/** Calls `run` at once, then at most every `ms` while values keep coming,
 *  always ending on the last one. For sliders that drive something slow. */
export function throttle<T>(ms: number, run: (v: T) => void) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let waiting: { v: T } | null = null;
  const next = () => {
    timer = undefined;
    if (!waiting) return;
    const { v } = waiting;
    waiting = null;
    timer = setTimeout(next, ms);
    run(v);
  };
  return (v: T) => {
    waiting = { v };
    if (timer === undefined) next();
  };
}
