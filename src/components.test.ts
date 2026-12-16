import { describe, expect, it } from "vitest";
import { Checkbox, escapeHtml, Field } from "./components";

describe("components", () => {
  it("escapes user-controlled attribute content", () => {
    const field = Field({
      label: "Serial",
      name: "serial",
      value: '\"><img src=x onerror=alert(1)>',
    });
    expect(field).not.toContain("<img");
    expect(field).toContain("&quot;&gt;&lt;img");
  });

  it("escapes option text", () => {
    expect(escapeHtml("< 300 & \"ok\"")).toBe("&lt; 300 &amp; &quot;ok&quot;");
  });

  it("renders distinct check states", () => {
    expect(Checkbox("done")).toContain("✓");
    expect(Checkbox("todo")).not.toContain("✓");
    expect(Checkbox("fail")).toContain("checkbox--fail");
  });
});
