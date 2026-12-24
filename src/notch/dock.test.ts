import { describe, expect, it } from "vitest";
import { STARTER, arrange, dockIds, moreIds, togglePin } from "./dock";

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

describe("arranging by hand", () => {
  const row = ["home", "mail", "timers"];
  const save = (v: object) => JSON.stringify(v);

  it("lists behind More what the row doesn't hold, arranged ones first", () => {
    expect(moreIds(save({ v: 1, ids: row }), ALL)).toEqual(["news", "agents", "media", "calendar", "clipboard", "weather"]);
    expect(moreIds(save({ v: 1, ids: row, more: ["weather", "mail", "news", "news", "gone"] }), ALL)).toEqual(["weather", "news", "agents", "media", "calendar", "clipboard"]);
  });
  it("comes back the way it was left", () => {
    const more = ["weather", "news", "agents", "media", "calendar", "clipboard"];
    const raw = save(arrange(undefined, ALL, ["mail", "home", "timers"], more));
    expect(dockIds(raw, ALL)).toEqual(["mail", "home", "timers"]);
    expect(moreIds(raw, ALL)).toEqual(more);
  });
  it("keeps the place of panels that can't be shown right now", () => {
    const raw = save({ v: 1, ids: ["home", "snippets", "font", "mail"], more: ["color", "news"] });
    const next = arrange(raw, ALL, ["mail", "home"], ["agents", "news"]);
    expect(next.ids).toEqual(["mail", "home", "snippets", "font"]);
    expect(next.more).toEqual(["color", "agents", "news"]);
  });
  it("keeps a switched-off panel of the usual row for when it comes back", () => {
    const off = ALL.filter((x) => x !== "weather");
    const raw = save(arrange(undefined, off, ["mail", "home", "timers"], ["news", "agents", "media", "calendar", "clipboard"]));
    expect(dockIds(raw, off)).toEqual(["mail", "home", "timers"]);
    expect(dockIds(raw, ALL)).toContain("weather");
  });
  it("doesn't put a hidden panel first when the icon before it moves to More", () => {
    const next = arrange(save({ v: 1, ids: ["home", "mail", "news", "snippets", "timers"] }), ALL, ["home", "mail", "timers"], ["news"]);
    expect(next.ids).toEqual(["home", "mail", "snippets", "timers"]);
  });
  it("pinning from Apps keeps the order behind More", () => {
    expect(togglePin(save({ v: 1, ids: row, more: ["weather"] }), ALL, "news")).toEqual({ v: 1, ids: [...row, "news"], more: ["weather"] });
  });
});
