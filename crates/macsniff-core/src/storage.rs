use crate::hardware::HardwareFacts;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_BENCHMARK_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_BENCHMARK_BYTES: usize = 64 * 1024 * 1024;
const CHUNK_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedReport {
    pub bytes_written: u64,
    pub read_mbps: u32,
    pub write_mbps: u32,
    pub duration_ms: u64,
    pub completed: bool,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageReport {
    /// NVMe Percentage Used (0–100+, vendor estimate of rated write life consumed).
    pub wear_percentage: Option<u8>,
    /// NVMe Available Spare percent, when smartctl reports it.
    pub available_spare: Option<u8>,
    /// True when a smartctl binary was found on disk (wear may still be unread).
    pub smartctl_available: bool,
    pub speed: Option<SpeedReport>,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BenchmarkPhase {
    Write,
    Read,
}

#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub phase: BenchmarkPhase,
    pub completed_bytes: usize,
    pub total_bytes: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum BenchmarkError {
    #[error("SSD benchmark size is invalid or exceeds 64 MiB")]
    InvalidSize,
    #[error("SSD benchmark I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("SSD benchmark was cancelled")]
    Cancelled,
}

const SMARTCTL_CANDIDATES: &[&str] = &[
    "/opt/homebrew/sbin/smartctl",
    "/opt/homebrew/bin/smartctl",
    "/usr/local/sbin/smartctl",
    "/usr/local/bin/smartctl",
];

const BREW_CANDIDATES: &[&str] = &["/opt/homebrew/bin/brew", "/usr/local/bin/brew"];

pub fn find_smartctl() -> Option<&'static str> {
    SMARTCTL_CANDIDATES
        .iter()
        .copied()
        .find(|path| Path::new(path).is_file())
}

pub fn find_brew() -> Option<&'static str> {
    BREW_CANDIDATES
        .iter()
        .copied()
        .find(|path| Path::new(path).is_file())
}

/// Install smartmontools via Homebrew so SSD wear (Percentage Used) can be read.
pub fn install_smartmontools() -> Result<&'static str, String> {
    if let Some(existing) = find_smartctl() {
        return Ok(existing);
    }
    let brew = find_brew().ok_or_else(|| {
        "Homebrew not found. Install Homebrew first, then tap Install smartctl again.".to_owned()
    })?;
    // Skip brew's auto-update — it often hangs on API downloads and looks like a stuck Install.
    crate::command::run_with_env(
        brew,
        &["install", "--formula", "smartmontools"],
        &[
            ("HOMEBREW_NO_AUTO_UPDATE", "1"),
            ("HOMEBREW_NO_ENV_HINTS", "1"),
            ("NONINTERACTIVE", "1"),
            ("CI", "1"),
        ],
        Duration::from_secs(180),
    )
    .map_err(|error| format!("brew install smartmontools failed: {error}"))?;
    find_smartctl().ok_or_else(|| {
        "smartmontools installed, but smartctl is not on the expected path yet. Restart Macsniff and retry."
            .to_owned()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NvmeWear {
    percentage_used: u8,
    available_spare: Option<u8>,
}

/// Parse smartctl JSON (-j) for NVMe Percentage Used / Available Spare.
pub(crate) fn parse_smartctl_wear_json(json: &str) -> Result<NvmeWear, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| format!("smartctl JSON: {error}"))?;
    let log = value
        .get("nvme_smart_health_information_log")
        .or_else(|| value.pointer("/nvme_smart_health_information_log"));
    let percentage = log
        .and_then(|item| item.get("percentage_used"))
        .and_then(serde_json::Value::as_u64)
        .or_else(|| {
            value
                .pointer("/ata_smart_attributes/table")
                .and_then(|table| table.as_array())
                .and_then(|rows| {
                    rows.iter().find_map(|row| {
                        let id = row.get("id").and_then(serde_json::Value::as_u64)?;
                        // ATA attribute 177 / 202 / 231 / 245 sometimes map to wear; prefer NVMe.
                        if id == 177 || id == 231 {
                            row.pointer("/raw/value")
                                .and_then(serde_json::Value::as_u64)
                                .or_else(|| row.get("value").and_then(serde_json::Value::as_u64))
                        } else {
                            None
                        }
                    })
                })
        })
        .ok_or_else(|| "smartctl output has no percentage_used".to_owned())?;
    let spare = log
        .and_then(|item| item.get("available_spare"))
        .and_then(serde_json::Value::as_u64)
        .map(|v| v.min(255) as u8);
    Ok(NvmeWear {
        percentage_used: percentage.min(255) as u8,
        available_spare: spare,
    })
}

fn read_wear_with_smartctl(smartctl: &str) -> Result<(NvmeWear, String), String> {
    // Prefer the whole internal disk; Apple Silicon usually exposes NVMe SMART on disk0.
    let devices = ["disk0", "/dev/disk0", "disk1", "/dev/disk1"];
    let mut last_error = "no device responded".to_owned();
    for device in devices {
        match crate::command::run_stdout(smartctl, &["-j", "-A", device], Duration::from_secs(12)) {
            Ok(json) => match parse_smartctl_wear_json(&json) {
                Ok(wear) => {
                    return Ok((wear, format!("{smartctl} -j -A {device}")));
                }
                Err(error) => last_error = error,
            },
            Err(error) => {
                // Some builds want -a instead of -A.
                match crate::command::run_stdout(
                    smartctl,
                    &["-j", "-a", device],
                    Duration::from_secs(12),
                ) {
                    Ok(json) => match parse_smartctl_wear_json(&json) {
                        Ok(wear) => {
                            return Ok((wear, format!("{smartctl} -j -a {device}")));
                        }
                        Err(error) => last_error = error,
                    },
                    Err(_) => last_error = error.to_string(),
                }
            }
        }
    }
    Err(last_error)
}

pub fn collect(hardware: &HardwareFacts) -> StorageReport {
    let mut sources = vec!["hardware report: system_profiler SPStorageDataType".to_owned()];
    let mut limitations = Vec::new();
    let smartctl_available = find_smartctl().is_some();
    let mut wear_percentage = None;
    let mut available_spare = None;

    if let Some(smartctl) = find_smartctl() {
        match read_wear_with_smartctl(smartctl) {
            Ok((wear, source)) => {
                wear_percentage = Some(wear.percentage_used);
                available_spare = wear.available_spare;
                sources.push(source);
            }
            Err(error) => {
                limitations.push(format!(
                    "smartctl is installed but SSD wear could not be read: {error}"
                ));
            }
        }
    } else {
        limitations.push(
            "SSD wear (Percentage Used) needs smartctl from Homebrew smartmontools — use Install on Static specs."
                .to_owned(),
        );
    }

    limitations.push(format!(
        "SMART status {:?} is only a basic pass/fail, not a wear or surface test.",
        hardware.smart_status
    ));

    StorageReport {
        wear_percentage,
        available_spare,
        smartctl_available,
        speed: None,
        sources,
        limitations,
    }
}

pub fn run_speed_test(
    directory: &Path,
    total_bytes: usize,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<SpeedReport, BenchmarkError> {
    if total_bytes == 0 || total_bytes > MAX_BENCHMARK_BYTES {
        return Err(BenchmarkError::InvalidSize);
    }
    let path = temporary_path(directory);
    let _guard = TempFileGuard(path.clone());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let buffer = vec![0xa5_u8; CHUNK_BYTES];
    let started = Instant::now();
    let write_started = Instant::now();
    let mut written = 0_usize;

    while written < total_bytes {
        if cancel.load(Ordering::Relaxed) {
            return Err(BenchmarkError::Cancelled);
        }
        let length = (total_bytes - written).min(CHUNK_BYTES);
        file.write_all(&buffer[..length])?;
        written += length;
        progress(Progress {
            phase: BenchmarkPhase::Write,
            completed_bytes: written,
            total_bytes,
        });
    }
    file.sync_all()?;
    drop(file);
    let write_elapsed = write_started.elapsed();
    let read_started = Instant::now();
    let mut file = File::open(&path)?;
    let mut read_buffer = vec![0_u8; CHUNK_BYTES];
    let mut read = 0_usize;
    while read < total_bytes {
        if cancel.load(Ordering::Relaxed) {
            return Err(BenchmarkError::Cancelled);
        }
        let length = file.read(&mut read_buffer)?;
        if length == 0 {
            break;
        }
        read += length;
        progress(Progress {
            phase: BenchmarkPhase::Read,
            completed_bytes: read,
            total_bytes,
        });
    }
    let read_elapsed = read_started.elapsed();
    let duration = started.elapsed();

    Ok(SpeedReport {
        bytes_written: written as u64,
        read_mbps: mbps(read, read_elapsed.as_secs_f64()),
        write_mbps: mbps(written, write_elapsed.as_secs_f64()),
        duration_ms: duration.as_millis() as u64,
        completed: read == total_bytes,
        limitations: vec![
            "One bounded 64 MiB maximum file; APFS caching, encryption and system load affect speed.".to_owned(),
            "Read speed may be cached. This is a comparative clue, not a laboratory benchmark.".to_owned(),
        ],
    })
}

fn mbps(bytes: usize, seconds: f64) -> u32 {
    if seconds <= 0.000_001 {
        return 0;
    }
    ((bytes as f64 / 1_000_000.0) / seconds).round() as u32
}

fn temporary_path(directory: &Path) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    directory.join(format!(".macsniff-ssd-{}-{nonce}.tmp", std::process::id()))
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("macsniff-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn benchmark_respects_write_limit_and_cleans_file() {
        let directory = test_directory("ssd-complete");
        let report =
            run_speed_test(&directory, 2 * CHUNK_BYTES, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(report.bytes_written, (2 * CHUNK_BYTES) as u64);
        assert!(report.completed);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn cancelled_benchmark_cleans_file() {
        let directory = test_directory("ssd-cancel");
        let cancel = AtomicBool::new(false);
        let result = run_speed_test(&directory, 2 * CHUNK_BYTES, &cancel, |event| {
            cancel.store(true, Ordering::Relaxed);
            assert_eq!(event.phase, BenchmarkPhase::Write);
        });
        assert!(matches!(result, Err(BenchmarkError::Cancelled)));
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn benchmark_size_is_bounded() {
        let directory = test_directory("ssd-limit");
        assert!(matches!(
            run_speed_test(
                &directory,
                MAX_BENCHMARK_BYTES + 1,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(BenchmarkError::InvalidSize)
        ));
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn parses_nvme_percentage_used_from_smartctl_json() {
        let json = r#"{
          "nvme_smart_health_information_log": {
            "critical_warning": 0,
            "available_spare": 100,
            "available_spare_threshold": 10,
            "percentage_used": 4
          }
        }"#;
        let wear = parse_smartctl_wear_json(json).unwrap();
        assert_eq!(wear.percentage_used, 4);
        assert_eq!(wear.available_spare, Some(100));
    }
}
