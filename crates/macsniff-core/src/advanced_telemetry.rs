use crate::telemetry::{self, TelemetryReading};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wait_timeout::ChildExt;

#[derive(Debug, thiserror::Error)]
pub enum AdvancedTelemetryError {
    #[error("could not start the macOS administrator request: {0}")]
    Start(#[from] std::io::Error),
    #[error("administrator access was cancelled or powermetrics failed to start")]
    AuthOrStart,
}

pub struct PowermetricsProcess {
    child: Child,
    output: PathBuf,
    cancel: PathBuf,
}

impl PowermetricsProcess {
    /// Start a long-running powermetrics session (admin prompt once).
    pub fn start_session() -> Result<Self, AdvancedTelemetryError> {
        Self::spawn(None)?.wait_until_ready(Duration::from_secs(90))
    }

    /// Start powermetrics for a bounded stress window (legacy path).
    pub fn start(duration: Duration) -> Result<Self, AdvancedTelemetryError> {
        let samples = duration.as_secs().saturating_add(2).max(2);
        Self::spawn(Some(samples))?.wait_until_ready(Duration::from_secs(90))
    }

    fn spawn(sample_count: Option<u64>) -> Result<Self, AdvancedTelemetryError> {
        let (output, cancel) = paths();
        std::fs::File::create(&output)?;
        // Apple Silicon has no `smc` sampler — that flag aborts powermetrics entirely.
        let sample_flag = sample_count
            .map(|count| format!(" -n {count}"))
            .unwrap_or_default();
        let command = format!(
            "/usr/bin/powermetrics --samplers cpu_power,gpu_power,thermal{sample_flag} -i 1000 > '{}' 2>/dev/null & pid=$!; while /bin/kill -0 \"$pid\" 2>/dev/null; do if [ -e '{}' ]; then /bin/kill -TERM \"$pid\"; exit 0; fi; /bin/sleep 1; done",
            output.display(),
            cancel.display()
        );
        let script = format!(
            "do shell script \"{}\" with administrator privileges",
            command.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let child = Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            child,
            output,
            cancel,
        })
    }

    fn wait_until_ready(mut self, timeout: Duration) -> Result<Self, AdvancedTelemetryError> {
        let deadline = Instant::now() + timeout;
        loop {
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                std::fs::remove_file(&self.output).ok();
                std::fs::remove_file(&self.cancel).ok();
                return Err(AdvancedTelemetryError::AuthOrStart);
            }
            if let Some(status) = self.child.try_wait()? {
                std::fs::remove_file(&self.output).ok();
                std::fs::remove_file(&self.cancel).ok();
                if status.success() {
                    // Shell loop exited cleanly without ever writing samples.
                    return Err(AdvancedTelemetryError::AuthOrStart);
                }
                return Err(AdvancedTelemetryError::AuthOrStart);
            }
            if output_looks_ready(&self.output) {
                return Ok(self);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn reading(&mut self) -> TelemetryReading {
        let mut reading = telemetry::basic_reading();
        if let Ok(output) = std::fs::read_to_string(&self.output) {
            // Prefer the latest sample block — logs grow quickly under stress.
            let advanced = parse(latest_chunk(&output));
            reading.cpu_frequency_ghz = advanced.cpu_frequency_ghz;
            reading.gpu_frequency_ghz = advanced.gpu_frequency_ghz;
            // Prefer HID temps on Apple Silicon; fall back to any parsed text temps (Intel/SMC).
            reading.cpu_temperature_c = advanced.cpu_temperature_c;
            reading.gpu_temperature_c = advanced.gpu_temperature_c;
        }
        let (hid_cpu, hid_gpu) = hid_temperatures();
        if hid_cpu.is_some() {
            reading.cpu_temperature_c = hid_cpu;
        }
        if hid_gpu.is_some() {
            reading.gpu_temperature_c = hid_gpu;
        } else if reading.gpu_temperature_c.is_none() {
            // Unified SoC: when no GPU-named sensor exists, mirror CPU/SoC die for charts.
            reading.gpu_temperature_c = reading.cpu_temperature_c;
        }
        // SMC SoC max (TCMz) tracks hotspot better than PMU HID on recent chips.
        if let Some(soc) = crate::smc::read_soc_max_temp_c() {
            reading.cpu_temperature_c = Some(soc);
        }
        reading.fan_rpm = crate::smc::read_fans().rpm_max.or(reading.fan_rpm);
        reading
    }
}

fn latest_chunk(output: &str) -> &str {
    const MAX: usize = 64 * 1024;
    if output.len() <= MAX {
        return output;
    }
    let tail = &output[output.len() - MAX..];
    match tail.find('\n') {
        Some(index) => &tail[index + 1..],
        None => tail,
    }
}

impl Drop for PowermetricsProcess {
    fn drop(&mut self) {
        std::fs::write(&self.cancel, b"stop").ok();
        if self
            .child
            .wait_timeout(Duration::from_secs(4))
            .ok()
            .flatten()
            .is_none()
        {
            self.child.kill().ok();
            self.child.wait().ok();
        }
        std::fs::remove_file(&self.output).ok();
        std::fs::remove_file(&self.cancel).ok();
    }
}

fn output_looks_ready(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() < 32 {
        return false;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let lower = text.to_ascii_lowercase();
    lower.contains("frequency") || lower.contains("thermal") || lower.contains("power")
}

fn paths() -> (PathBuf, PathBuf) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let base = std::env::temp_dir();
    (
        base.join(format!(
            ".macsniff-powermetrics-{}-{nonce}.out",
            std::process::id()
        )),
        base.join(format!(
            ".macsniff-powermetrics-{}-{nonce}.stop",
            std::process::id()
        )),
    )
}

#[derive(Default)]
struct AdvancedReading {
    cpu_temperature_c: Option<f64>,
    gpu_temperature_c: Option<f64>,
    cpu_frequency_ghz: Option<f64>,
    gpu_frequency_ghz: Option<f64>,
}

fn parse(output: &str) -> AdvancedReading {
    let mut reading = AdvancedReading::default();
    let mut e_cluster_ghz: Option<f64> = None;
    let mut p_cluster_ghz: Option<f64> = None;
    let mut core_ghz: Option<f64> = None;

    for line in output.lines() {
        let lower = line.trim().to_ascii_lowercase();

        if lower.contains("temperature") {
            let Some(value) = numeric_after_colon(&lower) else {
                continue;
            };
            if lower.contains("cpu") {
                reading.cpu_temperature_c = Some(value);
            } else if lower.contains("gpu") {
                reading.gpu_temperature_c = Some(value);
            }
            continue;
        }

        // Skip residency histograms — they embed "1020 MHz: 46%" and "100.00%" and
        // were misread as ~0.1 GHz. Only trust explicit frequency summary lines.
        if !lower.contains("frequency") || lower.contains("residency") {
            continue;
        }

        let Some(mhz) = frequency_mhz(&lower) else {
            continue;
        };
        let ghz = if lower.contains("ghz") {
            mhz
        } else {
            mhz / 1000.0
        };

        if lower.contains("gpu") {
            reading.gpu_frequency_ghz = Some(ghz);
        } else if is_performance_cluster(&lower) {
            p_cluster_ghz = Some(match p_cluster_ghz {
                Some(previous) => previous.max(ghz),
                None => ghz,
            });
        } else if lower.contains("e-cluster") || lower.contains("ecpu") {
            e_cluster_ghz = Some(ghz);
        } else if looks_like_per_core_cpu_frequency(&lower) {
            core_ghz = Some(match core_ghz {
                Some(previous) => previous.max(ghz),
                None => ghz,
            });
        } else if lower.contains("cpu frequency") || lower.contains("cpu die") {
            reading.cpu_frequency_ghz = Some(ghz);
        }
    }

    // Prefer P-cluster HW active frequency under stress (P0/P1-Cluster on Apple Silicon).
    reading.cpu_frequency_ghz = p_cluster_ghz
        .or(reading.cpu_frequency_ghz)
        .or(core_ghz)
        .or(e_cluster_ghz);
    reading
}

fn is_performance_cluster(lower: &str) -> bool {
    if lower.contains("pcpu") {
        return true;
    }
    for token in lower.split_whitespace() {
        let token = token.trim_end_matches(':');
        // "p-cluster", "p0-cluster", "p1-cluster", …
        if token == "p-cluster" {
            return true;
        }
        if token.starts_with('p') && token.ends_with("-cluster") && !token.starts_with("e") {
            return true;
        }
    }
    false
}

fn looks_like_per_core_cpu_frequency(lower: &str) -> bool {
    // "cpu 4 frequency: 4056 mhz"
    let mut parts = lower.split_whitespace();
    matches!(parts.next(), Some("cpu"))
        && parts
            .next()
            .is_some_and(|part| part.chars().all(|c| c.is_ascii_digit()))
        && lower.contains("frequency")
}

fn frequency_mhz(lower: &str) -> Option<f64> {
    // "p0-cluster hw active frequency: 4004 mhz"
    if let Some(value) = numeric_after_colon(lower) {
        if value > 0.0 {
            return Some(value);
        }
    }
    // "… frequency 4004 mhz"
    let mut previous: Option<&str> = None;
    for token in lower.split_whitespace() {
        if token == "mhz" || token == "ghz" {
            if let Some(raw) = previous {
                let cleaned =
                    raw.trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
                if let Ok(value) = cleaned.replace(',', ".").parse::<f64>() {
                    if value > 0.0 {
                        return Some(value);
                    }
                }
            }
        }
        previous = Some(token);
    }
    None
}

fn numeric_after_colon(line: &str) -> Option<f64> {
    let value = line.split_once(':')?.1.trim();
    value
        .split_whitespace()
        .next()?
        .trim_matches(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
        .replace(',', ".")
        .parse()
        .ok()
}

/// CPU/GPU package temperatures via IOHID (no admin). Works on Apple Silicon where `smc` is gone.
#[cfg(target_os = "macos")]
fn hid_temperatures() -> (Option<f64>, Option<f64>) {
    hid::read_cpu_gpu_temps()
}

#[cfg(not(target_os = "macos"))]
fn hid_temperatures() -> (Option<f64>, Option<f64>) {
    (None, None)
}

/// Advanced reading without powermetrics (HID temps only) — used if the session is unavailable mid-run.
pub fn hid_only_reading() -> TelemetryReading {
    let mut reading = telemetry::basic_reading();
    let (cpu, gpu) = hid_temperatures();
    reading.cpu_temperature_c = cpu;
    reading.gpu_temperature_c = gpu.or(cpu);
    reading
}

pub fn stop_files_remain(directory: &Path) -> bool {
    std::fs::read_dir(directory)
        .map(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".macsniff-powermetrics-")
            })
        })
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
mod hid {
    use std::ffi::c_void;
    use std::ptr;

    type CFIndex = isize;
    type CFTypeRef = *const c_void;
    type CFAllocatorRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFNumberType = i32;

    #[repr(C)]
    struct CFDictionaryKeyCallBacks {
        version: isize,
        retain: *const c_void,
        release: *const c_void,
        copy_description: *const c_void,
        equal: *const c_void,
        hash: *const c_void,
    }

    #[repr(C)]
    struct CFDictionaryValueCallBacks {
        version: isize,
        retain: *const c_void,
        release: *const c_void,
        copy_description: *const c_void,
        equal: *const c_void,
    }

    type IOHIDEventSystemClientRef = *const c_void;
    type IOHIDServiceClientRef = *const c_void;
    type IOHIDEventRef = *const c_void;

    const K_CF_NUMBER_INT_TYPE: CFNumberType = 9;
    const K_HID_PAGE_APPLE_VENDOR: i32 = 0xff00;
    const K_HID_USAGE_TEMP_SENSOR: i32 = 0x0005;
    const K_IOHID_EVENT_TYPE_TEMPERATURE: i64 = 15;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFAllocatorDefault: CFAllocatorRef;
        static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
        static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;
        fn CFRelease(cf: CFTypeRef);
        fn CFNumberCreate(
            allocator: CFAllocatorRef,
            the_type: CFNumberType,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFDictionaryCreate(
            allocator: CFAllocatorRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: CFIndex,
            key_call_backs: *const CFDictionaryKeyCallBacks,
            value_call_backs: *const CFDictionaryValueCallBacks,
        ) -> CFDictionaryRef;
        fn CFStringCreateWithCString(
            alloc: CFAllocatorRef,
            c_str: *const i8,
            encoding: u32,
        ) -> CFStringRef;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut i8,
            buffer_size: CFIndex,
            encoding: u32,
        ) -> u8;
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOHIDEventSystemClientCreate(allocator: CFAllocatorRef) -> IOHIDEventSystemClientRef;
        fn IOHIDEventSystemClientSetMatching(
            client: IOHIDEventSystemClientRef,
            matching: CFDictionaryRef,
        ) -> i32;
        fn IOHIDEventSystemClientCopyServices(client: IOHIDEventSystemClientRef) -> CFArrayRef;
        fn IOHIDServiceClientCopyProperty(
            service: IOHIDServiceClientRef,
            key: CFStringRef,
        ) -> CFTypeRef;
        fn IOHIDServiceClientCopyEvent(
            service: IOHIDServiceClientRef,
            event_type: i64,
            options: i32,
            unused: i64,
        ) -> IOHIDEventRef;
        fn IOHIDEventGetFloatValue(event: IOHIDEventRef, field: i32) -> f64;
    }

    pub fn read_cpu_gpu_temps() -> (Option<f64>, Option<f64>) {
        unsafe {
            let mut page = K_HID_PAGE_APPLE_VENDOR;
            let mut usage = K_HID_USAGE_TEMP_SENSOR;
            let page_num = CFNumberCreate(
                kCFAllocatorDefault,
                K_CF_NUMBER_INT_TYPE,
                (&raw mut page) as *mut c_void,
            );
            let usage_num = CFNumberCreate(
                kCFAllocatorDefault,
                K_CF_NUMBER_INT_TYPE,
                (&raw mut usage) as *mut c_void,
            );
            if page_num.is_null() || usage_num.is_null() {
                return (None, None);
            }

            let key_page = CFStringCreateWithCString(
                kCFAllocatorDefault,
                c"PrimaryUsagePage".as_ptr(),
                K_CF_STRING_ENCODING_UTF8,
            );
            let key_usage = CFStringCreateWithCString(
                kCFAllocatorDefault,
                c"PrimaryUsage".as_ptr(),
                K_CF_STRING_ENCODING_UTF8,
            );
            let keys = [key_page, key_usage];
            let values = [page_num, usage_num];
            let matching = CFDictionaryCreate(
                kCFAllocatorDefault,
                keys.as_ptr(),
                values.as_ptr(),
                2,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            );
            CFRelease(page_num);
            CFRelease(usage_num);
            CFRelease(key_page);
            CFRelease(key_usage);
            if matching.is_null() {
                return (None, None);
            }

            let system = IOHIDEventSystemClientCreate(kCFAllocatorDefault);
            if system.is_null() {
                CFRelease(matching);
                return (None, None);
            }
            IOHIDEventSystemClientSetMatching(system, matching);
            CFRelease(matching);

            let services = IOHIDEventSystemClientCopyServices(system);
            // system client is not CFRelease'd — matches common HID samples.
            if services.is_null() {
                return (None, None);
            }

            let product_key = CFStringCreateWithCString(
                kCFAllocatorDefault,
                c"Product".as_ptr(),
                K_CF_STRING_ENCODING_UTF8,
            );
            let mut cpu_vals: Vec<f64> = Vec::new();
            let mut gpu_vals: Vec<f64> = Vec::new();
            let mut pmu_die: Vec<f64> = Vec::new();
            let count = CFArrayGetCount(services);
            for index in 0..count {
                let service = CFArrayGetValueAtIndex(services, index) as IOHIDServiceClientRef;
                if service.is_null() {
                    continue;
                }
                let name_ref = if product_key.is_null() {
                    ptr::null()
                } else {
                    IOHIDServiceClientCopyProperty(service, product_key)
                };
                let name = cfstring_to_string(name_ref);
                if !name_ref.is_null() {
                    CFRelease(name_ref);
                }
                let event =
                    IOHIDServiceClientCopyEvent(service, K_IOHID_EVENT_TYPE_TEMPERATURE, 0, 0);
                if event.is_null() {
                    continue;
                }
                let temp =
                    IOHIDEventGetFloatValue(event, (K_IOHID_EVENT_TYPE_TEMPERATURE << 16) as i32);
                CFRelease(event);
                if !(1.0..=150.0).contains(&temp) {
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                if lower.contains("gpu") || (lower.starts_with("pmu tp") && lower.ends_with('g')) {
                    gpu_vals.push(temp);
                } else if lower.contains("pacc")
                    || lower.contains("eacc")
                    || lower.contains("cpu")
                    || lower.contains("mtr temp")
                {
                    cpu_vals.push(temp);
                } else if lower.contains("tdie") {
                    pmu_die.push(temp);
                }
            }
            if !product_key.is_null() {
                CFRelease(product_key);
            }
            CFRelease(services);

            let cpu = average(&cpu_vals).or_else(|| average(&pmu_die));
            let gpu = average(&gpu_vals).or(cpu);
            (cpu, gpu)
        }
    }

    fn average(values: &[f64]) -> Option<f64> {
        if values.is_empty() {
            return None;
        }
        Some(values.iter().sum::<f64>() / values.len() as f64)
    }

    unsafe fn cfstring_to_string(value: CFTypeRef) -> String {
        if value.is_null() {
            return String::new();
        }
        let mut buffer = [0i8; 128];
        let ok = unsafe {
            CFStringGetCString(
                value,
                buffer.as_mut_ptr(),
                buffer.len() as CFIndex,
                K_CF_STRING_ENCODING_UTF8,
            )
        };
        if ok == 0 {
            return String::new();
        }
        unsafe {
            std::ffi::CStr::from_ptr(buffer.as_ptr())
                .to_string_lossy()
                .into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_latest_cpu_and_gpu_samples() {
        let output = r#"
          CPU temperature: 60.50 C
          GPU temperature: 50.00 C
          CPU frequency: 3200 MHz
          GPU frequency: 1200 MHz
          CPU die temperature: 66.25 C
          GPU die temperature: 58.00 C
          CPU frequency: 3400 MHz
          GPU frequency: 1400 MHz
        "#;
        let reading = parse(output);
        assert_eq!(reading.cpu_temperature_c, Some(66.25));
        assert_eq!(reading.gpu_temperature_c, Some(58.0));
        assert_eq!(reading.cpu_frequency_ghz, Some(3.4));
        assert_eq!(reading.gpu_frequency_ghz, Some(1.4));
    }

    #[test]
    fn parses_apple_silicon_cluster_frequencies() {
        let output = r#"
**** Processor usage ****
E-Cluster HW active frequency: 1020 MHz
E-Cluster HW active residency: 100.00% (1020 MHz:  50% 1320 MHz:  18%)
P0-Cluster HW active frequency: 4004 MHz
P0-Cluster HW active residency: 100.00% (1092 MHz:   0% 4056 MHz:  68%)
P1-Cluster HW active frequency: 3218 MHz
**** GPU usage ****
GPU HW active frequency: 696 MHz
GPU HW active residency:  39.50% (338 MHz:  40% 618 MHz:   0%)
Current pressure level: Nominal
        "#;
        let reading = parse(output);
        // Max of P0/P1 — residency percentages must not become 0.1 GHz.
        assert_eq!(reading.cpu_frequency_ghz, Some(4.004));
        assert_eq!(reading.gpu_frequency_ghz, Some(0.696));
        assert_eq!(reading.cpu_temperature_c, None);
    }

    #[test]
    fn drop_stops_child_and_removes_temporary_files() {
        let (output, cancel) = paths();
        std::fs::write(&output, b"sample").unwrap();
        let child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let process = PowermetricsProcess {
            child,
            output: output.clone(),
            cancel: cancel.clone(),
        };
        drop(process);
        assert!(!output.exists());
        assert!(!cancel.exists());
    }

    #[test]
    fn malformed_lines_do_not_fabricate_measurements() {
        let reading = parse("permission denied\nCPU temperature: unknown");
        assert_eq!(reading.cpu_temperature_c, None);
        assert_eq!(reading.cpu_frequency_ghz, None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn hid_temperatures_return_plausible_cpu_on_this_machine() {
        let (cpu, gpu) = hid_temperatures();
        // Sensors vary by chip; when present they should be sane.
        if let Some(value) = cpu {
            assert!((1.0..=150.0).contains(&value), "cpu temp {value}");
        }
        if let Some(value) = gpu {
            assert!((1.0..=150.0).contains(&value), "gpu temp {value}");
        }
    }
}
