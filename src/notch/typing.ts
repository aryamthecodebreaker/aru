// Clicking a text box in the board: Aru notes that someone is typing here, so
// it can take the keyboard (Linux never gives it to the notch by itself) and
// hand it back to the app you came from when the board closes.
import { api } from "../lib/api";

/** Input types you don't type in. */
const NOT_TEXT = new Set(["button", "submit", "reset", "checkbox", "radio", "range", "color", "file", "image"]);

export function isTextBox(tag: string, type: string, editable: boolean): boolean {
  return editable || tag === "TEXTAREA" || (tag === "INPUT" && !NOT_TEXT.has(type));
}

export function installTyping() {
  window.addEventListener(
    "pointerdown",
    (e) => {
      const el = e.target instanceof HTMLElement ? (e.target.closest("label")?.control ?? e.target) : null;
      if (el instanceof HTMLElement && isTextBox(el.tagName, (el as HTMLInputElement).type ?? "", el.isContentEditable)) void api.notchTyping().catch(() => undefined);
    },
    true,
  );
}
