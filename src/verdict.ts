import {
  displayOverall,
  ensureManual,
  keyboardOverall,
  portsOverall,
  statusLabel,
  trackpadOverall,
  aggregateStatus,
} from "./manual-state";
import type { AppState } from "./store";
import { hasStopFactors } from "./store";
import type { ManualStatus, ManualTestReport } from "./types";
import type { Route } from "./router";

export type RowStatus = "pass" | "warn" | "fail" | "unknown" | "skipped";
export type VerdictKind = "walkAway" | "incomplete" | "caution" | "looksGood";
/** Matches macsniff_core::verdict::NextAction (serde camelCase). */
export type NextAction =
  | "locks"
  | "staticSpecs"
  | "speedCheck"
  | "controls"
  | "summary"
  | "report"
  | "walkAway";

export interface ScoreDeduction {
  points: number;
  reason: string;
}

export interface ScoreBreakdown {
  score: number;
  deductions: ScoreDeduction[];
}

export interface ReportRow {
  id: string;
  check: string;
  promised: string;
  found: string;
  status: RowStatus;
  statusLabel: string;
}

export interface Verdict {
  kind: VerdictKind;
  stamp: string;
  headline: string;
  eyebrow: string;
  summary: string;
  score: ScoreBreakdown;
  stopFactors: string[];
  rows: ReportRow[];
  questComplete: number;
  questTotal: number;
  firstIncomplete: NextAction | null;
  longStressAllowed: boolean;
  explanation: string;
  hasHardFail: boolean;
}

/**
 * Local mirror of macsniff-core::verdict — browser/dev fallback and unit tests only.
 * In the desktop app the UI must use `refreshVerdicts()` → Tauri `evaluate_verdicts`.
 */
const BASE = 100;

const fieldLabels: Record<string, string> = {
  model: "Model",
  chip: "Chip",
  cpuCores: "CPU cores",
  gpuCores: "GPU cores",
  memory: "Memory",
  ssd: "SSD",
};

function statusLabelFor(status: RowStatus): string {
  switch (status) {
    case "pass":
      return "OK";
    case "warn":
      return "CHECK";
    case "fail":
      return "BAD";
    case "skipped":
      return "SKIPPED";
    default:
      return "UNKNOWN";
  }
}

function row(
  id: string,
  check: string,
  promised: string,
  found: string,
  status: RowStatus,
  statusLabel = statusLabelFor(status),
): ReportRow {
  return { id, check, promised, found, status, statusLabel };
}

function deduct(list: ScoreDeduction[], points: number, reason: string): void {
  if (points > 0) list.push({ points, reason });
}

function applyDeductions(deductions: ScoreDeduction[]): number {
  const total = deductions.reduce((sum, item) => sum + item.points, 0);
  return Math.max(0, BASE - total);
}

function manualTone(status: ManualStatus): RowStatus {
  switch (status) {
    case "pass":
      return "pass";
    case "fail":
      return "fail";
    case "warn":
    case "inProgress":
      return "warn";
    default:
      return "unknown";
  }
}

function locksReady(state: AppState): boolean {
  const locks = state.locks;
  if (!locks) return false;
  return locks.findMy.state !== "unknown" && locks.activationLock.state !== "unknown";
}

function internalsReady(state: AppState): boolean {
  return Boolean(
    state.internals?.battery
      && state.internals.storage.speed?.completed
      && state.memoryTest?.completed,
  );
}

function manualReady(state: AppState): boolean {
  if (!state.manual) return false;
  const manual = ensureManual(state.manual);
  return (
    displayOverall(manual.display) === "pass"
    && aggregateStatus([keyboardOverall(manual.keyboard), trackpadOverall(manual.trackpad)]) === "pass"
    && portsOverall(manual) === "pass"
  );
}

export function nextActionRoute(action: NextAction | null): Route {
  switch (action) {
    case "locks":
      return "locks";
    case "staticSpecs":
      return "static-specs";
    case "speedCheck":
      return "speed";
    case "controls":
      return "controls";
    case "summary":
      return "summary";
    case "report":
      return "report";
    case "walkAway":
      return "summary";
    default:
      return "serial";
  }
}

/** @deprecated Desktop UI uses Rust via refreshVerdicts(); kept for browser fallback + vitest. */
export function evaluateVerdict(state: AppState, includeLong = false): Verdict {
  const stopped = hasStopFactors(state);
  const stopFactors = state.locks?.stopFactors ?? [];
  const deductions: ScoreDeduction[] = [];
  const rows: ReportRow[] = [];
  let hardFail = false;

  pushHardware(state, rows, deductions, (value) => {
    hardFail = hardFail || value;
  });
  pushSerial(state, rows, deductions, (value) => {
    hardFail = hardFail || value;
  });
  pushLocks(state, stopped, rows, deductions, (value) => {
    hardFail = hardFail || value;
  });
  pushBattery(state, rows, deductions, (value) => {
    hardFail = hardFail || value;
  });
  pushStorage(state, rows, deductions);
  pushMemory(state, rows, deductions, (value) => {
    hardFail = hardFail || value;
  });
  pushSpeedCheck(state, stopped, rows, deductions);
  pushManual(state, stopped, rows, deductions, (value) => {
    hardFail = hardFail || value;
  });
  void includeLong;

  const score = applyDeductions(deductions);
  const kind = decideKind(state, stopped, hardFail, score);
  const firstIncomplete = firstIncompleteAction(state, stopped);
  const quest = questProgress(state, stopped);
  const presentation = present(kind, stopFactors, score, deductions, hardFail);

  return {
    kind,
    ...presentation,
    score: { score, deductions },
    stopFactors,
    rows,
    questComplete: quest[0],
    questTotal: quest[1],
    firstIncomplete,
    longStressAllowed: !stopped,
    hasHardFail: hardFail,
  };
}

function decideKind(state: AppState, stopped: boolean, hardFail: boolean, score: number): VerdictKind {
  if (stopped) return "walkAway";
  if (!state.hardware || !state.locks) return "incomplete";
  if (state.locks.findMy.state === "unknown") return "incomplete";
  if (hardFail || score < 75) return "caution";
  return "looksGood";
}

function present(
  kind: VerdictKind,
  stopFactors: string[],
  score: number,
  deductions: ScoreDeduction[],
  hardFail: boolean,
): Pick<Verdict, "stamp" | "headline" | "eyebrow" | "summary" | "explanation"> {
  const explanation = deductions.length === 0
    ? `Score ${score}% with no deductions yet. Unknown and not-tested items still reduce the score when present.`
    : `Score ${score}% after deductions: ${deductions.map((item) => `−${item.points}% ${item.reason}`).join("; ")}.`;

  switch (kind) {
    case "walkAway":
      return {
        stamp: "WALK AWAY",
        headline: "WALK AWAY",
        eyebrow: "CONFIRMED STOP-FACTORS",
        summary: `Found: ${stopFactors.join(" · ")}. Speed check is blocked on purpose. Do not buy until the lock or enrollment is cleared.`,
        explanation,
      };
    case "looksGood":
      return {
        stamp: "BUY?",
        headline: "LOOKS GOOD!",
        eyebrow: "PRELIMINARY VERDICT",
        summary: `No stop-factors. Score ${score}%. Finish remaining checks or run Speed check before you treat this as final.`,
        explanation,
      };
    case "caution":
      return {
        stamp: "CAUTION",
        headline: hardFail ? "PROCEED WITH CARE" : "MIXED RESULTS",
        eyebrow: "PRELIMINARY VERDICT",
        summary: `No stop-factors, but the score is ${score}% with warnings or mismatches. Review every CHECK/BAD row before buying.`,
        explanation,
      };
    default:
      return {
        stamp: "NOT A VERDICT",
        headline: "INSPECTION INCOMPLETE",
        eyebrow: "INSPECTION SNAPSHOT",
        summary: `Score ${score}% so far. Pending checks remain unknown and are not treated as pass. Continue the inspection before buying.`,
        explanation,
      };
  }
}

function pushHardware(
  state: AppState,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
  setHard: (value: boolean) => void,
): void {
  const hardware = state.hardware;
  if (!hardware) {
    rows.push(row("hardware", "Hardware", "listed specs", "Not checked", "unknown"));
    deduct(deductions, 8, "hardware not collected");
    return;
  }
  for (const item of hardware.comparisons) {
    let status: RowStatus = "unknown";
    if (item.status === "match") status = "pass";
    else if (item.status === "mismatch") {
      status = "fail";
      setHard(true);
      deduct(deductions, 12, "hardware field mismatch");
    } else if (item.promised) {
      deduct(deductions, 3, "hardware field unknown");
    }
    rows.push(row(
      item.field,
      fieldLabels[item.field] ?? item.field,
      item.promised ?? "—",
      item.actual ?? "Unavailable",
      status,
    ));
  }
}

function pushSerial(
  state: AppState,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
  setHard: (value: boolean) => void,
): void {
  const serial = state.serialReport;
  const promised = serial?.promised || state.promise.serial || state.caseSerial || state.boxSerial || "—";
  const found = serial?.system ?? state.hardware?.facts.systemSerial ?? "Unavailable";
  const status = serial?.status ?? "unknown";
  if (status === "match") {
    rows.push(row("serial", "Serial", promised || "—", found, "pass"));
  } else if (status === "mismatch") {
    setHard(true);
    deduct(deductions, 15, "serial mismatch");
    rows.push(row("serial", "Serial", promised || "—", found, "fail"));
  } else {
    if (state.promise.serial || state.caseSerial || state.boxSerial) {
      deduct(deductions, 3, "serial not fully compared");
    }
    rows.push(row("serial", "Serial", promised || "—", found, "unknown"));
  }
}

function pushLocks(
  state: AppState,
  stopped: boolean,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
  setHard: (value: boolean) => void,
): void {
  const locks = state.locks;
  if (!locks) {
    rows.push(row("locks", "Locks", "Off / not enrolled", "Not checked", "unknown"));
    deduct(deductions, 10, "locks not checked");
    return;
  }
  const entries = [
    ["activationLock", "Activation Lock", "Off", locks.activationLock],
    ["findMy", "Find My", "Signed out", locks.findMy],
    ["mdm", "MDM", "Not enrolled", locks.mdm],
    ["dep", "DEP", "Not enrolled", locks.dep],
  ] as const;
  for (const [id, label, promised, check] of entries) {
    let status: RowStatus = "unknown";
    let labelText = statusLabelFor(status);
    if (check.state === "clean") {
      status = "pass";
      labelText = "OK";
    } else if (check.state === "stop") {
      status = "fail";
      labelText = "STOP";
      setHard(true);
    } else {
      if (!stopped) deduct(deductions, 4, `${label} unknown`);
      labelText = "UNKNOWN";
    }
    rows.push(row(id, label, promised, check.value, status, labelText));
  }
}

function pushBattery(
  state: AppState,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
  setHard: (value: boolean) => void,
): void {
  const battery = state.internals?.battery;
  if (!battery) {
    rows.push(row("battery", "Battery", "cycles & health", "Not checked", "unknown"));
    deduct(deductions, 5, "battery not checked");
    return;
  }
  const promised = battery.promisedCyclesMax
    ? `< ${battery.promisedCyclesMax} cycles`
    : "cycles & health";
  const found = `${battery.cycles ?? "?"} cycles · ${battery.rawHealthPercent ?? "?"}% raw · ${battery.condition ?? "unknown"}`;
  let status: RowStatus = "unknown";
  if (battery.cycleStatus === "withinPromise") status = "pass";
  else if (battery.cycleStatus === "abovePromise") {
    status = "warn";
    deduct(deductions, 3, `${battery.cycles ?? "?"} cycles (vs. expected ${promised})`);
  }
  if (battery.serviceRequired) {
    setHard(true);
    deduct(deductions, 10, "battery service required");
  }
  const condition = battery.condition?.toLowerCase() ?? "";
  if (condition.includes("poor") || condition.includes("service") || condition.includes("replace")) {
    setHard(true);
    deduct(deductions, 8, `battery condition ${battery.condition}`);
  }
  rows.push(row("battery", "Battery", promised, found, status));
}

function pushStorage(state: AppState, rows: ReportRow[], deductions: ScoreDeduction[]): void {
  const storage = state.internals?.storage;
  if (!storage) {
    rows.push(row("ssd", "SSD speed", "max 64 MiB", "Not checked", "unknown"));
    deduct(deductions, 3, "SSD not checked");
    return;
  }
  if (storage.wearPercentage === null || storage.wearPercentage === undefined) {
    deduct(deductions, 5, "unknown SSD wear");
  }
  const speed = storage.speed;
  if (speed?.completed) {
    rows.push(row("ssd", "SSD speed", "max 64 MiB", `${speed.readMbps} / ${speed.writeMbps} MB/s R/W`, "pass"));
  } else if (speed) {
    deduct(deductions, 3, "SSD speed incomplete");
    rows.push(row("ssd", "SSD speed", "max 64 MiB", `incomplete · ${speed.readMbps} / ${speed.writeMbps} MB/s`, "warn"));
  } else {
    deduct(deductions, 3, "SSD speed not run");
    rows.push(row("ssd", "SSD speed", "max 64 MiB", "Not run", "unknown"));
  }
}

function pushMemory(
  state: AppState,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
  setHard: (value: boolean) => void,
): void {
  const memoryTest = state.memoryTest;
  if (!memoryTest) {
    rows.push(row("ram", "RAM cells", "12 patterns", "Not run", "unknown"));
    deduct(deductions, 5, "RAM cell test not run");
    return;
  }
  const found = `${memoryTest.errors} errors · ${memoryTest.durationMs} ms`;
  if (!memoryTest.completed) {
    deduct(deductions, 5, "RAM cell test incomplete");
    rows.push(row("ram", "RAM cells", "12 patterns", found, "warn"));
  } else if (memoryTest.errors > 0) {
    setHard(true);
    deduct(deductions, 20, `${memoryTest.errors} RAM cell errors`);
    rows.push(row("ram", "RAM cells", "12 patterns", found, "fail"));
  } else {
    rows.push(row("ram", "RAM cells", "12 patterns", found, "pass"));
  }
}

function pushSpeedCheck(
  state: AppState,
  stopped: boolean,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
): void {
  if (stopped) {
    rows.push(row("speedCheck", "Speed check", "—", "Skipped — stop-factor", "skipped"));
    return;
  }
  const speed = state.speedCheck;
  if (!speed) {
    rows.push(row("speedCheck", "Speed check", "—", "Not run", "unknown"));
    deduct(deductions, 5, "speed check not run");
    return;
  }
  const promised = `${Math.round(speed.requestedDurationMs / 1000)} s`;
  const found = `${speed.elapsedMs} ms · ${speed.telemetryMode} · CPU ${speed.cpuDegradationPercent?.toFixed(1) ?? "?"}%`;
  if (!speed.completed) {
    deduct(deductions, 5, "speed check incomplete");
    rows.push(row("speedCheck", "Speed check", promised, found, "warn"));
  } else if ((speed.cpuDegradationPercent ?? 0) > 25) {
    deduct(deductions, 5, "speed check CPU throughput drop > 25%");
    rows.push(row("speedCheck", "Speed check", promised, found, "warn"));
  } else {
    rows.push(row("speedCheck", "Speed check", promised, found, "pass"));
  }
}

function pushManual(
  state: AppState,
  stopped: boolean,
  rows: ReportRow[],
  deductions: ScoreDeduction[],
  setHard: (value: boolean) => void,
): void {
  const manual: ManualTestReport | null = state.manual ? ensureManual(state.manual) : null;
  const categories: Array<[string, string, string, ManualStatus]> = manual
    ? [
      ["display", "Display", "panel OK", displayOverall(manual.display)],
      ["keyboard", "Keyboard", "keys + trackpad", aggregateStatus([keyboardOverall(manual.keyboard), trackpadOverall(manual.trackpad)])],
      ["ports", "Ports", "known-good device", portsOverall(manual)],
    ]
    : [
      ["display", "Display", "panel OK", "notTested"],
      ["keyboard", "Keyboard", "keys + trackpad", "notTested"],
      ["ports", "Ports", "known-good device", "notTested"],
    ];

  for (const [id, label, promised, status] of categories) {
    if (stopped && (status === "notTested" || status === "inProgress")) {
      rows.push(row(id, label, promised, "Skipped — stop-factor", "skipped"));
      continue;
    }
    let found = "Not tested";
    if (manual && id === "display") {
      found = `${manual.display.fillsViewed.length}/5 fills · ${statusLabel(status)}`;
    } else if (manual && id === "keyboard") {
      found = `${manual.keyboard.pressedCodes.length}/${manual.keyboard.expectedCodes.length} keys · ${statusLabel(status)}`;
    } else if (manual && id === "ports") {
      found = `${manual.ports.filter((port) => port.status !== "notTested").length}/${manual.ports.length} marked · ${statusLabel(status)}`;
    }
    if (status === "fail") {
      setHard(true);
      deduct(deductions, 10, `${label} fail`);
    } else if (status === "warn") deduct(deductions, 5, `${label} warning`);
    else if (status === "inProgress") deduct(deductions, 5, `${label} incomplete`);
    else if (status === "notTested") deduct(deductions, 5, `${label} not tested`);
    rows.push(row(id, label, promised, found, manualTone(status)));
  }
}

function questProgress(state: AppState, stopped: boolean): [number, number] {
  const hardwareDone = Boolean(state.hardware?.comparisons.some((item) => item.status === "match"));
  const locksDone = Boolean(
    state.locks
      && !hasStopFactors(state)
      && [state.locks.activationLock, state.locks.findMy, state.locks.mdm, state.locks.dep]
        .every((check) => check.state === "clean"),
  );
  const internalsDone = internalsReady(state);
  const speedDone = !stopped && Boolean(state.speedCheck?.completed);
  const displayDone = state.manual ? displayOverall(state.manual.display) === "pass" : false;
  const keyboardDone = state.manual
    ? aggregateStatus([keyboardOverall(state.manual.keyboard), trackpadOverall(state.manual.trackpad)]) === "pass"
    : false;
  const portsDone = state.manual ? portsOverall(state.manual) === "pass" : false;
  const complete = [hardwareDone, locksDone, internalsDone, speedDone, displayDone, keyboardDone, portsDone]
    .filter(Boolean).length;
  return [complete, 7];
}

function firstIncompleteAction(state: AppState, stopped: boolean): NextAction | null {
  if (stopped) return "walkAway";
  if (!locksReady(state)) return "locks";
  if (!internalsReady(state)) return "staticSpecs";
  if (!state.speedCheck?.completed) return "speedCheck";
  if (!manualReady(state)) return "controls";
  return "report";
}

export function rowTone(status: RowStatus): "done" | "active" | "todo" | "warn" | "fail" {
  switch (status) {
    case "pass":
      return "done";
    case "fail":
      return "fail";
    case "warn":
    case "skipped":
      return "warn";
    default:
      return "warn";
  }
}

export function stampTone(kind: VerdictKind): "success" | "warn" | "danger" {
  switch (kind) {
    case "walkAway":
      return "danger";
    case "looksGood":
      return "success";
    default:
      return "warn";
  }
}

export function heroTone(kind: VerdictKind): "success" | "warn" | "danger" {
  switch (kind) {
    case "walkAway":
      return "danger";
    case "looksGood":
      return "success";
    default:
      return "warn";
  }
}
