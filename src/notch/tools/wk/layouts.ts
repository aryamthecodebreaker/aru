// Window layouts: preset zone layouts (fractions of a screen's work area).
export type Zone = { x: number; y: number; w: number; h: number };
export type Layout = { id: string; name: string; zones: Zone[] };

const cols = (widths: number[]): Zone[] => {
  let x = 0;
  return widths.map((w) => {
    const z = { x, y: 0, w, h: 1 };
    x += w;
    return z;
  });
};

/** An even grid, left to right then top to bottom. */
export function grid(c: number, r: number): Zone[] {
  const out: Zone[] = [];
  for (let j = 0; j < r; j++) for (let i = 0; i < c; i++) out.push({ x: i / c, y: j / r, w: 1 / c, h: 1 / r });
  return out;
}

export const PRESETS: Layout[] = [
  { id: "wide-middle", name: "Wide middle", zones: cols([0.25, 0.5, 0.25]) },
  { id: "halves", name: "Halves", zones: cols([0.5, 0.5]) },
  { id: "thirds", name: "Thirds", zones: cols([1 / 3, 1 / 3, 1 / 3]) },
  { id: "focus", name: "Focus", zones: cols([2 / 3, 1 / 3]) },
  {
    id: "main-stack",
    name: "Main + stack",
    zones: [
      { x: 0, y: 0, w: 0.6, h: 1 },
      { x: 0.6, y: 0, w: 0.4, h: 0.5 },
      { x: 0.6, y: 0.5, w: 0.4, h: 0.5 },
    ],
  },
  { id: "grid-4", name: "Four", zones: grid(2, 2) },
  { id: "grid-6", name: "Six", zones: grid(3, 2) },
  { id: "rows", name: "Rows", zones: grid(1, 2) },
];

export const DEFAULT_LAYOUT = PRESETS[0];

/** The preset whose zones these are, if any. */
export function presetOf(zones: Zone[]): Layout | undefined {
  return PRESETS.find((p) => sameZones(p.zones, zones));
}

const sameZones = (a: Zone[], b: Zone[]) =>
  a.length === b.length && a.every((z, i) => Math.abs(z.x - b[i].x) + Math.abs(z.y - b[i].y) + Math.abs(z.w - b[i].w) + Math.abs(z.h - b[i].h) < 0.002);

/** The most columns and rows "your own grid" goes to. */
export const MAX_GRID = [4, 3] as const;

/** [columns, rows] when the zones are an even grid. */
export function gridOf(zones: Zone[]): [number, number] | null {
  for (let c = 1; c <= MAX_GRID[0]; c++) for (let r = 1; r <= MAX_GRID[1]; r++) if (sameZones(grid(c, r), zones)) return [c, r];
  return null;
}

/** Zones as CSS percentages for drawing. */
export const zoneStyle = (z: Zone, gapPx = 3) => ({
  left: `calc(${z.x * 100}% + ${gapPx}px)`,
  top: `calc(${z.y * 100}% + ${gapPx}px)`,
  width: `calc(${z.w * 100}% - ${gapPx * 2}px)`,
  height: `calc(${z.h * 100}% - ${gapPx * 2}px)`,
});

/** Windows on one or more screens, scaled to fit a small picture (fractions
 *  of the space they cover together). */
export function miniMap(rects: Zone[]): Zone[] {
  if (!rects.length) return [];
  const x0 = Math.min(...rects.map((r) => r.x));
  const y0 = Math.min(...rects.map((r) => r.y));
  const w = Math.max(1, Math.max(...rects.map((r) => r.x + r.w)) - x0);
  const h = Math.max(1, Math.max(...rects.map((r) => r.y + r.h)) - y0);
  return rects.map((r) => ({ x: (r.x - x0) / w, y: (r.y - y0) / h, w: r.w / w, h: r.h / h }));
}
