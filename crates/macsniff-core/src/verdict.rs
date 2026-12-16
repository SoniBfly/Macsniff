//! Deterministic preliminary/final verdict and Mac-health score.
//!
//! Rules (documented for the report):
//! - Start at 100. Every deduction has a reason string shown in the UI.
//! - Confirmed Activation Lock / Find My / MDM / DEP → [`VerdictKind::WalkAway`].
//!   Score is still computed for transparency; the stamp is never BUY.
//! - `unknown` / `not tested` / incomplete never count as pass.
//! - Checks skipped because of a stop-factor are labelled Skipped, not fail.
//! - The score is a completeness heuristic, not a hardware diagnosis.

use crate::battery::CycleStatus;
use crate::hardware::{ComparisonStatus, HardwareReport};
use crate::internals::InternalsReport;
use crate::locks::{LockReport, LockState};
use crate::manual::{ManualStatus, ManualTestReport};
use crate::memory::MemoryTestReport;
use crate::serial::{self, SerialReport, SerialStatus};
use crate::session::InspectionSession;
use crate::stress::StressReport;
use serde::{Deserialize, Serialize};

const BASE_SCORE: u8 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowStatus {
    Pass,
    Warn,
    Fail,
    Unknown,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VerdictKind {
    WalkAway,
    Incomplete,
    Caution,
    LooksGood,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NextAction {
    Locks,
    StaticSpecs,
    SpeedCheck,
    Controls,
    Summary,
    Report,
    WalkAway,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreDeduction {
    pub points: u8,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreBreakdown {
    pub score: u8,
    pub deductions: Vec<ScoreDeduction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportRow {
    pub id: String,
    pub check: String,
    pub promised: String,
    pub found: String,
    pub status: RowStatus,
    pub status_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    pub kind: VerdictKind,
    pub stamp: String,
    pub headline: String,
    pub eyebrow: String,
    pub summary: String,
    pub score: ScoreBreakdown,
    pub stop_factors: Vec<String>,
    pub rows: Vec<ReportRow>,
    pub quest_complete: u8,
    pub quest_total: u8,
    pub first_incomplete: Option<NextAction>,
    pub long_stress_allowed: bool,
    pub explanation: String,
    pub has_hard_fail: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct EvaluateOptions {
    pub include_long: bool,
}

pub fn evaluate(session: &InspectionSession) -> Verdict {
    evaluate_with(session, EvaluateOptions::default())
}

pub fn evaluate_with(session: &InspectionSession, options: EvaluateOptions) -> Verdict {
    let stop_factors = session
        .locks
        .as_ref()
        .map(|locks| locks.stop_factors.clone())
        .unwrap_or_default();
    let stopped = !stop_factors.is_empty();

    let serial = serial::compare(
        session
            .hardware
            .as_ref()
            .and_then(|report| report.facts.system_serial.as_deref()),
        session.case_serial.as_deref(),
        session.box_serial.as_deref(),
        session.promise.serial.as_deref(),
    );

    let mut deductions = Vec::new();
    let mut rows = Vec::new();
    let mut hard_fail = false;

    push_hardware(
        session.hardware.as_ref(),
        &mut rows,
        &mut deductions,
        &mut hard_fail,
    );
    push_serial(&serial, &mut rows, &mut deductions, &mut hard_fail);
    push_locks(
        session.locks.as_ref(),
        stopped,
        &mut rows,
        &mut deductions,
        &mut hard_fail,
    );
    push_battery(
        session.internals.as_ref(),
        &mut rows,
        &mut deductions,
        &mut hard_fail,
    );
    push_storage(session.internals.as_ref(), &mut rows, &mut deductions);
    push_memory(
        session.memory_test.as_ref(),
        &mut rows,
        &mut deductions,
        &mut hard_fail,
    );
    push_speed_check(
        session.speed_report(),
        stopped,
        options.include_long,
        &mut rows,
        &mut deductions,
    );
    push_manual(
        session.manual.as_ref(),
        stopped,
        &mut rows,
        &mut deductions,
        &mut hard_fail,
    );

    let score = apply_deductions(&deductions);
    let quest = quest_progress(session, stopped);
    let first_incomplete = first_incomplete(session, stopped);
    let kind = decide_kind(stopped, hard_fail, score, session);
    let presentation = present(kind, &stop_factors, &score, &deductions, hard_fail);

    Verdict {
        kind,
        stamp: presentation.stamp,
        headline: presentation.headline,
        eyebrow: presentation.eyebrow,
        summary: presentation.summary,
        score: ScoreBreakdown { score, deductions },
        stop_factors,
        rows,
        quest_complete: quest.0,
        quest_total: quest.1,
        first_incomplete,
        long_stress_allowed: !stopped,
        explanation: presentation.explanation,
        has_hard_fail: hard_fail,
    }
}

struct Presentation {
    stamp: String,
    headline: String,
    eyebrow: String,
    summary: String,
    explanation: String,
}

fn present(
    kind: VerdictKind,
    stop_factors: &[String],
    score: &u8,
    deductions: &[ScoreDeduction],
    hard_fail: bool,
) -> Presentation {
    let explanation = if deductions.is_empty() {
        format!(
            "Score {score}% with no deductions yet. Unknown and not-tested items still reduce the score when present."
        )
    } else {
        let list = deductions
            .iter()
            .map(|item| format!("−{}% {}", item.points, item.reason))
            .collect::<Vec<_>>()
            .join("; ");
        format!("Score {score}% after deductions: {list}.")
    };

    match kind {
        VerdictKind::WalkAway => Presentation {
            stamp: "WALK AWAY".into(),
            headline: "WALK AWAY".into(),
            eyebrow: "CONFIRMED STOP-FACTORS".into(),
            summary: format!(
                "Found: {}. The long stress test is hidden on purpose. Do not buy until the seller clears the lock or enrollment.",
                stop_factors.join(" · ")
            ),
            explanation,
        },
        VerdictKind::LooksGood => Presentation {
            stamp: "BUY?".into(),
            headline: "LOOKS GOOD!".into(),
            eyebrow: "PRELIMINARY VERDICT".into(),
            summary: format!(
                "No stop-factors. Score {score}%. Finish remaining checks or start the long stress test before you treat this as final."
            ),
            explanation,
        },
        VerdictKind::Caution => Presentation {
            stamp: "CAUTION".into(),
            headline: if hard_fail {
                "PROCEED WITH CARE".into()
            } else {
                "MIXED RESULTS".into()
            },
            eyebrow: "PRELIMINARY VERDICT".into(),
            summary: format!(
                "No stop-factors, but the score is {score}% with warnings or mismatches. Review every CHECK/BAD row before buying."
            ),
            explanation,
        },
        VerdictKind::Incomplete => Presentation {
            stamp: "NOT A VERDICT".into(),
            headline: "INSPECTION INCOMPLETE".into(),
            eyebrow: "INSPECTION SNAPSHOT".into(),
            summary: format!(
                "Score {score}% so far. Pending checks remain unknown and are not treated as pass. Continue the inspection before buying."
            ),
            explanation,
        },
    }
}

fn decide_kind(
    stopped: bool,
    hard_fail: bool,
    score: u8,
    session: &InspectionSession,
) -> VerdictKind {
    if stopped {
        return VerdictKind::WalkAway;
    }
    let basics_done = session.hardware.is_some() && session.locks.is_some();
    if !basics_done {
        return VerdictKind::Incomplete;
    }
    let locks_clean_enough = session
        .locks
        .as_ref()
        .is_some_and(|locks| locks.find_my.state != LockState::Unknown);
    if !locks_clean_enough {
        return VerdictKind::Incomplete;
    }
    if hard_fail || score < 75 {
        VerdictKind::Caution
    } else if score >= 75 {
        VerdictKind::LooksGood
    } else {
        VerdictKind::Caution
    }
}

fn apply_deductions(deductions: &[ScoreDeduction]) -> u8 {
    let total: u16 = deductions.iter().map(|item| u16::from(item.points)).sum();
    BASE_SCORE.saturating_sub(total.min(u16::from(BASE_SCORE)) as u8)
}

fn deduct(deductions: &mut Vec<ScoreDeduction>, points: u8, reason: impl Into<String>) {
    if points == 0 {
        return;
    }
    deductions.push(ScoreDeduction {
        points,
        reason: reason.into(),
    });
}

fn row(
    id: &str,
    check: &str,
    promised: impl Into<String>,
    found: impl Into<String>,
    status: RowStatus,
) -> ReportRow {
    ReportRow {
        id: id.into(),
        check: check.into(),
        promised: promised.into(),
        found: found.into(),
        status,
        status_label: status_label(status).into(),
    }
}

fn status_label(status: RowStatus) -> &'static str {
    match status {
        RowStatus::Pass => "OK",
        RowStatus::Warn => "CHECK",
        RowStatus::Fail => "BAD",
        RowStatus::Unknown => "UNKNOWN",
        RowStatus::Skipped => "SKIPPED",
    }
}

fn tone_from_manual(status: ManualStatus) -> RowStatus {
    match status {
        ManualStatus::Pass => RowStatus::Pass,
        ManualStatus::Warn | ManualStatus::InProgress => RowStatus::Warn,
        ManualStatus::Fail => RowStatus::Fail,
        ManualStatus::NotTested => RowStatus::Unknown,
    }
}

fn push_hardware(
    hardware: Option<&HardwareReport>,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
    hard_fail: &mut bool,
) {
    let Some(hardware) = hardware else {
        rows.push(row(
            "hardware",
            "Hardware",
            "—",
            "Not checked",
            RowStatus::Unknown,
        ));
        deduct(deductions, 8, "hardware not collected");
        return;
    };

    let labels = [
        ("model", "Model"),
        ("chip", "Chip"),
        ("cpuCores", "CPU cores"),
        ("gpuCores", "GPU cores"),
        ("memory", "Memory"),
        ("ssd", "SSD"),
    ];
    let mut mismatches = 0u8;
    let mut unknowns = 0u8;
    for (field, label) in labels {
        if let Some(item) = hardware.comparisons.iter().find(|item| item.field == field) {
            let status = match item.status {
                ComparisonStatus::Match => RowStatus::Pass,
                ComparisonStatus::Mismatch => {
                    mismatches = mismatches.saturating_add(1);
                    *hard_fail = true;
                    RowStatus::Fail
                }
                ComparisonStatus::Unknown => {
                    if item.promised.is_some() {
                        unknowns = unknowns.saturating_add(1);
                    }
                    RowStatus::Unknown
                }
            };
            rows.push(row(
                field,
                label,
                item.promised.clone().unwrap_or_else(|| "—".into()),
                item.actual.clone().unwrap_or_else(|| "Unavailable".into()),
                status,
            ));
        }
    }
    for _ in 0..mismatches {
        deduct(deductions, 12, "hardware field mismatch");
    }
    for _ in 0..unknowns {
        deduct(deductions, 3, "hardware field unknown");
    }
}

fn push_serial(
    serial: &SerialReport,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
    hard_fail: &mut bool,
) {
    let promised = serial
        .promised
        .clone()
        .or_else(|| serial.case.clone())
        .or_else(|| serial.box_sticker.clone())
        .unwrap_or_else(|| "—".into());
    let found = serial
        .system
        .clone()
        .unwrap_or_else(|| "Unavailable".into());
    let status = match serial.status {
        SerialStatus::Match => RowStatus::Pass,
        SerialStatus::Mismatch => {
            *hard_fail = true;
            deduct(deductions, 15, "serial mismatch");
            RowStatus::Fail
        }
        SerialStatus::Unknown => {
            if serial.promised.is_some() || serial.case.is_some() || serial.box_sticker.is_some() {
                deduct(deductions, 3, "serial not fully compared");
            }
            RowStatus::Unknown
        }
    };
    rows.push(row("serial", "Serial", promised, found, status));
}

fn push_locks(
    locks: Option<&LockReport>,
    stopped: bool,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
    hard_fail: &mut bool,
) {
    let Some(locks) = locks else {
        rows.push(row(
            "locks",
            "Locks",
            "Off / not enrolled",
            "Not checked",
            RowStatus::Unknown,
        ));
        deduct(deductions, 10, "locks not checked");
        return;
    };

    for (id, label, promised, check) in [
        (
            "activationLock",
            "Activation Lock",
            "Off",
            &locks.activation_lock,
        ),
        ("findMy", "Find My", "Signed out", &locks.find_my),
        ("mdm", "MDM", "Not enrolled", &locks.mdm),
        ("dep", "DEP", "Not enrolled", &locks.dep),
    ] {
        let status = match check.state {
            LockState::Clean => RowStatus::Pass,
            LockState::Stop => {
                *hard_fail = true;
                RowStatus::Fail
            }
            LockState::Unknown => {
                if !stopped {
                    deduct(deductions, 4, format!("{label} unknown"));
                }
                RowStatus::Unknown
            }
        };
        let status_label = if check.state == LockState::Stop {
            "STOP".into()
        } else {
            status_label(status).into()
        };
        rows.push(ReportRow {
            id: id.into(),
            check: label.into(),
            promised: promised.into(),
            found: check.value.clone(),
            status,
            status_label,
        });
    }
}

fn push_battery(
    internals: Option<&InternalsReport>,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
    hard_fail: &mut bool,
) {
    let battery = internals.and_then(|report| report.battery.as_ref());
    let Some(battery) = battery else {
        rows.push(row(
            "battery",
            "Battery",
            "cycles & health",
            "Not checked",
            RowStatus::Unknown,
        ));
        deduct(deductions, 5, "battery not checked");
        return;
    };

    let promised = battery
        .promised_cycles_max
        .map(|max| format!("< {max} cycles"))
        .unwrap_or_else(|| "cycles & health".into());
    let found = format!(
        "{} cycles · {}% raw · {}",
        battery
            .cycles
            .map(|value| value.to_string())
            .unwrap_or_else(|| "?".into()),
        battery
            .raw_health_percent
            .map(|value| value.to_string())
            .unwrap_or_else(|| "?".into()),
        battery.condition.as_deref().unwrap_or("unknown")
    );
    let status = match battery.cycle_status {
        CycleStatus::WithinPromise => RowStatus::Pass,
        CycleStatus::AbovePromise => {
            deduct(
                deductions,
                3,
                format!(
                    "{} cycles (vs. promised {})",
                    battery.cycles.unwrap_or(0),
                    promised
                ),
            );
            RowStatus::Warn
        }
        CycleStatus::Unknown => RowStatus::Unknown,
    };
    if battery.service_required == Some(true) {
        *hard_fail = true;
        deduct(deductions, 10, "battery service required");
    }
    if let Some(condition) = battery.condition.as_deref() {
        let lowered = condition.to_ascii_lowercase();
        if lowered.contains("poor") || lowered.contains("service") || lowered.contains("replace") {
            *hard_fail = true;
            deduct(deductions, 8, format!("battery condition {condition}"));
        }
    }
    rows.push(row("battery", "Battery", promised, found, status));
}

fn push_storage(
    internals: Option<&InternalsReport>,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
) {
    let storage = internals.map(|report| &report.storage);
    let Some(storage) = storage else {
        rows.push(row(
            "ssd",
            "SSD speed",
            "max 64 MiB",
            "Not checked",
            RowStatus::Unknown,
        ));
        deduct(deductions, 3, "SSD not checked");
        return;
    };

    if storage.wear_percentage.is_none() {
        deduct(deductions, 5, "unknown SSD wear");
    }

    let speed = storage.speed.as_ref();
    let (found, status) = match speed {
        Some(speed) if speed.completed => (
            format!("{} / {} MB/s R/W", speed.read_mbps, speed.write_mbps),
            RowStatus::Pass,
        ),
        Some(speed) => {
            deduct(deductions, 3, "SSD speed incomplete");
            (
                format!(
                    "incomplete · {} / {} MB/s",
                    speed.read_mbps, speed.write_mbps
                ),
                RowStatus::Warn,
            )
        }
        None => {
            deduct(deductions, 3, "SSD speed not run");
            ("Not run".into(), RowStatus::Unknown)
        }
    };
    rows.push(row("ssd", "SSD speed", "max 64 MiB", found, status));
}

fn push_memory(
    memory_test: Option<&MemoryTestReport>,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
    hard_fail: &mut bool,
) {
    let Some(memory_test) = memory_test else {
        rows.push(row(
            "ram",
            "RAM cells",
            "12 patterns",
            "Not run",
            RowStatus::Unknown,
        ));
        deduct(deductions, 5, "RAM cell test not run");
        return;
    };

    let found = format!(
        "{} errors · {} ms",
        memory_test.errors, memory_test.duration_ms
    );
    if !memory_test.completed {
        deduct(deductions, 5, "RAM cell test incomplete");
        rows.push(row(
            "ram",
            "RAM cells",
            "12 patterns",
            found,
            RowStatus::Warn,
        ));
        return;
    }
    if memory_test.errors > 0 {
        *hard_fail = true;
        deduct(
            deductions,
            20,
            format!("{} RAM cell errors", memory_test.errors),
        );
        rows.push(row(
            "ram",
            "RAM cells",
            "12 patterns",
            found,
            RowStatus::Fail,
        ));
    } else {
        rows.push(row(
            "ram",
            "RAM cells",
            "12 patterns",
            found,
            RowStatus::Pass,
        ));
    }
}

fn push_speed_check(
    speed: Option<&StressReport>,
    stopped: bool,
    required: bool,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
) {
    if stopped {
        rows.push(row(
            "speedCheck",
            "Speed check",
            "—",
            "Skipped — stop-factor",
            RowStatus::Skipped,
        ));
        return;
    }
    let Some(speed) = speed else {
        rows.push(row(
            "speedCheck",
            "Speed check",
            "—",
            "Not run",
            RowStatus::Unknown,
        ));
        // Always deduct a missing speed check; `required` kept for API parity with final report.
        let _ = required;
        deduct(deductions, 5, "speed check not run");
        return;
    };
    let expected = format!("{} ms", speed.requested_duration_ms);
    let found = format!(
        "{} ms · {} · CPU {}%",
        speed.elapsed_ms,
        speed.telemetry_mode,
        speed
            .cpu_degradation_percent
            .map(|value| format!("{value:.1}"))
            .unwrap_or_else(|| "?".into())
    );
    if !speed.completed {
        deduct(deductions, 5, "speed check incomplete");
        rows.push(row(
            "speedCheck",
            "Speed check",
            expected,
            found,
            RowStatus::Warn,
        ));
        return;
    }
    if speed
        .cpu_degradation_percent
        .is_some_and(|value| value > 25.0)
    {
        deduct(deductions, 5, "speed check CPU throughput drop > 25%");
        rows.push(row(
            "speedCheck",
            "Speed check",
            expected,
            found,
            RowStatus::Warn,
        ));
    } else {
        rows.push(row(
            "speedCheck",
            "Speed check",
            expected,
            found,
            RowStatus::Pass,
        ));
    }
}

fn push_manual(
    manual: Option<&ManualTestReport>,
    stopped: bool,
    rows: &mut Vec<ReportRow>,
    deductions: &mut Vec<ScoreDeduction>,
    hard_fail: &mut bool,
) {
    let categories: [(&str, &str, &str, ManualStatus); 3] = if let Some(manual) = manual {
        let keyboard = crate::manual::aggregate_status(&[
            manual.keyboard.overall(),
            manual.trackpad.overall(),
        ]);
        [
            ("display", "Display", "panel OK", manual.display.overall()),
            ("keyboard", "Keyboard", "keys + trackpad", keyboard),
            (
                "ports",
                "Ports",
                "known-good device",
                manual.overall_ports(),
            ),
        ]
    } else {
        [
            ("display", "Display", "panel OK", ManualStatus::NotTested),
            (
                "keyboard",
                "Keyboard",
                "keys + trackpad",
                ManualStatus::NotTested,
            ),
            (
                "ports",
                "Ports",
                "known-good device",
                ManualStatus::NotTested,
            ),
        ]
    };

    for (id, label, promised, status) in categories {
        if stopped && matches!(status, ManualStatus::NotTested | ManualStatus::InProgress) {
            rows.push(row(
                id,
                label,
                promised,
                "Skipped — stop-factor",
                RowStatus::Skipped,
            ));
            continue;
        }
        let found = match (manual, id) {
            (Some(manual), "display") => format!(
                "{}/5 fills · {}",
                manual.display.fills_viewed.len(),
                manual_label(status)
            ),
            (Some(manual), "keyboard") => format!(
                "{}/{} keys · {}",
                manual.keyboard.pressed_count(),
                manual.keyboard.expected_count(),
                manual_label(status)
            ),
            (Some(manual), "ports") => format!(
                "{}/{} marked · {}",
                manual
                    .ports
                    .iter()
                    .filter(|port| port.status != ManualStatus::NotTested)
                    .count(),
                manual.ports.len(),
                manual_label(status)
            ),
            _ => "Not tested".into(),
        };
        match status {
            ManualStatus::Fail => {
                *hard_fail = true;
                deduct(deductions, 10, format!("{label} fail"));
            }
            ManualStatus::Warn => deduct(deductions, 5, format!("{label} warning")),
            ManualStatus::InProgress => deduct(deductions, 5, format!("{label} incomplete")),
            ManualStatus::NotTested => deduct(deductions, 5, format!("{label} not tested")),
            ManualStatus::Pass => {}
        }
        rows.push(row(id, label, promised, found, tone_from_manual(status)));
    }
}

fn manual_label(status: ManualStatus) -> &'static str {
    match status {
        ManualStatus::Pass => "pass",
        ManualStatus::Warn => "warn",
        ManualStatus::Fail => "fail",
        ManualStatus::InProgress => "in progress",
        ManualStatus::NotTested => "not tested",
    }
}

fn quest_progress(session: &InspectionSession, stopped: bool) -> (u8, u8) {
    let hardware_done = session.hardware.as_ref().is_some_and(|report| {
        report
            .comparisons
            .iter()
            .any(|item| item.status == ComparisonStatus::Match)
    });
    let locks_done = session.locks.as_ref().is_some_and(|locks| {
        !locks.has_stop_factors()
            && [
                &locks.activation_lock,
                &locks.find_my,
                &locks.mdm,
                &locks.dep,
            ]
            .iter()
            .all(|check| check.state == LockState::Clean)
    });
    let internals_done = session.internals.as_ref().is_some_and(|internals| {
        internals.battery.is_some()
            && internals
                .storage
                .speed
                .as_ref()
                .is_some_and(|speed| speed.completed)
            && session
                .memory_test
                .as_ref()
                .is_some_and(|test| test.completed)
    });
    let speed_done = !stopped
        && session
            .speed_report()
            .is_some_and(|report| report.completed);
    let display_done = session
        .manual
        .as_ref()
        .is_some_and(|manual| manual.display.overall() == ManualStatus::Pass);
    let keyboard_done = session.manual.as_ref().is_some_and(|manual| {
        crate::manual::aggregate_status(&[manual.keyboard.overall(), manual.trackpad.overall()])
            == ManualStatus::Pass
    });
    let ports_done = session
        .manual
        .as_ref()
        .is_some_and(|manual| manual.overall_ports() == ManualStatus::Pass);

    let complete = [
        hardware_done,
        locks_done,
        internals_done,
        speed_done,
        display_done,
        keyboard_done,
        ports_done,
    ]
    .into_iter()
    .filter(|done| *done)
    .count() as u8;
    (complete, 7)
}

fn first_incomplete(session: &InspectionSession, stopped: bool) -> Option<NextAction> {
    if stopped {
        return Some(NextAction::WalkAway);
    }
    let locks_ready = session.locks.as_ref().is_some_and(|locks| {
        locks.find_my.state != LockState::Unknown
            && locks.activation_lock.state != LockState::Unknown
    });
    if session.locks.is_none() || !locks_ready {
        return Some(NextAction::Locks);
    }
    let internals_ready = session.internals.as_ref().is_some_and(|internals| {
        internals.battery.is_some()
            && internals
                .storage
                .speed
                .as_ref()
                .is_some_and(|speed| speed.completed)
            && session
                .memory_test
                .as_ref()
                .is_some_and(|test| test.completed)
    });
    if !internals_ready {
        return Some(NextAction::StaticSpecs);
    }
    if !session
        .speed_report()
        .is_some_and(|report| report.completed)
    {
        return Some(NextAction::SpeedCheck);
    }
    let manual_ready = session.manual.as_ref().is_some_and(|manual| {
        manual.display.overall() == ManualStatus::Pass
            && crate::manual::aggregate_status(&[
                manual.keyboard.overall(),
                manual.trackpad.overall(),
            ]) == ManualStatus::Pass
            && manual.overall_ports() == ManualStatus::Pass
    });
    if !manual_ready {
        return Some(NextAction::Controls);
    }
    Some(NextAction::Report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battery::{BatteryReport, CycleStatus};
    use crate::catalog::CatalogStatus;
    use crate::hardware::{Comparison, HardwareFacts, HardwareReport};
    use crate::internals::InternalsReport;
    use crate::locks::{FindMyConfirmation, LockCheck, LockReport, LockState};
    use crate::manual::{
        DisplayReport, KeyboardReport, ManualTestReport, PortCheck, PortKind, TrackpadReport,
    };
    use crate::memory::{MemoryInfo, MemoryTestReport};
    use crate::session::{InspectionSession, SellerPromise};
    use crate::storage::{SpeedReport, StorageReport};

    fn clean_lock(value: &str) -> LockCheck {
        LockCheck {
            state: LockState::Clean,
            value: value.into(),
            detail: "fixture".into(),
            source: "test".into(),
        }
    }

    fn stop_lock(value: &str) -> LockCheck {
        LockCheck {
            state: LockState::Stop,
            value: value.into(),
            detail: "fixture".into(),
            source: "test".into(),
        }
    }

    fn unknown_lock(value: &str) -> LockCheck {
        LockCheck {
            state: LockState::Unknown,
            value: value.into(),
            detail: "fixture".into(),
            source: "test".into(),
        }
    }

    fn base_hardware() -> HardwareReport {
        HardwareReport {
            facts: HardwareFacts {
                model_identifier: Some("Mac14,6".into()),
                model_name: Some("MacBook Pro".into()),
                model_number: Some("Z17H".into()),
                chip: Some("Apple M2 Max".into()),
                cpu_cores: Some(12),
                gpu_cores: Some(38),
                memory_gb: Some(32),
                ssd_gb: Some(1024),
                ssd_bytes: Some(1_000_000_000_000),
                storage_device: Some("APPLE SSD".into()),
                smart_status: Some("Verified".into()),
                system_serial: Some("TESTSERIAL1".into()),
                activation_lock_status: Some("Disabled".into()),
            },
            comparisons: vec![
                Comparison {
                    field: "model".into(),
                    promised: Some("MacBook Pro".into()),
                    actual: Some("MacBook Pro".into()),
                    status: ComparisonStatus::Match,
                },
                Comparison {
                    field: "chip".into(),
                    promised: Some("M2 Max".into()),
                    actual: Some("Apple M2 Max".into()),
                    status: ComparisonStatus::Match,
                },
                Comparison {
                    field: "memory".into(),
                    promised: Some("32 GB".into()),
                    actual: Some("32 GB".into()),
                    status: ComparisonStatus::Match,
                },
                Comparison {
                    field: "ssd".into(),
                    promised: Some("1 TB".into()),
                    actual: Some("1024 GB".into()),
                    status: ComparisonStatus::Match,
                },
            ],
            catalog_version: 1,
            catalog_status: CatalogStatus::KnownConfiguration,
            sources: vec!["test".into()],
            limitations: vec![],
        }
    }

    fn clean_locks() -> LockReport {
        LockReport {
            activation_lock: clean_lock("Off"),
            find_my: clean_lock("Signed out"),
            mdm: clean_lock("Not enrolled"),
            dep: clean_lock("Not enrolled"),
            configuration_profiles: Some(0),
            stop_factors: vec![],
            sources: vec!["test".into()],
            limitations: vec![],
        }
    }

    fn full_session() -> InspectionSession {
        let mut session = InspectionSession::new();
        session.promise = SellerPromise {
            model: Some("MacBook Pro".into()),
            chip: Some("M2 Max".into()),
            memory_gb: Some(32),
            ssd_gb: Some(1024),
            battery_cycles_max: Some(300),
            price: None,
            serial: Some("TESTSERIAL1".into()),
            listing_url: None,
        };
        session.hardware = Some(base_hardware());
        session.case_serial = Some("TESTSERIAL1".into());
        session.locks = Some(clean_locks());
        session.find_my_confirmation = FindMyConfirmation::SignedOut;
        session.internals = Some(InternalsReport {
            battery: Some(BatteryReport {
                cycles: Some(139),
                condition: Some("Good".into()),
                system_health_percent: Some(91),
                raw_health_percent: Some(86),
                design_capacity_mah: Some(10000),
                full_charge_capacity_mah: Some(8600),
                current_capacity_mah: Some(7000),
                service_required: Some(false),
                promised_cycles_max: Some(300),
                cycle_status: CycleStatus::WithinPromise,
                sources: vec![],
                limitations: vec![],
            }),
            storage: StorageReport {
                wear_percentage: None,
                available_spare: None,
                smartctl_available: false,
                speed: Some(SpeedReport {
                    bytes_written: 64 * 1024 * 1024,
                    read_mbps: 5000,
                    write_mbps: 4500,
                    duration_ms: 1000,
                    completed: true,
                    limitations: vec![],
                }),
                sources: vec![],
                limitations: vec![],
            },
            memory: Some(MemoryInfo {
                size_gb: Some(32),
                memory_type: Some("LPDDR5".into()),
                manufacturer: Some("Hynix".into()),
                sources: vec![],
                limitations: vec![],
            }),
            warnings: vec![],
        });
        session.memory_test = Some(MemoryTestReport {
            bytes_tested: 64 * 1024 * 1024,
            patterns: 12,
            errors: 0,
            duration_ms: 100,
            completed: true,
            limitations: vec![],
        });
        session.speed_check = Some(StressReport {
            requested_duration_ms: 60_000,
            elapsed_ms: 60_000,
            completed: true,
            samples: vec![],
            cpu_degradation_percent: Some(2.0),
            gpu_degradation_percent: Some(1.0),
            telemetry_mode: "basic".into(),
            limitations: vec![],
        });
        let mut manual = ManualTestReport::default();
        manual.display = DisplayReport {
            fills_viewed: vec![
                "Red".into(),
                "Green".into(),
                "Blue".into(),
                "White".into(),
                "Black".into(),
            ],
            dead_pixels: ManualStatus::Pass,
            blotches: ManualStatus::Pass,
            backlight: ManualStatus::Pass,
            notes: None,
        };
        manual.keyboard = KeyboardReport {
            layout: crate::manual::KeyboardLayout::Ansi,
            expected_codes: vec!["KeyA".into(), "KeyB".into()],
            pressed_codes: vec!["KeyA".into(), "KeyB".into()],
            reserved_notes: vec![],
            notes: None,
        };
        manual.trackpad = TrackpadReport {
            click: ManualStatus::Pass,
            right_click: ManualStatus::Pass,
            scroll: ManualStatus::Pass,
            pinch: ManualStatus::NotTested,
            rotate: ManualStatus::NotTested,
            force_click: ManualStatus::NotTested,
            observed_events: vec![],
            notes: None,
        };
        manual.ports = vec![PortCheck {
            id: "tb-1".into(),
            label: "USB-C / TB 1".into(),
            kind: PortKind::ThunderboltUsbC,
            controller_present: Some(true),
            detection_hint: None,
            status: ManualStatus::Pass,
            notes: None,
        }];
        for device in &mut manual.devices {
            device.status = ManualStatus::Pass;
            device.detail = Some("fixture pass".into());
        }
        session.manual = Some(manual);
        session
    }

    #[test]
    fn empty_session_is_incomplete_and_deterministic() {
        let a = evaluate(&InspectionSession::new());
        let b = evaluate(&InspectionSession::new());
        assert_eq!(a, b);
        assert_eq!(a.kind, VerdictKind::Incomplete);
        assert_eq!(a.stamp, "NOT A VERDICT");
        assert!(a.score.score < 100);
        assert!(!a.long_stress_allowed || a.first_incomplete == Some(NextAction::Locks));
        assert_eq!(a.first_incomplete, Some(NextAction::Locks));
    }

    #[test]
    fn stop_factor_dominates_score() {
        let mut session = full_session();
        let mut locks = clean_locks();
        locks.activation_lock = stop_lock("ON — STOP");
        locks.stop_factors = vec!["activationLock".into()];
        session.locks = Some(locks);

        let verdict = evaluate(&session);
        assert_eq!(verdict.kind, VerdictKind::WalkAway);
        assert_eq!(verdict.stamp, "WALK AWAY");
        assert!(!verdict.long_stress_allowed);
        assert_eq!(verdict.first_incomplete, Some(NextAction::WalkAway));
        assert!(
            verdict
                .rows
                .iter()
                .any(|row| row.id == "speedCheck" && row.status == RowStatus::Skipped)
        );
    }

    #[test]
    fn healthy_session_looks_good_with_wear_deduction() {
        let verdict = evaluate(&full_session());
        assert_eq!(verdict.kind, VerdictKind::LooksGood);
        assert_eq!(verdict.stamp, "BUY?");
        assert!(verdict.long_stress_allowed);
        assert_eq!(verdict.first_incomplete, Some(NextAction::Report));
        assert!(
            verdict
                .score
                .deductions
                .iter()
                .any(|item| item.reason.contains("unknown SSD wear"))
        );
        assert_eq!(verdict.score.score, 95);
    }

    #[test]
    fn battery_mismatch_and_manual_gap_reduce_score() {
        let mut session = full_session();
        if let Some(internals) = session.internals.as_mut() {
            if let Some(battery) = internals.battery.as_mut() {
                battery.cycles = Some(287);
                battery.promised_cycles_max = Some(200);
                battery.cycle_status = CycleStatus::AbovePromise;
            }
        }
        if let Some(manual) = session.manual.as_mut() {
            manual.keyboard.pressed_codes.clear();
            manual.trackpad.click = ManualStatus::NotTested;
            manual.trackpad.right_click = ManualStatus::NotTested;
            manual.trackpad.scroll = ManualStatus::NotTested;
        }

        let verdict = evaluate(&session);
        assert!(verdict.score.score < 95);
        assert!(
            verdict
                .score
                .deductions
                .iter()
                .any(|item| item.reason.contains("287 cycles"))
        );
        assert!(
            verdict
                .score
                .deductions
                .iter()
                .any(|item| item.reason.contains("Keyboard not tested"))
        );
        assert_eq!(verdict.first_incomplete, Some(NextAction::Controls));
    }

    #[test]
    fn hardware_mismatch_is_hard_fail_caution() {
        let mut session = full_session();
        if let Some(hardware) = session.hardware.as_mut() {
            if let Some(memory) = hardware
                .comparisons
                .iter_mut()
                .find(|item| item.field == "memory")
            {
                memory.status = ComparisonStatus::Mismatch;
                memory.promised = Some("64 GB".into());
                memory.actual = Some("32 GB".into());
            }
        }
        let verdict = evaluate(&session);
        assert_eq!(verdict.kind, VerdictKind::Caution);
        assert!(verdict.has_hard_fail);
        assert!(verdict.stamp == "CAUTION");
    }

    #[test]
    fn unknown_never_becomes_pass() {
        let mut session = InspectionSession::new();
        session.hardware = Some(base_hardware());
        session.locks = Some(LockReport {
            activation_lock: clean_lock("Off"),
            find_my: unknown_lock("Not confirmed"),
            mdm: clean_lock("Not enrolled"),
            dep: clean_lock("Not enrolled"),
            configuration_profiles: Some(0),
            stop_factors: vec![],
            sources: vec![],
            limitations: vec![],
        });
        let verdict = evaluate(&session);
        assert_eq!(verdict.kind, VerdictKind::Incomplete);
        assert!(
            verdict
                .rows
                .iter()
                .any(|row| row.id == "findMy" && row.status == RowStatus::Unknown)
        );
        assert!(verdict.rows.iter().all(|row| row.status != RowStatus::Pass
            || row.id == "model"
            || row.id == "chip"
            || row.id == "memory"
            || row.id == "ssd"
            || row.id == "activationLock"
            || row.id == "mdm"
            || row.id == "dep"));
    }

    #[test]
    fn missing_speed_check_is_deducted() {
        let mut session = full_session();
        session.speed_check = None;
        let verdict = evaluate_with(&session, EvaluateOptions { include_long: true });
        assert!(
            verdict
                .rows
                .iter()
                .any(|row| row.id == "speedCheck" && row.status == RowStatus::Unknown)
        );
        assert!(
            verdict
                .score
                .deductions
                .iter()
                .any(|item| item.reason.contains("speed check not run"))
        );
        assert_eq!(verdict.first_incomplete, Some(NextAction::SpeedCheck));
    }
}
