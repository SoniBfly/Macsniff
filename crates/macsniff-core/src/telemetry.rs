#[derive(Debug, Clone)]
pub struct TelemetryReading {
    pub thermal_state: String,
    pub cpu_temperature_c: Option<f64>,
    pub gpu_temperature_c: Option<f64>,
    pub cpu_frequency_ghz: Option<f64>,
    pub gpu_frequency_ghz: Option<f64>,
    pub fan_rpm: Option<f64>,
}

pub fn basic_reading() -> TelemetryReading {
    TelemetryReading {
        thermal_state: thermal_state(),
        cpu_temperature_c: None,
        gpu_temperature_c: None,
        cpu_frequency_ghz: None,
        gpu_frequency_ghz: None,
        // Fans are available without admin via AppleSMC.
        fan_rpm: crate::smc::read_fans().rpm_max,
    }
}

#[cfg(target_os = "macos")]
fn thermal_state() -> String {
    use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState};
    let state = NSProcessInfo::processInfo().thermalState();
    if state == NSProcessInfoThermalState::Nominal {
        "nominal"
    } else if state == NSProcessInfoThermalState::Fair {
        "fair"
    } else if state == NSProcessInfoThermalState::Serious {
        "serious"
    } else if state == NSProcessInfoThermalState::Critical {
        "critical"
    } else {
        "unknown"
    }
    .to_owned()
}

#[cfg(not(target_os = "macos"))]
fn thermal_state() -> String {
    "unavailable".to_owned()
}
