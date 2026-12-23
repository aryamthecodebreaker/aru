import { describe, expect, it } from "vitest";
import { STARTER, dockIds, togglePin } from "./dock";

const ALL = ["home", "news", "agents", "media", "mail", "calendar", "timers", "clipboard", "weather"];

describe("dockIds", () => {
  it("shows the usual row until someone chooses", () => {
    const usual = ["home", "news", "agents", "media", "mail", "calendar", "timers", "clipboard", "weather"];
    expect(dockIds(undefined, [...ALL, "money", "brand-new"])).toEqual(usual);
    expect(dockIds("not json", [...ALL, "money"])).toEqual(usual);
    expect(dockIds('{"v":1}', [...ALL, "money"])).toEqual(usual);
  });
  it("keeps every panel for someone who pressed Show every panel", () => {
    expect(dockIds("", [...ALL, "money"])).toEqual([...ALL, "money"]);
  });
  it("keeps order, drops duplicates and unknown ids, always keeps Home", () => {
    expect(dockIds(JSON.stringify({ v: 1, ids: ["mail", "mail", "snippets", "timers"] }), ALL)).toEqual(["home", "mail", "timers"]);
  });
});

describe("togglePin", () => {
  it("starts from the usual row", () => {
    expect(togglePin(undefined, ALL, "weather").ids).toEqual(STARTER.filter((x) => x !== "weather"));
    expect(togglePin(undefined, [...ALL, "money"], "money").ids).toEqual([...STARTER, "money"]);
  });
  it("starts from every panel after Show every panel", () => {
    expect(togglePin("", ALL, "weather").ids).toEqual(ALL.filter((x) => x !== "weather"));
  });
  it("adds to the end and keeps ids this platform lacks", () => {
    const raw = JSON.stringify({ v: 1, ids: ["home", "snippets"] });
    expect(togglePin(raw, ALL, "mail").ids).toEqual(["home", "snippets", "mail"]);
  });
});
