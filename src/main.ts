import "./styles.css";
import { DeviceModalMarkup } from "./screens/manual";
import {
  CameraMicTourScreen,
  ControlsScreen,
  DisplayFillWizardScreen,
  DisplayScreen,
  KeyboardTourScreen,
  LocksScreen,
  PortsTourScreen,
  ReportScreen,
  SerialScreen,
  SpeedCheckScreen,
  SpeedResultsScreen,
  StaticSpecsScreen,
  SummaryScreen,
  TrackpadTourScreen,
} from "./screens/wizard";
import { parseRoute, routeHash, type Route } from "./router";
import {
  hasStopFactors,
  markSessionDirty,
  markSessionSaved,
  emptySpecsQueue,
  resetInspection,
  state,
  LONG_DURATION_PRESETS_MS,
  MAX_LONG_DURATION_MS,
  MIN_LONG_DURATION_MS,
  type LongDurationPreset,
  type ManualTab,
  type SpecsQueueStep,
  type SpecsQueueStatus,
} from "./store";
import { buildReportHtml, SERIAL_WARNING } from "./report";
import { nextActionRoute } from "./verdict";
import {
  applyMutation,
  cancelBenchmark,
  collectHardware,
  collectInternals,
  collectLocks,
  compareSerials,
  collectRadioSnapshot,
  discoverManualPorts,
  enableAdvancedTelemetry,
  installSmartmontools,
  isDesktop,
  loadSession,
  openCoverage,
  openFindMySettings,
  refreshVerdicts,
  saveHtmlReport,
  saveSession,
  startBenchmark,
  startStressBenchmark,
} from "./backend";
import { expectedCodes } from "./keyboard";
import {
  FILL_COLORS,
  cycleManualStatus,
  defaultManualReport,
  ensureManual,
  mergeDiscoveredPorts,
} from "./manual-state";
import type { JobProgress, KeyboardLayout, ManualStatus, MemoryTestReport, SpeedReport, StressReport } from "./types";

const app = document.querySelector<HTMLDivElement>("#app") as HTMLDivElement | null;
if (!app) throw new Error("Missing #app root");
const appRoot: HTMLDivElement = app;
let hardwareRequest = 0;
let serialRequest = 0;
let locksRequest = 0;
let internalsRequest = 0;
let portsRequest = 0;
let mediaStream: MediaStream | null = null;
let micRaf = 0;
let audioContext: AudioContext | null = null;

function screen(route: Route): string {
  switch (route) {
    case "serial": return SerialScreen();
    case "locks": return LocksScreen();
    case "static-specs": return StaticSpecsScreen();
    case "speed": return SpeedCheckScreen();
    case "speed-results": return SpeedResultsScreen();
    case "display": return DisplayScreen();
    case "display-fill": return DisplayFillWizardScreen();
    case "controls": return ControlsScreen();
    case "keyboard": return KeyboardTourScreen();
    case "trackpad": return TrackpadTourScreen();
    case "ports": return PortsTourScreen();
    case "camera-mic": return CameraMicTourScreen();
    case "summary": return SummaryScreen();
    case "report": return ReportScreen();
  }
}

function render(): void {
  stopMediaPreview();
  appRoot.innerHTML = screen(state.route) + DeviceModalMarkup();
  document.body.classList.toggle("fill-mode", state.route === "display-fill");
  document.title = `Macsniff · ${state.route === "serial" ? "Check your MacBook before you buy" : state.route}`;
  if (state.route === "keyboard") {
    const map = appRoot.querySelector<HTMLElement>("[data-keyboard-map]");
    map?.focus({ preventScroll: true });
  }
  if (state.deviceModal === "camera") void startCameraPreview();
  if (state.deviceModal === "microphone") void startMicPreview();
}

function renderPreservingFocus(): void {
  const active = document.activeElement as HTMLInputElement | null;
  const id = active?.id;
  const start = active?.selectionStart;
  const end = active?.selectionEnd;
  const keyboardFocused = Boolean(active?.closest?.("[data-keyboard-map]"));
  render();
  if (keyboardFocused) {
    appRoot.querySelector<HTMLElement>("[data-keyboard-map]")?.focus({ preventScroll: true });
    return;
  }
  if (!id) return;
  const replacement = document.getElementById(id) as HTMLInputElement | null;
  replacement?.focus();
  if (start !== null && start !== undefined) replacement?.setSelectionRange(start, end ?? start);
}

/** Refresh Mac-health verdict from Rust (or local fallback), then paint. */
async function paint(preserveFocus = false): Promise<void> {
  await refreshVerdicts(state);
  if (preserveFocus) renderPreservingFocus();
  else render();
}

function navigate(route: Route): void {
  state.route = route;
  if (location.hash !== routeHash(state.route)) history.pushState(null, "", routeHash(state.route));
  void paint().then(() => prepareRoute());
}

function toast(message: string): void {
  document.querySelector(".toast")?.remove();
  const element = document.createElement("div");
  element.className = "toast";
  element.setAttribute("role", "status");
  element.textContent = message;
  document.body.append(element);
  window.setTimeout(() => element.remove(), 3600);
}

function dialog(title: string, body: string): void {
  document.querySelector(".modal-backdrop")?.remove();
  const element = document.createElement("div");
  element.className = "modal-backdrop";
  element.setAttribute("data-action", "close-modal");
  element.innerHTML = `<section class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title"><button class="modal__close" data-action="close-modal" aria-label="Close">×</button><span class="eyebrow">MACSNIFF</span><h2 id="modal-title">${title}</h2><p>${body}</p><small>Stage 9 · offline HTML/PDF export. Reports may include the Mac serial number.</small></section>`;
  // Must live under #app — clicks are delegated from appRoot, not document.body.
  appRoot.append(element);
  element.querySelector<HTMLButtonElement>(".modal__close")?.focus();
}

function mutateManual(mutator: (manual: ReturnType<typeof ensureManual>) => void): void {
  const manual = ensureManual(state.manual);
  mutator(manual);
  state.manual = manual;
  markSessionDirty();
}

async function commitManual(): Promise<void> {
  await applyMutation(state, { type: "setManual", manual: ensureManual(state.manual) });
}

async function refreshHardware(): Promise<void> {
  if (state.hardwareLoading || state.hardware || state.hardwareError) return;
  const request = ++hardwareRequest;
  state.hardwareLoading = true;
  state.locks = null;
  state.locksError = null;
  state.internals = null;
  state.internalsError = null;
  state.memoryTest = null;
  render();
  try {
    const report = await collectHardware(state);
    if (request !== hardwareRequest) return;
    state.hardwareError = null;
    await applyMutation(state, { type: "setHardware", hardware: report });
    await refreshSerial(false);
  } catch (error) {
    if (request !== hardwareRequest) return;
    state.hardwareError = error instanceof Error ? error.message : String(error);
  } finally {
    if (request === hardwareRequest) {
      state.hardwareLoading = false;
      await paint();
    }
  }
}

async function refreshSerial(preserveFocus = true): Promise<void> {
  const request = ++serialRequest;
  try {
    const report = await compareSerials(state);
    if (request !== serialRequest) return;
    state.serialReport = report;
    markSessionDirty();
    if (state.route === "serial" || state.route === "locks") await paint(preserveFocus);
    else await refreshVerdicts(state);
  } catch {
    if (request === serialRequest && (state.route === "serial" || state.route === "locks")) {
      toast("Could not compare serial numbers.");
    }
  }
}

async function refreshLocks(): Promise<void> {
  if (!state.hardware || state.locksLoading || state.locks || state.locksError) return;
  const request = ++locksRequest;
  state.locksLoading = true;
  render();
  try {
    const report = await collectLocks(state);
    if (request !== locksRequest) return;
    state.locksError = null;
    await applyMutation(state, { type: "setLocks", locks: report });
  } catch (error) {
    if (request !== locksRequest) return;
    state.locksError = error instanceof Error ? error.message : String(error);
  } finally {
    if (request === locksRequest) {
      state.locksLoading = false;
      await paint();
    }
  }
}

async function refreshInternals(force = false): Promise<void> {
  if (!state.hardware || state.internalsLoading) return;
  if (state.internals && !force) return;
  if (state.internalsError && !force) return;
  const request = ++internalsRequest;
  state.internalsLoading = true;
  if (force) {
    state.internalsError = null;
  }
  render();
  try {
    const report = await collectInternals(state);
    if (request !== internalsRequest) return;
    // Keep an already-finished SSD speed benchmark across a forced re-collect.
    if (force && state.internals?.storage.speed?.completed && !report.storage.speed?.completed) {
      report.storage.speed = state.internals.storage.speed;
    }
    state.internalsError = null;
    await applyMutation(state, { type: "setInternals", internals: report });
  } catch (error) {
    if (request !== internalsRequest) return;
    state.internalsError = error instanceof Error ? error.message : String(error);
  } finally {
    if (request === internalsRequest) {
      state.internalsLoading = false;
      await paint();
    }
  }
}

async function installSmartctlForWear(): Promise<void> {
  if (!isDesktop() || state.smartctlInstalling) return;
  const confirmed = window.confirm(
    "Install Homebrew package smartmontools?\n\nRuns `brew install --formula smartmontools` (no auto-update, ~3 min max). Needs network.",
  );
  if (!confirmed) return;
  state.smartctlInstalling = true;
  render();
  try {
    const path = await installSmartmontools();
    toast(`smartctl ready: ${path}`);
    await refreshInternals(true);
  } catch (error) {
    toast(`smartctl install failed: ${error instanceof Error ? error.message : String(error)}`);
  } finally {
    state.smartctlInstalling = false;
    await paint();
  }
}

/** Clear a stuck “installing…” row if the brew invoke was aborted externally. */
function cancelSmartctlInstallUi(): void {
  if (!state.smartctlInstalling) return;
  state.smartctlInstalling = false;
  toast("Install UI cleared. If brew is still running in the background, wait or retry Install.");
  render();
}

async function ensureManualPorts(force = false): Promise<void> {
  if (state.manualLoading) return;
  if (state.manual && !force) return;
  const request = ++portsRequest;
  state.manualLoading = true;
  if (!state.manual) state.manual = defaultManualReport();
  render();
  try {
    const discovered = await discoverManualPorts(state.hardware?.facts.modelIdentifier ?? null);
    if (request !== portsRequest) return;
    const merged = mergeDiscoveredPorts(ensureManual(state.manual), discovered);
    await applyMutation(state, { type: "setManual", manual: merged });
  } catch (error) {
    if (request !== portsRequest) return;
    toast(`Port discovery failed: ${error instanceof Error ? error.message : String(error)}`);
    if (!state.manual) state.manual = defaultManualReport();
  } finally {
    if (request === portsRequest) {
      state.manualLoading = false;
      await paint();
    }
  }
}

async function startJob(kind: "ssd" | "memory"): Promise<boolean> {
  if (state.activeJob || !state.internals) return false;
  const runId = crypto.randomUUID();
  state.activeJob = { kind, runId, phase: "starting", completedBytes: 0, totalBytes: 0 };
  render();
  try {
    const report = await startBenchmark(state.activeJob, (progress: JobProgress) => {
      if (state.activeJob?.runId !== progress.runId) return;
      state.activeJob.phase = progress.phase;
      state.activeJob.completedBytes = progress.completedBytes;
      state.activeJob.totalBytes = progress.totalBytes;
      render();
    });
    if (kind === "ssd" && state.internals) {
      // Keep speed on the local object first so a later wear refresh cannot lose it.
      state.internals.storage.speed = report as SpeedReport;
      await applyMutation(state, { type: "setInternals", internals: state.internals });
      return Boolean(state.internals.storage.speed?.completed);
    }
    if (kind === "memory") {
      const memoryReport = report as MemoryTestReport;
      state.memoryTest = memoryReport;
      await applyMutation(state, { type: "setMemoryTest", memoryTest: memoryReport });
      // Trust local write if session round-trip drops the field.
      if (!state.memoryTest) state.memoryTest = memoryReport;
      return Boolean(state.memoryTest?.completed);
    }
    return false;
  } catch (error) {
    toast(`${kind === "ssd" ? "SSD" : "RAM"} test did not complete: ${error instanceof Error ? error.message : String(error)}`);
    return false;
  } finally {
    state.activeJob = null;
    await refreshVerdicts(state);
    render();
  }
}

/**
 * Static specs queue (one pass per visit):
 * facts (already collected) → SSD speed → RAM cells → SSD wear read.
 * Never started from render() — only from prepareRoute after internals exist.
 */
let specsQueuePromise: Promise<void> | null = null;

function setSpecsStep(step: SpecsQueueStep, status: SpecsQueueStatus): void {
  if (!state.specsQueue) state.specsQueue = emptySpecsQueue();
  state.specsQueue.steps[step] = status;
}

async function runStaticSpecsQueue(): Promise<void> {
  if (!isDesktop()) return;
  if (state.route !== "static-specs") return;
  if (!state.internals) return;
  if (specsQueuePromise) return;

  specsQueuePromise = (async () => {
    state.specsQueue = emptySpecsQueue();
    state.specsQueue.running = true;
    setSpecsStep("facts", "done");
    render();

    try {
      // 1) SSD speed
      if (state.internals?.storage.speed?.completed) {
        setSpecsStep("ssd-speed", "done");
        render();
      } else {
        setSpecsStep("ssd-speed", "running");
        render();
        const ok = await startJob("ssd");
        setSpecsStep(
          "ssd-speed",
          ok || state.internals?.storage.speed?.completed ? "done" : "failed",
        );
        render();
      }

      if (state.route !== "static-specs") return;

      // 2) RAM cells
      if (state.memoryTest?.completed) {
        setSpecsStep("ram-cells", "done");
        render();
      } else {
        setSpecsStep("ram-cells", "running");
        render();
        await startJob("memory");
        setSpecsStep("ram-cells", state.memoryTest?.completed ? "done" : "failed");
        render();
      }

      if (state.route !== "static-specs") return;

      // 3) SSD wear — already sampled in collect_internals; do not re-collect (avoids clobbering UI).
      if (state.internals?.storage.wearPercentage != null) {
        setSpecsStep("ssd-wear", "done");
      } else if (!state.internals?.storage.smartctlAvailable) {
        setSpecsStep("ssd-wear", "skipped");
      } else {
        setSpecsStep("ssd-wear", "failed");
      }
      render();
    } finally {
      if (state.specsQueue) state.specsQueue.running = false;
      specsQueuePromise = null;
      await refreshVerdicts(state);
      if (state.route === "static-specs") render();
    }
  })();

  await specsQueuePromise;
}

let advancedTelemetryReady = false;
let advancedTelemetryStarting: Promise<void> | null = null;

/** Start powermetrics once per app session when entering Speed. Later visits reuse it. */
async function ensureAdvancedTelemetry(): Promise<void> {
  if (advancedTelemetryReady) return;
  if (advancedTelemetryStarting) {
    await advancedTelemetryStarting;
    return;
  }
  advancedTelemetryStarting = (async () => {
    try {
      await enableAdvancedTelemetry();
      advancedTelemetryReady = true;
      state.advancedTelemetry = true;
    } catch (error) {
      advancedTelemetryReady = false;
      // Cancelled auth: next visit to Speed can try again. Check still has a one-off fallback.
      toast(`Full telemetry needs admin once: ${error instanceof Error ? error.message : String(error)}`);
    } finally {
      advancedTelemetryStarting = null;
    }
  })();
  await advancedTelemetryStarting;
}

function draftStressFromLive(requestedMs: number, completed: boolean): StressReport | null {
  const samples = state.liveStressSamples;
  if (!samples.length) return null;
  const advanced = samples.some(
    (sample) => sample.cpuTemperatureC != null || sample.cpuFrequencyGhz != null || sample.fanRpm != null,
  );
  return {
    requestedDurationMs: requestedMs,
    elapsedMs: samples.at(-1)?.elapsedMs ?? 0,
    completed,
    samples: [...samples],
    cpuDegradationPercent: null,
    gpuDegradationPercent: null,
    telemetryMode: advanced ? "advanced" : "basic",
    limitations: completed
      ? []
      : ["Test stopped early or failed to sync. Incomplete is not a pass."],
  };
}

async function startStress(durationMs = state.longDurationMs): Promise<void> {
  if (state.activeJob) return;
  const clamped = Math.min(MAX_LONG_DURATION_MS, Math.max(MIN_LONG_DURATION_MS, durationMs));
  const runId = crypto.randomUUID();
  const previousReport = state.speedCheck;
  state.liveStressSample = null;
  state.liveStressSamples = [];
  state.activeJob = { kind: "stress", runId, phase: "stress", completedBytes: 0, totalBytes: clamped };
  // Clear the previous report only after the results screen is showing a live run,
  // so a failed start cannot strand the user on an empty "No speed run" panel.
  navigate("speed-results");
  state.speedCheck = null;
  render();
  try {
    await ensureAdvancedTelemetry();
    const report = await startStressBenchmark(runId, clamped, true, (progress: JobProgress) => {
      if (state.activeJob?.runId !== progress.runId) return;
      state.activeJob.completedBytes = progress.completedBytes;
      state.activeJob.totalBytes = progress.totalBytes;
      if (progress.sample) {
        state.liveStressSample = progress.sample;
        state.liveStressSamples = [...state.liveStressSamples, progress.sample];
      }
      render();
    });
    // Keep the report even if session mutation sync fails.
    state.speedCheck = report;
    state.liveStressSamples = report.samples;
    try {
      await applyMutation(state, { type: "setSpeedCheck", speedCheck: report });
    } catch (syncError) {
      markSessionDirty();
      toast(`Speed finished, but session sync failed: ${syncError instanceof Error ? syncError.message : String(syncError)}`);
    }
    if (!report.completed) toast("Speed check stopped early — recorded as incomplete.");
  } catch (error) {
    const draft = draftStressFromLive(clamped, false) ?? previousReport;
    state.speedCheck = draft;
    toast(`Speed check did not complete: ${error instanceof Error ? error.message : String(error)}`);
    navigate(draft ? "speed-results" : "speed");
  } finally {
    state.activeJob = null;
    state.liveStressSample = null;
    await paint();
  }
}

async function startLongStress(): Promise<void> {
  if (state.activeJob) return;
  if (hasStopFactors()) {
    toast("A stop-factor is confirmed — review Locks / Summary before a long run.");
    navigate("summary");
    return;
  }
  const durationMs = state.longDurationMs;
  if (durationMs < MIN_LONG_DURATION_MS || durationMs > MAX_LONG_DURATION_MS) {
    toast(`Custom duration must be between ${MIN_LONG_DURATION_MS / 60_000} and ${MAX_LONG_DURATION_MS / 60_000} minutes.`);
    return;
  }
  const runId = crypto.randomUUID();
  state.speedCheck = null;
  state.liveStressSample = null;
  state.liveStressSamples = [];
  state.activeJob = { kind: "long-stress", runId, phase: "stress", completedBytes: 0, totalBytes: durationMs };
  render();
  try {
    await ensureAdvancedTelemetry();
    const report = await startStressBenchmark(runId, durationMs, true, (progress: JobProgress) => {
      if (state.activeJob?.runId !== progress.runId) return;
      state.activeJob.completedBytes = progress.completedBytes;
      state.activeJob.totalBytes = progress.totalBytes;
      if (progress.sample) {
        state.liveStressSample = progress.sample;
        state.liveStressSamples = [...state.liveStressSamples, progress.sample];
      }
      render();
    });
    state.speedCheck = report;
    state.liveStressSamples = report.samples;
    await applyMutation(state, { type: "setSpeedCheck", speedCheck: report });
    if (!report.completed) {
      toast("Speed check stopped early — recorded as incomplete.");
      navigate("report");
      return;
    }
  } catch (error) {
    state.speedCheck = draftStressFromLive(durationMs, false);
    toast(`Speed check did not complete: ${error instanceof Error ? error.message : String(error)}`);
  } finally {
    state.activeJob = null;
    state.liveStressSample = null;
    await paint();
  }
}

function setLongDuration(preset: LongDurationPreset): void {
  if (state.activeJob?.kind === "long-stress") return;
  state.longDurationPreset = preset;
  if (preset !== "custom") {
    state.longDurationMs = LONG_DURATION_PRESETS_MS[preset];
    render();
    return;
  }
  const minutes = window.prompt("Custom duration in minutes (2–60):", String(Math.round(state.longDurationMs / 60_000)));
  if (minutes === null) {
    state.longDurationPreset = "15";
    state.longDurationMs = LONG_DURATION_PRESETS_MS["15"];
    render();
    return;
  }
  const parsed = Number.parseFloat(minutes);
  if (!Number.isFinite(parsed)) {
    toast("Enter a number of minutes between 2 and 60.");
    state.longDurationPreset = "15";
    state.longDurationMs = LONG_DURATION_PRESETS_MS["15"];
    render();
    return;
  }
  const ms = Math.round(parsed * 60_000);
  if (ms < MIN_LONG_DURATION_MS || ms > MAX_LONG_DURATION_MS) {
    toast(`Custom duration must be between ${MIN_LONG_DURATION_MS / 60_000} and ${MAX_LONG_DURATION_MS / 60_000} minutes.`);
    state.longDurationPreset = "15";
    state.longDurationMs = LONG_DURATION_PRESETS_MS["15"];
    render();
    return;
  }
  state.longDurationMs = ms;
  render();
}

async function cancelActiveJob(): Promise<void> {
  if (!state.activeJob) return;
  await cancelBenchmark(state.activeJob.runId);
  toast("Cancellation requested. The test will be marked incomplete.");
}

async function prepareRoute(): Promise<void> {
  if (state.route === "speed" || state.route === "speed-results") {
    void ensureAdvancedTelemetry();
  }
  if (["serial", "locks", "static-specs", "summary", "report"].includes(state.route)) {
    await refreshHardware();
  }
  if (["locks", "summary", "report"].includes(state.route)) {
    await refreshLocks();
  }
  if (["static-specs", "summary", "report"].includes(state.route)) {
    await refreshInternals();
  }
  if (state.route === "static-specs") {
    void runStaticSpecsQueue();
  } else {
    // Keep in-flight promise handle so a re-entry does not start a second queue.
    state.specsQueue = null;
  }
  if (state.route === "serial") await refreshSerial(false);
  if (state.route === "ports" || state.route === "controls") await ensureManualPorts(false);
}

async function saveCurrentSession(): Promise<void> {
  try {
    const path = await saveSession(state);
    if (path) {
      markSessionSaved();
      toast(`Session saved: ${path}`);
    }
  } catch (error) {
    toast(`Save failed: ${error instanceof Error ? error.message : String(error)}`);
  }
}

async function exportHtml(): Promise<void> {
  try {
    toast(SERIAL_WARNING);
    await refreshVerdicts(state);
    const path = await saveHtmlReport(buildReportHtml(state));
    if (path) toast(`HTML report saved: ${path}`);
  } catch (error) {
    toast(`HTML export failed: ${error instanceof Error ? error.message : String(error)}`);
  }
}

function requestNewInspection(): void {
  if (state.sessionDirty) {
    const confirmed = window.confirm(
      "This inspection has unsaved changes. Start a new inspection and discard the current session?",
    );
    if (!confirmed) return;
  }
  state.specsQueue = null;
  specsQueuePromise = null;
  resetInspection();
  void applyMutation(state, { type: "reset" }).then(() => {
    history.pushState(null, "", routeHash("serial"));
    return paint();
  }).then(() => toast("New inspection started."));
}

async function loadSavedSession(): Promise<void> {
  try {
    const path = await loadSession(state);
    if (!path) return;
    navigate(state.route);
    toast(`Session loaded: ${path}`);
  } catch (error) {
    toast(`Load failed: ${error instanceof Error ? error.message : String(error)}`);
  }
}

async function confirmFindMy(confirmation: "unknown" | "signedOut" | "signedIn"): Promise<void> {
  locksRequest += 1;
  state.locksLoading = false;
  await applyMutation(state, { type: "setFindMy", findMy: confirmation });
  await refreshLocks();
}

function markFillViewed(index: number): void {
  const fill = FILL_COLORS[index];
  if (!fill) return;
  mutateManual((manual) => {
    if (!manual.display.fillsViewed.includes(fill.name)) {
      manual.display.fillsViewed = [...manual.display.fillsViewed, fill.name];
    }
  });
}

async function startFill(index: number): Promise<void> {
  state.fillIndex = Number.isFinite(index) ? index : 0;
  markFillViewed(state.fillIndex);
  try {
    await document.documentElement.requestFullscreen();
  } catch {
    toast("Full-screen is unavailable here; the fill will open in the app window.");
  }
  navigate("display-fill");
}

async function finishFill(): Promise<void> {
  markFillViewed(state.fillIndex);
  if (document.fullscreenElement) await document.exitFullscreen();
  state.manualTab = "display";
  // Return to Display so the user can mark dead pixels / blotches after the cycle.
  navigate("display");
}

function recordKey(code: string): void {
  mutateManual((manual) => {
    if (!manual.keyboard.expectedCodes.includes(code)) return;
    if (!manual.keyboard.pressedCodes.includes(code)) {
      manual.keyboard.pressedCodes = [...manual.keyboard.pressedCodes, code];
    }
  });
}

function noteTrackpadEvent(
  label: string,
  field?: "click" | "rightClick" | "scroll" | "forceClick",
): void {
  let changed = false;
  mutateManual((manual) => {
    if (!manual.trackpad.observedEvents.includes(label)) {
      manual.trackpad.observedEvents = [...manual.trackpad.observedEvents, label].slice(-12);
      changed = true;
    }
    if (field && manual.trackpad[field] === "notTested") {
      manual.trackpad[field] = "pass";
      changed = true;
    }
  });
  if (changed) void commitManual().then(() => paint());
}

function isTrackpadSurfaceTarget(target: EventTarget | null): boolean {
  return Boolean((target as HTMLElement | null)?.closest?.("[data-trackpad-surface]"));
}

/** Force Touch threshold: WEBKIT_FORCE_AT_FORCE_MOUSE_DOWN === 2. */
function noteForceClickIfNeeded(event: Event): void {
  if (!isTrackpadSurfaceTarget(event.target)) return;
  const force = (event as MouseEvent & { webkitForce?: number }).webkitForce ?? 0;
  const forceDown =
    typeof MouseEvent !== "undefined" &&
    "WEBKIT_FORCE_AT_FORCE_MOUSE_DOWN" in MouseEvent
      ? (MouseEvent as typeof MouseEvent & { WEBKIT_FORCE_AT_FORCE_MOUSE_DOWN: number })
          .WEBKIT_FORCE_AT_FORCE_MOUSE_DOWN
      : 2;
  if (force < forceDown && event.type !== "webkitmouseforcedown") return;
  noteTrackpadEvent("force-click", "forceClick");
}

function stopMediaPreview(): void {
  if (micRaf) {
    cancelAnimationFrame(micRaf);
    micRaf = 0;
  }
  if (mediaStream) {
    for (const track of mediaStream.getTracks()) track.stop();
    mediaStream = null;
  }
  if (audioContext) {
    void audioContext.close();
    audioContext = null;
  }
}

async function startCameraPreview(): Promise<void> {
  const video = document.getElementById("device-camera") as HTMLVideoElement | null;
  if (!video) return;
  try {
    mediaStream = await navigator.mediaDevices.getUserMedia({ video: true, audio: false });
    video.srcObject = mediaStream;
  } catch (error) {
    const denied = error instanceof DOMException && (error.name === "NotAllowedError" || error.name === "PermissionDeniedError");
    mutateManual((manual) => {
      const device = manual.devices.find((item) => item.id === "camera");
      if (!device) return;
      device.status = "notTested";
      device.detail = denied ? "Permission denied — recorded as not tested." : `Unavailable: ${String(error)}`;
    });
    state.deviceModal = null;
    render();
    toast(denied ? "Camera permission denied — marked not tested." : `Camera unavailable: ${String(error)}`);
  }
}

async function startMicPreview(): Promise<void> {
  const bar = document.getElementById("mic-level");
  if (!bar) return;
  try {
    mediaStream = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
    audioContext = new AudioContext();
    const source = audioContext.createMediaStreamSource(mediaStream);
    const analyser = audioContext.createAnalyser();
    analyser.fftSize = 256;
    source.connect(analyser);
    const data = new Uint8Array(analyser.frequencyBinCount);
    const tick = (): void => {
      analyser.getByteFrequencyData(data);
      const average = data.reduce((sum, value) => sum + value, 0) / data.length;
      (bar as HTMLElement).style.width = `${Math.min(100, Math.round((average / 180) * 100))}%`;
      micRaf = requestAnimationFrame(tick);
    };
    tick();
  } catch (error) {
    const denied = error instanceof DOMException && (error.name === "NotAllowedError" || error.name === "PermissionDeniedError");
    mutateManual((manual) => {
      const device = manual.devices.find((item) => item.id === "microphone");
      if (!device) return;
      device.status = "notTested";
      device.detail = denied ? "Permission denied — recorded as not tested." : `Unavailable: ${String(error)}`;
    });
    state.deviceModal = null;
    render();
    toast(denied ? "Microphone permission denied — marked not tested." : `Microphone unavailable: ${String(error)}`);
  }
}

function playSpeakerTone(channel: "left" | "right"): void {
  const context = new AudioContext();
  const oscillator = context.createOscillator();
  const gain = context.createGain();
  const merger = context.createChannelMerger(2);
  oscillator.type = "sine";
  oscillator.frequency.value = channel === "left" ? 440 : 554.37;
  gain.gain.value = 0.08;
  oscillator.connect(gain);
  gain.connect(merger, 0, channel === "left" ? 0 : 1);
  merger.connect(context.destination);
  oscillator.start();
  oscillator.stop(context.currentTime + 0.45);
  window.setTimeout(() => void context.close(), 700);
}

function openDeviceCheck(deviceId: string): void {
  if (
    deviceId === "camera"
    || deviceId === "microphone"
    || deviceId === "speakers"
    || deviceId === "wifi"
    || deviceId === "bluetooth"
  ) {
    // Render inside #app so Pass/Fail/× hit the same click handler as the rest of the UI.
    state.deviceModal = deviceId;
    render();
    if (deviceId === "wifi" || deviceId === "bluetooth") {
      void refreshRadioSnapshot();
    }
  }
}

async function refreshRadioSnapshot(): Promise<void> {
  if (!isDesktop()) {
    state.radioError = "Radio snapshot needs the Macsniff desktop app.";
    state.radioLoading = false;
    render();
    return;
  }
  state.radioLoading = true;
  state.radioError = null;
  render();
  try {
    state.radioSnapshot = await collectRadioSnapshot();
  } catch (error) {
    state.radioError = error instanceof Error ? error.message : String(error);
  } finally {
    state.radioLoading = false;
    render();
  }
}

function setDeviceResult(deviceId: string, result: ManualStatus): void {
  mutateManual((manual) => {
    const device = manual.devices.find((item) => item.id === deviceId);
    if (!device) return;
    device.status = result;
    if (result === "notTested") device.detail = device.detail ?? "Left as not tested.";
    else if (!device.detail) device.detail = `Marked ${result} by user.`;
  });
  state.deviceModal = null;
  stopMediaPreview();
  document.querySelector(".modal-backdrop")?.remove();
  void commitManual().then(() => paint());
}

appRoot.addEventListener("click", (event) => {
  const target = event.target as HTMLElement;
  const button = target.closest<HTMLElement>("button, [data-action]");
  if (!button) return;

  // Prefer data-action when both action and nav are set (e.g. fill Next must cycle colors).
  if (button.dataset.action) {
    switch (button.dataset.action) {
    case "help":
      dialog(
        "How to sniff",
        "Follow the conveyor: confirm the serial, check locks, review static specs, run a speed check, inspect the display, then controls and ports. Summary shows the score; Report exports HTML, PDF and JSON offline.",
      );
      break;
    case "continue-inspection": {
      void refreshVerdicts(state).then(() => {
        navigate(nextActionRoute(state.verdict.firstIncomplete));
      });
      break;
    }
    case "skip-export":
      navigate("report");
      break;
    case "confirm-serial": {
      const input = appRoot.querySelector<HTMLInputElement>("#confirmed-serial");
      const value = input?.value.trim() ?? "";
      state.promise.serial = value;
      state.caseSerial = value;
      markSessionDirty();
      void applyMutation(state, { type: "setCaseSerial", value: value || null }).then(() => {
        navigate("locks");
      });
      break;
    }
    case "find-my": {
      const value = button.dataset.value as "unknown" | "signedOut" | "signedIn" | undefined;
      if (value) void confirmFindMy(value);
      break;
    }
    case "speed-duration": {
      const ms = Number(button.dataset.ms);
      if (Number.isFinite(ms) && ms > 0) {
        state.longDurationMs = ms;
        state.longDurationPreset = ms === 300_000 ? "5" : ms === 900_000 ? "15" : ms === 1_800_000 ? "30" : "custom";
        render();
      } else if (button.dataset.preset === "custom") {
        const raw = window.prompt("Custom duration in minutes (1–60)", "10");
        const minutes = Number(raw);
        if (!Number.isFinite(minutes) || minutes < 1 || minutes > 60) {
          toast("Enter a duration between 1 and 60 minutes.");
          break;
        }
        state.longDurationMs = Math.round(minutes * 60_000);
        state.longDurationPreset = "custom";
        render();
      }
      break;
    }
    case "start-speed-check":
      void startStress(state.longDurationMs);
      break;
    case "display-fill-done":
      void finishFill();
      break;
    case "wizard-done":
      requestNewInspection();
      break;
    case "print-report":
      toast(SERIAL_WARNING);
      window.print();
      break;
    case "settings":
      dialog("About this build", "Apple Silicon · macOS 13+ · offline-first. Hardware comes from system_profiler and IORegistry. Only Check Coverage opens an external page, and only on demand.");
      break;
    case "close-modal":
      document.querySelector(".modal-backdrop")?.remove();
      break;
    case "close-device-modal":
      state.deviceModal = null;
      stopMediaPreview();
      render();
      break;
    case "load-report":
      void loadSavedSession();
      break;
    case "save-session":
      void saveCurrentSession();
      break;
    case "export":
      toast(SERIAL_WARNING);
      window.print();
      break;
    case "export-html":
      void exportHtml();
      break;
    case "new-inspection":
      requestNewInspection();
      break;
    case "coverage": {
      const serial = state.hardware?.facts.systemSerial;
      if (serial) void openCoverage(serial).catch((error: unknown) => toast(`Could not open Coverage: ${String(error)}`));
      break;
    }
    case "find-my-settings":
      void openFindMySettings().catch((error: unknown) => toast(String(error)));
      break;
    case "find-my-signed-out":
      void confirmFindMy("signedOut");
      break;
    case "find-my-signed-in":
      void confirmFindMy("signedIn");
      break;
    case "find-my-unknown":
      void confirmFindMy("unknown");
      break;
    case "start-ssd":
      void startJob("ssd");
      break;
    case "start-memory":
      void startJob("memory");
      break;
    case "install-smartctl":
      void installSmartctlForWear();
      break;
    case "cancel-smartctl-install":
      cancelSmartctlInstallUi();
      break;
    case "refresh-ssd-wear":
      void refreshInternals(true).then(() => {
        if (state.internals?.storage.wearPercentage == null) {
          toast("SSD wear still unread. SMART Verified alone is not a wear reading.");
        }
      });
      break;
    case "start-stress":
      void startStress();
      break;
    case "start-long-stress":
      void startLongStress();
      break;
    case "cancel-job":
      void cancelActiveJob();
      break;
    case "manual-tab": {
      const label = button.textContent?.toLowerCase() ?? "display";
      state.manualTab = (label.startsWith("keyboard") ? "keyboard" : label.startsWith("ports") ? "ports" : "display") as ManualTab;
      render();
      break;
    }
    case "keyboard-layout": {
      const layout = (button.textContent?.trim().toLowerCase() === "iso" ? "iso" : "ansi") as KeyboardLayout;
      mutateManual((manual) => {
        manual.keyboard.layout = layout;
        manual.keyboard.expectedCodes = expectedCodes(layout);
        manual.keyboard.pressedCodes = manual.keyboard.pressedCodes.filter((code) => manual.keyboard.expectedCodes.includes(code));
      });
      void commitManual().then(() => paint());
      break;
    }
    case "reset-keys":
      mutateManual((manual) => {
        manual.keyboard.pressedCodes = [];
      });
      state.currentKeyCode = null;
      state.heldKeyCodes = [];
      void commitManual().then(() => paint());
      break;
    case "cycle-display": {
      const field = button.dataset.field as "deadPixels" | "blotches" | "backlight" | undefined;
      if (!field) break;
      mutateManual((manual) => {
        manual.display[field] = cycleManualStatus(manual.display[field]);
      });
      void commitManual().then(() => paint());
      break;
    }
    case "cycle-port": {
      const portId = button.dataset.portId;
      if (!portId) break;
      mutateManual((manual) => {
        const port = manual.ports.find((item) => item.id === portId);
        if (port) port.status = cycleManualStatus(port.status);
      });
      void commitManual().then(() => paint());
      break;
    }
    case "discover-ports":
      void ensureManualPorts(true);
      break;
    case "start-fill":
      void startFill(Number(button.dataset.fill ?? 0));
      break;
    case "fill-next":
      markFillViewed(state.fillIndex);
      if (state.fillIndex >= FILL_COLORS.length - 1) void finishFill();
      else {
        state.fillIndex += 1;
        markFillViewed(state.fillIndex);
        render();
      }
      break;
    case "duration": {
      const preset = (button.dataset.preset ?? "15") as LongDurationPreset;
      if (preset === "5" || preset === "15" || preset === "30" || preset === "custom") {
        setLongDuration(preset);
      }
      break;
    }
    case "device-check": {
      const deviceId = button.dataset.deviceId;
      if (deviceId) openDeviceCheck(deviceId);
      break;
    }
    case "refresh-radio":
      void refreshRadioSnapshot();
      break;
    case "device-result": {
      const deviceId = button.dataset.deviceId;
      const result = button.dataset.result as ManualStatus | undefined;
      if (deviceId && result) setDeviceResult(deviceId, result);
      break;
    }
    case "play-speaker": {
      const channel = button.dataset.channel === "right" ? "right" : "left";
      playSpeakerTone(channel);
      break;
    }
    }
    return;
  }

  const route = button.dataset.nav as Route | undefined;
  if (route) navigate(route);
});

appRoot.addEventListener("input", (event) => {
  const input = event.target as HTMLInputElement;
  if (input.dataset.serial === "case") {
    void applyMutation(state, { type: "setCaseSerial", value: input.value || null }).then(() => refreshSerial());
  } else if (input.dataset.serial === "box") {
    void applyMutation(state, { type: "setBoxSerial", value: input.value || null }).then(() => refreshSerial());
  }
});

appRoot.addEventListener("pointerdown", (event) => {
  if (state.route !== "trackpad" && state.route !== "keyboard") return;
  const surface = (event.target as HTMLElement).closest("[data-trackpad-surface], .keyboard-summary");
  if (!surface) return;
  if (event.button === 0) noteTrackpadEvent("click", "click");
  if (event.button === 2) {
    event.preventDefault();
    noteTrackpadEvent("right-click", "rightClick");
  }
});

appRoot.addEventListener("wheel", (event) => {
  if (state.route !== "trackpad" && state.route !== "keyboard") return;
  if (!(event.target as HTMLElement).closest("[data-trackpad-surface], .keyboard-summary, .trackpad-list")) return;
  noteTrackpadEvent("scroll", "scroll");
}, { passive: true });

// Force Touch / Force click (WKWebView / Safari).
for (const type of ["webkitmouseforcedown", "webkitmouseforcechanged"] as const) {
  appRoot.addEventListener(type, (event) => {
    if (state.route !== "trackpad" && state.route !== "keyboard") return;
    noteForceClickIfNeeded(event);
  });
}

appRoot.addEventListener("contextmenu", (event) => {
  if (
    (state.route === "trackpad" || state.route === "keyboard")
    && (event.target as HTMLElement).closest("[data-trackpad-surface], .keyboard-summary, .trackpad-list, .wizard-panel")
  ) {
    event.preventDefault();
  }
});

window.addEventListener("hashchange", () => {
  navigate(parseRoute(location.hash));
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    if (state.deviceModal) {
      state.deviceModal = null;
      stopMediaPreview();
      render();
      return;
    }
    document.querySelector(".modal-backdrop")?.remove();
    if (state.route === "display-fill") void finishFill();
    return;
  }

  if (state.route !== "keyboard") return;
  if (!document.querySelector("[data-keyboard-map]")) return;
  const code = event.code;
  const manual = ensureManual(state.manual);
  if (!manual.keyboard.expectedCodes.includes(code)) return;
  if (code === "Space" || code.startsWith("Arrow") || code === "Tab") event.preventDefault();
  state.currentKeyCode = code;
  if (!state.heldKeyCodes.includes(code)) state.heldKeyCodes = [...state.heldKeyCodes, code];
  recordKey(code);
  renderPreservingFocus();
});

document.addEventListener("keyup", (event) => {
  if (state.route !== "keyboard") return;
  state.heldKeyCodes = state.heldKeyCodes.filter((code) => code !== event.code);
  if (state.currentKeyCode === event.code) state.currentKeyCode = null;
  renderPreservingFocus();
});

window.addEventListener("blur", () => {
  if (state.heldKeyCodes.length === 0 && !state.currentKeyCode) return;
  state.heldKeyCodes = [];
  state.currentKeyCode = null;
  if (state.route === "keyboard") render();
});

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") {
    state.heldKeyCodes = [];
    state.currentKeyCode = null;
  }
});

// parseRoute remaps legacy 01→09 hashes; navigate rewrites the URL to the conveyor route.
navigate(parseRoute(location.hash));
