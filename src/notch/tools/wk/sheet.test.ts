import { describe, expect, it } from "vitest";
import type { Rule } from "./keys";
import { appSheet, aruGroup, filterGroups, keycaps, linuxGroups, MAC, WINDOWS } from "./sheet";

const RULES: Rule[] = [
  { from: { key: "CapsLock" }, to: { key: "Escape" }, app: "", on: true },
  { from: { key: "Insert" }, to: { key: "Disabled" }, app: "notepad.exe", on: true },
  { from: { key: "F1" }, to: { key: "F2" }, app: "", on: false },
];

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
  it("builds Aru shortcuts from defaults when settings are unset", () => {
    const win = aruGroup({ os: "windows", s: {}, rules: RULES, commandBar: "Alt + Space" });
    expect(win.items).toEqual([
      ["Alt + Space", "Command bar"],
      ["Ctrl + Alt + Win + 1…9", "Snap to zone"],
      ["Ctrl + Alt + Win + ← / →", "Next zone"],
      ["Alt + `", "Next window of this app"],
      ["Shift + drag a window", "Drop it in a zone"],
      ["Caps Lock", "→ Esc"],
      ["Insert", "→ off in notepad.exe"],
    ]);

    const macRules: Rule[] = [{ from: { key: "KeyC", win: true }, to: { key: "KeyV", win: true }, app: "", on: true }];
    const mac = aruGroup({ os: "mac", s: {}, rules: macRules });
    expect(mac.items).toEqual([
      ["⌃ + ⌥ + ⌘ + 1…9", "Snap to zone"],
      ["⌃ + ⌥ + ⌘ + ← / →", "Next zone"],
      ["⌘ + C", "→ ⌘ + V"],
    ]);

    const linuxDefault = aruGroup({ os: "linux", s: {}, rules: RULES, linuxCan: { place: true, windows: true } });
    expect(linuxDefault.items).toEqual([
      ["Caps Lock", "→ Esc"],
      ["Insert", "→ off in notepad.exe"],
    ]);

    const linuxEnabled = aruGroup({
      os: "linux",
      s: { "tool.window-layouts.keys": "1", "tool.window-hopper.keys": "1" },
      rules: [],
      linuxCan: { place: true, windows: true },
    });
    expect(linuxEnabled.items).toEqual([
      ["Ctrl + Alt + Super + 1…9", "Snap to zone"],
      ["Ctrl + Alt + Super + ← / →", "Next zone"],
      ["Alt + `", "Next window of this app"],
    ]);
  });
  it("hides key remaps when Remaps on is switched off, and shows enabled ones when on", () => {
    const paused = aruGroup({ os: "windows", s: { "tool.key-remapper.on": "0" }, rules: RULES });
    expect(paused.items).not.toContainEqual(["Caps Lock", "→ Esc"]);
    expect(paused.items).not.toContainEqual(["Insert", "→ off in notepad.exe"]);
    expect(paused.items).toContainEqual(["Shift + drag a window", "Drop it in a zone"]);

    const resumed = aruGroup({ os: "windows", s: { "tool.key-remapper.on": "1" }, rules: RULES });
    expect(resumed.items).toContainEqual(["Caps Lock", "→ Esc"]);
    expect(resumed.items).toContainEqual(["Insert", "→ off in notepad.exe"]);
    expect(resumed.items).not.toContainEqual(["F1", "→ F2"]);
  });
  it("shows Shift-drag on Windows only when Shift-drag is enabled", () => {
    const dragOff = aruGroup({ os: "windows", s: { "tool.window-layouts.drag": "0", "tool.window-layouts.keys": "0" }, rules: [] });
    expect(dragOff.items).toEqual([["Alt + `", "Next window of this app"]]);

    const dragOn = aruGroup({ os: "windows", s: { "tool.window-layouts.drag": "1", "tool.window-layouts.keys": "0" }, rules: [] });
    expect(dragOn.items).toContainEqual(["Shift + drag a window", "Drop it in a zone"]);

    const macDragOn = aruGroup({ os: "mac", s: { "tool.window-layouts.drag": "1", "tool.window-layouts.keys": "0" }, rules: [] });
    expect(macDragOn.items).toEqual([]);

    const linuxDragOn = aruGroup({ os: "linux", s: { "tool.window-layouts.drag": "1" }, rules: [], linuxCan: { place: true, windows: true } });
    expect(linuxDragOn.items).toEqual([]);
  });
});

it("splits shortcuts into keycaps", () => {
  expect(keycaps("Ctrl + Shift + P")).toEqual([["Ctrl"], ["Shift"], ["P"]]);
  expect(keycaps("Ctrl + C / X / V")).toEqual([["Ctrl"], ["C", "X", "V"]]);
  // The slash key itself.
  expect(keycaps("Ctrl + /")).toEqual([["Ctrl"], ["/"]]);
});
