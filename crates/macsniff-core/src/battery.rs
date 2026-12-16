use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CycleStatus {
    WithinPromise,
    AbovePromise,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryReport {
    pub cycles: Option<u32>,
    pub condition: Option<String>,
    pub system_health_percent: Option<u32>,
    pub raw_health_percent: Option<u32>,
    pub design_capacity_mah: Option<u32>,
    pub full_charge_capacity_mah: Option<u32>,
    pub current_capacity_mah: Option<u32>,
    pub service_required: Option<bool>,
    pub promised_cycles_max: Option<u32>,
    pub cycle_status: CycleStatus,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum BatteryError {
    #[error("battery command failed: {0}")]
    Command(#[from] crate::command::CommandError),
    #[error("invalid battery JSON: {0}")]
    Json(#[from] serde_json::Error),
}

pub fn collect(promised_cycles_max: Option<u32>) -> Result<BatteryReport, BatteryError> {
    let profiler = crate::command::run(
        "/usr/sbin/system_profiler",
        &["-json", "SPPowerDataType"],
        Duration::from_secs(12),
    )?;
    let ioreg = crate::command::run(
        "/usr/sbin/ioreg",
        &["-rn", "AppleSmartBattery"],
        Duration::from_secs(5),
    );
    parse(&profiler, ioreg.as_deref().ok(), promised_cycles_max)
}

pub fn parse(
    profiler_json: &str,
    ioreg_output: Option<&str>,
    promised_cycles_max: Option<u32>,
) -> Result<BatteryReport, BatteryError> {
    let root: Value = serde_json::from_str(profiler_json)?;
    let battery = root
        .get("SPPowerDataType")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("sppower_battery_health_info").is_some())
                .or_else(|| items.first())
        });
    let health = battery.and_then(|item| item.get("sppower_battery_health_info"));
    let cycles = ioreg_output
        .and_then(|output| extract_number(output, "CycleCount"))
        .or_else(|| {
            health
                .and_then(|item| item.get("sppower_battery_cycle_count")?.as_u64())
                .and_then(|value| u32::try_from(value).ok())
        });
    let design_capacity_mah =
        ioreg_output.and_then(|output| extract_number(output, "DesignCapacity"));
    let full_charge_capacity_mah = ioreg_output
        .and_then(|output| extract_number(output, "AppleRawMaxCapacity"))
        .or_else(|| ioreg_output.and_then(|output| extract_number(output, "FullChargeCapacity")));
    let current_capacity_mah = ioreg_output
        .and_then(|output| extract_number(output, "AppleRawCurrentCapacity"))
        .or_else(|| ioreg_output.and_then(|output| extract_number(output, "RemainingCapacity")));
    let raw_health_percent = match (full_charge_capacity_mah, design_capacity_mah) {
        (Some(full), Some(design)) if design > 0 && full <= design => {
            Some((u64::from(full) * 100).div_ceil(u64::from(design)) as u32)
        }
        _ => None,
    };
    let condition = health
        .and_then(|item| item.get("sppower_battery_health"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let service_required = condition.as_deref().map(|condition| {
        let normalized = condition.to_ascii_lowercase();
        normalized.contains("service") || normalized.contains("replace")
    });
    let system_health_percent = health
        .and_then(|item| item.get("sppower_battery_health_maximum_capacity"))
        .and_then(Value::as_str)
        .and_then(leading_u32);
    let cycle_status = match (cycles, promised_cycles_max) {
        (Some(cycles), Some(max)) if cycles <= max => CycleStatus::WithinPromise,
        (Some(_), Some(_)) => CycleStatus::AbovePromise,
        _ => CycleStatus::Unknown,
    };
    let mut sources = vec!["system_profiler -json SPPowerDataType".to_owned()];
    let mut limitations = vec![
        "Raw health = full charge / design mAh. macOS health is a separate system metric and may differ.".to_owned(),
        "Capacity stays in mAh because design voltage is not exposed consistently.".to_owned(),
    ];
    if ioreg_output.is_some() {
        sources.push("ioreg -rn AppleSmartBattery".to_owned());
    } else {
        limitations.push("Raw AppleSmartBattery capacities are unavailable.".to_owned());
    }
    if raw_health_percent.is_none() {
        limitations.push(
            "Raw health is unknown because design/full-charge capacity is missing or inconsistent."
                .to_owned(),
        );
    }

    Ok(BatteryReport {
        cycles,
        condition,
        system_health_percent,
        raw_health_percent,
        design_capacity_mah,
        full_charge_capacity_mah,
        current_capacity_mah,
        service_required,
        promised_cycles_max,
        cycle_status,
        sources,
        limitations,
    })
}

fn extract_number(output: &str, key: &str) -> Option<u32> {
    let quoted = format!("\"{key}\"");
    output.lines().find_map(|line| {
        if !line.contains(&quoted) {
            return None;
        }
        let start = line.find(&quoted)?;
        let value = line[start + quoted.len()..]
            .split_once('=')?
            .1
            .split([',', '}'])
            .next()?
            .trim();
        value.parse().ok()
    })
}

fn leading_u32(value: &str) -> Option<u32> {
    value.split_whitespace().next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const POWER: &str = r#"{
      "SPPowerDataType": [{
        "sppower_battery_health_info": {
          "sppower_battery_cycle_count": 138,
          "sppower_battery_health": "Good",
          "sppower_battery_health_maximum_capacity": "91 %"
        }
      }]
    }"#;

    #[test]
    fn keeps_mah_and_separates_raw_from_system_health() {
        let ioreg = r#"
          "CycleCount" = 139
          "BatteryData" = {"AppleRawMaxCapacity"=7452,"AppleRawCurrentCapacity"=7343,"DesignCapacity"=8694,"RemainingCapacity"=7343}
        "#;
        let report = parse(POWER, Some(ioreg), Some(100)).unwrap();
        assert_eq!(report.cycles, Some(139));
        assert_eq!(report.raw_health_percent, Some(86));
        assert_eq!(report.system_health_percent, Some(91));
        assert_eq!(report.design_capacity_mah, Some(8694));
        assert_eq!(report.full_charge_capacity_mah, Some(7452));
        assert_eq!(report.current_capacity_mah, Some(7343));
        assert_eq!(report.cycle_status, CycleStatus::AbovePromise);
        assert_eq!(report.service_required, Some(false));
    }

    #[test]
    fn missing_or_inconsistent_capacity_is_unknown() {
        let report = parse(POWER, Some("\"DesignCapacity\" = 0"), None).unwrap();
        assert_eq!(report.raw_health_percent, None);
        assert_eq!(report.cycle_status, CycleStatus::Unknown);
    }

    #[test]
    fn cycles_within_promise_are_not_a_warning() {
        let ioreg =
            "\"CycleCount\" = 139\n\"DesignCapacity\" = 8694\n\"AppleRawMaxCapacity\" = 7452";
        assert_eq!(
            parse(POWER, Some(ioreg), Some(300)).unwrap().cycle_status,
            CycleStatus::WithinPromise
        );
    }
}
