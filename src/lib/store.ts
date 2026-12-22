import { useSyncExternalStore } from "react";

/** Tiny shared state that survives panel switches (stopwatch, shelf drops). */
export function createStore<T>(initial: T) {
  let value = initial;
  const subs = new Set<() => void>();
  return {
    get: () => value,
    set(next: T | ((v: T) => T)) {
      value = typeof next === "function" ? (next as (v: T) => T)(value) : next;
      subs.forEach((f) => f());
    },
    use(): T {
      return useSyncExternalStore(
        (f) => {
          subs.add(f);
          return () => subs.delete(f);
        },
        () => value,
      );
    },
  };
}

/** Like useState, but the value outlives the screen: work in progress is
 *  still there after the board closes (it does when the mouse leaves). */
export function createSession<T>(initial: T) {
  const store = createStore(initial);
  return () => [store.use(), store.set] as const;
}
