import { describe, expect, it } from "vitest";
import { nextRoute, parseRoute, previousRoute, routeHash, wizardStep } from "./router";

describe("router", () => {
  it("parses hashes and falls back safely", () => {
    expect(parseRoute("#/static-specs")).toBe("static-specs");
    expect(parseRoute("#/display-fill?color=red")).toBe("display-fill");
    expect(parseRoute("not-a-route")).toBe("serial");
  });

  it("redirects legacy 01→09 hashes into the conveyor", () => {
    expect(parseRoute("#/promise")).toBe("serial");
    expect(parseRoute("#/passport")).toBe("locks");
    expect(parseRoute("#/quick-stress")).toBe("speed");
    expect(parseRoute("#/final")).toBe("report");
  });

  it("builds canonical route hashes", () => {
    expect(routeHash("speed")).toBe("#/speed");
  });

  it("walks the main flow without leaving its bounds", () => {
    expect(nextRoute("serial")).toBe("locks");
    expect(nextRoute("summary")).toBe("report");
    expect(nextRoute("report")).toBe("report");
    expect(previousRoute("report")).toBe("summary");
    expect(previousRoute("serial")).toBe("serial");
  });

  it("handles speed/display/tour branches", () => {
    expect(nextRoute("speed-results")).toBe("display");
    expect(previousRoute("speed-results")).toBe("speed");
    expect(nextRoute("keyboard")).toBe("trackpad");
    expect(nextRoute("camera-mic")).toBe("controls");
    expect(previousRoute("ports")).toBe("controls");
    expect(wizardStep("serial")).toBe(1);
    expect(wizardStep("summary")).toBe(7);
    expect(wizardStep("report")).toBeNull();
  });
});
