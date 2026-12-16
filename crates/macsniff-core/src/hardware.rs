//! system_profiler / IORegistry hardware facts and promised/found comparisons.

use crate::catalog::{self, CatalogStatus};
use crate::session::SellerPromise;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ComparisonStatus {
    Match,
    Mismatch,
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareFacts {
    pub model_identifier: Option<String>,
    pub model_name: Option<String>,
    pub model_number: Option<String>,
    pub chip: Option<String>,
    pub cpu_cores: Option<u32>,
    pub gpu_cores: Option<u32>,
    pub memory_gb: Option<u32>,
    pub ssd_gb: Option<u32>,
    pub ssd_bytes: Option<u64>,
    pub storage_device: Option<String>,
    pub smart_status: Option<String>,
    pub system_serial: Option<String>,
    pub activation_lock_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub field: String,
    pub promised: Option<String>,
    pub actual: Option<String>,
    pub status: ComparisonStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareReport {
    pub facts: HardwareFacts,
    pub comparisons: Vec<Comparison>,
    pub catalog_version: u32,
    pub catalog_status: CatalogStatus,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum HardwareError {
    #[error("hardware command failed: {0}")]
    Command(#[from] crate::command::CommandError),
    #[error("invalid hardware JSON: {0}")]
    Json(#[from] serde_json::Error),
}

pub fn collect(promise: &SellerPromise) -> Result<HardwareReport, HardwareError> {
    let profiler = crate::command::run(
        "/usr/sbin/system_profiler",
        &[
            "-json",
            "SPHardwareDataType",
            "SPDisplaysDataType",
            "SPStorageDataType",
        ],
        Duration::from_secs(20),
    )?;
    let ioreg = crate::command::run(
        "/usr/sbin/ioreg",
        &["-d2", "-c", "IOPlatformExpertDevice"],
        Duration::from_secs(5),
    );
    parse(&profiler, ioreg.as_deref().ok(), promise)
}

pub fn parse(
    profiler_json: &str,
    ioreg_output: Option<&str>,
    promise: &SellerPromise,
) -> Result<HardwareReport, HardwareError> {
    let root: Value = serde_json::from_str(profiler_json)?;
    let hardware = root
        .get("SPHardwareDataType")
        .and_then(Value::as_array)
        .and_then(|items| items.first());
    let displays = root
        .get("SPDisplaysDataType")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let storage = root
        .get("SPStorageDataType")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let model_identifier = text(hardware, "machine_model");
    let model_name = text(hardware, "machine_name");
    let model_number = text(hardware, "model_number");
    let chip = text(hardware, "chip_type");
    let cpu_cores = hardware
        .and_then(|item| item.get("number_processors"))
        .and_then(Value::as_str)
        .and_then(parse_cpu_cores);
    let gpu_cores = displays.iter().find_map(|item| {
        item.get("sppci_cores")
            .and_then(Value::as_str)
            .and_then(|value| value.parse().ok())
            .or_else(|| {
                item.get("sppci_cores")
                    .and_then(Value::as_u64)
                    .map(|v| v as u32)
            })
    });
    let memory_gb = hardware
        .and_then(|item| item.get("physical_memory"))
        .and_then(Value::as_str)
        .and_then(parse_memory_gb);
    let root_disk = storage.iter().find(|item| {
        item.get("mount_point")
            .and_then(Value::as_str)
            .is_some_and(|mount| mount == "/")
    });
    let ssd_bytes = root_disk
        .and_then(|item| item.get("size_in_bytes"))
        .and_then(Value::as_u64);
    let ssd_gb = ssd_bytes.map(bytes_to_marketing_gb);
    let storage_device = root_disk
        .and_then(|item| item.get("physical_drive"))
        .and_then(|drive| text(Some(drive), "device_name"));
    let smart_status = root_disk
        .and_then(|item| item.get("physical_drive"))
        .and_then(|drive| text(Some(drive), "smart_status"));
    let profiler_serial = text(hardware, "serial_number");
    let ioreg_serial = ioreg_output.and_then(extract_ioreg_serial);
    let system_serial = ioreg_serial.or(profiler_serial);
    let activation_lock_status = text(hardware, "activation_lock_status");

    let facts = HardwareFacts {
        model_identifier,
        model_name,
        model_number,
        chip,
        cpu_cores,
        gpu_cores,
        memory_gb,
        ssd_gb,
        ssd_bytes,
        storage_device,
        smart_status,
        system_serial,
        activation_lock_status,
    };

    let catalog_status = catalog::lookup(
        facts.model_identifier.as_deref(),
        facts.chip.as_deref(),
        facts.cpu_cores,
        facts.gpu_cores,
        facts.memory_gb,
        facts.ssd_gb,
    );

    let comparisons = build_comparisons(promise, &facts, catalog_status);
    let mut sources = vec![
        "system_profiler -json SPHardwareDataType SPDisplaysDataType SPStorageDataType".to_owned(),
    ];
    let mut limitations = Vec::new();
    if ioreg_output.is_some() {
        sources.push("ioreg -d2 -c IOPlatformExpertDevice".to_owned());
    } else {
        limitations.push(
            "IORegistry serial was unavailable; falling back to system_profiler serial when present."
                .to_owned(),
        );
    }
    if facts.ssd_gb.is_none() {
        limitations.push("Internal SSD capacity is unknown.".to_owned());
    }

    Ok(HardwareReport {
        facts,
        comparisons,
        catalog_version: catalog::CATALOG_VERSION,
        catalog_status,
        sources,
        limitations,
    })
}

fn build_comparisons(
    promise: &SellerPromise,
    facts: &HardwareFacts,
    catalog_status: CatalogStatus,
) -> Vec<Comparison> {
    vec![
        compare_model(
            promise.model.as_deref(),
            facts.model_name.as_deref(),
            catalog_status,
        ),
        compare_chip(promise.chip.as_deref(), facts.chip.as_deref()),
        compare_number(
            "cpuCores",
            extract_promised_cpu(promise.chip.as_deref()),
            facts.cpu_cores,
            |value| value.to_string(),
        ),
        compare_number(
            "gpuCores",
            extract_promised_gpu(promise.chip.as_deref()),
            facts.gpu_cores,
            |value| value.to_string(),
        ),
        compare_number("memory", promise.memory_gb, facts.memory_gb, |value| {
            format!("{value} GB")
        }),
        compare_number("ssd", promise.ssd_gb, facts.ssd_gb, |value| {
            if value >= 1024 && value % 1024 == 0 {
                format!("{} TB", value / 1024)
            } else {
                format!("{value} GB")
            }
        }),
    ]
}

fn compare_model(
    promised: Option<&str>,
    actual: Option<&str>,
    catalog_status: CatalogStatus,
) -> Comparison {
    let status = match (promised, actual, catalog_status) {
        // No listing: report observed facts as match (catalog is separate).
        (None, Some(_), _) => ComparisonStatus::Match,
        (None, None, _) => ComparisonStatus::Unknown,
        (Some(_), None, _) => ComparisonStatus::Unknown,
        (Some(_), Some(_), CatalogStatus::UnknownModel) => ComparisonStatus::Unknown,
        (Some(promised), Some(actual), _) => {
            let promised_l = promised.to_ascii_lowercase();
            let actual_l = actual.to_ascii_lowercase();
            let promised_core = promised_l.split('(').next().unwrap_or(&promised_l).trim();
            if promised_l.contains(&actual_l) || actual_l.contains(promised_core) {
                ComparisonStatus::Match
            } else {
                ComparisonStatus::Mismatch
            }
        }
    };
    Comparison {
        field: "model".into(),
        promised: promised.map(str::to_owned),
        actual: actual.map(str::to_owned),
        status,
    }
}

fn compare_chip(promised: Option<&str>, actual: Option<&str>) -> Comparison {
    let status = match (promised, actual) {
        (None, Some(_)) => ComparisonStatus::Match,
        (None, None) => ComparisonStatus::Unknown,
        (Some(_), None) => ComparisonStatus::Unknown,
        (Some(promised), Some(actual)) => {
            let promised_core = promised
                .split('·')
                .next()
                .unwrap_or(promised)
                .trim()
                .to_ascii_lowercase()
                .replace("apple ", "");
            let actual_l = actual.to_ascii_lowercase().replace("apple ", "");
            if actual_l.contains(&promised_core) || promised_core.contains(&actual_l) {
                ComparisonStatus::Match
            } else {
                ComparisonStatus::Mismatch
            }
        }
    };
    Comparison {
        field: "chip".into(),
        promised: promised.map(str::to_owned),
        actual: actual.map(str::to_owned),
        status,
    }
}

fn compare_number(
    field: &str,
    promised: Option<u32>,
    actual: Option<u32>,
    format: impl Fn(u32) -> String,
) -> Comparison {
    let status = match (promised, actual) {
        (None, Some(_)) => ComparisonStatus::Match,
        (None, None) => ComparisonStatus::Unknown,
        (Some(_), None) => ComparisonStatus::Unknown,
        (Some(promised), Some(actual)) if promised == actual => ComparisonStatus::Match,
        (Some(_), Some(_)) => ComparisonStatus::Mismatch,
    };
    Comparison {
        field: field.into(),
        promised: promised.map(&format),
        actual: actual.map(format),
        status,
    }
}

fn text(parent: Option<&Value>, key: &str) -> Option<String> {
    parent
        .and_then(|item| item.get(key))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn parse_cpu_cores(value: &str) -> Option<u32> {
    // "proc 12:0:8:4" / "proc 8:4:4" → first number is total CPU cores
    let rest = value.strip_prefix("proc ")?.trim();
    rest.split(':').next()?.parse().ok()
}

fn parse_memory_gb(value: &str) -> Option<u32> {
    let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn bytes_to_marketing_gb(bytes: u64) -> u32 {
    let approx = ((bytes as f64) / 1_000_000_000.0).round() as u32;
    const SIZES: &[u32] = &[128, 256, 512, 1024, 2048, 4096, 8192];
    SIZES
        .iter()
        .min_by_key(|size| (**size as i64 - approx as i64).unsigned_abs())
        .copied()
        .unwrap_or(approx)
}

fn extract_ioreg_serial(output: &str) -> Option<String> {
    for line in output.lines() {
        if let Some(rest) = line.split("\"IOPlatformSerialNumber\" = ").nth(1) {
            let trimmed = rest.trim().trim_matches('"');
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn extract_promised_cpu(chip: Option<&str>) -> Option<u32> {
    let chip = chip?;
    let lower = chip.to_ascii_lowercase();
    let idx = lower.find("cpu")?;
    let before = &chip[..idx];
    before
        .rsplit(|c: char| !c.is_ascii_digit())
        .find(|part| !part.is_empty())?
        .parse()
        .ok()
}

fn extract_promised_gpu(chip: Option<&str>) -> Option<u32> {
    let chip = chip?;
    let lower = chip.to_ascii_lowercase();
    let idx = lower.find("gpu")?;
    let before = &chip[..idx];
    before
        .rsplit(|c: char| !c.is_ascii_digit())
        .find(|part| !part.is_empty())?
        .parse()
        .ok()
}
