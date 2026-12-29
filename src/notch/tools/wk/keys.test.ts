import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { comboFromEvent, comboName, KEY_CODES, keyCodes, keyName, ruleProblem, type Rule } from "./keys";

const ev = (code: string, m: Partial<{ ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }> = {}) => ({
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...m,
});

describe("key remapper names", () => {
  it("names keys and combos", () => {
    expect(keyName("KeyA")).toBe("A");
    expect(keyName("Digit7")).toBe("7");
    expect(keyName("CapsLock")).toBe("Caps Lock");
    expect(comboName({ key: "KeyC", ctrl: true, shift: true })).toBe("Ctrl + Shift + C");
    expect(comboName({ key: "KeyC", win: true }, true)).toBe("⌘ + C");
  });
  it("reads key presses", () => {
    expect(comboFromEvent(ev("CapsLock"))).toEqual({ key: "CapsLock" });
    expect(comboFromEvent(ev("ControlLeft", { ctrlKey: true }))).toEqual({ key: "ControlLeft" });
    expect(comboFromEvent(ev("KeyV", { ctrlKey: true, shiftKey: true }))).toEqual({ key: "KeyV", ctrl: true, shift: true });
    expect(comboFromEvent(ev("Unidentified"))).toBeNull();
  });
  it("offers a Mac only the keys it can remap", () => {
    // The Rust table has the last word: 0 is "no such key on a Mac".
    const table = readFileSync("src-tauri/src/tools/wk/keys.rs", "utf8");
    const none = [...table.matchAll(/\("(\w+)", "[^"]+", 0x\w+, 0\)/g)].map((m) => m[1]);
    expect(none).toHaveLength(8);
    expect(KEY_CODES.filter((c) => !keyCodes(true).includes(c)).sort()).toEqual([...none].sort());
    expect(keyCodes(false)).toEqual(KEY_CODES);
    const to = (key: string): Rule => ({ from: { key: "F13" }, to: { key }, app: "", on: true });
    for (const k of none) expect(ruleProblem(to(k), [], null, true)).toMatch(/on a Mac/);
    expect(ruleProblem(to("AudioVolumeMute"), [], null, false)).toBeNull();
  });
  it("checks rules", () => {
    const r = (from: string, to: string, extra: Partial<Rule> = {}): Rule => ({ from: { key: from }, to: { key: to }, app: "", on: true, ...extra });
    expect(ruleProblem(r("CapsLock", "Escape"), [], null, false)).toBeNull();
    expect(ruleProblem(r("CapsLock", "CapsLock"), [], null, false)).toMatch(/itself/);
    expect(ruleProblem(r("CapsLock", "Escape"), [r("CapsLock", "Tab")], null, false)).toMatch(/already/);
    expect(ruleProblem(r("CapsLock", "Escape"), [r("CapsLock", "Tab")], 0, false)).toBeNull();
    const short: Rule = { from: { key: "KeyC", ctrl: true }, to: { key: "KeyV", ctrl: true }, app: "", on: true };
    expect(ruleProblem(short, [], null, true)).toMatch(/single keys/);
    expect(ruleProblem({ ...short, from: { key: "ShiftLeft", ctrl: true } }, [], null, false)).toMatch(/normal key/);
  });
});
