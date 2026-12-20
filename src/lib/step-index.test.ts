import { describe, expect, it } from "vitest";
import { stepIndex } from "./step-index";

describe("stepIndex", () => {
  it("keeps a valid saved step", () => {
    expect(stepIndex("2", 4)).toBe(2);
  });
  it("clamps negative, fractional and too-large values", () => {
    expect(stepIndex("-1", 4)).toBe(0);
    expect(stepIndex("1.5", 4)).toBe(1);
    expect(stepIndex("99", 4)).toBe(3);
  });
  it("falls back to the first step for missing or unreadable values", () => {
    expect(stepIndex(null, 4)).toBe(0);
    expect(stepIndex("", 4)).toBe(0);
    expect(stepIndex("abc", 4)).toBe(0);
  });
});
