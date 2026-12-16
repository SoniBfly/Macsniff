//! Offline catalog of known Apple Silicon Mac configurations.

use serde::{Deserialize, Serialize};

pub const CATALOG_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogStatus {
    KnownConfiguration,
    UnlistedConfiguration,
    UnknownModel,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    model_identifier: &'static str,
    chip_needle: &'static str,
    cpu_cores: u32,
    gpu_cores: u32,
    memory_gb: &'static [u32],
    ssd_gb: &'static [u32],
}

/// Partial coverage M1–M4 used for offline promised/found checks.
const ENTRIES: &[Entry] = &[
    Entry {
        model_identifier: "MacBookAir10,1",
        chip_needle: "M1",
        cpu_cores: 8,
        gpu_cores: 7,
        memory_gb: &[8, 16],
        ssd_gb: &[256, 512, 1024, 2048],
    },
    Entry {
        model_identifier: "MacBookPro17,1",
        chip_needle: "M1",
        cpu_cores: 8,
        gpu_cores: 8,
        memory_gb: &[8, 16],
        ssd_gb: &[256, 512, 1024, 2048, 4096],
    },
    Entry {
        model_identifier: "MacBookPro18,1",
        chip_needle: "M1 Pro",
        cpu_cores: 10,
        gpu_cores: 16,
        memory_gb: &[16, 32],
        ssd_gb: &[512, 1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "MacBookPro18,2",
        chip_needle: "M1 Max",
        cpu_cores: 10,
        gpu_cores: 32,
        memory_gb: &[32, 64],
        ssd_gb: &[512, 1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "Mac14,2",
        chip_needle: "M2",
        cpu_cores: 8,
        gpu_cores: 8,
        memory_gb: &[8, 16, 24],
        ssd_gb: &[256, 512, 1024, 2048],
    },
    Entry {
        model_identifier: "Mac14,5",
        chip_needle: "M2 Max",
        cpu_cores: 12,
        gpu_cores: 30,
        memory_gb: &[32, 64, 96],
        ssd_gb: &[512, 1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "Mac14,6",
        chip_needle: "M2 Max",
        cpu_cores: 12,
        gpu_cores: 38,
        memory_gb: &[32, 64, 96],
        ssd_gb: &[512, 1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "Mac14,7",
        chip_needle: "M2 Pro",
        cpu_cores: 12,
        gpu_cores: 19,
        memory_gb: &[16, 32],
        ssd_gb: &[512, 1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "Mac15,3",
        chip_needle: "M3",
        cpu_cores: 8,
        gpu_cores: 10,
        memory_gb: &[8, 16, 24],
        ssd_gb: &[256, 512, 1024, 2048],
    },
    Entry {
        model_identifier: "Mac15,6",
        chip_needle: "M3 Pro",
        cpu_cores: 12,
        gpu_cores: 18,
        memory_gb: &[18, 36],
        ssd_gb: &[512, 1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "Mac15,8",
        chip_needle: "M3 Max",
        cpu_cores: 16,
        gpu_cores: 40,
        memory_gb: &[48, 64, 128],
        ssd_gb: &[1024, 2048, 4096, 8192],
    },
    Entry {
        model_identifier: "Mac16,1",
        chip_needle: "M4",
        cpu_cores: 10,
        gpu_cores: 10,
        memory_gb: &[16, 24, 32],
        ssd_gb: &[256, 512, 1024, 2048],
    },
];

pub fn lookup(
    model_identifier: Option<&str>,
    chip: Option<&str>,
    cpu_cores: Option<u32>,
    gpu_cores: Option<u32>,
    memory_gb: Option<u32>,
    ssd_gb: Option<u32>,
) -> CatalogStatus {
    let Some(model) = model_identifier else {
        return CatalogStatus::UnknownModel;
    };
    let matches: Vec<&Entry> = ENTRIES
        .iter()
        .filter(|entry| entry.model_identifier == model)
        .collect();
    if matches.is_empty() {
        return CatalogStatus::UnknownModel;
    }

    let known = matches.iter().any(|entry| {
        chip_ok(entry, chip)
            && cpu_cores
                .map(|value| value == entry.cpu_cores)
                .unwrap_or(true)
            && gpu_cores
                .map(|value| value == entry.gpu_cores)
                .unwrap_or(true)
            && memory_gb
                .map(|value| entry.memory_gb.contains(&value))
                .unwrap_or(true)
            && ssd_gb
                .map(|value| entry.ssd_gb.contains(&value))
                .unwrap_or(true)
    });

    if known {
        CatalogStatus::KnownConfiguration
    } else {
        CatalogStatus::UnlistedConfiguration
    }
}

fn chip_ok(entry: &Entry, chip: Option<&str>) -> bool {
    let Some(chip) = chip else {
        return true;
    };
    let normalized = chip.to_ascii_lowercase();
    normalized.contains(&entry.chip_needle.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m2_max_32_1024_is_known() {
        assert_eq!(
            lookup(
                Some("Mac14,6"),
                Some("Apple M2 Max"),
                Some(12),
                Some(38),
                Some(32),
                Some(1024)
            ),
            CatalogStatus::KnownConfiguration
        );
    }

    #[test]
    fn unknown_model_stays_unknown() {
        assert_eq!(
            lookup(
                Some("Mac99,1"),
                Some("Apple M9"),
                Some(20),
                Some(64),
                Some(128),
                Some(1024)
            ),
            CatalogStatus::UnknownModel
        );
    }
}
