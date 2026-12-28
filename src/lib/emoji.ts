import { useEffect, useLayoutEffect, useState } from "react";
import listUrl from "emojibase-data/en/compact.json?url";
import namesUrl from "emojibase-data/en/shortcodes/github.json?url";
import moreUrl from "./emoji-more.json?url";
import type { Emoji, EmojiList } from "./emoji-search";

export type { Emoji, EmojiList } from "./emoji-search";

/** Groups of our own, after Unicode's 0 to 9. */
export const CHARACTERS = 10;
export const FACES = 11;

type Raw = { unicode: string; hexcode: string; label: string; tags?: string[]; group?: number; skins?: { unicode: string }[] };
type More = { words: Record<string, string>; characters: [string, string][]; faces: [string, string][] };

/** Every emoji in Unicode, then characters and text faces, with the words
 *  they're known by. */
export function assemble(raw: Raw[], names: Record<string, string | string[]>, more: More): EmojiList {
  const all: Emoji[] = [];
  const last: Emoji[] = [];
  for (const { unicode, hexcode, label, tags, group, skins } of raw) {
    // Bare skin tones are only ever part of another emoji.
    if (group === 2 && label.includes("skin tone")) continue;
    const e: Emoji = { unicode, label, tags: [...(tags ?? []), ...[names[hexcode] ?? []].flat()], group, skins: skins?.map((s) => s.unicode) };
    // Hair goes with people, single flag letters with symbols, both at the end.
    if (group == null) last.push({ ...e, group: 8 });
    else if (group === 2) last.push({ ...e, group: 1 });
    else all.push(e);
  }
  const text = (list: [string, string][], group: number) =>
    list.map(([unicode, said]): Emoji => {
      const [label, ...tags] = said.split(", ");
      return { unicode, label, tags, group, text: true };
    });
  return { all: [...all, ...last, ...text(more.characters, CHARACTERS), ...text(more.faces, FACES)], words: more.words };
}

// The list is by far the biggest thing the notch can load (3 MB once read), so
// it's fetched when something shows emoji and dropped a minute after the last
// use. Not import(): a page never lets go of a module.
const KEEP_MS = 60_000;
let list: Promise<EmojiList> | null = null;
let users = 0;
let dropping: ReturnType<typeof setTimeout> | undefined;

const get = async (url: string) => (await fetch(url)).json();
const load = () =>
  (list ??= Promise.all([get(listUrl), get(namesUrl), get(moreUrl)])
    .then(([raw, names, more]) => assemble(raw as Raw[], names as Record<string, string>, more as More))
    .catch((e: unknown) => {
      list = null; // so the next look tries again
      throw e;
    }));

/** Every emoji, or null until they're here. They load while `wanted`. */
export function useEmoji(wanted = true): EmojiList | null {
  const [all, setAll] = useState<EmojiList | null>(null);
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

let boxes: CanvasRenderingContext2D | null | undefined;
/** The empty box a missing character is drawn as: its size, and the ink every
 *  one has, -1 where they differ (Linux writes the character's number in it). */
let box: Ink = { wide: 0, ink: [] };

type Ink = { wide: number; ink: number[] };

/** The ink of a character, cut to its edges: how high it sits can vary. */
function inkOf(g: CanvasRenderingContext2D, c: string): Ink {
  const size = SIZE * 2;
  g.clearRect(0, 0, size, size);
  g.fillText(c, 2, SIZE + 4);
  const { data } = g.getImageData(0, 0, size, size);
  let [left, right, top, bottom] = [size, -1, size, -1];
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      if (!data[(y * size + x) * 4 + 3]) continue;
      [left, right, top, bottom] = [Math.min(left, x), Math.max(right, x), Math.min(top, y), Math.max(bottom, y)];
    }
  const ink: number[] = [];
  for (let y = top; y <= bottom; y++) for (let x = left; x <= right; x++) ink.push(data[(y * size + x) * 4 + 3]);
  return { wide: right - left + 1, ink };
}

/** False when a character or text face would have an empty box in it. */
function hasLetters(text: string): boolean {
  const seen = known.get(text);
  if (seen !== undefined) return seen;
  if (boxes === undefined) {
    boxes = typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    if (boxes) {
      const g = boxes;
      g.canvas.width = g.canvas.height = SIZE * 2;
      g.font = `${SIZE}px ${getComputedStyle(document.body).fontFamily}`;
      // Characters that don't exist, so no font has them.
      const [first, ...others] = ["\u0378", "\u1cfb", "\u2e5e", "\uabee"].map((c) => inkOf(g, c));
      box = { wide: first.wide, ink: first.ink.map((ink, i) => (others.every((o) => o.ink[i] === ink) ? ink : -1)) };
      // Nothing is drawn for them here, or not one kind of box.
      if (!first.ink.length || others.some((o) => o.wide !== box.wide || o.ink.length !== box.ink.length)) boxes = null;
    }
  }
  const g = boxes;
  const missing = (g: CanvasRenderingContext2D, c: string) => {
    const { wide, ink } = inkOf(g, c);
    if (wide !== box.wide || ink.length !== box.ink.length) return false;
    const shared = box.ink.filter((x) => x >= 0).length;
    return ink.filter((x, i) => x === box.ink[i]).length > shared * 0.85;
  };
  const ok = !g || [...text].every((c) => c <= "~" || /\p{M}/u.test(c) || !missing(g, c));
  known.set(text, ok);
  return ok;
}

/** `e` as it can be shown: in the skin tone asked for (1 to 5), without it if
 *  the font lacks that one, or null if it lacks both. */
export function drawable(e: Emoji, tone = 0): Emoji | null {
  if (e.text) return hasLetters(e.unicode) ? e : null;
  const toned = tone ? inTone(e, tone) : null;
  if (toned && canDraw(toned)) return { ...e, unicode: toned };
  return canDraw(e.unicode) ? e : null;
}

const TONES = ["🏻", "🏼", "🏽", "🏾", "🏿"];

/** The one of its skins where everyone has this tone. */
function inTone(e: Emoji, tone: number): string | undefined {
  return e.skins?.find((s) => (s.match(/[\u{1F3FB}-\u{1F3FF}]/gu) ?? []).every((t) => t === TONES[tone - 1]));
}

// Checking an emoji draws it, which takes Windows 2 to 10 ms the first time:
// seconds for a whole group. So check a few per frame and show those already.
const SLICE_MS = 24;

/** The first `max` of `list` the font can draw, in a skin tone, growing until
 *  `done`.
 *  `list` must keep its identity between renders. */
export function useDrawable(list: Emoji[], max = Infinity, tone = 0): { shown: Emoji[]; done: boolean } {
  const [state, setState] = useState<{ shown: Emoji[]; done: boolean }>({ shown: [], done: false });
  useLayoutEffect(() => {
    const found: Emoji[] = [];
    let at = 0;
    let frame = 0;
    const more = () => {
      const end = performance.now() + SLICE_MS;
      while (at < list.length && found.length < max && performance.now() < end) {
        const e = drawable(list[at++], tone);
        if (e) found.push(e);
      }
      const done = at >= list.length || found.length >= max;
      setState({ shown: [...found], done });
      if (!done) frame = requestAnimationFrame(more);
    };
    more();
    return () => cancelAnimationFrame(frame);
  }, [list, max, tone]);
  return state;
}
