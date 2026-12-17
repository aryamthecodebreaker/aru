import { describe, expect, it } from "vitest";
import { comboFromEvent, comboName, keyName, ruleProblem, type Rule } from "./keys";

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
