import { describe, expect, it } from "vitest";
import { hasStopFactors, resetInspection, state } from "./store";

describe("store", () => {
  it("exposes stop-factor helper and reset clears verdict cache", () => {
    expect(hasStopFactors()).toBe(false);
    state.verdict.stamp = "TEMP";
    resetInspection();
    expect(state.verdict.stamp).toBe("NOT A VERDICT");
    expect(state.finalVerdict.stamp).toBe("NOT A VERDICT");
    expect(state.projection.quests).toEqual([]);
    expect(state.route).toBe("serial");
  });
});
