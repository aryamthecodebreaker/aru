import { describe, expect, it } from "vitest";
import { scaleOf, staysOverFullscreen, stepScale } from "./look";

describe("notch size", () => {
  it("reads the saved size, within the limits", () => {
    expect(scaleOf(undefined)).toBe(100);
    expect(scaleOf("")).toBe(100);
    expect(scaleOf("1.15")).toBe(115);
    expect(scaleOf("9")).toBe(130);
    expect(scaleOf("0.1")).toBe(80);
    expect(scaleOf("big")).toBe(100);
  });

  it("steps by 5% and stops at the ends", () => {
    expect(stepScale(100, 1)).toBe(105);
    expect(stepScale(100, -1)).toBe(95);
    expect(stepScale(130, 1)).toBe(130);
    expect(stepScale(80, -1)).toBe(80);
  });

  it("goes to the nearest step from a size between two", () => {
    expect(stepScale(93, 1)).toBe(95);
    expect(stepScale(93, -1)).toBe(90);
  });
});

it("keeps the notch over full screen by default only on Mac and honours the switch", () => {
  expect(staysOverFullscreen(undefined, true)).toBe(true);
  expect(staysOverFullscreen(undefined, false)).toBe(false);
  for (const mac of [true, false]) {
    expect(staysOverFullscreen("0", mac)).toBe(false);
    expect(staysOverFullscreen("1", mac)).toBe(true);
  }
});
