/** How long to wait after `fails` failures in a row: 2, 5, 10, 20, 40...
 *  seconds, never longer than the normal wait. */
export function retryWait(fails: number, every: number): number {
  if (!fails) return every;
  return Math.min(every, fails < 3 ? [2000, 5000][fails - 1] : 10_000 * 2 ** Math.min(fails - 3, 16));
}

/** The most tries ahead of the normal wait in any hour. */
const EARLY_PER_HOUR = 20;

/** Runs `job` at once and then `every` ms, but sooner after it fails (it
 *  rejects), so a start before the network is up doesn't cost a whole wait.
 *  One at a time; offline for hours is one try per normal wait, and a line
 *  that comes and goes costs at most 20 extra tries an hour. */
export function keepFresh(job: (force: boolean) => Promise<unknown>, every: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let fails = 0;
  let latest = 0;
  let busy = false;
  let early: number[] = [];
  const mayHurry = () => (early = early.filter((t) => performance.now() - t < 3600_000)).length < EARLY_PER_HOUR;
  const hurry = () => {
    early.push(performance.now());
    run();
  };
  /** `force` starts even while one is running, and then decides the next wait. */
  const run = (force = false) => {
    if (busy && !force) return;
    clearTimeout(timer);
    busy = true;
    const n = ++latest;
    const done = (ok: boolean) => {
      if (n !== latest) return;
      busy = false;
      fails = ok ? 0 : fails + 1;
      const wait = retryWait(fails, every);
      timer = wait < every && mayHurry() ? setTimeout(hurry, wait) : setTimeout(run, every);
    };
    job(force).then(() => done(true), () => done(false));
  };
  return {
    run,
    /** Back online: don't wait out the pause after a failure. */
    online: () => {
      if (busy || !fails || !mayHurry()) return;
      fails = Math.min(fails, 4); // if this fails too, 40 s until the next
      hurry();
    },
    stop: () => {
      latest++;
      busy = false;
      clearTimeout(timer);
    },
  };
}
