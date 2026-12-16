import type { AppState, SellerPromise } from "./store";
import type {
  FindMyConfirmation,
  HardwareReport,
  InspectionSessionDto,
  InternalsReport,
  LockReport,
  ManualTestReport,
  MemoryTestReport,
  SellerPromiseDto,
  StressReport,
} from "./types";
import type { Route } from "./router";

export type SessionMutation =
  | { type: "reset" }
  | { type: "setPromise"; promise: SellerPromiseDto }
  | { type: "setFindMy"; findMy: FindMyConfirmation }
  | { type: "setCaseSerial"; value: string | null }
  | { type: "setBoxSerial"; value: string | null }
  | { type: "setHardware"; hardware: HardwareReport | null }
  | { type: "setLocks"; locks: LockReport | null }
  | { type: "setInternals"; internals: InternalsReport | null }
  | { type: "setMemoryTest"; memoryTest: MemoryTestReport | null }
  | { type: "setSpeedCheck"; speedCheck: StressReport | null }
  | { type: "setManual"; manual: ManualTestReport | null }
  | { type: "setScreen"; screen: string };

function optional(value: string): string | null {
  const trimmed = value.trim();
  return trimmed ? trimmed : null;
}

function number(value: string): number | null {
  const parsed = Number.parseInt(value.replace(/[^0-9]/g, ""), 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

function storageGb(value: string): number | null {
  const parsed = number(value);
  return value.toLowerCase().includes("tb") && parsed !== null ? parsed * 1024 : parsed;
}

export function toPromiseDto(promise: SellerPromise): SellerPromiseDto {
  return {
    model: optional(promise.model),
    chip: optional(promise.chip),
    memoryGb: number(promise.memory),
    ssdGb: storageGb(promise.ssd),
    batteryCyclesMax: promise.cycles === "Not specified" ? null : number(promise.cycles),
    price: optional(promise.price),
    serial: optional(promise.serial),
    listingUrl: optional(promise.listingUrl),
  };
}

/** camelCase Screen enum ↔ router Route */
const screens: Record<string, Route> = {
  serial: "serial",
  locks: "locks",
  staticSpecs: "static-specs",
  speedCheck: "speed",
  speedResults: "speed-results",
  display: "display",
  displayFill: "display-fill",
  controls: "controls",
  keyboard: "keyboard",
  trackpad: "trackpad",
  ports: "ports",
  cameraMic: "camera-mic",
  summary: "summary",
  report: "report",
  // schema 1 leftovers (applySession after core migration should not need these)
  promise: "serial",
  inspection: "serial",
  passport: "locks",
  internals: "static-specs",
  quickStress: "speed",
  manualTests: "controls",
  preliminaryReport: "summary",
  walkAway: "summary",
  longStress: "speed",
  finalReport: "report",
};

const routeToScreenId: Record<Route, string> = {
  serial: "serial",
  locks: "locks",
  "static-specs": "staticSpecs",
  speed: "speedCheck",
  "speed-results": "speedResults",
  display: "display",
  "display-fill": "displayFill",
  controls: "controls",
  keyboard: "keyboard",
  trackpad: "trackpad",
  ports: "ports",
  "camera-mic": "cameraMic",
  summary: "summary",
  report: "report",
};

function routeToScreen(route: Route): string {
  return routeToScreenId[route];
}

export function toSessionDto(state: AppState): InspectionSessionDto {
  return {
    schemaVersion: 2,
    promise: toPromiseDto(state.promise),
    currentScreen: routeToScreen(state.route),
    hardware: state.hardware,
    caseSerial: optional(state.caseSerial),
    boxSerial: optional(state.boxSerial),
    locks: state.locks,
    findMyConfirmation: state.findMyConfirmation,
    internals: state.internals,
    memoryTest: state.memoryTest,
    speedCheck: state.speedCheck,
    manual: state.manual,
  };
}

function applyPromise(state: AppState, session: InspectionSessionDto): void {
  state.promise = {
    model: session.promise.model ?? "",
    chip: session.promise.chip ?? "",
    memory: session.promise.memoryGb ? `${session.promise.memoryGb} GB` : "",
    ssd: session.promise.ssdGb
      ? session.promise.ssdGb >= 1024
        ? `${session.promise.ssdGb / 1024} TB`
        : `${session.promise.ssdGb} GB`
      : "",
    cycles: session.promise.batteryCyclesMax ? `< ${session.promise.batteryCyclesMax}` : "Not specified",
    price: session.promise.price ?? "",
    serial: session.promise.serial ?? "",
    listingUrl: session.promise.listingUrl ?? "",
  };
}

function assertSupportedSchema(version: number): void {
  if (version !== 1 && version !== 2) {
    throw new Error(`Unsupported session schema: ${version}`);
  }
}

export function applySessionDto(state: AppState, session: InspectionSessionDto): void {
  assertSupportedSchema(session.schemaVersion);
  applyPromise(state, session);
  state.hardware = session.hardware ?? null;
  state.hardwareError = null;
  state.caseSerial = session.caseSerial ?? "";
  state.boxSerial = session.boxSerial ?? "";
  state.locks = session.locks ?? null;
  state.locksError = null;
  state.findMyConfirmation = session.findMyConfirmation ?? "unknown";
  state.internals = session.internals ?? null;
  state.internalsError = null;
  state.memoryTest = session.memoryTest ?? null;
  state.speedCheck = session.speedCheck ?? session.longStress ?? session.quickStress ?? null;
  state.manual = session.manual ?? null;
  state.manualLoading = false;
  state.liveStressSample = null;
  state.liveStressSamples = [];
  state.activeJob = null;
  state.currentKeyCode = null;
  state.heldKeyCodes = [];
  state.deviceModal = null;
  state.route = screens[session.currentScreen] ?? "serial";
  state.sessionDirty = false;
}

/** Merge persisted session fields without wiping ephemeral UI (keys, jobs, modals). */
export function applySessionDomain(
  state: AppState,
  session: InspectionSessionDto,
  options: { syncRoute?: boolean; markDirty?: boolean } = {},
): void {
  assertSupportedSchema(session.schemaVersion);
  applyPromise(state, session);
  state.hardware = session.hardware ?? null;
  state.caseSerial = session.caseSerial ?? "";
  state.boxSerial = session.boxSerial ?? "";
  state.locks = session.locks ?? null;
  state.findMyConfirmation = session.findMyConfirmation ?? "unknown";
  state.internals = session.internals ?? null;
  state.memoryTest = session.memoryTest ?? null;
  state.speedCheck = session.speedCheck ?? session.longStress ?? session.quickStress ?? null;
  state.manual = session.manual ?? null;
  if (options.syncRoute) {
    state.route = screens[session.currentScreen] ?? state.route;
  }
  if (options.markDirty) state.sessionDirty = true;
}
