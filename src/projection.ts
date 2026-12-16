import type { AppState } from "./store";
import { evaluateVerdict, type Verdict } from "./verdict";

export type QuestTone = "done" | "active" | "todo" | "warn" | "fail";

export interface QuestRow {
  id: string;
  name: string;
  result: string;
  tone: QuestTone;
  nav: string;
  complete: boolean;
}

export interface UiHints {
  hardwareLoading?: boolean;
  locksLoading?: boolean;
  internalsLoading?: boolean;
  stressRunning?: boolean;
}

export interface SessionProjection {
  preliminary: Verdict;
  finalReport: Verdict;
  quests: QuestRow[];
  stopped: boolean;
  tip: string;
  speech: string;
  primaryAction: string;
  primaryLabel: string;
  pips: string[];
}

/** Browser/dev fallback — desktop must use Tauri `evaluate_projection`. */
export function projectLocal(state: AppState, hints: UiHints = {}): SessionProjection {
  const preliminary = evaluateVerdict(state, false);
  const finalReport = evaluateVerdict(state, true);
  const stopped = (state.locks?.stopFactors.length ?? 0) > 0;
  const quests = localQuests(state, hints, stopped);
  return {
    preliminary,
    finalReport,
    quests,
    stopped,
    tip: stopped
      ? "Stop-factor found. Speed check is blocked on purpose."
      : "Only completed checks can turn green. Unknown is never clean.",
    speech: stopped ? "Hold on — I've found a leash!" : "I've found this Mac's real specs!",
    primaryAction: stopped ? "walk-away" : "continue-inspection",
    primaryLabel: stopped ? "See stop factors →" : "Continue Inspection",
    pips: [
      "green",
      stopped ? "yellow" : quests.find((quest) => quest.id === "locks")?.complete ? "green" : "off",
      quests.find((quest) => quest.id === "staticSpecs")?.complete ? "green" : "off",
      quests.find((quest) => quest.id === "speedCheck")?.complete ? "green" : "off",
      ["display", "keyboard", "ports"].every((id) => quests.find((quest) => quest.id === id)?.complete)
        ? "green"
        : "off",
    ],
  };
}

function localQuests(state: AppState, hints: UiHints, stopped: boolean): QuestRow[] {
  const hardwareLoading = hints.hardwareLoading ?? state.hardwareLoading;
  const locksLoading = hints.locksLoading ?? state.locksLoading;
  const internalsLoading = hints.internalsLoading ?? state.internalsLoading;
  const stressRunning = hints.stressRunning ?? (
    state.activeJob?.kind === "stress" || state.activeJob?.kind === "long-stress"
  );

  const hardware: QuestRow = hardwareLoading
    ? { id: "hardware", name: "Hardware", result: "Checking hardware…", tone: "active", nav: "static-specs", complete: false }
    : !state.hardware
      ? { id: "hardware", name: "Hardware", result: "Not checked", tone: "todo", nav: "static-specs", complete: false }
      : {
          id: "hardware",
          name: "Hardware",
          result: `${state.hardware.comparisons.filter((item) => item.status === "match").length}/${state.hardware.comparisons.length} fields match`,
          tone: state.hardware.comparisons.some((item) => item.status === "mismatch") ? "fail" : "done",
          nav: "static-specs",
          complete: state.hardware.comparisons.some((item) => item.status === "match"),
        };

  const locks: QuestRow = stopped
    ? { id: "locks", name: "Locks", result: `STOP · ${(state.locks?.stopFactors ?? []).join(" · ")}`, tone: "fail", nav: "locks", complete: false }
    : locksLoading
      ? { id: "locks", name: "Locks", result: "Checking locks…", tone: "active", nav: "locks", complete: false }
      : !state.locks
        ? { id: "locks", name: "Locks", result: "Not checked", tone: "todo", nav: "locks", complete: false }
        : {
            id: "locks",
            name: "Locks",
            result: [state.locks.activationLock, state.locks.findMy, state.locks.mdm, state.locks.dep].every((check) => check.state === "clean")
              ? "serial compared · locks clean"
              : "Find My confirmation needed",
            tone: [state.locks.activationLock, state.locks.findMy, state.locks.mdm, state.locks.dep].every((check) => check.state === "clean") ? "done" : "active",
            nav: "locks",
            complete: [state.locks.activationLock, state.locks.findMy, state.locks.mdm, state.locks.dep].every((check) => check.state === "clean"),
          };

  const benchmarksDone = Boolean(
    state.internals?.battery
      && state.internals.memory
      && state.internals.storage.speed?.completed
      && state.memoryTest?.completed,
  );
  const staticSpecs: QuestRow = internalsLoading
    ? { id: "staticSpecs", name: "Static specs", result: "Checking battery & memory…", tone: "active", nav: "static-specs", complete: false }
    : !state.internals
      ? { id: "staticSpecs", name: "Static specs", result: "Not checked", tone: "todo", nav: "static-specs", complete: false }
      : {
          id: "staticSpecs",
          name: "Static specs",
          result: `${state.internals.battery?.cycles ?? "?"} cycles · ${benchmarksDone ? "SSD/RAM tested" : "benchmarks pending"}`,
          tone: state.internals.battery?.cycleStatus === "abovePromise" ? "warn" : benchmarksDone ? "done" : "active",
          nav: "static-specs",
          complete: benchmarksDone,
        };

  const speed: QuestRow = stopped
    ? { id: "speedCheck", name: "Speed check", result: "blocked — stop-factor", tone: "fail", nav: "summary", complete: false }
    : stressRunning
      ? { id: "speedCheck", name: "Speed check", result: "CPU + GPU running…", tone: "active", nav: "speed", complete: false }
      : !state.speedCheck
        ? { id: "speedCheck", name: "Speed check", result: "Not run", tone: "todo", nav: "speed", complete: false }
        : {
            id: "speedCheck",
            name: "Speed check",
            result: `${Math.round(state.speedCheck.requestedDurationMs / 1000)} s · ${state.speedCheck.telemetryMode} · ${state.speedCheck.cpuDegradationPercent?.toFixed(0) ?? "?"}% CPU delta`,
            tone: state.speedCheck.completed ? "done" : "warn",
            nav: "speed",
            complete: state.speedCheck.completed,
          };

  return [
    hardware,
    locks,
    staticSpecs,
    speed,
    { id: "display", name: "Display", result: state.manual ? "checked" : "not tested", tone: state.manual ? "active" : "todo", nav: "display", complete: false },
    { id: "keyboard", name: "Keyboard", result: state.manual ? "checked" : "not tested", tone: state.manual ? "active" : "todo", nav: "controls", complete: false },
    { id: "ports", name: "Ports", result: state.manual ? "checked" : "not tested", tone: state.manual ? "active" : "todo", nav: "controls", complete: false },
  ];
}
