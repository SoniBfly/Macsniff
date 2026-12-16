import { describe, expect, it } from "vitest";
import {
  aggregateStatus,
  cycleManualStatus,
  defaultManualReport,
  displayOverall,
  keyboardOverall,
  mergeDiscoveredPorts,
} from "./manual-state";

describe("manual state helpers", () => {
  it("never auto-passes an unmarked display", () => {
    const report = defaultManualReport();
    report.display.fillsViewed = ["Red", "Green", "Blue", "White", "Black"];
    expect(displayOverall(report.display)).toBe("notTested");
  });

  it("cycles observation status through the checklist", () => {
    expect(cycleManualStatus("notTested")).toBe("pass");
    expect(cycleManualStatus("pass")).toBe("warn");
    expect(cycleManualStatus("warn")).toBe("fail");
    expect(cycleManualStatus("fail")).toBe("notTested");
  });

  it("keeps keyboard in progress until enough keys are seen", () => {
    const report = defaultManualReport();
    report.keyboard.pressedCodes = report.keyboard.expectedCodes.slice(0, 8);
    expect(keyboardOverall(report.keyboard)).toBe("inProgress");
    report.keyboard.pressedCodes = [...report.keyboard.expectedCodes];
    expect(keyboardOverall(report.keyboard)).toBe("pass");
  });

  it("preserves user port marks when discovery refreshes", () => {
    const current = defaultManualReport();
    current.ports[0].status = "pass";
    current.ports[0].notes = "dock confirmed";
    const discovered = defaultManualReport();
    discovered.ports[0].detectionHint = "controller present";
    discovered.sources = ["system_profiler"];
    const merged = mergeDiscoveredPorts(current, discovered);
    expect(merged.ports[0].status).toBe("pass");
    expect(merged.ports[0].notes).toBe("dock confirmed");
    expect(merged.ports[0].detectionHint).toBe("controller present");
    expect(merged.sources).toEqual(["system_profiler"]);
  });

  it("lets fail dominate aggregated status", () => {
    expect(aggregateStatus(["pass", "fail", "warn"])).toBe("fail");
    expect(aggregateStatus(["pass", "pass"])).toBe("pass");
    expect(aggregateStatus(["notTested", "notTested"])).toBe("notTested");
  });
});
