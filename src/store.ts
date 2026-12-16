import type { Route } from "./router";
import type { FindMyConfirmation, HardwareReport, InternalsReport, LockReport, ManualTestReport, MemoryTestReport, RadioSnapshot, SerialReport, StressReport } from "./types";
import type { Verdict } from "./verdict";
import type { SessionProjection } from "./projection";

export function emptyVerdict(): Verdict {
  return {
    kind: "incomplete",
    stamp: "NOT A VERDICT",
    headline: "INSPECTION INCOMPLETE",
    eyebrow: "INSPECTION SNAPSHOT",
    summary: "Score pending. Collect hardware and locks to start the Mac health score.",
    score: { score: 100, deductions: [] },
    stopFactors: [],
    rows: [],
    questComplete: 0,
    questTotal: 7,
    firstIncomplete: "locks",
    longStressAllowed: true,
    explanation: "Verdict is computed by macsniff-core.",
    hasHardFail: false,
  };
}

export function emptyProjection(): SessionProjection {
  const preliminary = emptyVerdict();
  return {
    preliminary,
    finalReport: { ...preliminary },
    quests: [],
    stopped: false,
    tip: "Only completed checks can turn green. Unknown is never clean.",
    speech: "I've found this Mac's real specs!",
    primaryAction: "continue-inspection",
    primaryLabel: "Next step",
    pips: ["green", "off", "off", "off", "off"],
  };
}

export type ManualTab = "display" | "keyboard" | "ports";
export type LongDurationPreset = "5" | "15" | "30" | "custom";

export const LONG_DURATION_PRESETS_MS: Record<Exclude<LongDurationPreset, "custom">, number> = {
  "5": 300_000,
  "15": 900_000,
  "30": 1_800_000,
};

export const MIN_LONG_DURATION_MS = 30_000;
export const MAX_LONG_DURATION_MS = 3_600_000;

export interface SellerPromise {
  model: string;
  chip: string;
  memory: string;
  ssd: string;
  cycles: string;
  price: string;
  serial: string;
  listingUrl: string;
}

export interface ActiveJob {
  kind: "ssd" | "memory" | "stress" | "long-stress";
  runId: string;
  phase: string;
  completedBytes: number;
  totalBytes: number;
}

/** One pass on Static specs: general facts, then SSD speed, RAM cells, SSD wear. */
export type SpecsQueueStep = "facts" | "ssd-speed" | "ram-cells" | "ssd-wear";
export type SpecsQueueStatus = "pending" | "running" | "done" | "failed" | "skipped";

export interface SpecsQueueState {
  running: boolean;
  steps: Record<SpecsQueueStep, SpecsQueueStatus>;
}

export function emptySpecsQueue(): SpecsQueueState {
  return {
    running: false,
    steps: {
      facts: "pending",
      "ssd-speed": "pending",
      "ram-cells": "pending",
      "ssd-wear": "pending",
    },
  };
}

export interface AppState {
  route: Route;
  promise: SellerPromise;
  hardware: HardwareReport | null;
  hardwareError: string | null;
  hardwareLoading: boolean;
  serialReport: SerialReport | null;
  caseSerial: string;
  boxSerial: string;
  locks: LockReport | null;
  locksError: string | null;
  locksLoading: boolean;
  findMyConfirmation: FindMyConfirmation;
  internals: InternalsReport | null;
  internalsError: string | null;
  internalsLoading: boolean;
  memoryTest: MemoryTestReport | null;
  speedCheck: StressReport | null;
  liveStressSample: StressReport["samples"][number] | null;
  /** Live chart buffer while stress runs (progress events only keep the latest sample otherwise). */
  liveStressSamples: StressReport["samples"];
  advancedTelemetry: boolean;
  /** Homebrew smartmontools install in progress for SSD wear. */
  smartctlInstalling: boolean;
  /**
   * Static specs job queue (facts → SSD speed → RAM → wear).
   * Null when not on that step / queue cleared.
   */
  specsQueue: SpecsQueueState | null;
  longDurationPreset: LongDurationPreset;
  longDurationMs: number;
  activeJob: ActiveJob | null;
  manual: ManualTestReport | null;
  manualLoading: boolean;
  manualTab: ManualTab;
  fillIndex: number;
  currentKeyCode: string | null;
  heldKeyCodes: string[];
  deviceModal: "camera" | "microphone" | "speakers" | "wifi" | "bluetooth" | null;
  radioSnapshot: RadioSnapshot | null;
  radioLoading: boolean;
  radioError: string | null;
  toast: string | null;
  sessionDirty: boolean;
  /** Cached from macsniff-core (includeLong=false). */
  verdict: Verdict;
  /** Cached from macsniff-core (includeLong=true) for final report / HTML export. */
  finalVerdict: Verdict;
  /** Full UI projection (verdicts + quest rows) from macsniff-core. */
  projection: SessionProjection;
}

export const initialPromise: SellerPromise = {
  model: "",
  chip: "",
  memory: "",
  ssd: "",
  cycles: "Not specified",
  price: "",
  serial: "",
  listingUrl: "",
};

export const state: AppState = {
  route: "serial",
  promise: { ...initialPromise },
  hardware: null,
  hardwareError: null,
  hardwareLoading: false,
  serialReport: null,
  caseSerial: "",
  boxSerial: "",
  locks: null,
  locksError: null,
  locksLoading: false,
  findMyConfirmation: "unknown",
  internals: null,
  internalsError: null,
  internalsLoading: false,
  memoryTest: null,
  speedCheck: null,
  liveStressSample: null,
  liveStressSamples: [],
  advancedTelemetry: true,
  smartctlInstalling: false,
  specsQueue: null,
  longDurationPreset: "5",
  longDurationMs: 60_000,
  activeJob: null,
  manual: null,
  manualLoading: false,
  manualTab: "display",
  fillIndex: 0,
  currentKeyCode: null,
  heldKeyCodes: [],
  deviceModal: null,
  radioSnapshot: null,
  radioLoading: false,
  radioError: null,
  toast: null,
  sessionDirty: false,
  verdict: emptyVerdict(),
  finalVerdict: emptyVerdict(),
  projection: emptyProjection(),
};

export function updatePromise(values: Partial<SellerPromise>): void {
  Object.assign(state.promise, values);
  state.hardware = null;
  state.hardwareError = null;
  state.serialReport = null;
  state.locks = null;
  state.locksError = null;
  state.internals = null;
  state.internalsError = null;
  state.memoryTest = null;
  state.speedCheck = null;
  state.liveStressSample = null;
  state.liveStressSamples = [];
  state.manual = null;
  state.manualLoading = false;
  state.currentKeyCode = null;
  state.heldKeyCodes = [];
  state.deviceModal = null;
  state.radioSnapshot = null;
  state.radioLoading = false;
  state.radioError = null;
  state.sessionDirty = true;
}

export function hasStopFactors(current: AppState = state): boolean {
  return (current.locks?.stopFactors.length ?? 0) > 0;
}

export function markSessionDirty(): void {
  state.sessionDirty = true;
}

export function markSessionSaved(): void {
  state.sessionDirty = false;
}

export function hasInspectionData(current: AppState = state): boolean {
  return Boolean(
    current.hardware
      || current.locks
      || current.internals
      || current.memoryTest
      || current.speedCheck
      || current.manual
      || current.caseSerial.trim()
      || current.boxSerial.trim()
      || current.findMyConfirmation !== "unknown"
      || current.serialReport,
  );
}

export function resetInspection(): void {
  state.route = "serial";
  state.promise = { ...initialPromise };
  state.hardware = null;
  state.hardwareError = null;
  state.hardwareLoading = false;
  state.serialReport = null;
  state.caseSerial = "";
  state.boxSerial = "";
  state.locks = null;
  state.locksError = null;
  state.locksLoading = false;
  state.findMyConfirmation = "unknown";
  state.internals = null;
  state.internalsError = null;
  state.internalsLoading = false;
  state.memoryTest = null;
  state.speedCheck = null;
  state.liveStressSample = null;
  state.liveStressSamples = [];
  state.smartctlInstalling = false;
  state.specsQueue = null;
  state.activeJob = null;
  state.manual = null;
  state.manualLoading = false;
  state.manualTab = "display";
  state.fillIndex = 0;
  state.currentKeyCode = null;
  state.heldKeyCodes = [];
  state.deviceModal = null;
  state.sessionDirty = false;
  state.verdict = emptyVerdict();
  state.finalVerdict = emptyVerdict();
  state.projection = emptyProjection();
}
