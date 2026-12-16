//! Battery + storage + memory snapshot for the internals screen.

use crate::battery::{self, BatteryReport};
use crate::hardware::HardwareFacts;
use crate::memory::{self, MemoryInfo};
use crate::session::SellerPromise;
use crate::storage::{self, StorageReport};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InternalsReport {
    pub battery: Option<BatteryReport>,
    pub storage: StorageReport,
    pub memory: Option<MemoryInfo>,
    pub warnings: Vec<String>,
}

pub fn collect(hardware: &HardwareFacts, promise: &SellerPromise) -> InternalsReport {
    let mut warnings = Vec::new();

    let battery = match battery::collect(promise.battery_cycles_max) {
        Ok(report) => Some(report),
        Err(error) => {
            warnings.push(format!("Battery collection failed: {error}"));
            None
        }
    };

    let storage = storage::collect(hardware);
    let memory = match memory::collect(hardware) {
        Ok(info) => Some(info),
        Err(error) => {
            warnings.push(format!("Memory collection failed: {error}"));
            None
        }
    };

    InternalsReport {
        battery,
        storage,
        memory,
        warnings,
    }
}
