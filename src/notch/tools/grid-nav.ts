// Arrow keys in the tools grid. Tiles sit in several short grids (one per
// group), so "down" means the nearest tile in the next row on screen, not
// "so many further on".

type Spot = { x: number; y: number };

/** Where an arrow key goes from tile `from`: an index, -1 for "above the
 *  grid" (the search box), or null when the key does nothing here. */
export function nextTile(tiles: Spot[], from: number, key: string): number | null {
  if (key === "ArrowRight") return from + 1 < tiles.length ? from + 1 : null;
  if (key === "ArrowLeft") return from > 0 ? from - 1 : null;
  if (key !== "ArrowDown" && key !== "ArrowUp") return null;
  const down = key === "ArrowDown";
  const { x, y } = tiles[from];
  const rows = tiles.map((t) => t.y).filter((v) => (down ? v > y : v < y));
  if (rows.length === 0) return down ? null : -1;
  const row = down ? Math.min(...rows) : Math.max(...rows);
  let best = -1;
  tiles.forEach((t, i) => {
    if (t.y === row && (best < 0 || Math.abs(t.x - x) < Math.abs(tiles[best].x - x))) best = i;
  });
  return best;
}
