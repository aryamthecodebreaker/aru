/** Read a saved step index, clamped to the steps that exist. */
export function stepIndex(raw: string | null, length: number): number {
  if (length <= 0) return 0;
  const value = Number(raw);
  const n = Number.isFinite(value) ? Math.trunc(value) : 0;
  return Math.max(0, Math.min(n, length - 1));
}
