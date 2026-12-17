import { describe, expect, it } from "vitest";
import { COMPACT, dockIds, togglePin } from "./dock";

const ALL = ["home", "news", "agents", "media", "mail", "calendar", "timers", "clipboard", "weather"];

describe("dockIds", () => {
  it("shows every panel until someone chooses", () => {
    expect(dockIds(undefined, ALL)).toEqual(ALL);
    expect(dockIds("not json", ALL)).toEqual(ALL);
    expect(dockIds('{"v":1}', ALL)).toEqual(ALL);
  });
  it("keeps order, drops duplicates and unknown ids, always keeps Home", () => {
    expect(dockIds(JSON.stringify({ v: 1, ids: ["mail", "mail", "snippets", "timers"] }), ALL)).toEqual(["home", "mail", "timers"]);
  });
  it("compact row is all real panels", () => {
    expect(dockIds(JSON.stringify({ v: 1, ids: COMPACT }), ALL)).toEqual(COMPACT);
  });
});

describe("togglePin", () => {
  it("starts from every panel and removes one", () => {
    expect(togglePin(undefined, ALL, "weather").ids).toEqual(ALL.filter((x) => x !== "weather"));
  });
  it("adds to the end and keeps ids this platform lacks", () => {
    const raw = JSON.stringify({ v: 1, ids: ["home", "snippets"] });
    expect(togglePin(raw, ALL, "mail").ids).toEqual(["home", "snippets", "mail"]);
  });
});
