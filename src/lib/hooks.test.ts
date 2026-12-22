import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const { settingsAll } = vi.hoisted(() => {
  // Node has no window; the settings store schedules its retry on window.setTimeout.
  (globalThis as { window?: unknown }).window = globalThis;
  return { settingsAll: vi.fn() };
});

vi.mock("./api", () => ({
  api: { settingsAll: (...a: unknown[]) => settingsAll(...a), settingsSet: vi.fn() },
  errText: (e: unknown) => String(e),
  on: () => () => {},
}));

// No React tree here (jsdom cannot load in this environment), so a "render" is a
// call to useSettings(): it runs the same ensureLoaded() path a component render does.
vi.mock("react", async (orig) => ({
  ...(await orig<typeof import("react")>()),
  useSyncExternalStore: (_sub: unknown, get: () => unknown) => get(),
  useCallback: <T,>(f: T) => f,
}));

import { useSettings } from "./hooks";

const render = () => useSettings().s;

describe("useSettings startup load", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    settingsAll.mockReset();
  });

  it("re-renders and retries settingsAll after a transient failure, without a manual call", async () => {
    settingsAll
      .mockRejectedValueOnce(new Error("transient"))
      .mockResolvedValueOnce({ theme: "dark" });

    render();
    await vi.advanceTimersByTimeAsync(0);
    expect(settingsAll).toHaveBeenCalledTimes(1);

    // Renders during the backoff window must not fire more requests.
    render();
    render();
    await vi.advanceTimersByTimeAsync(0);
    expect(settingsAll).toHaveBeenCalledTimes(1);

    // The backoff timer retries the load on its own.
    await vi.advanceTimersByTimeAsync(1000);

    expect(settingsAll).toHaveBeenCalledTimes(2);
    expect(render()).toEqual({ theme: "dark" });
  });
});
