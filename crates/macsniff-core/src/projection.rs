//! UI projections — quest rows and screen copy derived from session + verdict.
//!
//! The TypeScript shell should render these DTOs instead of re-deriving summaries.

use crate::locks::LockState;
use crate::manual::{ManualStatus, ManualTestReport};
use crate::session::InspectionSession;
use crate::verdict::{self, EvaluateOptions, NextAction, Verdict, VerdictKind};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuestTone {
    Done,
    Active,
    Todo,
    Warn,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestRow {
    pub id: String,
    pub name: String,
    pub result: String,
    pub tone: QuestTone,
    /// Hash route without leading `#`, kebab-case (`quick-stress`).
    pub nav: String,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionProjection {
    pub preliminary: Verdict,
    pub final_report: Verdict,
    pub quests: Vec<QuestRow>,
    pub stopped: bool,
    pub tip: String,
    pub speech: String,
    /// `walk-away` or `continue-inspection`
    pub primary_action: String,
    pub primary_label: String,
    /// Pip colors for the health panel: green | yellow | off
    pub pips: Vec<String>,
}

/// Optional live UI hints that are not part of the persisted session.

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionBundle {
    pub session: InspectionSession,
    pub projection: SessionProjection,
}

pub fn apply_and_project(
    mut session: InspectionSession,
    mutation: crate::session::SessionMutation,
    hints: UiHints,
) -> SessionBundle {
    session.apply_mutation(mutation);
    let projection = project_with(&session, hints);
    SessionBundle {
        session,
        projection,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiHints {
    pub hardware_loading: bool,
    pub locks_loading: bool,
    pub internals_loading: bool,
    pub stress_running: bool,
}

pub fn project(session: &InspectionSession) -> SessionProjection {
    project_with(session, UiHints::default())
}

pub fn project_with(session: &InspectionSession, hints: UiHints) -> SessionProjection {
    let preliminary = verdict::evaluate_with(
        session,
        EvaluateOptions {
            include_long: false,
        },
    );
    let final_report = verdict::evaluate_with(session, EvaluateOptions { include_long: true });
    let stopped = !preliminary.stop_factors.is_empty();
    let quests = build_quests(session, &hints, stopped);
    let pips = build_pips(&quests, stopped);

    let (primary_action, primary_label) = if stopped {
        ("summary".to_owned(), "Review summary →".to_owned())
    } else {
        (
            "continue-inspection".to_owned(),
            "Continue Inspection".to_owned(),
        )
    };

    SessionProjection {
        tip: if stopped {
            "Stop-factor found. Review Locks and Summary before you buy.".into()
        } else {
            "Only completed checks can turn green. Unknown is never clean.".into()
        },
        speech: if stopped {
            "Hold on — I've found a leash!".into()
        } else {
            "I've found this Mac's real specs!".into()
        },
        preliminary,
        final_report,
        quests,
        stopped,
        primary_action,
        primary_label,
        pips,
    }
}

fn build_quests(session: &InspectionSession, hints: &UiHints, stopped: bool) -> Vec<QuestRow> {
    vec![
        hardware_quest(session, hints),
        locks_quest(session, hints, stopped),
        internals_quest(session, hints),
        speed_check_quest(session, hints, stopped),
        display_quest(session),
        keyboard_quest(session),
        ports_quest(session),
    ]
}

fn hardware_quest(session: &InspectionSession, hints: &UiHints) -> QuestRow {
    if hints.hardware_loading {
        return quest(
            "hardware",
            "Hardware",
            "Checking hardware…",
            QuestTone::Active,
            "static-specs",
            false,
        );
    }
    match session.hardware.as_ref() {
        None => quest(
            "hardware",
            "Hardware",
            "Not checked",
            QuestTone::Todo,
            "static-specs",
            false,
        ),
        Some(report) => {
            let matches = report
                .comparisons
                .iter()
                .filter(|item| item.status == crate::hardware::ComparisonStatus::Match)
                .count();
            let total = report.comparisons.len();
            let mismatches = report
                .comparisons
                .iter()
                .any(|item| item.status == crate::hardware::ComparisonStatus::Mismatch);
            let complete = matches > 0 && !mismatches;
            quest(
                "hardware",
                "Hardware",
                format!("{matches}/{total} fields match"),
                if mismatches {
                    QuestTone::Fail
                } else if complete {
                    QuestTone::Done
                } else {
                    QuestTone::Warn
                },
                "static-specs",
                complete,
            )
        }
    }
}

fn locks_quest(session: &InspectionSession, hints: &UiHints, stopped: bool) -> QuestRow {
    if stopped {
        let factors = session
            .locks
            .as_ref()
            .map(|locks| locks.stop_factors.join(" · "))
            .unwrap_or_default();
        return quest(
            "locks",
            "Locks",
            format!("STOP · {factors}"),
            QuestTone::Fail,
            "locks",
            false,
        );
    }
    if hints.locks_loading {
        return quest(
            "locks",
            "Locks",
            "Checking locks…",
            QuestTone::Active,
            "locks",
            false,
        );
    }
    let Some(locks) = session.locks.as_ref() else {
        return quest(
            "locks",
            "Locks",
            "Not checked",
            QuestTone::Todo,
            "locks",
            false,
        );
    };
    let clean = [
        locks.activation_lock.state,
        locks.find_my.state,
        locks.mdm.state,
        locks.dep.state,
    ]
    .iter()
    .all(|state| *state == LockState::Clean);
    if clean {
        quest(
            "locks",
            "Locks",
            "serial compared · locks clean",
            QuestTone::Done,
            "locks",
            true,
        )
    } else {
        quest(
            "locks",
            "Locks",
            "Find My confirmation needed",
            QuestTone::Active,
            "locks",
            false,
        )
    }
}

fn internals_quest(session: &InspectionSession, hints: &UiHints) -> QuestRow {
    if hints.internals_loading {
        return quest(
            "static-specs",
            "Static specs",
            "Checking battery & memory…",
            QuestTone::Active,
            "static-specs",
            false,
        );
    }
    let Some(internals) = session.internals.as_ref() else {
        return quest(
            "static-specs",
            "Static specs",
            "Not checked",
            QuestTone::Todo,
            "static-specs",
            false,
        );
    };
    let benchmarks_done = internals.battery.is_some()
        && internals.memory.is_some()
        && internals
            .storage
            .speed
            .as_ref()
            .is_some_and(|speed| speed.completed)
        && session
            .memory_test
            .as_ref()
            .is_some_and(|test| test.completed);
    let cycles = internals
        .battery
        .as_ref()
        .and_then(|battery| battery.cycles);
    let cycle_warning = internals
        .battery
        .as_ref()
        .is_some_and(|battery| battery.cycle_status == crate::battery::CycleStatus::AbovePromise);
    quest(
        "static-specs",
        "Static specs",
        format!(
            "{} cycles · {}",
            cycles
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".into()),
            if benchmarks_done {
                "SSD/RAM tested"
            } else {
                "benchmarks pending"
            }
        ),
        if cycle_warning {
            QuestTone::Warn
        } else if benchmarks_done {
            QuestTone::Done
        } else {
            QuestTone::Active
        },
        "static-specs",
        benchmarks_done,
    )
}

fn speed_check_quest(session: &InspectionSession, hints: &UiHints, stopped: bool) -> QuestRow {
    if hints.stress_running {
        return quest(
            "speedCheck",
            "Speed check",
            "CPU + GPU running…",
            QuestTone::Active,
            "speed",
            false,
        );
    }
    if stopped {
        return quest(
            "speedCheck",
            "Speed check",
            "skipped — stop-factor",
            QuestTone::Warn,
            "speed",
            false,
        );
    }
    match session.speed_report() {
        None => quest(
            "speedCheck",
            "Speed check",
            "Not run",
            QuestTone::Todo,
            "speed",
            false,
        ),
        Some(report) => {
            let seconds = report.requested_duration_ms / 1000;
            quest(
                "speedCheck",
                "Speed check",
                format!(
                    "{seconds} s · {} · {}% CPU delta",
                    report.telemetry_mode,
                    report
                        .cpu_degradation_percent
                        .map(|value| format!("{value:.0}"))
                        .unwrap_or_else(|| "?".into())
                ),
                if report.completed {
                    QuestTone::Done
                } else {
                    QuestTone::Warn
                },
                "speed",
                report.completed,
            )
        }
    }
}

fn display_quest(session: &InspectionSession) -> QuestRow {
    manual_category_quest(
        session,
        "display",
        "Display",
        "controls",
        |manual| manual.overall_display(),
        |_manual, status| {
            if matches!(status, ManualStatus::NotTested) {
                "not tested".into()
            } else {
                status_label(status).into()
            }
        },
    )
}

fn keyboard_quest(session: &InspectionSession) -> QuestRow {
    manual_category_quest(
        session,
        "keyboard",
        "Keyboard",
        "controls",
        |manual| manual.overall_keyboard(),
        |manual, status| {
            format!(
                "{}/{} keys · {}",
                manual.keyboard.pressed_codes.len(),
                manual.keyboard.expected_codes.len(),
                status_label(status)
            )
        },
    )
}

fn ports_quest(session: &InspectionSession) -> QuestRow {
    manual_category_quest(
        session,
        "ports",
        "Ports",
        "controls",
        |manual| manual.overall_ports(),
        |manual, status| {
            let tested = manual
                .ports
                .iter()
                .filter(|port| port.status != ManualStatus::NotTested)
                .count();
            format!(
                "{tested}/{} ports · {}",
                manual.ports.len(),
                status_label(status)
            )
        },
    )
}

fn manual_category_quest(
    session: &InspectionSession,
    id: &str,
    name: &str,
    nav: &str,
    overall: impl Fn(&ManualTestReport) -> ManualStatus,
    format: impl Fn(&ManualTestReport, ManualStatus) -> String,
) -> QuestRow {
    let Some(manual) = session.manual.as_ref() else {
        return quest(id, name, "not tested", QuestTone::Todo, nav, false);
    };
    let status = overall(manual);
    quest(
        id,
        name,
        format(manual, status),
        status_to_tone(status),
        nav,
        status == ManualStatus::Pass,
    )
}

fn build_pips(quests: &[QuestRow], stopped: bool) -> Vec<String> {
    let by_id = |id: &str| quests.iter().find(|quest| quest.id == id);
    let locks = by_id("locks");
    let internals = by_id("static-specs");
    let speed = by_id("speedCheck");
    let display = by_id("display");
    let keyboard = by_id("keyboard");
    let ports = by_id("ports");

    vec![
        "green".into(),
        pip(locks.is_some_and(|quest| quest.complete), stopped),
        pip(internals.is_some_and(|quest| quest.complete), false),
        pip(speed.is_some_and(|quest| quest.complete), false),
        pip(
            display.is_some_and(|quest| quest.complete)
                && keyboard.is_some_and(|quest| quest.complete)
                && ports.is_some_and(|quest| quest.complete),
            false,
        ),
    ]
}

fn pip(complete: bool, warn: bool) -> String {
    if complete {
        "green".into()
    } else if warn {
        "yellow".into()
    } else {
        "off".into()
    }
}

fn quest(
    id: &str,
    name: &str,
    result: impl Into<String>,
    tone: QuestTone,
    nav: &str,
    complete: bool,
) -> QuestRow {
    QuestRow {
        id: id.into(),
        name: name.into(),
        result: result.into(),
        tone,
        nav: nav.into(),
        complete,
    }
}

fn status_label(status: ManualStatus) -> &'static str {
    match status {
        ManualStatus::Pass => "pass",
        ManualStatus::Warn => "warn",
        ManualStatus::Fail => "fail",
        ManualStatus::InProgress => "in progress",
        ManualStatus::NotTested => "not tested",
    }
}

fn status_to_tone(status: ManualStatus) -> QuestTone {
    match status {
        ManualStatus::Pass => QuestTone::Done,
        ManualStatus::Fail => QuestTone::Fail,
        ManualStatus::Warn | ManualStatus::InProgress => QuestTone::Warn,
        ManualStatus::NotTested => QuestTone::Todo,
    }
}

pub fn next_action_route(action: Option<NextAction>) -> &'static str {
    match action {
        Some(NextAction::Locks) => "locks",
        Some(NextAction::StaticSpecs) => "static-specs",
        Some(NextAction::SpeedCheck) => "speed",
        Some(NextAction::Controls) => "controls",
        Some(NextAction::Summary) => "summary",
        Some(NextAction::Report) => "report",
        Some(NextAction::WalkAway) => "summary",
        None => "serial",
    }
}

pub fn stamp_tone(kind: VerdictKind) -> &'static str {
    match kind {
        VerdictKind::WalkAway => "danger",
        VerdictKind::LooksGood => "success",
        VerdictKind::Incomplete | VerdictKind::Caution => "warn",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_session_projection_is_incomplete() {
        let projection = project(&InspectionSession::new());
        assert_eq!(projection.preliminary.kind, VerdictKind::Incomplete);
        assert_eq!(projection.quests.len(), 7);
        assert!(!projection.stopped);
        assert_eq!(projection.primary_action, "continue-inspection");
    }
}
