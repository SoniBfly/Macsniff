import { Channel, invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { ActiveJob, AppState } from "./store";
import {
  applySessionDomain,
  applySessionDto,
  toPromiseDto,
  toSessionDto,
  type SessionMutation,
} from "./session";
import type { HardwareReport, InspectionSessionDto, InternalsReport, JobProgress, LockReport, ManualTestReport, MemoryTestReport, RadioSnapshot, SerialReport, SpeedReport, StressReport } from "./types";
import { defaultManualReport } from "./manual-state";
import { projectLocal, type SessionProjection, type UiHints } from "./projection";

export function isDesktop(): boolean {
  return Boolean((window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__);
}

function currentHints(state: AppState): UiHints {
  return {
    hardwareLoading: state.hardwareLoading,
    locksLoading: state.locksLoading,
    internalsLoading: state.internalsLoading,
    stressRunning: state.activeJob?.kind === "stress",
  };
}

/** Pull UI projection (verdicts + quests) from Rust, or local fallback in browser. */
export async function refreshVerdicts(state: AppState): Promise<void> {
  if (isDesktop()) {
    const projection = await invoke<SessionProjection>("evaluate_projection", {
      session: toSessionDto(state),
      hints: currentHints(state),
    });
    state.projection = projection;
    state.verdict = projection.preliminary;
    state.finalVerdict = projection.finalReport;
    return;
  }
  const projection = projectLocal(state, currentHints(state));
  state.projection = projection;
  state.verdict = projection.preliminary;
  state.finalVerdict = projection.finalReport;
}



interface SessionBundle {
  session: InspectionSessionDto;
  projection: SessionProjection;
}

function applyBundle(state: AppState, bundle: SessionBundle, markDirty: boolean): void {
  // Route stays with the frontend router; syncing currentScreen here yanked users
  // mid-benchmark and aborted the Static specs RAM pass after SSD.
  applySessionDomain(state, bundle.session, { syncRoute: false, markDirty });
  state.projection = bundle.projection;
  state.verdict = bundle.projection.preliminary;
  state.finalVerdict = bundle.projection.finalReport;
  if (bundle.session.hardware == null) state.hardwareError = null;
  if (bundle.session.locks == null) state.locksError = null;
  if (bundle.session.internals == null) state.internalsError = null;
}

/** Apply a typed session mutation in Rust (desktop) or locally (browser). */
export async function applyMutation(state: AppState, mutation: SessionMutation): Promise<void> {
  const markDirty = mutation.type !== "reset";
  if (isDesktop()) {
    const bundle = await invoke<SessionBundle>("apply_session_mutation", {
      session: toSessionDto(state),
      mutation,
      hints: currentHints(state),
    });
    applyBundle(state, bundle, markDirty);
    if (mutation.type === "reset") {
      state.sessionDirty = false;
      state.hardwareError = null;
      state.locksError = null;
      state.internalsError = null;
      state.liveStressSample = null;
      state.liveStressSamples = [];
      state.activeJob = null;
      state.manualLoading = false;
      state.manualTab = "display";
      state.fillIndex = 0;
      state.currentKeyCode = null;
      state.heldKeyCodes = [];
      state.deviceModal = null;
    }
    return;
  }

  // Browser fallback: mirror core invalidation rules in TS.
  applyMutationLocal(state, mutation);
  const projection = projectLocal(state, currentHints(state));
  state.projection = projection;
  state.verdict = projection.preliminary;
  state.finalVerdict = projection.finalReport;
  if (markDirty) state.sessionDirty = true;
  if (mutation.type === "reset") state.sessionDirty = false;
}

function applyMutationLocal(state: AppState, mutation: SessionMutation): void {
  switch (mutation.type) {
    case "reset":
      // caller uses resetInspection for ephemeral wipe; domain cleared here
      state.hardware = null;
      state.locks = null;
      state.internals = null;
      state.memoryTest = null;
      state.speedCheck = null;
      state.manual = null;
      state.caseSerial = "";
      state.boxSerial = "";
      state.findMyConfirmation = "unknown";
      state.serialReport = null;
      break;
    case "setPromise":
      // promise UI strings are already applied by caller via updatePromise fields
      state.hardware = null;
      state.hardwareError = null;
      state.serialReport = null;
      state.locks = null;
      state.locksError = null;
      state.internals = null;
      state.internalsError = null;
      state.memoryTest = null;
      state.speedCheck = null;
      state.manual = null;
      break;
    case "setFindMy":
      state.findMyConfirmation = mutation.findMy;
      state.locks = null;
      state.locksError = null;
      break;
    case "setCaseSerial":
      state.caseSerial = mutation.value ?? "";
      break;
    case "setBoxSerial":
      state.boxSerial = mutation.value ?? "";
      break;
    case "setHardware":
      state.hardware = mutation.hardware;
      break;
    case "setLocks":
      state.locks = mutation.locks;
      break;
    case "setInternals":
      state.internals = mutation.internals;
      break;
    case "setMemoryTest":
      state.memoryTest = mutation.memoryTest;
      break;
    case "setSpeedCheck":
      state.speedCheck = mutation.speedCheck;
      break;
    case "setManual":
      state.manual = mutation.manual;
      break;
    case "setScreen":
      break;
  }
}

export async function collectHardware(state: AppState): Promise<HardwareReport> {
  if (!isDesktop()) throw new Error("Hardware collection is available only in the Macsniff app.");
  return invoke<HardwareReport>("collect_hardware", { promise: toPromiseDto(state.promise) });
}

export async function collectInternals(state: AppState): Promise<InternalsReport> {
  if (!state.hardware) throw new Error("Hardware facts are required before internals checks.");
  if (!isDesktop()) throw new Error("Internals collection is available only in the Macsniff app.");
  return invoke<InternalsReport>("collect_internals", { hardwareFacts: state.hardware.facts, promise: toPromiseDto(state.promise) });
}

export async function startBenchmark(
  job: ActiveJob,
  onProgress: (progress: JobProgress) => void,
): Promise<SpeedReport | MemoryTestReport> {
  if (!isDesktop()) throw new Error("Benchmarks are available only in the Macsniff app.");
  const channel = new Channel<JobProgress>();
  channel.onmessage = onProgress;
  const command = job.kind === "ssd" ? "start_ssd_test" : "start_memory_test";
  return invoke<SpeedReport | MemoryTestReport>(command, { runId: job.runId, onEvent: channel });
}

export async function startStressBenchmark(
  runId: string,
  durationMs: number,
  advanced: boolean,
  onProgress: (progress: JobProgress) => void,
): Promise<StressReport> {
  if (!isDesktop()) throw new Error("Stress tests are available only in the Macsniff app.");
  const channel = new Channel<JobProgress>();
  channel.onmessage = onProgress;
  return invoke<StressReport>("start_stress_test", { runId, durationMs, advanced, onEvent: channel });
}

export async function enableAdvancedTelemetry(): Promise<void> {
  if (!isDesktop()) throw new Error("Advanced telemetry needs the Macsniff app.");
  await invoke("enable_advanced_telemetry");
}

export async function disableAdvancedTelemetry(): Promise<void> {
  if (!isDesktop()) return;
  await invoke("disable_advanced_telemetry");
}

/** Install Homebrew smartmontools so SSD Percentage Used can be read. */
export async function installSmartmontools(): Promise<string> {
  if (!isDesktop()) throw new Error("smartctl install needs the Macsniff app.");
  return invoke<string>("install_smartmontools");
}

export async function cancelBenchmark(runId: string): Promise<boolean> {
  if (!isDesktop()) return false;
  return invoke<boolean>("cancel_job", { runId });
}

export async function collectLocks(state: AppState): Promise<LockReport> {
  if (!state.hardware) throw new Error("Hardware facts are required before lock checks.");
  if (isDesktop()) return invoke<LockReport>("collect_locks", { hardwareFacts: state.hardware.facts, findMy: state.findMyConfirmation });
  const findMy = state.findMyConfirmation === "signedIn"
    ? { state: "stop" as const, value: "Still signed in — STOP", detail: "User confirmed Find My is active.", source: "manual user checklist" }
    : state.findMyConfirmation === "signedOut"
      ? { state: "clean" as const, value: "Signed out (confirmed)", detail: "User confirmed the seller signed out.", source: "manual user checklist" }
      : { state: "unknown" as const, value: "Not confirmed", detail: "Manual confirmation required.", source: "manual user checklist" };
  const unknown = { state: "unknown" as const, value: "Unknown", detail: "Available only in the Macsniff app.", source: "browser fallback" };
  return {
    activationLock: unknown,
    findMy,
    mdm: unknown,
    dep: unknown,
    configurationProfiles: null,
    stopFactors: findMy.state === "stop" ? ["findMy"] : [],
    sources: ["browser fallback"],
    limitations: ["Activation Lock and MDM require the desktop app."],
  };
}

export async function openFindMySettings(): Promise<void> {
  if (isDesktop()) return invoke<void>("open_find_my_settings");
  throw new Error("Apple Account settings are available only in the Macsniff app.");
}

export async function compareSerials(state: AppState): Promise<SerialReport> {
  const args = {
    system: state.hardware?.facts.systemSerial ?? null,
    caseSerial: state.caseSerial || null,
    boxSerial: state.boxSerial || null,
    promised: state.promise.serial || null,
  };
  if (isDesktop()) return invoke<SerialReport>("compare_serials", args);
  const system = args.system?.trim().toUpperCase() || null;
  const provided = [args.caseSerial, args.boxSerial, args.promised].filter((value): value is string => Boolean(value)).map((value) => value.trim().toUpperCase());
  return {
    system,
    case: args.caseSerial?.trim().toUpperCase() || null,
    boxSticker: args.boxSerial?.trim().toUpperCase() || null,
    promised: args.promised?.trim().toUpperCase() || null,
    status: !system || provided.length === 0 ? "unknown" : provided.some((value) => value !== system) ? "mismatch" : "match",
    coverageUrl: system ? `https://checkcoverage.apple.com/?sn=${encodeURIComponent(system)}` : null,
  };
}

export async function openCoverage(serial: string): Promise<void> {
  if (isDesktop()) return invoke<void>("open_check_coverage", { serialNumber: serial });
  window.open(`https://checkcoverage.apple.com/?sn=${encodeURIComponent(serial)}`, "_blank", "noopener,noreferrer");
}

export async function discoverManualPorts(modelIdentifier: string | null): Promise<ManualTestReport> {
  if (isDesktop()) return invoke<ManualTestReport>("discover_manual_ports", { modelIdentifier });
  const report = defaultManualReport();
  report.sources = ["browser fallback — port discovery needs the desktop app"];
  report.limitations = [
    ...report.limitations,
    "Browser mode cannot query Thunderbolt or radio controllers.",
  ];
  return report;
}

export async function collectRadioSnapshot(): Promise<RadioSnapshot> {
  if (!isDesktop()) {
    throw new Error("Wi-Fi / Bluetooth snapshot needs the Macsniff app.");
  }
  return invoke<RadioSnapshot>("collect_radio_snapshot");
}

export async function saveSession(state: AppState): Promise<string | null> {
  const session = toSessionDto(state);
  if (isDesktop()) {
    const path = await save({
      defaultPath: "macsniff-inspection.json",
      filters: [{ name: "Macsniff inspection", extensions: ["json"] }],
    });
    if (!path) return null;
    await invoke<void>("save_session", { path, sessionJson: JSON.stringify(session) });
    return path;
  }
  const blob = new Blob([JSON.stringify(session, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "macsniff-inspection.json";
  anchor.click();
  URL.revokeObjectURL(url);
  return anchor.download;
}

export async function saveHtmlReport(html: string): Promise<string | null> {
  if (isDesktop()) {
    const path = await save({
      defaultPath: "macsniff-report.html",
      filters: [{ name: "HTML report", extensions: ["html"] }],
    });
    if (!path) return null;
    await invoke<void>("save_text_file", { path, contents: html });
    return path;
  }
  const blob = new Blob([html], { type: "text/html;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = "macsniff-report.html";
  anchor.click();
  URL.revokeObjectURL(url);
  return anchor.download;
}

function parseSessionJson(text: string): InspectionSessionDto {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error("Session file is not valid JSON.");
  }
  if (!parsed || typeof parsed !== "object") {
    throw new Error("Session file is not a JSON object.");
  }
  const session = parsed as InspectionSessionDto;
  if (session.schemaVersion !== 1 && session.schemaVersion !== 2) {
    throw new Error(`Unsupported session schema: ${String(session.schemaVersion)}`);
  }
  if (session.promise == null || typeof session.promise !== "object") {
    session.promise = {
      model: null,
      chip: null,
      memoryGb: null,
      ssdGb: null,
      batteryCyclesMax: null,
      price: null,
      serial: null,
      listingUrl: null,
    };
  }
  return session;
}

export async function loadSession(state: AppState): Promise<string | null> {
  if (isDesktop()) {
    const path = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Macsniff inspection", extensions: ["json"] }],
    });
    if (!path || Array.isArray(path)) return null;
    const session = await invoke<InspectionSessionDto>("load_session", { path });
    applySessionDto(state, session);
    return path;
  }
  return new Promise<string | null>((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".json,application/json";
    input.addEventListener("change", () => {
      const file = input.files?.[0];
      if (!file) return resolve(null);
      if (file.size > 2 * 1024 * 1024) return reject(new Error("Session file is too large (maximum 2 MiB)."));
      file.text().then((text) => {
        try {
          applySessionDto(state, parseSessionJson(text));
          resolve(file.name);
        } catch (error) {
          reject(error instanceof Error ? error : new Error(String(error)));
        }
      }).catch(reject);
    }, { once: true });
    input.click();
  });
}
