import { useEffect, useState } from "react";
import listUrl from "emojibase-data/en/compact.json?url";

export type Emoji = { unicode: string; label: string; tags?: string[]; group?: number };

// The list is by far the biggest thing the notch can load (3 MB once read), so
// it's fetched when something shows emoji and dropped a minute after the last
// use. Not import(): a page never lets go of a module.
const KEEP_MS = 60_000;
let list: Promise<Emoji[]> | null = null;
let users = 0;
let dropping: ReturnType<typeof setTimeout> | undefined;

const load = () =>
  (list ??= fetch(listUrl)
    .then((r) => r.json() as Promise<Emoji[]>)
    .then((all) => all.map(({ unicode, label, tags, group }) => ({ unicode, label, tags, group })))
    .catch((e: unknown) => {
      list = null; // so the next look tries again
      throw e;
    }));

/** Every emoji, or null until they're here. They load while `wanted`. */
export function useEmoji(wanted = true): Emoji[] | null {
  const [all, setAll] = useState<Emoji[] | null>(null);
  useEffect(() => {
    if (!wanted) return;
    let here = true;
    users++;
    clearTimeout(dropping);
    load().then((l) => here && setAll(l)).catch(() => {});
    return () => {
      here = false;
      setAll(null);
      if (--users === 0) dropping = setTimeout(() => (list = null), KEEP_MS);
    };
  }, [wanted]);
  return all;
}

// Emoji the system's font can draw. Windows gets new emoji long after the list
// Aru ships has them, and an empty box is no use to anyone.

const SIZE = 16;

let canvas: CanvasRenderingContext2D | null | undefined;
let single = 0;
const known = new Map<string, boolean>();

/** Emoji bring their own colours; a missing one is a box in the text colour,
 *  which is pure green here. */
function inColour(g: CanvasRenderingContext2D, text: string): boolean {
  g.clearRect(0, 0, SIZE * 2, SIZE * 2);
  g.fillText(text, 0, SIZE);
  const { data } = g.getImageData(0, 0, SIZE * 2, SIZE * 2);
  for (let i = 0; i < data.length; i += 4) if (data[i + 3] && (data[i] || data[i + 2])) return true;
  return false;
}

/** True unless it's clear the font has no picture for `emoji`. */
export function canDraw(emoji: string): boolean {
  const seen = known.get(emoji);
  if (seen !== undefined) return seen;
  if (canvas === undefined) {
    canvas = typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    if (canvas) {
      canvas.canvas.width = canvas.canvas.height = SIZE * 2;
      // The same fonts as --font-emoji, which the emoji are shown in.
      canvas.font = `${SIZE}px "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif`;
      canvas.fillStyle = "#0f0";
      single = canvas.measureText("😀").width;
      // No colour emoji at all: nothing to tell apart, so hide nothing.
      if (!inColour(canvas, "😀")) canvas = null;
    }
  }
  if (!canvas) return true;
  // A joined emoji the font doesn't know falls apart into its pieces.
  const ok = canvas.measureText(emoji).width < single * 1.6 && inColour(canvas, emoji);
  known.set(emoji, ok);
  return ok;
}
