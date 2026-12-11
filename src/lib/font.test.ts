import { describe, expect, it } from "vitest";
import { fontCss, fontDetail, weightName } from "./font";

const f = { family: "Inter", px: 16, weight: 600, italic: false, sample: "Hello" };

describe("font finder text", () => {
  it("names weights", () => {
    expect(weightName(400)).toBe("Regular");
    expect(weightName(590)).toBe("Semibold");
    expect(weightName(1000)).toBe("Black");
  });
  it("describes a font", () => {
    expect(fontDetail(f)).toBe("16px · Semibold");
    expect(fontDetail({ ...f, px: null, weight: null, italic: true })).toBe("Italic");
  });
  it("writes CSS", () => {
    expect(fontCss(f)).toBe('font-family: "Inter"; font-size: 16px; font-weight: 600;');
    expect(fontCss({ ...f, family: "serif", weight: 400, px: null })).toBe("font-family: serif;");
  });
});
