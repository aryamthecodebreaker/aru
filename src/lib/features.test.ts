import { describe, expect, it } from "vitest";
import { offSet, withSwitch } from "./features";

describe("features", () => {
  it("is all on until something is switched off", () => {
    expect(offSet(undefined).size).toBe(0);
    expect(offSet("").size).toBe(0);
    expect(offSet("not json").size).toBe(0);
    expect(offSet('{"a":1}').size).toBe(0);
  });

  it("switching one keeps every other choice", () => {
    let saved = withSwitch(undefined, "panel.weather", false);
    saved = withSwitch(saved, "track.clipboard", false);
    expect([...offSet(saved)]).toEqual(["panel.weather", "track.clipboard"]);
    saved = withSwitch(saved, "panel.weather", true);
    expect([...offSet(saved)]).toEqual(["track.clipboard"]);
    // Switching something on that was never off changes nothing.
    expect(withSwitch(saved, "tool.text-grab", true)).toBe(saved);
  });
});
