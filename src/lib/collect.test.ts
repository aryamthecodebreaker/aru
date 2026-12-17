import { describe, expect, it } from "vitest";
import { collectState } from "./collect";

describe("collectState", () => {
  it("defaults to on so existing installs keep their history", () => {
    expect(collectState(undefined, undefined, 0)).toEqual({ kind: "on" });
  });
  it("off wins over a pause", () => {
    expect(collectState("off", "999999", 0)).toEqual({ kind: "off" });
  });
  it("a pause ends by itself", () => {
    expect(collectState("on", "1000", 999)).toEqual({ kind: "paused", until: 1000 });
    expect(collectState("on", "1000", 1000)).toEqual({ kind: "on" });
    expect(collectState(undefined, "", 5)).toEqual({ kind: "on" });
  });
});
