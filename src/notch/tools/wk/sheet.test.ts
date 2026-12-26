import { describe, expect, it } from "vitest";
import { appSheet, filterGroups, keycaps, linuxGroups, MAC, WINDOWS } from "./sheet";

describe("shortcut sheet", () => {
  it("finds the sheet for the app in front", () => {
    expect(appSheet("chrome.exe", "windows")?.name).toBe("Browser");
    expect(appSheet("Safari", "mac")?.items[0][0]).toBe("⌘ + T");
    expect(appSheet("unknown.exe", "windows")).toBeNull();
    expect(appSheet(null, "windows")).toBeNull();
  });
  it("shows a Linux desktop's own keys, and none for one you set up yourself", () => {
    expect(linuxGroups("ubuntu:GNOME").map((g) => g.title)).toContain("GNOME");
    expect(linuxGroups("KDE").map((g) => g.title)).toContain("KDE Plasma");
    expect(linuxGroups("bspwm").map((g) => g.title)).toEqual(["Everyday", "Text"]);
    expect(appSheet("konsole", "linux")?.items[0][0]).toBe("Ctrl + Shift + C / V");
  });
  it("searches keys and descriptions", () => {
    const hits = filterGroups(WINDOWS, "lock");
    expect(hits.flatMap((g) => g.items).some(([k]) => k === "Win + L")).toBe(true);
    expect(filterGroups(MAC, "zzzz")).toEqual([]);
    expect(filterGroups(MAC, "")).toBe(MAC);
  });
});

it("splits shortcuts into keycaps", () => {
  expect(keycaps("Ctrl + Shift + P")).toEqual([["Ctrl"], ["Shift"], ["P"]]);
  expect(keycaps("Ctrl + C / X / V")).toEqual([["Ctrl"], ["C", "X", "V"]]);
  // The slash key itself.
  expect(keycaps("Ctrl + /")).toEqual([["Ctrl"], ["/"]]);
});
