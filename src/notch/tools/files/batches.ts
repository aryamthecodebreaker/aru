/** How many jobs may run side by side: half the cores, at most `most`. */
export const lanes = (most: number, cores = navigator.hardwareConcurrency || 2) => Math.max(1, Math.min(most, cores >> 1));

/** Gives `items` to `job` in order, `size` at a time and up to `side` jobs at
 *  once. Once `live` says no, nothing more is started. A job that fails only
 *  loses its own items. */
export async function inBatches<T>(items: T[], size: number, side: number, live: () => boolean, job: (batch: T[]) => Promise<void>) {
  let next = 0;
  const lane = async () => {
    while (live() && next < items.length) {
      const batch = items.slice(next, (next += size));
      await job(batch).catch(() => {});
    }
  };
  await Promise.all(Array.from({ length: side }, lane));
}
