import { describe, expect, it } from "vitest";
import { appSheet, filterGroups, MAC, WINDOWS } from "./sheet";

describe("shortcut sheet", () => {
  it("finds the sheet for the app in front", () => {
    expect(appSheet("chrome.exe", false)?.name).toBe("Browser");
    expect(appSheet("Safari", true)?.items[0][0]).toBe("⌘ + T");
    expect(appSheet("unknown.exe", false)).toBeNull();
    expect(appSheet(null, false)).toBeNull();
  });
  it("searches keys and descriptions", () => {
    const hits = filterGroups(WINDOWS, "lock");
    expect(hits.flatMap((g) => g.items).some(([k]) => k === "Win + L")).toBe(true);
    expect(filterGroups(MAC, "zzzz")).toEqual([]);
    expect(filterGroups(MAC, "")).toBe(MAC);
  });
});
