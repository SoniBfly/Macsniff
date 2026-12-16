use crate::hardware::HardwareFacts;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const DEFAULT_TEST_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_TEST_BYTES: usize = 256 * 1024 * 1024;
const CHUNK_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInfo {
    pub size_gb: Option<u32>,
    pub memory_type: Option<String>,
    pub manufacturer: Option<String>,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryTestReport {
    pub bytes_tested: u64,
    pub patterns: u8,
    pub errors: u64,
    pub duration_ms: u64,
    pub completed: bool,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub completed_bytes: usize,
    pub total_bytes: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum MemoryError {
    #[error("memory command failed: {0}")]
    Command(#[from] crate::command::CommandError),
    #[error("invalid memory JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("memory test size is invalid or exceeds 256 MiB")]
    InvalidSize,
    #[error("memory test was cancelled")]
    Cancelled,
}

pub fn collect(hardware: &HardwareFacts) -> Result<MemoryInfo, MemoryError> {
    let output = crate::command::run(
        "/usr/sbin/system_profiler",
        &["-json", "SPMemoryDataType"],
        Duration::from_secs(10),
    )?;
    parse(&output, hardware)
}

pub fn parse(json: &str, hardware: &HardwareFacts) -> Result<MemoryInfo, MemoryError> {
    let root: Value = serde_json::from_str(json)?;
    let item = root
        .get("SPMemoryDataType")
        .and_then(Value::as_array)
        .and_then(|items| items.first());
    let memory_type = item
        .and_then(|item| item.get("dimm_type"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let manufacturer = item
        .and_then(|item| item.get("dimm_manufacturer"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let size_gb = item
        .and_then(|item| item.get("SPMemoryDataType"))
        .and_then(Value::as_str)
        .and_then(|value| value.split_whitespace().next()?.parse().ok())
        .or(hardware.memory_gb);
    let mut limitations = Vec::new();
    if memory_type.is_none() {
        limitations.push("Unified memory type is not exposed by this Mac.".to_owned());
    }
    if manufacturer.is_none() {
        limitations.push("Memory manufacturer is not exposed by this Mac.".to_owned());
    }
    limitations.push(
        "Type and manufacturer are reported only when present in SPMemoryDataType.".to_owned(),
    );
    Ok(MemoryInfo {
        size_gb,
        memory_type,
        manufacturer,
        sources: vec!["system_profiler -json SPMemoryDataType".to_owned()],
        limitations,
    })
}

pub fn run_test(
    bytes: usize,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<MemoryTestReport, MemoryError> {
    if bytes == 0 || bytes > MAX_TEST_BYTES {
        return Err(MemoryError::InvalidSize);
    }
    let patterns: [u8; 4] = [0x00, 0xff, 0xaa, 0x55];
    let total_bytes = bytes
        .checked_mul(patterns.len() + 8)
        .ok_or(MemoryError::InvalidSize)?;
    let mut memory = vec![0_u8; bytes];
    let started = Instant::now();
    let mut completed_bytes = 0_usize;
    let mut errors = 0_u64;

    for pattern in patterns {
        test_pattern(
            &mut memory,
            pattern,
            cancel,
            &mut completed_bytes,
            total_bytes,
            &mut errors,
            &mut progress,
        )?;
    }
    for bit in 0..8 {
        test_pattern(
            &mut memory,
            1 << bit,
            cancel,
            &mut completed_bytes,
            total_bytes,
            &mut errors,
            &mut progress,
        )?;
    }
    black_box(&memory);

    Ok(MemoryTestReport {
        bytes_tested: bytes as u64,
        patterns: 12,
        errors,
        duration_ms: started.elapsed().as_millis() as u64,
        completed: true,
        limitations: vec![
            "Bounded userspace patterns do not test all physical RAM or memory reserved by macOS."
                .to_owned(),
            "Zero errors is a short-pass result, not proof of memory stability.".to_owned(),
        ],
    })
}

#[allow(clippy::too_many_arguments)]
fn test_pattern(
    memory: &mut [u8],
    pattern: u8,
    cancel: &AtomicBool,
    completed_bytes: &mut usize,
    total_bytes: usize,
    errors: &mut u64,
    progress: &mut impl FnMut(Progress),
) -> Result<(), MemoryError> {
    for chunk in memory.chunks_mut(CHUNK_BYTES) {
        if cancel.load(Ordering::Relaxed) {
            return Err(MemoryError::Cancelled);
        }
        chunk.fill(pattern);
        black_box(&chunk);
        for (index, value) in chunk.iter().enumerate() {
            if black_box(*value) != pattern {
                *errors = errors.saturating_add(1);
                if *errors >= 100 {
                    return Ok(());
                }
            }
            if index % 16_384 == 0 && cancel.load(Ordering::Relaxed) {
                return Err(MemoryError::Cancelled);
            }
        }
        *completed_bytes += chunk.len();
        progress(Progress {
            completed_bytes: *completed_bytes,
            total_bytes,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_memory_fields_when_available() {
        let json = "{\"SPMemoryDataType\":[{\"dimm_manufacturer\":\"Hynix\",\"dimm_type\":\"LPDDR5\",\"SPMemoryDataType\":\"32 GB\"}]}";
        let info = parse(json, &HardwareFacts::default()).unwrap();
        assert_eq!(info.size_gb, Some(32));
        assert_eq!(info.memory_type.as_deref(), Some("LPDDR5"));
        assert_eq!(info.manufacturer.as_deref(), Some("Hynix"));
    }

    #[test]
    fn missing_manufacturer_stays_unknown() {
        let info = parse(
            "{\"SPMemoryDataType\":[]}",
            &HardwareFacts {
                memory_gb: Some(16),
                ..HardwareFacts::default()
            },
        )
        .unwrap();
        assert_eq!(info.size_gb, Some(16));
        assert_eq!(info.manufacturer, None);
    }

    #[test]
    fn short_pattern_test_completes() {
        let report = run_test(CHUNK_BYTES, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!(report.errors, 0);
        assert_eq!(report.bytes_tested, CHUNK_BYTES as u64);
        assert!(report.completed);
    }

    #[test]
    fn cancelled_test_does_not_complete() {
        let cancel = AtomicBool::new(false);
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            run_test(CHUNK_BYTES, &cancel, |_| {}),
            Err(MemoryError::Cancelled)
        ));
    }

    #[test]
    fn test_size_is_bounded() {
        assert!(matches!(
            run_test(MAX_TEST_BYTES + 1, &AtomicBool::new(false), |_| {}),
            Err(MemoryError::InvalidSize)
        ));
    }
}
