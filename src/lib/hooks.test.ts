// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { api } from "./api";
import { useSettings } from "./hooks";

vi.mock("./api", () => ({ api: { settingsAll: vi.fn() }, errText: String, on: vi.fn(() => () => {}) }));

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
