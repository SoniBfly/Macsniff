import { describe, expect, it } from "vitest";
import { applySessionDto, toPromiseDto, toSessionDto } from "./session";
import { initialPromise, state } from "./store";
import type { InspectionSessionDto } from "./types";

describe("session DTO", () => {
  it("converts seller fields when present", () => {
    const dto = toPromiseDto({
      ...initialPromise,
      model: 'MacBook Pro 16" (2023)',
      chip: "M2 Max · 12 CPU / 38 GPU",
      memory: "32 GB",
      ssd: "1 TB",
      cycles: "< 300",
      price: "165 000 ₽",
      serial: " TEST12345 ",
      listingUrl: "https://example.test/item",
    });
    expect(dto).toEqual({
      model: 'MacBook Pro 16" (2023)',
      chip: "M2 Max · 12 CPU / 38 GPU",
      memoryGb: 32,
      ssdGb: 1024,
      batteryCyclesMax: 300,
      price: "165 000 ₽",
      serial: "TEST12345",
      listingUrl: "https://example.test/item",
    });
  });

  it("does not turn unspecified values into matches or zeroes", () => {
    const dto = toPromiseDto({ ...initialPromise, serial: "", cycles: "Not specified", listingUrl: "" });
    expect(dto.serial).toBeNull();
    expect(dto.batteryCyclesMax).toBeNull();
    expect(dto.listingUrl).toBeNull();
  });

  it("round-trips conveyor session values", () => {
    state.promise = { ...initialPromise, serial: "CASE12345" };
    state.caseSerial = "CASE12345";
    state.boxSerial = "BOX12345";
    state.route = "locks";
    const dto = toSessionDto(state);
    expect(dto.schemaVersion).toBe(2);
    expect(dto.currentScreen).toBe("locks");
    applySessionDto(state, structuredClone(dto));
    expect(toSessionDto(state)).toEqual(dto);
  });

  it("accepts schema 1 payloads on the TypeScript side", () => {
    applySessionDto(state, {
      schemaVersion: 1,
      promise: {},
      currentScreen: "passport",
    } as InspectionSessionDto);
    expect(state.route).toBe("locks");
  });

  it("folds legacy quickStress/longStress into speedCheck on load", () => {
    applySessionDto(state, {
      schemaVersion: 2,
      promise: {
        model: null,
        chip: null,
        memoryGb: null,
        ssdGb: null,
        batteryCyclesMax: null,
        price: null,
        serial: null,
        listingUrl: null,
      },
      currentScreen: "speedCheck",
      quickStress: {
        requestedDurationMs: 60_000,
        elapsedMs: 60_000,
        completed: true,
        samples: [],
        cpuDegradationPercent: 1,
        gpuDegradationPercent: 1,
        telemetryMode: "basic",
        limitations: [],
      },
    });
    expect(state.speedCheck?.completed).toBe(true);
    expect(toSessionDto(state).speedCheck?.completed).toBe(true);
    expect(toSessionDto(state).quickStress).toBeUndefined();
  });

  it("rejects an unsupported schema", () => {
    expect(() => applySessionDto(state, { schemaVersion: 99 } as InspectionSessionDto)).toThrow("Unsupported session schema");
  });
});
