import { describe, expect, it } from "vitest";
import { evaluateVerdict, nextActionRoute } from "./verdict";
import { emptyProjection, emptyVerdict, initialPromise, state, type AppState } from "./store";
import type { HardwareReport, LockReport, ManualTestReport } from "./types";
import { defaultManualReport } from "./manual-state";

function blankState(): AppState {
  return {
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
    longDurationPreset: "15" as const,
    longDurationMs: 900_000,
    sessionDirty: false,
    liveStressSamples: [],
    advancedTelemetry: true,
    smartctlInstalling: false,
    specsQueue: null,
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
    verdict: emptyVerdict(),
    finalVerdict: emptyVerdict(),
    projection: emptyProjection(),
  };
}

function cleanLocks(): LockReport {
  const clean = {
    state: "clean" as const,
    value: "Off",
    detail: "fixture",
    source: "test",
  };
  return {
    activationLock: { ...clean, value: "Off" },
    findMy: { ...clean, value: "Signed out" },
    mdm: { ...clean, value: "Not enrolled" },
    dep: { ...clean, value: "Not enrolled" },
    configurationProfiles: 0,
    stopFactors: [],
    sources: ["test"],
    limitations: [],
  };
}

function hardware(): HardwareReport {
  return {
    facts: {
      modelIdentifier: "Mac14,6",
      modelName: "MacBook Pro",
      modelNumber: "Z17H",
      chip: "Apple M2 Max",
      cpuCores: 12,
      gpuCores: 38,
      memoryGb: 32,
      ssdGb: 1024,
      ssdBytes: 1_000_000_000_000,
      storageDevice: "APPLE SSD",
      smartStatus: "Verified",
      systemSerial: "TESTSERIAL1",
      activationLockStatus: "Disabled",
    },
    comparisons: [
      { field: "model", promised: "MacBook Pro", actual: "MacBook Pro", status: "match" },
      { field: "chip", promised: "M2 Max", actual: "Apple M2 Max", status: "match" },
      { field: "memory", promised: "32 GB", actual: "32 GB", status: "match" },
      { field: "ssd", promised: "1 TB", actual: "1024 GB", status: "match" },
    ],
    catalogVersion: 1,
    catalogStatus: "knownConfiguration",
    sources: ["test"],
    limitations: [],
  };
}

function completeManual(): ManualTestReport {
  const manual = defaultManualReport();
  manual.display = {
    fillsViewed: ["Red", "Green", "Blue", "White", "Black"],
    deadPixels: "pass",
    blotches: "pass",
    backlight: "pass",
    notes: null,
  };
  manual.keyboard.pressedCodes = [...manual.keyboard.expectedCodes];
  manual.trackpad.click = "pass";
  manual.trackpad.rightClick = "pass";
  manual.trackpad.scroll = "pass";
  manual.trackpad.forceClick = "pass";
  for (const port of manual.ports) port.status = "pass";
  for (const device of manual.devices) device.status = "pass";
  return manual;
}

describe("evaluateVerdict", () => {
  it("is deterministic for an empty session", () => {
    const a = evaluateVerdict(blankState());
    const b = evaluateVerdict(blankState());
    expect(a).toEqual(b);
    expect(a.kind).toBe("incomplete");
    expect(a.stamp).toBe("NOT A VERDICT");
    expect(a.firstIncomplete).toBe("locks");
    expect(nextActionRoute(a.firstIncomplete)).toBe("locks");
  });

  it("marks walk away when stop-factors are present", () => {
    const current = blankState();
    current.hardware = hardware();
    current.locks = {
      ...cleanLocks(),
      activationLock: {
        state: "stop",
        value: "ON — STOP",
        detail: "fixture",
        source: "test",
      },
      stopFactors: ["activationLock"],
    };
    const verdict = evaluateVerdict(current);
    expect(verdict.kind).toBe("walkAway");
    expect(verdict.longStressAllowed).toBe(false);
    expect(verdict.rows.some((row) => row.id === "speedCheck" && row.status === "skipped")).toBe(true);
  });

  it("looks good when basics and manual checks pass", () => {
    const current = blankState();
    current.hardware = hardware();
    current.serialReport = {
      system: "TESTSERIAL1",
      case: "TESTSERIAL1",
      boxSticker: null,
      promised: "TESTSERIAL1",
      status: "match",
      coverageUrl: null,
    };
    current.locks = cleanLocks();
    current.findMyConfirmation = "signedOut";
    current.internals = {
      battery: {
        cycles: 139,
        condition: "Good",
        systemHealthPercent: 91,
        rawHealthPercent: 86,
        designCapacityMah: 10000,
        fullChargeCapacityMah: 8600,
        currentCapacityMah: 7000,
        serviceRequired: false,
        promisedCyclesMax: 300,
        cycleStatus: "withinPromise",
        sources: [],
        limitations: [],
      },
      storage: {
        wearPercentage: null,
        availableSpare: null,
        smartctlAvailable: false,
        speed: {
          bytesWritten: 64 * 1024 * 1024,
          readMbps: 5000,
          writeMbps: 4500,
          durationMs: 1000,
          completed: true,
          limitations: [],
        },
        sources: [],
        limitations: [],
      },
      memory: {
        sizeGb: 32,
        memoryType: "LPDDR5",
        manufacturer: "Hynix",
        sources: [],
        limitations: [],
      },
      warnings: [],
    };
    current.memoryTest = {
      bytesTested: 64 * 1024 * 1024,
      patterns: 12,
      errors: 0,
      durationMs: 100,
      completed: true,
      limitations: [],
    };
    current.speedCheck = {
      requestedDurationMs: 60000,
      elapsedMs: 60000,
      completed: true,
      samples: [],
      cpuDegradationPercent: 2,
      gpuDegradationPercent: 1,
      telemetryMode: "basic",
      limitations: [],
    };
    current.manual = completeManual();

    const verdict = evaluateVerdict(current);
    expect(verdict.kind).toBe("looksGood");
    expect(verdict.stamp).toBe("BUY?");
    expect(verdict.score.score).toBe(95);
    expect(verdict.score.deductions.some((item) => item.reason.includes("unknown SSD wear"))).toBe(true);
    expect(verdict.firstIncomplete).toBe("report");
  });

  it("never treats unknown locks as pass", () => {
    const current = blankState();
    current.hardware = hardware();
    current.locks = {
      ...cleanLocks(),
      findMy: {
        state: "unknown",
        value: "Not confirmed",
        detail: "fixture",
        source: "test",
      },
    };
    const verdict = evaluateVerdict(current);
    expect(verdict.kind).toBe("incomplete");
    expect(verdict.rows.find((row) => row.id === "findMy")?.status).toBe("unknown");
  });

  it("includes a speed-check unknown row when not run", () => {
    const current = blankState();
    current.hardware = hardware();
    current.locks = cleanLocks();
    const verdict = evaluateVerdict(current, true);
    expect(verdict.rows.some((row) => row.id === "speedCheck" && row.status === "unknown")).toBe(true);
    expect(verdict.firstIncomplete).toBe("staticSpecs");
  });
});

describe("store smoke", () => {
  it("keeps the live store importable", () => {
    expect(state.route).toBeTruthy();
  });
});
