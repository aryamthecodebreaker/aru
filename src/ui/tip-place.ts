type Box = { left: number; top: number; right: number; bottom: number };

/** Space between a tip and what it describes. */
const GAP = 6;
/** Taller than this (a card, a drop area) and the tip follows the pointer. */
const TALL = 64;

const clamp = (n: number, lo: number, hi: number) => Math.max(lo, Math.min(n, hi));

/** Where a tip goes: under the element at the pointer, above it when there is
 *  no room below, or to its right for items stacked in a list. Always inside
 *  `inside`. */
export function placeTip(el: Box, at: { x: number; y: number }, tip: { width: number; height: number }, inside: Box, right = false): { left: number; top: number } {
  const maxLeft = Math.max(inside.left + GAP, inside.right - tip.width - GAP);
  if (right) {
    const middle = (el.top + el.bottom) / 2 - tip.height / 2;
    return { left: clamp(el.right + GAP, inside.left + GAP, maxLeft), top: clamp(middle, inside.top + GAP, inside.bottom - tip.height - GAP) };
  }
  const tall = el.bottom - el.top > TALL;
  const below = tall ? at.y + 18 : el.bottom + GAP;
  const above = (tall ? at.y - GAP : el.top - GAP) - tip.height;
  const top = below + tip.height <= inside.bottom - 2 ? below : Math.max(inside.top + 2, above);
  return { left: clamp(at.x - tip.width / 2, inside.left + GAP, maxLeft), top };
}
