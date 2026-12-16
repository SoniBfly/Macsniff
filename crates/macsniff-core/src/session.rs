use crate::hardware::HardwareReport;
use crate::internals::InternalsReport;
use crate::locks::{FindMyConfirmation, LockReport};
use crate::manual::ManualTestReport;
use crate::memory::MemoryTestReport;
use crate::stress::StressReport;
use serde::{Deserialize, Serialize};

pub const SESSION_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CheckStatus {
    Todo,
    Active,
    Done,
    Warn,
    Fail,
    Unknown,
    Skipped,
}

/// Conveyor Wizard v2 screens (schema 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Screen {
    Serial,
    Locks,
    StaticSpecs,
    SpeedCheck,
    SpeedResults,
    Display,
    DisplayFill,
    Controls,
    Keyboard,
    Trackpad,
    Ports,
    CameraMic,
    Summary,
    Report,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SellerPromise {
    pub model: Option<String>,
    pub chip: Option<String>,
    pub memory_gb: Option<u32>,
    pub ssd_gb: Option<u32>,
    pub battery_cycles_max: Option<u32>,
    pub price: Option<String>,
    pub serial: Option<String>,
    pub listing_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionSession {
    pub schema_version: u32,
    pub promise: SellerPromise,
    pub current_screen: Screen,
    #[serde(default)]
    pub hardware: Option<HardwareReport>,
    #[serde(default)]
    pub case_serial: Option<String>,
    #[serde(default)]
    pub box_serial: Option<String>,
    #[serde(default)]
    pub locks: Option<LockReport>,
    #[serde(default)]
    pub find_my_confirmation: FindMyConfirmation,
    #[serde(default)]
    pub internals: Option<InternalsReport>,
    #[serde(default)]
    pub memory_test: Option<MemoryTestReport>,
    /// Unified Speed check report (W4 / W4b). Prefer this over legacy fields.
    #[serde(default)]
    pub speed_check: Option<StressReport>,
    /// Legacy schema 1 / early schema 2 — folded into `speed_check` on load.
    #[serde(default, skip_serializing)]
    pub quick_stress: Option<StressReport>,
    /// Legacy schema 1 / early schema 2 — folded into `speed_check` on load.
    #[serde(default, skip_serializing)]
    pub long_stress: Option<StressReport>,
    #[serde(default)]
    pub manual: Option<ManualTestReport>,
}

impl InspectionSession {
    pub fn new() -> Self {
        Self {
            schema_version: SESSION_SCHEMA_VERSION,
            promise: SellerPromise::default(),
            current_screen: Screen::Serial,
            hardware: None,
            case_serial: None,
            box_serial: None,
            locks: None,
            find_my_confirmation: FindMyConfirmation::Unknown,
            internals: None,
            memory_test: None,
            speed_check: None,
            quick_stress: None,
            long_stress: None,
            manual: None,
        }
    }

    /// Effective Speed check report after folding legacy quick/long fields.
    pub fn speed_report(&self) -> Option<&StressReport> {
        self.speed_check
            .as_ref()
            .or(self.long_stress.as_ref())
            .or(self.quick_stress.as_ref())
    }

    fn normalize_speed(&mut self) {
        if self.speed_check.is_none() {
            self.speed_check = self.long_stress.take().or_else(|| self.quick_stress.take());
        } else {
            self.quick_stress = None;
            self.long_stress = None;
        }
    }

    pub fn to_json(&self) -> Result<String, SessionError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(input: &str) -> Result<Self, SessionError> {
        let value: serde_json::Value = serde_json::from_str(input)?;
        let version = value
            .get("schemaVersion")
            .and_then(|item| item.as_u64())
            .unwrap_or(0) as u32;
        let mut session = match version {
            SESSION_SCHEMA_VERSION => serde_json::from_value(value)?,
            1 => migrate_v1(value)?,
            other => return Err(SessionError::UnsupportedSchema(other)),
        };
        session.normalize_speed();
        Ok(session)
    }
}

impl Default for InspectionSession {
    fn default() -> Self {
        Self::new()
    }
}

fn migrate_v1(mut value: serde_json::Value) -> Result<InspectionSession, SessionError> {
    let screen = value
        .get("currentScreen")
        .and_then(|item| item.as_str())
        .unwrap_or("promise")
        .to_owned();
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "schemaVersion".into(),
            serde_json::json!(SESSION_SCHEMA_VERSION),
        );
        object.insert(
            "currentScreen".into(),
            serde_json::Value::String(map_v1_screen(&screen).into()),
        );
    }
    Ok(serde_json::from_value(value)?)
}

fn map_v1_screen(screen: &str) -> &'static str {
    match screen {
        "promise" | "inspection" => "serial",
        "passport" => "locks",
        "internals" => "staticSpecs",
        "quickStress" => "speedCheck",
        "manualTests" => "controls",
        "displayFill" => "displayFill",
        "preliminaryReport" | "walkAway" => "summary",
        "longStress" => "speedResults",
        "finalReport" => "report",
        _ => "serial",
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("invalid session: {0}")]
    Invalid(#[from] serde_json::Error),
    #[error("unsupported session schema version: {0}")]
    UnsupportedSchema(u32),
}

/// Typed session edits — UI should not invent invalidation rules in TypeScript.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SessionMutation {
    Reset,
    SetPromise {
        promise: SellerPromise,
    },
    SetFindMy {
        find_my: FindMyConfirmation,
    },
    SetCaseSerial {
        value: Option<String>,
    },
    SetBoxSerial {
        value: Option<String>,
    },
    SetHardware {
        hardware: Option<HardwareReport>,
    },
    SetLocks {
        locks: Option<LockReport>,
    },
    SetInternals {
        internals: Option<InternalsReport>,
    },
    SetMemoryTest {
        memory_test: Option<MemoryTestReport>,
    },
    SetSpeedCheck {
        speed_check: Option<StressReport>,
    },
    /// Legacy alias — writes `speed_check`.
    SetQuickStress {
        quick_stress: Option<StressReport>,
    },
    /// Legacy alias — writes `speed_check`.
    SetLongStress {
        long_stress: Option<StressReport>,
    },
    SetManual {
        manual: Option<ManualTestReport>,
    },
    SetScreen {
        screen: Screen,
    },
}

impl InspectionSession {
    pub fn apply_mutation(&mut self, mutation: SessionMutation) {
        match mutation {
            SessionMutation::Reset => {
                *self = Self::new();
            }
            SessionMutation::SetPromise { promise } => {
                self.promise = promise;
                self.clear_derived_from_promise();
            }
            SessionMutation::SetFindMy { find_my } => {
                self.find_my_confirmation = find_my;
                self.locks = None;
            }
            SessionMutation::SetCaseSerial { value } => {
                self.case_serial = empty_to_none(value);
            }
            SessionMutation::SetBoxSerial { value } => {
                self.box_serial = empty_to_none(value);
            }
            SessionMutation::SetHardware { hardware } => {
                self.hardware = hardware;
            }
            SessionMutation::SetLocks { locks } => {
                self.locks = locks;
            }
            SessionMutation::SetInternals { internals } => {
                self.internals = internals;
            }
            SessionMutation::SetMemoryTest { memory_test } => {
                self.memory_test = memory_test;
            }
            SessionMutation::SetSpeedCheck { speed_check } => {
                self.speed_check = speed_check;
                self.quick_stress = None;
                self.long_stress = None;
            }
            SessionMutation::SetQuickStress { quick_stress } => {
                self.speed_check = quick_stress;
                self.quick_stress = None;
                self.long_stress = None;
            }
            SessionMutation::SetLongStress { long_stress } => {
                self.speed_check = long_stress;
                self.quick_stress = None;
                self.long_stress = None;
            }
            SessionMutation::SetManual { manual } => {
                self.manual = manual;
            }
            SessionMutation::SetScreen { screen } => {
                self.current_screen = screen;
            }
        }
    }

    fn clear_derived_from_promise(&mut self) {
        self.hardware = None;
        self.locks = None;
        self.internals = None;
        self.memory_test = None;
        self.speed_check = None;
        self.quick_stress = None;
        self.long_stress = None;
        self.manual = None;
    }
}

fn empty_to_none(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_session_starts_at_serial() {
        let session = InspectionSession::new();
        assert_eq!(session.schema_version, 2);
        assert_eq!(session.current_screen, Screen::Serial);
        assert_eq!(session.promise.memory_gb, None);
    }

    #[test]
    fn session_round_trip_preserves_promise() {
        let mut session = InspectionSession::new();
        session.promise.memory_gb = Some(32);
        session.promise.ssd_gb = Some(1024);
        session.current_screen = Screen::StaticSpecs;

        let restored = InspectionSession::from_json(&session.to_json().unwrap()).unwrap();
        assert_eq!(restored, session);
    }

    #[test]
    fn unsupported_schema_is_rejected() {
        let error = InspectionSession::from_json(
            r#"{"schemaVersion":99,"promise":{},"currentScreen":"serial"}"#,
        )
        .unwrap_err();
        assert!(matches!(error, SessionError::UnsupportedSchema(99)));
    }

    #[test]
    fn schema_v1_migrates_to_conveyor_screens() {
        let restored = InspectionSession::from_json(
            r#"{"schemaVersion":1,"promise":{"memoryGb":32},"currentScreen":"passport"}"#,
        )
        .unwrap();
        assert_eq!(restored.schema_version, 2);
        assert_eq!(restored.current_screen, Screen::Locks);
        assert_eq!(restored.promise.memory_gb, Some(32));
    }

    #[test]
    fn session_round_trip_preserves_manual_and_memory_test() {
        let mut session = InspectionSession::new();
        session.current_screen = Screen::Controls;
        session.memory_test = Some(crate::memory::MemoryTestReport {
            bytes_tested: 64,
            patterns: 12,
            errors: 0,
            duration_ms: 10,
            completed: true,
            limitations: vec![],
        });
        let mut manual = crate::manual::ManualTestReport::default();
        manual.display.dead_pixels = crate::manual::ManualStatus::Pass;
        manual.ports[0].status = crate::manual::ManualStatus::Warn;
        session.manual = Some(manual);

        let restored = InspectionSession::from_json(&session.to_json().unwrap()).unwrap();
        assert_eq!(restored, session);
        assert_eq!(
            restored.manual.as_ref().unwrap().display.dead_pixels,
            crate::manual::ManualStatus::Pass
        );
    }

    #[test]
    fn set_promise_clears_derived_reports() {
        let mut session = InspectionSession::new();
        session.hardware = Some(crate::hardware::HardwareReport {
            facts: crate::hardware::HardwareFacts::default(),
            comparisons: vec![],
            catalog_version: 1,
            catalog_status: crate::catalog::CatalogStatus::UnknownModel,
            sources: vec![],
            limitations: vec![],
        });
        session.locks = Some(crate::locks::LockReport {
            activation_lock: crate::locks::LockCheck {
                state: crate::locks::LockState::Unknown,
                value: "x".into(),
                detail: "x".into(),
                source: "t".into(),
            },
            find_my: crate::locks::LockCheck {
                state: crate::locks::LockState::Unknown,
                value: "x".into(),
                detail: "x".into(),
                source: "t".into(),
            },
            mdm: crate::locks::LockCheck {
                state: crate::locks::LockState::Unknown,
                value: "x".into(),
                detail: "x".into(),
                source: "t".into(),
            },
            dep: crate::locks::LockCheck {
                state: crate::locks::LockState::Unknown,
                value: "x".into(),
                detail: "x".into(),
                source: "t".into(),
            },
            configuration_profiles: None,
            stop_factors: vec![],
            sources: vec![],
            limitations: vec![],
        });
        session.apply_mutation(SessionMutation::SetPromise {
            promise: SellerPromise {
                model: Some("MacBook Air".into()),
                ..SellerPromise::default()
            },
        });
        assert!(session.hardware.is_none());
        assert!(session.locks.is_none());
        assert_eq!(session.promise.model.as_deref(), Some("MacBook Air"));
    }

    #[test]
    fn load_folds_legacy_quick_stress_into_speed_check() {
        let json = r#"{
            "schemaVersion":2,
            "promise":{},
            "currentScreen":"speedCheck",
            "quickStress":{
                "requestedDurationMs":30000,
                "elapsedMs":30000,
                "completed":true,
                "samples":[],
                "cpuDegradationPercent":1.0,
                "gpuDegradationPercent":null,
                "telemetryMode":"basic",
                "limitations":[]
            }
        }"#;
        let session = InspectionSession::from_json(json).unwrap();
        assert!(session.speed_check.as_ref().is_some_and(|r| r.completed));
        assert!(session.quick_stress.is_none());
        assert_eq!(
            session.speed_report().unwrap().requested_duration_ms,
            30_000
        );
    }

    #[test]
    fn set_find_my_clears_locks_only() {
        let mut session = InspectionSession::new();
        session.hardware = Some(crate::hardware::HardwareReport {
            facts: crate::hardware::HardwareFacts::default(),
            comparisons: vec![],
            catalog_version: 1,
            catalog_status: crate::catalog::CatalogStatus::UnknownModel,
            sources: vec![],
            limitations: vec![],
        });
        session.locks = Some(crate::locks::LockReport {
            activation_lock: crate::locks::LockCheck {
                state: crate::locks::LockState::Clean,
                value: "Off".into(),
                detail: "t".into(),
                source: "t".into(),
            },
            find_my: crate::locks::LockCheck {
                state: crate::locks::LockState::Clean,
                value: "Out".into(),
                detail: "t".into(),
                source: "t".into(),
            },
            mdm: crate::locks::LockCheck {
                state: crate::locks::LockState::Clean,
                value: "No".into(),
                detail: "t".into(),
                source: "t".into(),
            },
            dep: crate::locks::LockCheck {
                state: crate::locks::LockState::Clean,
                value: "No".into(),
                detail: "t".into(),
                source: "t".into(),
            },
            configuration_profiles: Some(0),
            stop_factors: vec![],
            sources: vec![],
            limitations: vec![],
        });
        session.apply_mutation(SessionMutation::SetFindMy {
            find_my: FindMyConfirmation::SignedIn,
        });
        assert!(session.hardware.is_some());
        assert!(session.locks.is_none());
        assert_eq!(session.find_my_confirmation, FindMyConfirmation::SignedIn);
    }
}
