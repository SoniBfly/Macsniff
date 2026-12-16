//! Activation Lock / Find My / MDM / DEP checks and stop-factor policy.

use crate::hardware::HardwareFacts;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FindMyConfirmation {
    #[default]
    Unknown,
    SignedOut,
    SignedIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LockState {
    Clean,
    Stop,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockCheck {
    pub state: LockState,
    pub value: String,
    pub detail: String,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockReport {
    pub activation_lock: LockCheck,
    pub find_my: LockCheck,
    pub mdm: LockCheck,
    pub dep: LockCheck,
    pub configuration_profiles: Option<u32>,
    pub stop_factors: Vec<String>,
    pub sources: Vec<String>,
    pub limitations: Vec<String>,
}

impl LockReport {
    pub fn has_stop_factors(&self) -> bool {
        !self.stop_factors.is_empty()
    }
}

pub fn collect(hardware: &HardwareFacts, find_my: FindMyConfirmation) -> LockReport {
    let activation_lock = activation_from_hardware(hardware);
    let find_my_check = find_my_from_confirmation(find_my);
    let (mdm, dep, profiles, enrollment_source, enrollment_limitation) = enrollment_status();

    let mut stop_factors = Vec::new();
    if activation_lock.state == LockState::Stop {
        stop_factors.push("activationLock".into());
    }
    if find_my_check.state == LockState::Stop {
        stop_factors.push("findMy".into());
    }
    if mdm.state == LockState::Stop {
        stop_factors.push("mdm".into());
    }
    if dep.state == LockState::Stop {
        stop_factors.push("dep".into());
    }

    let mut sources = vec!["hardware facts (activation lock)".to_owned()];
    if let Some(source) = enrollment_source {
        sources.push(source);
    }
    sources.push("manual Find My confirmation".to_owned());

    let mut limitations = Vec::new();
    if let Some(limitation) = enrollment_limitation {
        limitations.push(limitation);
    }
    if find_my == FindMyConfirmation::Unknown {
        limitations.push(
            "Find My requires a manual seller confirmation in Apple Account settings.".into(),
        );
    }

    LockReport {
        activation_lock,
        find_my: find_my_check,
        mdm,
        dep,
        configuration_profiles: profiles,
        stop_factors,
        sources,
        limitations,
    }
}

fn activation_from_hardware(hardware: &HardwareFacts) -> LockCheck {
    match hardware.activation_lock_status.as_deref() {
        Some(status) => {
            let lower = status.to_ascii_lowercase();
            if lower.contains("disabled") || lower.contains("off") {
                LockCheck {
                    state: LockState::Clean,
                    value: "Off".into(),
                    detail: format!("system_profiler reports {status}."),
                    source: "system_profiler SPHardwareDataType".into(),
                }
            } else if lower.contains("enabled") || lower.contains("on") {
                LockCheck {
                    state: LockState::Stop,
                    value: "ON — STOP".into(),
                    detail: format!("system_profiler reports {status}."),
                    source: "system_profiler SPHardwareDataType".into(),
                }
            } else {
                LockCheck {
                    state: LockState::Unknown,
                    value: status.to_owned(),
                    detail: "Activation Lock status was present but not recognized.".into(),
                    source: "system_profiler SPHardwareDataType".into(),
                }
            }
        }
        None => LockCheck {
            state: LockState::Unknown,
            value: "Unknown".into(),
            detail: "Activation Lock status was missing from hardware facts.".into(),
            source: "system_profiler SPHardwareDataType".into(),
        },
    }
}

fn find_my_from_confirmation(confirmation: FindMyConfirmation) -> LockCheck {
    match confirmation {
        FindMyConfirmation::SignedOut => LockCheck {
            state: LockState::Clean,
            value: "Signed out (confirmed)".into(),
            detail: "User confirmed the seller signed out of Find My / Apple Account.".into(),
            source: "manual user checklist".into(),
        },
        FindMyConfirmation::SignedIn => LockCheck {
            state: LockState::Stop,
            value: "Still signed in — STOP".into(),
            detail: "User confirmed Find My / Apple Account is still signed in.".into(),
            source: "manual user checklist".into(),
        },
        FindMyConfirmation::Unknown => LockCheck {
            state: LockState::Unknown,
            value: "Not confirmed".into(),
            detail: "Manual confirmation required before treating Find My as clean.".into(),
            source: "manual user checklist".into(),
        },
    }
}

fn enrollment_status() -> (
    LockCheck,
    LockCheck,
    Option<u32>,
    Option<String>,
    Option<String>,
) {
    match crate::command::run(
        "/usr/bin/profiles",
        &["status", "-type", "enrollment"],
        Duration::from_secs(8),
    ) {
        Ok(output) => {
            let lower = output.to_ascii_lowercase();
            let dep_enrolled = lower.contains("enrolled via dep: yes")
                || lower.contains("enrolled via dep status: yes")
                || (lower.contains("dep")
                    && lower.contains("yes")
                    && !lower.contains("enrolled via dep: no"));
            let mdm_enrolled = lower.contains("mdm enrollment: yes")
                || (lower.contains("mdm") && lower.contains("yes") && lower.contains("enrollment"));

            // Prefer explicit no when present.
            let dep = if lower.contains("enrolled via dep: no") {
                LockCheck {
                    state: LockState::Clean,
                    value: "Not enrolled".into(),
                    detail: "profiles reports DEP is not enrolled.".into(),
                    source: "profiles status -type enrollment".into(),
                }
            } else if dep_enrolled {
                LockCheck {
                    state: LockState::Stop,
                    value: "Enrolled — STOP".into(),
                    detail: "profiles reports DEP enrollment.".into(),
                    source: "profiles status -type enrollment".into(),
                }
            } else {
                LockCheck {
                    state: LockState::Unknown,
                    value: "Unknown".into(),
                    detail: "Could not parse DEP enrollment status.".into(),
                    source: "profiles status -type enrollment".into(),
                }
            };

            let mdm = if lower.contains("mdm enrollment: no") {
                LockCheck {
                    state: LockState::Clean,
                    value: "Not enrolled".into(),
                    detail: "profiles reports MDM is not enrolled.".into(),
                    source: "profiles status -type enrollment".into(),
                }
            } else if mdm_enrolled {
                LockCheck {
                    state: LockState::Stop,
                    value: "Enrolled — STOP".into(),
                    detail: "profiles reports MDM enrollment.".into(),
                    source: "profiles status -type enrollment".into(),
                }
            } else {
                LockCheck {
                    state: LockState::Unknown,
                    value: "Unknown".into(),
                    detail: "Could not parse MDM enrollment status.".into(),
                    source: "profiles status -type enrollment".into(),
                }
            };

            let profiles =
                crate::command::run("/usr/bin/profiles", &["-P"], Duration::from_secs(8))
                    .ok()
                    .map(|list| {
                        list.lines()
                            .filter(|line| {
                                line.contains("profileIdentifier")
                                    || line.contains("attribute: name")
                            })
                            .count() as u32
                    });

            (
                mdm,
                dep,
                profiles,
                Some("profiles status -type enrollment".into()),
                None,
            )
        }
        Err(error) => {
            let unknown = |label: &str| LockCheck {
                state: LockState::Unknown,
                value: "Unknown".into(),
                detail: format!("{label} could not be queried: {error}"),
                source: "profiles status -type enrollment".into(),
            };
            (
                unknown("MDM"),
                unknown("DEP"),
                None,
                None,
                Some(format!("Enrollment query failed: {error}")),
            )
        }
    }
}
