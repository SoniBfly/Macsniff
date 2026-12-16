import { describe, expect, it } from "vitest";
import { buildReportHtml, SERIAL_WARNING } from "./report";
import { initialPromise, type AppState } from "./store";
import { evaluateVerdict } from "./verdict";

function blankState(): AppState {
  return {
    route: "report",
    promise: { ...initialPromise, serial: "TESTSERIAL1" },
    hardware: {
      facts: {
        modelIdentifier: "Mac14,6",
        modelName: "MacBook Pro",
        modelNumber: "Z17H",
        chip: "Apple M2 Max",
        cpuCores: 12,
        gpuCores: 38,
        memoryGb: 32,
        ssdGb: 1024,
        ssdBytes: null,
        storageDevice: null,
        smartStatus: null,
        systemSerial: "TESTSERIAL1",
        activationLockStatus: "Disabled",
      },
      comparisons: [
        { field: "model", promised: "MacBook Pro", actual: "MacBook Pro", status: "match" },
      ],
      catalogVersion: 1,
      catalogStatus: "knownConfiguration",
      sources: ["fixture"],
      limitations: ["Fixture limitation"],
    },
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
    longDurationPreset: "15",
    longDurationMs: 900_000,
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
    verdict: null as unknown as AppState["verdict"],
    finalVerdict: null as unknown as AppState["finalVerdict"],
    projection: null as unknown as AppState["projection"],
  };
}

function stateWithVerdict(): AppState {
  const current = blankState();
  current.verdict = evaluateVerdict(current, false);
  current.finalVerdict = evaluateVerdict(current, true);
  current.projection = {
    preliminary: current.verdict,
    finalReport: current.finalVerdict,
    quests: [],
    stopped: false,
    tip: "",
    speech: "",
    primaryAction: "continue-inspection",
    primaryLabel: "Continue",
    pips: ["green", "off", "off", "off", "off"],
  };
  return current;
}

describe("buildReportHtml", () => {
  it("embeds styles and serial privacy warning without external URLs", () => {
    const html = buildReportHtml(stateWithVerdict());
    expect(html.startsWith("<!DOCTYPE html>")).toBe(true);
    expect(html).toContain("<style>");
    expect(html).toContain(SERIAL_WARNING);
    expect(html).toContain("TESTSERIAL1");
    expect(html).toContain("INSPECTION");
    expect(html).not.toMatch(/https?:\/\//i);
    expect(html).not.toContain("src=\"/");
  });
});
