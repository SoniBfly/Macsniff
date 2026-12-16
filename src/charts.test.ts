import { describe, expect, it } from "vitest";
import { chartPolyline, chartUnit, pickCharts } from "./charts";
import type { TelemetrySample } from "./types";

function sample(partial: Partial<TelemetrySample> & { elapsedMs: number }): TelemetrySample {
  return {
    cpuScore: 100,
    gpuScore: 80,
    thermalState: "nominal",
    cpuTemperatureC: null,
    gpuTemperatureC: null,
    cpuFrequencyGhz: null,
    gpuFrequencyGhz: null,
    ...partial,
  };
}

describe("charts", () => {
  it("falls back to throughput and thermal when advanced metrics are missing", () => {
    const samples = [sample({ elapsedMs: 0 }), sample({ elapsedMs: 1000, cpuScore: 90 })];
    expect(pickCharts(samples)).toEqual(["throughput", "thermal"]);
    expect(chartPolyline("throughput", samples).length).toBeGreaterThan(0);
    expect(chartUnit("temperature", samples)).toBe("N/A");
  });

  it("uses temperature and clock when samples include them", () => {
    const samples = [
      sample({ elapsedMs: 0, cpuTemperatureC: 40, cpuFrequencyGhz: 3.1 }),
      sample({ elapsedMs: 1000, cpuTemperatureC: 70, cpuFrequencyGhz: 2.8, thermalState: "fair" }),
    ];
    expect(pickCharts(samples)).toEqual(["temperature", "clock"]);
    expect(chartUnit("temperature", samples)).toContain("°C");
    expect(chartUnit("clock", samples)).toContain("GHz");
  });
});
