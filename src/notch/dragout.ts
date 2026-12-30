import { api } from "../lib/api";

/** How far the pointer goes with the button down before it's a drag, not a click. */
const START_PX = 6;
/** The drop on our own window can be told a moment after the drag's end. */
const SETTLE_MS = 500;

let out = false;

/** A file from the Shelf is being dragged: dropped back on the notch, it's no new one. */
export const draggingOut = () => out;

type Press = { button: number; pointerType: string; clientX: number; clientY: number };

/** Watches a press on a file's row and hands it to the system once it's
 *  carried off. The system takes the pointer then, so the page may never hear
 *  the button go up. `onStart` runs first, `onError` if it can't be dragged. */
export function pressFile(e: Press, path: string, onStart: () => void, onError: (e: unknown) => void) {
  if (e.button !== 0 || e.pointerType === "touch" || out) return;
  const stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", stop);
    window.removeEventListener("pointercancel", stop);
  };
  const move = (ev: PointerEvent) => {
    if (!(ev.buttons & 1)) return stop();
    if (Math.hypot(ev.clientX - e.clientX, ev.clientY - e.clientY) < START_PX) return;
    stop();
    out = true;
    onStart();
    void api
      .fileDragOut(path)
      .catch(onError)
      .finally(() => window.setTimeout(() => (out = false), SETTLE_MS));
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", stop);
  window.addEventListener("pointercancel", stop);
}
