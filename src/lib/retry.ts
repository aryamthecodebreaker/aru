/** How long to wait after `fails` failures in a row: 2, 5, 10, 20, 40...
 *  seconds, never longer than the normal wait. */
export function retryWait(fails: number, every: number): number {
  if (!fails) return every;
  return Math.min(every, fails < 3 ? [2000, 5000][fails - 1] : 10_000 * 2 ** Math.min(fails - 3, 16));
}

/** Runs `job` at once and then `every` ms, but sooner after it fails (it
 *  rejects), so a start before the network is up doesn't cost a whole wait.
 *  One at a time; offline for hours is one try per normal wait. */
export function keepFresh(job: (force: boolean) => Promise<unknown>, every: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let fails = 0;
  let latest = 0;
  let busy = false;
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
      timer = setTimeout(run, retryWait(fails, every));
    };
    job(force).then(() => done(true), () => done(false));
  };
  return {
    run,
    /** Back online: don't wait out the pause after a failure. */
    online: () => {
      if (busy || !fails) return;
      fails = 0;
      run();
    },
    stop: () => {
      latest++;
      busy = false;
      clearTimeout(timer);
    },
  };
}
