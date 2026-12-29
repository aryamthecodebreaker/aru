// Keyboard focus for the small windows inside a page (event details, New
// event, Enable calendar): it goes in, Tab stays in, and closing gives it back.
import { useEffect, useRef, useState } from "react";

const TABBABLE = "a[href], button, input, select, textarea, [tabindex]";

function tabbable(box: HTMLElement): HTMLElement[] {
  return [...box.querySelectorAll<HTMLElement>(TABBABLE)].filter((e) => e.tabIndex >= 0 && !e.matches(":disabled") && e.getClientRects().length > 0);
}

/** What the open dialog gives the focus back to. A dialog that opens from
 *  inside another one (Edit) goes back to where the first came from. */
let opener: Element | null = null;

/** Put the ref on the element with role="dialog", with tabIndex={-1}. */
export function useDialogFocus<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  // Read while drawing: an autoFocus inside has taken it by the first effect.
  const [back] = useState(() => {
    const at = document.activeElement;
    if (!at?.closest("[role=dialog]")) opener = at;
    return opener;
  });
  useEffect(() => {
    const box = ref.current;
    if (!box) return;
    if (!box.contains(document.activeElement)) box.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Tab") return;
      const all = tabbable(box);
      const at = document.activeElement;
      const edge = e.shiftKey ? all[0] : all[all.length - 1];
      if (all.length && at !== edge && at !== box && box.contains(at)) return;
      if (at === box && all.length && !e.shiftKey) return;
      e.preventDefault();
      (e.shiftKey ? all[all.length - 1] : all[0])?.focus();
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      if (document.activeElement && document.activeElement !== document.body) return;
      if (back instanceof HTMLElement && back.isConnected && back !== document.body) return back.focus({ preventScroll: true });
      // It's gone (a deleted event): the page itself, not nowhere.
      const main = document.querySelector("main");
      if (main) main.tabIndex = -1;
      main?.focus({ preventScroll: true });
    };
  }, [back]);
  return ref;
}
