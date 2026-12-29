import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api, errText, on } from "./api";
import { createCache } from "./cache";

/** Listen to a Rust event for the component's lifetime. */
export function useEvent<T>(event: string, cb: (payload: T) => void) {
  const ref = useRef(cb);
  ref.current = cb;
  useEffect(() => on<T>(event, (p) => ref.current(p)), [event]);
}

export type Async<T> = {
  data: T | undefined;
  error: string | null;
  loading: boolean;
  reload: () => Promise<void>;
  set: (v: T) => void;
};

/** Run an async loader on mount and when deps change; keep the last good data
 *  while reloading so the screen doesn't flash empty. */
export function useAsync<T>(fn: () => Promise<T>, deps: unknown[] = []): Async<T> {
  const [data, setData] = useState<T>();
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const seq = useRef(0);
  const fnRef = useRef(fn);
  fnRef.current = fn;
  const reload = useCallback(async () => {
    const n = ++seq.current;
    setLoading(true);
    try {
      const v = await fnRef.current();
      if (n === seq.current) {
        setData(v);
        setError(null);
      }
    } catch (e) {
      if (n === seq.current) setError(errText(e));
    } finally {
      if (n === seq.current) setLoading(false);
    }
  }, []);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => void reload(), deps);
  return { data, error, loading, reload, set: setData };
}

const answers = createCache<unknown>(40);

/** useAsync for a read that has a name: opening it again, or going back to an
 *  earlier `key` (another month, another week), shows its last answer at once
 *  and refreshes behind it. `data` is only ever this key's answer. */
export function useCached<T>(key: string, fn: () => Promise<T>): Async<T> {
  const a = useAsync<{ key: string; value: T }>(async () => {
    const value: T = await fn();
    answers.set(key, value);
    return { key, value };
  }, [key]);
  return {
    ...a,
    data: a.data?.key === key ? a.data.value : (answers.get(key) as T | undefined),
    set: (value) => {
      answers.set(key, value);
      a.set({ key, value });
    },
  };
}

/** Give useCached an answer already in hand, so the next view needn't wait for it. */
export const remember = (key: string, value: unknown) => answers.set(key, value);
/** Whether useCached would show something for this key at once. */
export const haveAnswer = (key: string) => answers.get(key) !== undefined;

/** Re-run a loader every `ms` while mounted (and once immediately). */
export function usePoll<T>(fn: () => Promise<T>, ms: number, deps: unknown[] = []): Async<T> {
  const a = useAsync(fn, deps);
  useEffect(() => {
    const id = window.setInterval(() => void a.reload(), ms);
    return () => window.clearInterval(id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ms, ...deps]);
  return a;
}

/** Current time, re-rendering every `ms`. */
export function useNow(ms = 1000): number {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), ms);
    return () => window.clearInterval(id);
  }, [ms]);
  return now;
}

// ------------------------------------------------------------------ settings
// One shared copy per window, kept current by the `settings:changed` event
// (which every window receives, so the notch sees changes made in Settings).

let settings: Record<string, string> = {};
let loaded = false;
const subs = new Set<() => void>();
const notify = () => subs.forEach((f) => f());

function applySetting(key: string, value: string | undefined) {
  settings = { ...settings };
  if (value === undefined) delete settings[key];
  else settings[key] = value;
  notify();
}

// Text editors keep their own drafts. Publish to the ticker and other
// consumers only after the local write succeeds.
export async function saveSetting(key: string, value: string) {
  await api.settingsSet(key, value);
  if (settings[key] !== value) applySetting(key, value);
}

/** Settings this window is saving right now, and how many saves of each are under way. */
const saving = new Map<string, number>();
let listening = false;
let loadFailures = 0;
let retryTimer: number | undefined;

// Retry a failed load on a timer with exponential backoff (1s, 2s, 4s ... 30s),
// so the window recovers without a manual reload and a persistent failure
// cannot flood the backend on every render.
function scheduleRetry() {
  const delay = Math.min(1000 * 2 ** loadFailures, 30_000);
  loadFailures++;
  retryTimer = window.setTimeout(() => {
    retryTimer = undefined;
    ensureLoaded();
  }, delay);
}

function ensureLoaded() {
  if (loaded || retryTimer !== undefined) return;
  loaded = true;
  if (!listening) {
    listening = true;
    // While this window is still saving a setting, news of it is about an
    // older value, and would undo what was just typed or picked.
    on<[string, string]>("settings:changed", ([k, v]) => {
      if (!saving.has(k)) applySetting(k, v);
    });
  }
  api
    .settingsAll()
    .then((s) => {
      settings = { ...s, ...settings };
      loadFailures = 0;
      notify();
    })
    .catch(() => {
      loaded = false;
      scheduleRetry();
    });
}

/** Calls `f` with every saved setting once they load, and after each change. */
export function watchSettings(f: (s: Record<string, string>) => void) {
  subs.add(() => f(settings));
  ensureLoaded();
}

export function useSettings() {
  ensureLoaded();
  const snap = useSyncExternalStore(
    (f) => {
      subs.add(f);
      return () => subs.delete(f);
    },
    () => settings,
  );
  const set = useCallback(async (key: string, value: string) => {
    const before = settings[key];
    applySetting(key, value);
    saving.set(key, (saving.get(key) ?? 0) + 1);
    try {
      await api.settingsSet(key, value);
    } catch (e) {
      // Not saved: show what's really stored, unless it was changed again since.
      if (settings[key] === value) applySetting(key, before);
      throw e;
    } finally {
      const left = (saving.get(key) ?? 1) - 1;
      if (left) saving.set(key, left);
      else saving.delete(key);
    }
  }, []);
  return { s: snap, set };
}

/** A JSON value stored in one setting. */
export function useJsonSetting<T>(key: string, fallback: T): [T, (v: T) => Promise<void>] {
  const { s, set } = useSettings();
  let value = fallback;
  try {
    if (s[key]) value = JSON.parse(s[key]) as T;
  } catch {
    value = fallback;
  }
  return [value, (v: T) => set(key, JSON.stringify(v))];
}

/** Value that settles `ms` after the last change (for autosave and search). */
export function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const id = window.setTimeout(() => setV(value), ms);
    return () => window.clearTimeout(id);
  }, [value, ms]);
  return v;
}
