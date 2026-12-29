// Key names for the key remapper: KeyboardEvent.code, as the Rust side uses.
export type Combo = { ctrl?: boolean; alt?: boolean; shift?: boolean; win?: boolean; key: string };
export type Rule = { from: Combo; to: Combo; app: string; on: boolean };

export const DISABLED = "Disabled";

const NAMES: Record<string, string> = {
  Enter: "Enter", Escape: "Esc", Backspace: "Backspace", Tab: "Tab", Space: "Space", Minus: "-", Equal: "=",
  BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Backquote: "`", Comma: ",", Period: ".",
  Slash: "/", CapsLock: "Caps Lock", PrintScreen: "Print Screen", ScrollLock: "Scroll Lock", Pause: "Pause", Insert: "Insert",
  Home: "Home", PageUp: "Page Up", Delete: "Delete", End: "End", PageDown: "Page Down", ArrowRight: "→", ArrowLeft: "←",
  ArrowDown: "↓", ArrowUp: "↑", NumLock: "Num Lock", ContextMenu: "Menu", IntlBackslash: "\\ (ISO)", NumpadDivide: "Num /",
  NumpadMultiply: "Num *", NumpadSubtract: "Num -", NumpadAdd: "Num +", NumpadDecimal: "Num .", ControlLeft: "Left Ctrl",
  ShiftLeft: "Left Shift", AltLeft: "Left Alt", MetaLeft: "Left Win", ControlRight: "Right Ctrl", ShiftRight: "Right Shift",
  AltRight: "Right Alt", MetaRight: "Right Win", AudioVolumeMute: "Mute", AudioVolumeDown: "Volume down", AudioVolumeUp: "Volume up",
  MediaPlayPause: "Play/pause", MediaTrackNext: "Next track", MediaTrackPrevious: "Previous track", BrowserBack: "Browser back",
  BrowserForward: "Browser forward", Disabled: "Nothing (off)",
};

/** Every key the remapper knows, in picker order. */
export const KEY_CODES: string[] = [
  ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").map((c) => `Key${c}`),
  ..."1234567890".split("").map((d) => `Digit${d}`),
  ...Array.from({ length: 20 }, (_, i) => `F${i + 1}`),
  ...Object.keys(NAMES).filter((k) => k !== DISABLED),
  ..."0123456789".split("").map((d) => `Numpad${d}`),
];

/** Media and browser keys: a Mac's keyboard driver has no number for them. */
const NOT_ON_MAC = ["AudioVolumeMute", "AudioVolumeDown", "AudioVolumeUp", "MediaPlayPause", "MediaTrackNext", "MediaTrackPrevious", "BrowserBack", "BrowserForward"];

/** The keys to pick from on this computer. */
export const keyCodes = (mac: boolean) => (mac ? KEY_CODES.filter((c) => !NOT_ON_MAC.includes(c)) : KEY_CODES);

export function keyName(code: string, mac = false): string {
  if (code.startsWith("Key")) return code.slice(3);
  if (code.startsWith("Digit")) return code.slice(5);
  if (code.startsWith("Numpad") && code.length === 7) return `Num ${code.slice(6)}`;
  if (mac) {
    const m: Record<string, string> = { MetaLeft: "Left ⌘", MetaRight: "Right ⌘", AltLeft: "Left ⌥", AltRight: "Right ⌥", ControlLeft: "Left ⌃", ControlRight: "Right ⌃" };
    if (m[code]) return m[code];
  }
  return NAMES[code] ?? code;
}

export const isModifier = (code: string) => /^(Control|Shift|Alt|Meta)(Left|Right)$/.test(code);

export const isPlain = (c: Combo) => !c.ctrl && !c.alt && !c.shift && !c.win;

/** "Ctrl + Shift + C" (or "⌃⇧C"-style words on a Mac). */
export function comboName(c: Combo, mac = false): string {
  const mods = [c.ctrl && (mac ? "⌃" : "Ctrl"), c.alt && (mac ? "⌥" : "Alt"), c.shift && (mac ? "⇧" : "Shift"), c.win && (mac ? "⌘" : "Win")].filter(Boolean) as string[];
  return [...mods, keyName(c.key, mac)].join(" + ");
}

/** The combo a keydown event means (modifier keys on their own are a plain key). */
export function comboFromEvent(e: { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): Combo | null {
  if (!e.code || !(KEY_CODES.includes(e.code) || isModifier(e.code))) return null;
  if (isModifier(e.code)) return { key: e.code };
  return { key: e.code, ctrl: e.ctrlKey || undefined, alt: e.altKey || undefined, shift: e.shiftKey || undefined, win: e.metaKey || undefined };
}

/** What's wrong with a rule before it's saved, or null. */
export function ruleProblem(r: Rule, all: Rule[], editing: number | null, mac: boolean): string | null {
  if (!r.from.key) return "Press the key or shortcut to change.";
  if (!r.to.key) return "Pick what it should become.";
  if (!isPlain(r.from) && isModifier(r.from.key)) return "Shortcuts need a normal key, not only modifiers.";
  if (JSON.stringify(r.from) === JSON.stringify(r.to)) return "That maps a key to itself.";
  if (mac && !(isPlain(r.from) && isPlain(r.to))) return "On a Mac, Aru remaps single keys only (not shortcuts).";
  const missing = mac && [r.from.key, r.to.key].find((k) => NOT_ON_MAC.includes(k));
  if (missing) return `Aru can't remap ${keyName(missing, mac)} on a Mac.`;
  if (mac && r.app) return "On a Mac, remaps apply to every app.";
  const same = all.findIndex((x, i) => i !== editing && JSON.stringify(x.from) === JSON.stringify(r.from) && x.app === r.app.trim().toLowerCase());
  if (same >= 0) return "That key already has a remap.";
  return null;
}
