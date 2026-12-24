// Pure helpers for the screen overlay (ruler edges, zoom view), kept out of
// the React file so they can be tested.

export type Mon = { x: number; y: number; w: number; h: number; unit: number };

/** Global units (physical px on Windows, points on Mac) -> CSS px in this overlay. */
export const toLocal = (m: Mon, gx: number, gy: number) => ({ x: (gx - m.x) / m.unit, y: (gy - m.y) / m.unit });
export const toGlobal = (m: Mon, lx: number, ly: number) => ({ x: Math.round(m.x + lx * m.unit), y: Math.round(m.y + ly * m.unit) });

/** Pixels are "the same" while every channel is within `tol`. */
export function same(d: Uint8ClampedArray, a: number, b: number, tol: number) {
  return Math.abs(d[a] - d[b]) <= tol && Math.abs(d[a + 1] - d[b + 1]) <= tol && Math.abs(d[a + 2] - d[b + 2]) <= tol;
}

export type Edges = { left: number; right: number; top: number; bottom: number };

/** From (x, y) in image pixels, walk out each way until the colour changes.
 *  Returns the last same-coloured pixel in each direction. */
export function findEdges(d: Uint8ClampedArray, w: number, h: number, x: number, y: number, tol: number): Edges {
  x = Math.max(0, Math.min(w - 1, Math.round(x)));
  y = Math.max(0, Math.min(h - 1, Math.round(y)));
  const at = (px: number, py: number) => (py * w + px) * 4;
  const o = at(x, y);
  let left = x;
  while (left > 0 && same(d, o, at(left - 1, y), tol)) left--;
  let right = x;
  while (right < w - 1 && same(d, o, at(right + 1, y), tol)) right++;
  let top = y;
  while (top > 0 && same(d, o, at(x, top - 1), tol)) top--;
  let bottom = y;
  while (bottom < h - 1 && same(d, o, at(x, bottom + 1), tol)) bottom++;
  return { left, right, top, bottom };
}

/** Zoom view that keeps the point under the pointer still: the visible part
 *  of the image starts at `c * (1 - 1/z)`. Returns the image point shown at
 *  screen point s. */
export const viewOrigin = (c: number, z: number) => c * (1 - 1 / z);
export const screenToImage = (s: number, origin: number, z: number) => origin + s / z;

export const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

/** Where a label `w` × `h` goes next to the pointer: below and to the right,
 *  or on the other side where that would leave the screen. */
export function besidePointer(p: { x: number; y: number }, w: number, h: number, screenW: number, screenH: number) {
  const x = p.x + 16 + w <= screenW ? p.x + 16 : p.x - 16 - w;
  const y = p.y + 18 + h <= screenH ? p.y + 18 : p.y - 18 - h;
  return { left: Math.max(0, x), top: Math.max(0, y) };
}

/** Normalised rectangle from two corners. */
export function rectOf(a: { x: number; y: number }, b: { x: number; y: number }) {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
}

/** Whether something this far around a point (CSS px) shows on the screen. */
export function nearScreen(m: Mon, p: { x: number; y: number }, by: number) {
  return p.x > -by && p.y > -by && p.x < m.w / m.unit + by && p.y < m.h / m.unit + by;
}
