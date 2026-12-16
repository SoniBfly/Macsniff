use crate::telemetry::{self, TelemetryReading};
use metal::{Device, MTLResourceOptions, MTLSize};
use serde::{Deserialize, Serialize};
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Hard cap on stored samples so a 30–60 minute run cannot grow without bound.
pub const MAX_STORED_SAMPLES: usize = 360;
/// Conveyor Speed check allows short chips (30s / 1 min) through the same runner.
pub const MIN_TIMED_DURATION_MS: u64 = 30_000;
pub const MAX_TIMED_DURATION_MS: u64 = 3_600_000;
/// Legacy alias used by older call sites / tests.
pub const MIN_LONG_DURATION_MS: u64 = MIN_TIMED_DURATION_MS;
pub const MAX_LONG_DURATION_MS: u64 = MAX_TIMED_DURATION_MS;
pub const PRESET_5_MIN_MS: u64 = 300_000;
pub const PRESET_15_MIN_MS: u64 = 900_000;
pub const PRESET_30_MIN_MS: u64 = 1_800_000;

#[derive(Debug, Clone, Copy)]
pub struct StressConfig {
    pub duration: Duration,
    pub sample_interval: Duration,
    pub enable_cpu: bool,
    pub enable_gpu: bool,
}

impl StressConfig {
    pub fn quick() -> Self {
        Self {
            duration: Duration::from_secs(60),
            sample_interval: Duration::from_secs(1),
            enable_cpu: true,
            enable_gpu: true,
        }
    }

    /// Long stress: same CPU+GPU workload, sample interval scaled to keep ≤ [`MAX_STORED_SAMPLES`].
    pub fn long(duration: Duration) -> Result<Self, StressError> {
        Self::timed(duration)
    }

    /// Unified Speed check duration (30s … 60 min).
    pub fn timed(duration: Duration) -> Result<Self, StressError> {
        let ms = duration.as_millis() as u64;
        if !(MIN_TIMED_DURATION_MS..=MAX_TIMED_DURATION_MS).contains(&ms) {
            return Err(StressError::InvalidConfig);
        }
        Ok(Self {
            duration,
            sample_interval: sample_interval_for(duration),
            enable_cpu: true,
            enable_gpu: true,
        })
    }
}

fn sample_interval_for(duration: Duration) -> Duration {
    let secs = duration.as_secs().max(1);
    let target = (secs / MAX_STORED_SAMPLES as u64).clamp(1, 5);
    Duration::from_secs(target)
}

/// Keep at most `max` samples by retaining endpoints and evenly spaced points.
pub fn decimate_samples(samples: &[TelemetrySample], max: usize) -> Vec<TelemetrySample> {
    if samples.len() <= max || max < 2 {
        return samples.to_vec();
    }
    let last = samples.len() - 1;
    let mut kept = Vec::with_capacity(max);
    for index in 0..max {
        let source = if index == max - 1 {
            last
        } else {
            index * last / (max - 1)
        };
        if kept.last().is_some_and(|previous: &TelemetrySample| {
            previous.elapsed_ms == samples[source].elapsed_ms
        }) {
            continue;
        }
        kept.push(samples[source].clone());
    }
    kept
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySample {
    pub elapsed_ms: u64,
    pub cpu_score: f64,
    pub gpu_score: f64,
    pub thermal_state: String,
    pub cpu_temperature_c: Option<f64>,
    pub gpu_temperature_c: Option<f64>,
    pub cpu_frequency_ghz: Option<f64>,
    pub gpu_frequency_ghz: Option<f64>,
    #[serde(default)]
    pub fan_rpm: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StressReport {
    pub requested_duration_ms: u64,
    pub elapsed_ms: u64,
    pub completed: bool,
    pub samples: Vec<TelemetrySample>,
    pub cpu_degradation_percent: Option<f64>,
    pub gpu_degradation_percent: Option<f64>,
    pub telemetry_mode: String,
    pub limitations: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum StressError {
    #[error("stress duration or sample interval is invalid")]
    InvalidConfig,
    #[error("no supported stress workload is available")]
    NoWorkload,
}

pub fn run(
    config: StressConfig,
    cancel: &AtomicBool,
    progress: impl FnMut(TelemetrySample),
) -> Result<StressReport, StressError> {
    let mut basic = telemetry::basic_reading;
    run_with_telemetry(config, cancel, progress, &mut basic)
}

pub fn run_with_telemetry(
    config: StressConfig,
    cancel: &AtomicBool,
    mut progress: impl FnMut(TelemetrySample),
    telemetry: &mut dyn FnMut() -> TelemetryReading,
) -> Result<StressReport, StressError> {
    if config.duration.is_zero()
        || config.sample_interval.is_zero()
        || config.duration > Duration::from_secs(60 * 60 * 4)
        || (!config.enable_cpu && !config.enable_gpu)
    {
        return Err(StressError::InvalidConfig);
    }

    let started = Instant::now();
    let cpu_counter = Arc::new(AtomicU64::new(0));
    let gpu_counter = Arc::new(AtomicU64::new(0));
    let worker_cancel = Arc::new(AtomicBool::new(false));
    let mut cpu_workers = Vec::new();
    let mut limitations = Vec::new();

    if config.enable_cpu {
        let threads = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1);
        for _ in 0..threads {
            let counter = Arc::clone(&cpu_counter);
            let worker_cancel = Arc::clone(&worker_cancel);
            cpu_workers.push(std::thread::spawn(move || cpu_work(counter, worker_cancel)));
        }
    }

    let mut gpu = if config.enable_gpu {
        match GpuWorkload::new() {
            Ok(workload) => Some(workload),
            Err(error) => {
                limitations.push(format!("Metal GPU workload unavailable: {error}"));
                None
            }
        }
    } else {
        None
    };
    if cpu_workers.is_empty() && gpu.is_none() {
        return Err(StressError::NoWorkload);
    }

    let mut samples = Vec::new();
    let mut last_sample = Instant::now();
    let mut last_cpu = 0_u64;
    let mut last_gpu = 0_u64;
    let mut cancelled = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        if started.elapsed() >= config.duration {
            break;
        }
        if let Some(workload) = gpu.as_mut() {
            workload.run_iteration();
            gpu_counter.fetch_add(1, Ordering::Relaxed);
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
        if last_sample.elapsed() >= config.sample_interval {
            let sample = sample(
                started.elapsed(),
                last_sample.elapsed(),
                &cpu_counter,
                &gpu_counter,
                &mut last_cpu,
                &mut last_gpu,
                telemetry(),
            );
            last_sample = Instant::now();
            progress(sample.clone());
            samples.push(sample);
        }
    }
    worker_cancel.store(true, Ordering::Relaxed);
    for worker in cpu_workers {
        worker.join().ok();
    }
    let elapsed = started.elapsed();
    if samples.is_empty() || elapsed < config.sample_interval {
        let sample = sample(
            elapsed,
            elapsed,
            &cpu_counter,
            &gpu_counter,
            &mut last_cpu,
            &mut last_gpu,
            telemetry(),
        );
        progress(sample.clone());
        samples.push(sample);
    }

    let samples = decimate_samples(&samples, MAX_STORED_SAMPLES);
    let cpu_degradation_percent = degradation(&samples, true);
    let gpu_degradation_percent = degradation(&samples, false);
    limitations.push(
        "Throughput degradation can have many causes and is not proof of thermal throttling."
            .to_owned(),
    );
    limitations.push(
        "Display sleep and power-source changes can interrupt a long run; stay awake and preferably on AC power."
            .to_owned(),
    );
    if cancelled {
        limitations.push("Test was stopped early. Incomplete is not a pass.".to_owned());
    }
    if samples
        .iter()
        .all(|sample| sample.cpu_temperature_c.is_none())
    {
        limitations.push(
            "CPU/GPU temperature and frequency were unavailable in basic telemetry mode."
                .to_owned(),
        );
    }
    let advanced = samples
        .iter()
        .any(|sample| sample.cpu_temperature_c.is_some() || sample.cpu_frequency_ghz.is_some());

    Ok(StressReport {
        requested_duration_ms: config.duration.as_millis() as u64,
        elapsed_ms: elapsed.as_millis() as u64,
        completed: !cancelled,
        samples,
        cpu_degradation_percent,
        gpu_degradation_percent,
        telemetry_mode: if advanced { "advanced" } else { "basic" }.to_owned(),
        limitations,
    })
}

fn cpu_work(counter: Arc<AtomicU64>, cancel: Arc<AtomicBool>) {
    let mut value = 0x9e37_79b9_u64;
    let mut local = 0_u64;
    while !cancel.load(Ordering::Relaxed) {
        for _ in 0..10_000 {
            value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            value ^= value.rotate_left(17);
            black_box(value);
        }
        local += 10_000;
        if local >= 100_000 {
            counter.fetch_add(local, Ordering::Relaxed);
            local = 0;
        }
    }
    if local > 0 {
        counter.fetch_add(local, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn sample(
    elapsed: Duration,
    interval: Duration,
    cpu_counter: &AtomicU64,
    gpu_counter: &AtomicU64,
    last_cpu: &mut u64,
    last_gpu: &mut u64,
    reading: TelemetryReading,
) -> TelemetrySample {
    let cpu = cpu_counter.load(Ordering::Relaxed);
    let gpu = gpu_counter.load(Ordering::Relaxed);
    let seconds = interval.as_secs_f64().max(0.000_001);
    let sample = TelemetrySample {
        elapsed_ms: elapsed.as_millis() as u64,
        cpu_score: (cpu - *last_cpu) as f64 / seconds / 1_000_000.0,
        gpu_score: (gpu - *last_gpu) as f64 / seconds,
        thermal_state: reading.thermal_state,
        cpu_temperature_c: reading.cpu_temperature_c,
        gpu_temperature_c: reading.gpu_temperature_c,
        cpu_frequency_ghz: reading.cpu_frequency_ghz,
        gpu_frequency_ghz: reading.gpu_frequency_ghz,
        fan_rpm: reading.fan_rpm,
    };
    *last_cpu = cpu;
    *last_gpu = gpu;
    sample
}

fn degradation(samples: &[TelemetrySample], cpu: bool) -> Option<f64> {
    let baseline = samples.first()?;
    let latest = samples.last()?;
    let (baseline_score, latest_score) = if cpu {
        (baseline.cpu_score, latest.cpu_score)
    } else {
        (baseline.gpu_score, latest.gpu_score)
    };
    if baseline_score <= 0.0 || latest_score <= 0.0 {
        return None;
    }
    Some(((baseline_score - latest_score) / baseline_score * 100.0).clamp(0.0, 100.0))
}

struct GpuWorkload {
    queue: metal::CommandQueue,
    pipeline: metal::ComputePipelineState,
    buffer: metal::Buffer,
    size: MTLSize,
    threads: MTLSize,
}

impl GpuWorkload {
    fn new() -> Result<Self, String> {
        let device = Device::system_default().ok_or("no Metal device".to_owned())?;
        let shader = r#"
            #include <metal_stdlib>
            using namespace metal;
            kernel void macsniff_burn(device uint* values [[buffer(0)]], uint index [[thread_position_in_grid]]) {
                uint value = values[index];
                for (uint i = 0; i < 64; ++i) {
                    value = value * 1664525u + 1013904223u;
                    value ^= rotate(value, 17u);
                }
                values[index] = value;
            }
        "#;
        let library = device
            .new_library_with_source(shader, &metal::CompileOptions::new())
            .map_err(|error| error.to_string())?;
        let function = library
            .get_function("macsniff_burn", None)
            .map_err(|error| error.to_string())?;
        let pipeline = device
            .new_compute_pipeline_state_with_function(&function)
            .map_err(|error| error.to_string())?;
        let count = 1_048_576_usize;
        let buffer = device.new_buffer(
            (count * std::mem::size_of::<u32>()) as u64,
            MTLResourceOptions::StorageModeShared,
        );
        Ok(Self {
            queue: device.new_command_queue(),
            pipeline,
            buffer,
            size: MTLSize::new(count as u64, 1, 1),
            threads: MTLSize::new(64, 1, 1),
        })
    }

    fn run_iteration(&mut self) {
        let command = self.queue.new_command_buffer();
        let encoder = command.new_compute_command_encoder();
        encoder.set_compute_pipeline_state(&self.pipeline);
        encoder.set_buffer(0, Some(&self.buffer), 0);
        encoder.dispatch_threads(self.size, self.threads);
        encoder.end_encoding();
        command.commit();
        command.wait_until_completed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_cpu_run_produces_samples_and_completes() {
        let report = run(
            StressConfig {
                duration: Duration::from_millis(80),
                sample_interval: Duration::from_millis(20),
                enable_cpu: true,
                enable_gpu: false,
            },
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert!(report.completed);
        assert!(!report.samples.is_empty());
        assert!(report.samples.iter().any(|sample| sample.cpu_score > 0.0));
    }

    #[test]
    fn cancelled_run_returns_incomplete_report() {
        let cancel = AtomicBool::new(true);
        let report = run(StressConfig::quick(), &cancel, |_| {}).unwrap();
        assert!(!report.completed);
        assert!(
            report
                .limitations
                .iter()
                .any(|item| item.contains("stopped early"))
        );
    }

    #[test]
    fn invalid_config_is_rejected() {
        let result = run(
            StressConfig {
                duration: Duration::ZERO,
                sample_interval: Duration::from_millis(10),
                enable_cpu: true,
                enable_gpu: false,
            },
            &AtomicBool::new(false),
            |_| {},
        );
        assert!(matches!(result, Err(StressError::InvalidConfig)));
    }

    #[test]
    fn long_config_scales_sample_interval_and_rejects_out_of_range() {
        let five = StressConfig::long(Duration::from_millis(PRESET_5_MIN_MS)).unwrap();
        assert_eq!(five.sample_interval, Duration::from_secs(1));
        let thirty = StressConfig::long(Duration::from_millis(PRESET_30_MIN_MS)).unwrap();
        assert_eq!(thirty.sample_interval, Duration::from_secs(5));
        assert!(StressConfig::timed(Duration::from_secs(30)).is_ok());
        assert!(StressConfig::timed(Duration::from_secs(10)).is_err());
        assert!(StressConfig::long(Duration::from_secs(60 * 90)).is_err());
    }

    #[test]
    fn decimate_keeps_endpoints_and_bounds_length() {
        let samples: Vec<_> = (0..1000)
            .map(|index| TelemetrySample {
                elapsed_ms: index * 1000,
                cpu_score: index as f64,
                gpu_score: 0.0,
                thermal_state: "nominal".into(),
                cpu_temperature_c: None,
                gpu_temperature_c: None,
                cpu_frequency_ghz: None,
                gpu_frequency_ghz: None,
                fan_rpm: None,
            })
            .collect();
        let kept = decimate_samples(&samples, MAX_STORED_SAMPLES);
        assert!(kept.len() <= MAX_STORED_SAMPLES);
        assert_eq!(kept.first().unwrap().elapsed_ms, 0);
        assert_eq!(
            kept.last().unwrap().elapsed_ms,
            samples.last().unwrap().elapsed_ms
        );
    }
}
