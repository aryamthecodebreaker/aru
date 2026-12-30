// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { api } from "./api";
import { useNow, useSettings } from "./hooks";

vi.mock("./api", () => ({ api: { settingsAll: vi.fn(), settingsSet: vi.fn() }, errText: String, on: vi.fn(() => () => {}) }));

it("retries a failed settings load on its own, backing off, then shows the saved values", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  const load = vi.mocked(api.settingsAll);
  load.mockRejectedValueOnce("database busy").mockRejectedValueOnce("database busy").mockResolvedValue({ theme: "dark" });
  const Theme = () => useSettings().s.theme ?? "default";
  const host = document.createElement("div");
  const root = createRoot(host);
  const render = () => act(async () => root.render(createElement(Theme)));
  const wait = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));
  try {
    await render();
    await render(); // a render while waiting must not ask again
    expect(load).toHaveBeenCalledTimes(1);
    expect(host.textContent).toBe("default");
    await wait(1000);
    expect(load).toHaveBeenCalledTimes(2);
    await wait(1999);
    expect(load).toHaveBeenCalledTimes(2);
    await wait(1);
    expect(load).toHaveBeenCalledTimes(3);
    expect(host.textContent).toBe("dark");
  } finally {
    await act(async () => root.unmount());
    vi.useRealTimers();
    vi.unstubAllGlobals();
  }
});

it("goes back to the stored value when a change can't be saved", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.mocked(api.settingsAll).mockResolvedValue({});
  vi.mocked(api.settingsSet).mockRejectedValueOnce("database busy").mockResolvedValue(undefined);
  let change = async (_: string) => {};
  const Size = () => {
    const { s, set } = useSettings();
    change = (v) => set("size", v);
    return s.size ?? "default";
  };
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(Size)));
    await act(async () => void (await expect(change("big")).rejects.toBe("database busy")));
    expect(host.textContent).toBe("default");
    await act(() => change("small"));
    expect(host.textContent).toBe("small");
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});

it("returns to the saved setting after two quick changes both fail", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.mocked(api.settingsSet).mockRejectedValueOnce("busy").mockRejectedValueOnce("busy");
  let change: ReturnType<typeof useSettings>["set"];
  const Volume = () => {
    const { s, set } = useSettings();
    change = set;
    return s.volume ?? "default";
  };
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(Volume)));
    await act(async () => {
      await Promise.allSettled([change("volume", "0.4"), change("volume", "0.5")]);
    });
    expect(host.textContent).toBe("default");
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});

it("reads the clock at once when the pace changes", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  vi.setSystemTime(0);
  const Clock = ({ ms }: { ms: number }) => useNow(ms);
  const host = document.createElement("div");
  const root = createRoot(host);
  const render = (ms: number) => act(async () => root.render(createElement(Clock, { ms })));
  try {
    await render(60_000);
    await act(async () => void (await vi.advanceTimersByTimeAsync(30_000)));
    expect(host.textContent).toBe("0");
    await render(1000);
    expect(host.textContent).toBe("30000");
  } finally {
    await act(async () => root.unmount());
    vi.useRealTimers();
    vi.unstubAllGlobals();
  }
});
