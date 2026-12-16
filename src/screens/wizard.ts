import { Chart, pickCharts } from "../charts";
import {
  BottomBar,
  Button,
  Checkbox,
  Chip,
  Detective,
  escapeHtml,
  Key,
  Panel,
  Pip,
  SpeechBubble,
  Stamp,
  Tip,
  WindowShell,
  type Tone,
} from "../components";
import { isWideKey, keyLabel, keyboardRows } from "../keyboard";
import {
  ensureManual,
  keyboardOverall,
  pipTone,
  portsOverall,
  statusLabel,
  statusToTone,
  trackpadOverall,
} from "../manual-state";
import { FILL_COLORS } from "../manual-state";
import { previousRoute, screenTitles, wizardStep, type Route } from "../router";
import { hasStopFactors, state } from "../store";
import type { LockCheck, LockState, ManualStatus, PortCheck, TrackpadReport } from "../types";
import { rowTone, stampTone } from "../verdict";

export interface WizardNav {
  back?: Route | false;
  check?: { label?: string; action?: string; nav?: Route; tone?: "secondary" | "primary" };
  next?: { label?: string; nav?: Route; action?: string };
  tip?: string;
}

function stepLabel(route: Route): string {
  const step = wizardStep(route);
  if (route === "report" || step == null) return "Done";
  if (route === "keyboard") return "Controls  1 / 4";
  if (route === "trackpad") return "Controls  2 / 4";
  if (route === "ports") return "Controls  3 / 4";
  if (route === "camera-mic") return "Controls  4 / 4";
  return `Step ${step} / 7`;
}

export function WizardShell(
  route: Route,
  body: string,
  nav: WizardNav = {},
  scene = "",
): string {
  const title = screenTitles[route];
  const header = `<header class="wizard-header"><span class="wizard-header__step">${stepLabel(route)}</span><h1 class="wizard-header__title">${title}</h1></header>`;
  const layout = scene
    ? `<div class="wizard-layout"><div class="wizard-layout__main">${header}${body}</div>${scene}</div>`
    : `${header}${body}`;

  const backRoute = nav.back === false ? null : nav.back ?? previousRoute(route);
  const actions: string[] = [];
  if (backRoute) {
    actions.push(Button({ label: "Back", tone: "ghost", nav: backRoute }));
  }
  if (nav.check) {
    actions.push(
      Button({
        label: nav.check.label ?? "Check",
        tone: nav.check.tone ?? "secondary",
        action: nav.check.action,
        nav: nav.check.nav,
      }),
    );
  }
  if (nav.next) {
    actions.push(
      Button({
        label: nav.next.label ?? "Next",
        tone: "primary",
        nav: nav.next.nav,
        action: nav.next.action,
      }),
    );
  }

  return WindowShell(
    title,
    layout,
    BottomBar(nav.tip ?? "Semi-automatic MacBook inspection.", ...actions),
  );
}

function statusRow(name: string, result: string, tone: Tone = "todo"): string {
  return `<div class="wizard-row">${Checkbox(tone)}<span class="wizard-row__name">${escapeHtml(name)}</span><span class="wizard-row__result">${escapeHtml(result)}</span></div>`;
}

function lockTone(lockState: LockState | undefined): Tone {
  if (lockState === "clean") return "done";
  if (lockState === "stop") return "fail";
  if (lockState === "unknown") return "warn";
  return "todo";
}

function lockResult(check: LockCheck | undefined, loading: boolean): string {
  if (check) return check.value || check.state;
  return loading ? "checking…" : "not checked";
}

function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  if (minutes === 0) return `${seconds}s`;
  if (seconds === 0) return `${minutes} min`;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

function durationAxisLabel(ms: number): string {
  if (ms % 60_000 === 0) return `${ms / 60_000} min`;
  return formatDuration(ms);
}


function trackpadItem(
  field: keyof Pick<TrackpadReport, "click" | "rightClick" | "scroll" | "forceClick">,
  label: string,
): string {
  const trackpad = ensureManual(state.manual).trackpad;
  const status = trackpad[field];
  return `<div class="trackpad-item" aria-live="polite">${Checkbox(statusToTone(status))}<span>${escapeHtml(label)}</span><strong>${statusLabel(status)}</strong></div>`;
}

function keyTone(code: string): "idle" | "pressed" | "current" | "missing" {
  const manual = ensureManual(state.manual);
  if (state.currentKeyCode === code || state.heldKeyCodes.includes(code)) return "current";
  if (manual.keyboard.pressedCodes.includes(code)) return "pressed";
  return "idle";
}

function portStatusText(port: PortCheck): string {
  if (port.status !== "notTested") return statusLabel(port.status);
  return port.detectionHint ?? "not tested";
}

function tourShell(
  route: Route,
  body: string,
  next: { label: string; nav: Route },
  back: Route = "controls",
): string {
  return WindowShell(
    screenTitles[route],
    `<header class="wizard-header"><span class="wizard-header__step">${stepLabel(route)}</span><h1 class="wizard-header__title">${screenTitles[route]}</h1></header>${body}`,
    BottomBar(
      "Exit returns to the controls hub.",
      Button({ label: "Exit", tone: "ghost", nav: "controls" }),
      Button({ label: "Back", tone: "ghost", nav: back }),
      Button({ label: next.label, nav: next.nav }),
    ),
  );
}

/** W1 · Serial — auto-read + confirm. */
export function SerialScreen(): string {
  const serial =
    state.hardware?.facts.systemSerial
    || state.promise.serial
    || state.caseSerial
    || "";
  const loading = state.hardwareLoading;
  const error = state.hardwareError;
  const status = loading
    ? `<p class="wizard-hint">Reading system serial…</p>`
    : error
      ? `<p class="wizard-note">Hardware read failed: ${escapeHtml(error)}. Type the case sticker manually.</p>`
      : `<p class="wizard-hint">Edit if the case sticker differs. We pre-fill from this Mac when hardware facts are available.</p>`;
  const coverage = serial
    ? `<div class="wizard-serial-actions">${Button({ label: "Open Check Coverage →", tone: "secondary", action: "coverage" })}</div>`
    : "";
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Does this match the chassis?</h2>
    <label class="wizard-serial" for="confirmed-serial">
      <span>Serial</span>
      <input id="confirmed-serial" name="confirmed-serial" type="text" value="${escapeHtml(serial)}" placeholder="C02XXXXXXXXX" autocomplete="off" autocapitalize="characters" spellcheck="false" ${loading ? "readonly" : ""} />
    </label>
    ${status}
    ${coverage}`,
    "wizard-panel",
  );
  return WizardShell(
    "serial",
    body,
    {
      back: false,
      next: { label: "Next", action: "confirm-serial" },
      tip: "Serial is personal data — treat exports carefully.",
    },
    Detective("idle", SpeechBubble("*sniff*", "Does this serial match the case?")),
  );
}

/** W2 · Locks */
export function LocksScreen(): string {
  const locks = state.locks;
  const loading = state.locksLoading;
  const rows = [
    statusRow("Activation Lock", lockResult(locks?.activationLock, loading), lockTone(locks?.activationLock.state)),
    statusRow("MDM", lockResult(locks?.mdm, loading), lockTone(locks?.mdm.state)),
    statusRow("DEP", lockResult(locks?.dep, loading), lockTone(locks?.dep.state)),
    statusRow(
      "Find My Mac",
      locks?.findMy ? (locks.findMy.value || locks.findMy.detail) : "confirm with seller",
      lockTone(locks?.findMy.state),
    ),
  ].join("");
  const stop = hasStopFactors()
    ? `<div class="stop-banner"><strong>STOP-FACTOR CONFIRMED</strong><span>${(locks?.stopFactors ?? []).map(escapeHtml).join(" · ")}</span></div>`
    : "";
  const findMyDetail = locks?.findMy?.detail
    ? `<p class="wizard-hint">${escapeHtml(locks.findMy.detail)}</p>`
    : "";
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Activation & Find My</h2>
    ${stop}
    ${rows}
    ${findMyDetail}
    ${Tip("If Find My / Activation Lock is on — walk away.")}
    <div class="wizard-findmy">
      <span>Find My confirmation</span>
      <div class="find-my-actions">
        ${Button({ label: "Open settings", tone: "ghost", action: "find-my-settings" })}
        ${Button({ label: "Signed out", tone: state.findMyConfirmation === "signedOut" ? "primary" : "ghost", action: "find-my-signed-out" })}
        ${Button({ label: "Still signed in", tone: state.findMyConfirmation === "signedIn" ? "danger" : "ghost", action: "find-my-signed-in" })}
        ${Button({ label: "Not checked", tone: state.findMyConfirmation === "unknown" ? "secondary" : "ghost", action: "find-my-unknown" })}
      </div>
    </div>
    ${state.locksError ? `<p class="wizard-note">Locks read failed: ${escapeHtml(state.locksError)}</p>` : ""}
    <p class="muted small">Profiles: ${locks?.configurationProfiles ?? "unavailable"} · context only, not proof of MDM.</p>`,
    "wizard-panel",
  );
  return WizardShell(
    "locks",
    body,
    {
      next: { nav: "static-specs" },
      tip: "Stop factors stay visible here — no separate walk-away screen.",
    },
    Detective("concerned", SpeechBubble("*ruff?*", "Any locks that block a clean handoff?")),
  );
}

/** W3 · Static specs */
export function StaticSpecsScreen(): string {
  const facts = state.hardware?.facts;
  const battery = state.internals?.battery;
  const storage = state.internals?.storage;
  const speed = storage?.speed;
  const memoryTest = state.memoryTest;
  const hwLoading = state.hardwareLoading;
  const intLoading = state.internalsLoading;
  const job = state.activeJob;
  const ssdRunning = job?.kind === "ssd";
  const ramRunning = job?.kind === "memory";
  const jobPct =
    job && job.totalBytes > 0
      ? Math.min(100, Math.round((job.completedBytes / job.totalBytes) * 100))
      : 0;
  const smartLabel = facts?.smartStatus ? `SMART ${facts.smartStatus}` : "SMART —";
  const wear = storage?.wearPercentage;
  const spare = storage?.availableSpare;
  const smartctlAvailable = Boolean(storage?.smartctlAvailable);
  const installingWear = Boolean(state.smartctlInstalling);

  const queue = state.specsQueue;
  const qSpeed = queue?.steps["ssd-speed"];
  const qRam = queue?.steps["ram-cells"];
  const qWear = queue?.steps["ssd-wear"];

  let ssdSpeedText: string;
  let ssdSpeedTone: Tone;
  if (ssdRunning || qSpeed === "running") {
    ssdSpeedText = `${job?.phase ?? "ssd"}… ${jobPct}%`;
    ssdSpeedTone = "active";
  } else if (speed?.completed) {
    ssdSpeedText = `${speed.readMbps} / ${speed.writeMbps} MB/s R/W`;
    ssdSpeedTone = "done";
  } else if (speed) {
    ssdSpeedText = `incomplete · ${speed.readMbps} / ${speed.writeMbps} MB/s`;
    ssdSpeedTone = "warn";
  } else if (qSpeed === "pending" || intLoading || !state.internals) {
    ssdSpeedText = qSpeed === "pending" ? "queued…" : "checking…";
    ssdSpeedTone = "active";
  } else if (qSpeed === "failed") {
    ssdSpeedText = "failed";
    ssdSpeedTone = "fail";
  } else {
    ssdSpeedText = "—";
    ssdSpeedTone = "todo";
  }

  let wearText: string;
  let wearTone: Tone;
  if (installingWear) {
    wearText = "installing smartctl…";
    wearTone = "active";
  } else if (wear != null) {
    wearText =
      spare != null
        ? `${wear}% used · spare ${spare}% · ${smartLabel}`
        : `${wear}% used · ${smartLabel}`;
    wearTone = wear >= 90 ? "fail" : wear >= 70 ? "warn" : "done";
  } else if (qWear === "running") {
    wearText = "reading…";
    wearTone = "active";
  } else if (qWear === "pending") {
    wearText = "queued…";
    wearTone = "todo";
  } else if (qWear === "skipped" || (!smartctlAvailable && state.internals)) {
    wearText = `needs smartctl · ${smartLabel}`;
    wearTone = "warn";
  } else if (qWear === "failed") {
    wearText = `unread · ${smartLabel}`;
    wearTone = "warn";
  } else if (intLoading || !state.internals) {
    wearText = "checking…";
    wearTone = "active";
  } else {
    wearText = `unknown · ${smartLabel}`;
    wearTone = "warn";
  }

  let ramText: string;
  let ramTone: Tone;
  if (memoryTest?.completed) {
    ramText =
      memoryTest.errors > 0
        ? `${memoryTest.errors} errors · ${memoryTest.durationMs} ms`
        : `0 errors · ${memoryTest.durationMs} ms`;
    ramTone = memoryTest.errors > 0 ? "fail" : "done";
  } else if (ramRunning || qRam === "running") {
    ramText = `${job?.phase ?? "memory"}… ${jobPct}%`;
    ramTone = "active";
  } else if (qRam === "pending" || ssdRunning || qSpeed === "running" || qSpeed === "pending") {
    ramText = "queued…";
    ramTone = "todo";
  } else if (memoryTest) {
    ramText = `incomplete · ${memoryTest.errors} errors`;
    ramTone = "warn";
  } else if (qRam === "failed") {
    ramText = "failed";
    ramTone = "fail";
  } else if (qRam === "done") {
    ramText = "finished";
    ramTone = "done";
  } else if (intLoading || !state.internals || queue?.running) {
    ramText = "checking…";
    ramTone = "active";
  } else {
    ramText = "queued…";
    ramTone = "todo";
  }

  const rows = [
    statusRow(
      "Model",
      facts?.modelName ?? (hwLoading ? "checking…" : state.hardwareError ? "unavailable" : "—"),
      facts?.modelName ? "done" : hwLoading ? "active" : "todo",
    ),
    statusRow("Chip", facts?.chip ?? (hwLoading ? "checking…" : "—"), facts?.chip ? "done" : "todo"),
    statusRow(
      "Memory",
      facts?.memoryGb != null ? `${facts.memoryGb} GB` : hwLoading ? "checking…" : "—",
      facts?.memoryGb != null ? "done" : "todo",
    ),
    statusRow(
      "SSD",
      facts?.ssdGb != null
        ? facts.ssdGb >= 1024
          ? `${facts.ssdGb / 1024} TB`
          : `${facts.ssdGb} GB`
        : hwLoading
          ? "checking…"
          : "—",
      facts?.ssdGb != null ? "done" : "todo",
    ),
    statusRow("SSD wear", wearText, wearTone),
    statusRow("SSD speed", ssdSpeedText, ssdSpeedTone),
    statusRow("RAM cells", ramText, ramTone),
    statusRow(
      "Battery",
      battery
        ? `${battery.cycles ?? "?"} cycles · ${battery.rawHealthPercent ?? battery.systemHealthPercent ?? "?"}%`
        : intLoading
          ? "checking…"
          : state.internalsError
            ? "unavailable"
            : "—",
      battery ? "done" : intLoading ? "active" : "todo",
    ),
  ].join("");
  const progress =
    ssdRunning || ramRunning
      ? `<div class="job-progress"><div><span>${ssdRunning ? "SSD speed" : "RAM cells"}</span><span>${jobPct}%</span></div><div class="timer-track"><i style="width:${jobPct}%"></i></div></div>`
      : "";
  const wearAction = !state.internals
    ? ""
    : installingWear
      ? `<div class="wizard-quick-tests">${Button({
          label: "Cancel install UI",
          tone: "ghost",
          action: "cancel-smartctl-install",
          className: "button--tiny",
        })}</div>`
      : wear == null
        ? `<div class="wizard-quick-tests">${
            smartctlAvailable
              ? Button({
                  label: "Re-read wear",
                  tone: "ghost",
                  action: "refresh-ssd-wear",
                  className: "button--tiny",
                })
              : Button({
                  label: "Install smartctl",
                  tone: "secondary",
                  action: "install-smartctl",
                  className: "button--tiny",
                })
          }</div>`
        : "";
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Static check finished</h2>
    ${rows}
    ${progress}
    ${wearAction}
    ${state.hardwareError ? `<p class="wizard-note">${escapeHtml(state.hardwareError)}</p>` : ""}`,
    "wizard-panel",
  );
  const scene = `<div class="wizard-scene">${Detective("search", SpeechBubble("*woof*", "Static specs are on the board!"))}<img class="mountain" src="/assets/mountain-quest.png" alt="" /></div>`;
  return WizardShell(
    "static-specs",
    body,
    { next: { nav: "speed" } },
    scene,
  );
}

/** W4 · Speed check idle */
export function SpeedCheckScreen(): string {
  const presets: Array<{ id: string; label: string; ms: number }> = [
    { id: "30s", label: "30s", ms: 30_000 },
    { id: "1", label: "1 min", ms: 60_000 },
    { id: "2", label: "2 min", ms: 120_000 },
    { id: "5", label: "5 min", ms: 300_000 },
    { id: "custom", label: "Custom", ms: 0 },
  ];
  const selectedMs = state.longDurationMs;
  const known = new Set([30_000, 60_000, 120_000, 300_000]);
  const chips = presets
    .map((preset) => {
      const selected =
        preset.id === "custom" ? !known.has(selectedMs) : selectedMs === preset.ms;
      return Chip(preset.label, selected, "speed-duration", {
        ms: String(preset.ms),
        preset: preset.id,
      });
    })
    .join("");
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Speed check</h2>
    <p class="wizard-copy">Pick how long to push CPU / GPU / memory. Check starts the run; charts open when samples arrive.</p>
    <div class="wizard-duration"><span>Duration</span><div class="chip-row">${chips}</div></div>
    <p class="wizard-hint">Full telemetry (temps, clocks, fans) starts when you open this step. macOS asks for admin once; later visits reuse it.</p>`,
    "wizard-panel",
  );
  return WizardShell(
    "speed",
    body,
    {
      check: { label: "Check", action: "start-speed-check" },
      next: { nav: "display" },
      tip: "Next skips the stress run.",
    },
    Detective("focused", SpeechBubble("*huff*", "Ready when you are.")),
  );
}

/** W4b · Speed results with charts */
export function SpeedResultsScreen(): string {
  const running = state.activeJob?.kind === "stress" || state.activeJob?.kind === "long-stress";
  const report = state.speedCheck;
  const targetMs = running
    ? (state.activeJob?.totalBytes ?? state.longDurationMs)
    : (report?.requestedDurationMs ?? state.longDurationMs);
  const elapsed = running
    ? (state.activeJob?.completedBytes ?? 0)
    : (report?.elapsedMs ?? 0);
  const sample = state.liveStressSample ?? report?.samples.at(-1) ?? state.liveStressSamples.at(-1) ?? null;
  const samples = report?.samples?.length
    ? report.samples
    : state.liveStressSamples.length
      ? state.liveStressSamples
      : sample
        ? [sample]
        : [];
  const hasRun = Boolean(report || running || samples.length);
  const [leftKind, rightKind] = pickCharts(samples);
  const progressPct = Math.min(100, targetMs > 0 ? (elapsed / targetMs) * 100 : 0);
  const stamp = running
    ? Stamp("RUNNING", "warn")
    : report
      ? Stamp(report.completed ? "COMPLETED" : "INCOMPLETE", report.completed ? "success" : "warn")
      : samples.length
        ? Stamp("PARTIAL", "warn")
        : Stamp("READY", "warn");
  const fanLabel = sample?.fanRpm == null ? "N/A" : `${Math.round(sample.fanRpm)} RPM`;
  const metrics = `<div class="live-metrics">
    <span>CPU <b>${sample?.cpuTemperatureC == null ? "N/A" : `${sample.cpuTemperatureC.toFixed(0)} °C`}</b></span>
    <span>GPU <b>${sample?.gpuTemperatureC == null ? "N/A" : `${sample.gpuTemperatureC.toFixed(0)} °C`}</b></span>
    <span>Clock <b>${sample?.cpuFrequencyGhz == null ? "N/A" : `${sample.cpuFrequencyGhz.toFixed(2)} GHz`}</b></span>
    <span>Fan <b>${fanLabel}</b></span>
  </div>
  <p class="wizard-hint">Thermal ${escapeHtml(sample?.thermalState ?? "—")} · ${samples.length} sample${samples.length === 1 ? "" : "s"}</p>`;
  const timeBar = `<div class="wizard-timebar">
    <div class="wizard-timebar__labels"><strong>${formatDuration(elapsed)}</strong><span>/ ${formatDuration(targetMs)}</span>${stamp}</div>
    <div class="timer-track"><i style="width:${progressPct}%"></i></div>
  </div>`;
  const result = report && !running
    ? `<div class="throttle-banner">${Stamp(report.completed ? "PASS SUMMARY" : "INCOMPLETE", report.completed ? "success" : "warn")}<span>CPU Δ ${report.cpuDegradationPercent?.toFixed(1) ?? "?"}% · GPU Δ ${report.gpuDegradationPercent?.toFixed(1) ?? "?"}% · ${escapeHtml(report.telemetryMode)} · ${report.samples.length} samples</span></div>`
    : "";
  const stop = running
    ? `<div class="wizard-stop">${Button({ label: "Stop", tone: "danger", action: "cancel-job" })}</div>`
    : "";
  const empty = `<p class="wizard-copy">No speed run on this visit yet.</p>
    <div class="wizard-advanced">${Button({ label: "Back to Check", tone: "secondary", nav: "speed" })}</div>
    <p class="wizard-hint">Open Speed check and press Check to start CPU / GPU samples. Next still skips.</p>`;
  const body = Panel(
    "SPEED CHECK",
    hasRun
      ? `${timeBar}<div class="charts">${Chart(leftKind, samples, durationAxisLabel(targetMs))}${Chart(rightKind, samples, durationAxisLabel(targetMs))}</div>${metrics}${result}${stop}`
      : empty,
    "wizard-panel",
  );
  return WizardShell(
    "speed-results",
    body,
    {
      back: "speed",
      next: { nav: "display" },
      tip: running ? "Stay with the Mac — a shutdown mid-run is itself a finding." : "Charts only plot measured samples.",
    },
    Detective("focused", SpeechBubble("*pant*", hasRun ? "Sprint logged." : "Nothing to chart yet.")),
  );
}

/** W5 · Display */
export function DisplayScreen(): string {
  const manual = ensureManual(state.manual);
  const viewed = manual.display.fillsViewed.length;
  const swatches = ["#111111", "#FFFFFF", "#E53935", "#4CAF50", "#3E7BD6", "#9E9E9E"]
    .map((color) => `<span class="wizard-swatch" style="background:${color}"></span>`)
    .join("");
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Display check</h2>
    <p class="wizard-copy">Press Check to flood the screen with solid colors. Watch for dead pixels, blotches and backlight bleed.</p>
    <div class="wizard-swatches">${swatches}</div>
    <p class="wizard-hint">${viewed} / ${FILL_COLORS.length} fills viewed</p>`,
    "wizard-panel",
  );
  return WizardShell(
    "display",
    body,
    {
      back: state.speedCheck ? "speed-results" : "speed",
      check: { label: "Check", action: "start-fill" },
      next: { nav: "controls" },
    },
    Detective("search", SpeechBubble("*sniff*", "Any dead pixels hiding?")),
  );
}

/** W5b · full-screen color cycle (Next advances color; last color returns to Display). */
export function DisplayFillWizardScreen(): string {
  const fill = FILL_COLORS[state.fillIndex] ?? FILL_COLORS[0];
  const step = `${state.fillIndex + 1} / ${FILL_COLORS.length}`;
  const isLast = state.fillIndex >= FILL_COLORS.length - 1;
  return `<main class="display-fill" style="background:${fill.color}" data-action="fill-next" data-fill="${escapeHtml(fill.name)}">
    <p class="display-fill__hint">${escapeHtml(step)} · ${escapeHtml(fill.name)} · Next for ${isLast ? "done" : "next color"} · Esc to finish</p>
    ${Button({ label: isLast ? "Done" : "Next", tone: "primary", action: "fill-next" })}
  </main>`;
}

/** W6 · Controls hub */
export function ControlsScreen(): string {
  const manual = ensureManual(state.manual);
  const kb = keyboardOverall(manual.keyboard);
  const pad = trackpadOverall(manual.trackpad);
  const ports = portsOverall(manual);
  const devices = manual.devices.filter((device) =>
    device.id === "camera" || device.id === "microphone" || device.id === "speakers",
  );
  const camMic = devices.length
    ? (devices.every((d) => d.status === "pass")
      ? "pass"
      : devices.some((d) => d.status === "fail")
        ? "fail"
        : devices.some((d) => d.status !== "notTested")
          ? "inProgress"
          : "notTested") as ManualStatus
    : "notTested";
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Manual controls checklist</h2>
    <p class="wizard-copy">Check opens a short tour — one item per screen. Exit returns here anytime.</p>
    ${statusRow("Keyboard", statusLabel(kb), statusToTone(kb))}
    ${statusRow("Trackpad", statusLabel(pad), statusToTone(pad))}
    ${statusRow("Ports", statusLabel(ports), statusToTone(ports))}
    ${statusRow("Camera & Mic", statusLabel(camMic), statusToTone(camMic))}
    <p class="wizard-hint">Or press Next to skip manual checks (not recommended at the seller).</p>`,
    "wizard-panel",
  );
  return WizardShell(
    "controls",
    body,
    {
      check: { label: "Check", nav: "keyboard" },
      next: { nav: "summary" },
    },
    Detective("search", SpeechBubble("*tap*", "Keys, trackpad, ports — one by one.")),
  );
}

export function KeyboardTourScreen(): string {
  const manual = ensureManual(state.manual);
  const keyboard = manual.keyboard;
  const rows = keyboardRows(keyboard.layout);
  const overall = keyboardOverall(keyboard);
  const stamp = overall === "pass"
    ? Stamp("KEYS OK", "success")
    : overall === "warn"
      ? Stamp("PARTIAL", "warn")
      : Stamp("KEYS", "warn");
  const body = Panel(
    "KEYBOARD",
    `<div class="wizard-tour wizard-tour--keyboard">
      <div>
        <div class="layout-toggle">
          <span>Layout</span>
          ${Chip("ANSI", keyboard.layout === "ansi", "keyboard-layout")}
          ${Chip("ISO", keyboard.layout === "iso", "keyboard-layout")}
          ${Button({ label: "Reset keys", tone: "ghost", action: "reset-keys", className: "button--tiny" })}
        </div>
        <div class="keyboard-map" tabindex="0" data-keyboard-map="true">${rows.map((row) => `<div class="keyboard-row">${row.map((code) => Key(keyLabel(code), keyTone(code), isWideKey(code), code)).join("")}</div>`).join("")}</div>
        <p class="muted small">Focus the map and press keys. Blur clears stuck highlights. ${escapeHtml(keyboard.reservedNotes[0] ?? "")}</p>
      </div>
      <div class="wizard-tour__side">
        <div><strong>${keyboard.pressedCodes.length} / ${keyboard.expectedCodes.length}</strong><span> keys seen · ${statusLabel(overall)}</span></div>
        ${stamp}
        <p class="wizard-hint">Looks OK when every expected key lights up. Sticky modifiers show as stuck highlights.</p>
      </div>
    </div>`,
    "wizard-panel",
  );
  return tourShell("keyboard", body, { label: "Next", nav: "trackpad" }, "controls");
}

export function TrackpadTourScreen(): string {
  const pad = ensureManual(state.manual).trackpad;
  const overall = trackpadOverall(pad);
  const stamp = overall === "pass"
    ? Stamp("TRACKPAD OK", "success")
    : overall === "fail"
      ? Stamp("TRACKPAD BAD", "danger")
      : Stamp("TRACKPAD", "warn");
  const seen = pad.observedEvents.length
    ? pad.observedEvents.map(escapeHtml).join(" · ")
    : "waiting for input…";
  const body = Panel(
    "TRACKPAD",
    `<p class="wizard-copy">Use the pad below — click, right-click, scroll, and Force click. Status rows update only from real gestures.</p>
    <div class="wizard-tour wizard-tour--trackpad">
      <div class="trackpad-stage">
        <div class="trackpad-surface" tabindex="0" data-trackpad-surface="true" role="application" aria-label="Trackpad test surface">
          <span class="trackpad-surface__label">Click · right-click · scroll · Force click</span>
          <span class="trackpad-surface__seen">${seen}</span>
        </div>
        <div class="trackpad-list">
          ${trackpadItem("click", "Click")}
          ${trackpadItem("rightClick", "Right click")}
          ${trackpadItem("scroll", "Scroll")}
          ${trackpadItem("forceClick", "Force click")}
        </div>
      </div>
      <div class="wizard-tour__side">${stamp}<p class="wizard-hint">Press harder for Force click (Force Touch). Rows mark only from the pad.</p></div>
    </div>`,
    "wizard-panel",
  );
  return tourShell("trackpad", body, { label: "Next", nav: "ports" }, "keyboard");
}

export function PortsTourScreen(): string {
  const manual = ensureManual(state.manual);
  const overall = portsOverall(manual);
  const body = Panel(
    "PORTS",
    `<div class="wizard-tour wizard-tour--ports">
      <div class="port-list">
        <div class="port-toolbar">
          ${Button({ label: state.manualLoading ? "Scanning…" : "Refresh discovery", tone: "secondary", action: "discover-ports", disabled: state.manualLoading })}
          <span class="muted small">Controllers help; you confirm each physical port.</span>
        </div>
        ${manual.ports.map((port) => `<button class="port-row" type="button" data-action="cycle-port" data-port-id="${escapeHtml(port.id)}"><div>${Pip(pipTone(port.status))}<strong>${escapeHtml(port.label)}</strong></div><span>${escapeHtml(portStatusText(port))}</span>${Checkbox(statusToTone(port.status))}</button>`).join("")}
        <p class="muted small">Overall ports &amp; devices: <strong>${statusLabel(overall)}</strong></p>
      </div>
      <div class="device-checks">
        <h3>Guided device checks</h3>
        ${manual.devices.map((device) => `<button data-action="device-check" data-device-id="${escapeHtml(device.id)}" type="button"><span class="device-check__label">${Checkbox(statusToTone(device.status))}${escapeHtml(device.label)}</span><span>${device.status === "notTested" ? "Run check →" : statusLabel(device.status)}</span></button>`).join("")}
        <p class="wizard-hint">Discovery alone is not a pass. Plug in a known-good device when you can.</p>
      </div>
    </div>`,
    "wizard-panel",
  );
  return tourShell("ports", body, { label: "Next", nav: "camera-mic" }, "trackpad");
}

export function CameraMicTourScreen(): string {
  const manual = ensureManual(state.manual);
  const devices = manual.devices.filter((device) =>
    device.id === "camera" || device.id === "microphone" || device.id === "speakers",
  );
  const body = Panel(
    "CAMERA & MIC",
    `<p class="wizard-copy">Preview camera and mic permissions. Refusal counts as not tested.</p>
    <div class="device-checks wizard-device-checks">
      ${devices.map((device) => `<button data-action="device-check" data-device-id="${escapeHtml(device.id)}" type="button"><span class="device-check__label">${Checkbox(statusToTone(device.status))}${escapeHtml(device.label)}</span><span>${device.status === "notTested" ? "Run check →" : statusLabel(device.status)}</span></button>`).join("")}
    </div>
    <p class="wizard-hint">Camera/mic permission denial is recorded as not tested, not a fail. Confirm speakers by ear.</p>`,
    "wizard-panel",
  );
  return tourShell("camera-mic", body, { label: "Done", nav: "controls" }, "ports");
}

/** W7 · Summary */
export function SummaryScreen(): string {
  const verdict = state.verdict;
  const tone = stampTone(verdict.kind);
  const battery = state.internals?.battery;
  const softFlags: string[] = [];
  if ((verdict.stopFactors || []).length) {
    softFlags.push(`Stop factors: ${verdict.stopFactors.join(", ")}`);
  }
  if (state.findMyConfirmation === "unknown") {
    softFlags.push("Find My still needs seller confirmation");
  }
  if (battery?.rawHealthPercent != null && battery.rawHealthPercent < 90) {
    softFlags.push(`Battery raw health ${battery.rawHealthPercent}% (< 90)`);
  }
  const grouped = new Map<string, typeof verdict.rows>();
  for (const row of verdict.rows) {
    const section = row.id.includes("lock") || row.id === "activation" || row.id === "mdm" || row.id === "dep" || row.id === "findMy"
      ? "Identity & locks"
      : row.id.includes("stress") || row.id === "display" || row.id === "keyboard" || row.id === "ports"
        ? "Live checks"
        : "Hardware";
    const list = grouped.get(section) ?? [];
    list.push(row);
    grouped.set(section, list);
  }
  const sections = ["Identity & locks", "Hardware", "Live checks"]
    .map((title) => {
      const rows = (grouped.get(title) ?? []).slice(0, 6);
      if (rows.length === 0) return "";
      return `<div class="wizard-summary-section"><h3>${title}</h3>${rows.map((row) => statusRow(row.check, `${row.found} · ${row.statusLabel}`, rowTone(row.status))).join("")}</div>`;
    })
    .join("");
  const flags = softFlags.length
    ? `<div class="wizard-soft-flags"><strong>Soft flags</strong><ul>${softFlags.map((flag) => `<li>${escapeHtml(flag)}</li>`).join("")}</ul></div>`
    : `<p class="wizard-hint">No soft flags right now.</p>`;
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Preliminary verdict</h2>
    <div class="wizard-summary-hero">${Stamp(verdict.stamp || "CAUTION", tone)}<strong>Score  ${verdict.score.score} / 100</strong></div>
    <p class="wizard-copy">${escapeHtml(verdict.summary)}</p>
    ${flags}
    ${sections || `<p class="wizard-hint">${escapeHtml(verdict.explanation || "Open the report for the full table.")}</p>`}`,
    "wizard-panel",
  );
  const scene = `<div class="wizard-scene">${Detective("search", SpeechBubble("*woof*", "Here's the sniff so far."))}<img class="mountain" src="/assets/mountain-quest.png" alt="" /></div>`;
  return WizardShell(
    "summary",
    body,
    { next: { label: "To report", nav: "report" } },
    scene,
  );
}

/** W8 · Report */
export function ReportScreen(): string {
  const verdict = state.finalVerdict ?? state.verdict;
  const tone = stampTone(verdict.kind);
  const meta = state.hardware?.facts;
  const model = meta?.modelName ?? "MacBook";
  const chip = meta?.chip ?? "—";
  const body = Panel(
    "",
    `<h2 class="wizard-body__heading">Final report pack</h2>
    <div class="wizard-summary-hero">${Stamp(verdict.stamp || "CAUTION", tone)}</div>
    <p class="wizard-copy">${escapeHtml(model)} · ${escapeHtml(chip)} · inspected just now</p>
    <p class="wizard-note">Serial included in exports — treat as personal data</p>
    <div class="wizard-export-grid">
      <div class="wizard-export-card"><h3>HTML report</h3><p>Self-contained file for sharing offline.</p>${Button({ label: "Export HTML", tone: "secondary", action: "export-html" })}</div>
      <div class="wizard-export-card"><h3>Print / PDF</h3><p>System print dialog → Save as PDF.</p>${Button({ label: "Print", tone: "secondary", action: "print-report" })}</div>
      <div class="wizard-export-card"><h3>Session JSON</h3><p>Resume or archive this inspection.</p>${Button({ label: "Save JSON", tone: "secondary", action: "save-session" })}</div>
    </div>
    <p class="wizard-hint">No network upload. Files stay where you save them. Done returns to Serial.</p>`,
    "wizard-panel",
  );
  return WizardShell(
    "report",
    body,
    {
      next: { label: "Done", action: "wizard-done" },
      tip: "Serial is personal data — share only with people you trust.",
    },
    Detective("idle", SpeechBubble("*wag*", "Pack it up — sniff complete!")),
  );
}
