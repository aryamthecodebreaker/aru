// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { CommandBar } from "./command";
import { api } from "../lib/api";

vi.mock("./data", () => ({ useNotch: () => ({ agents: [], events: [], accounts: [] }) }));
vi.mock("../lib/hooks", () => ({
  useNow: () => 0,
  useSettings: () => ({ s: {} }),
  useJsonSetting: (_: string, fallback: unknown) => [fallback, vi.fn().mockResolvedValue(undefined)],
}));
vi.mock("../lib/features", () => ({ useFeatures: () => ({ panelOn: () => false, toolOn: () => false }) }));
vi.mock("../lib/api", () => ({
  api: { launcherApps: async () => [], chromeProfiles: async () => [], clipHistory: async () => [], notes: async () => [], awakeGet: async () => 0, screensInfo: async () => null, clipCopy: vi.fn(async () => {}) },
}));

it("runs the new top result after editing a query with a deliberate pick", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const scroll = HTMLElement.prototype.scrollIntoView;
  HTMLElement.prototype.scrollIntoView = vi.fn();
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(CommandBar, { onClose: vi.fn(), onPanel: vi.fn(), onPickColor: vi.fn(), onPickFont: vi.fn(), flash: vi.fn() })));
    const input = host.querySelector("input")!;
    const type = (value: string) => act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    const key = (key: string) => act(async () => {
      input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
    });
    await type("example.org");
    await key("ArrowDown");
    await key("ArrowUp");
    expect(host.querySelector(".cmd-row.on")?.textContent).toContain("example.org");
    await type("6*7");
    await key("Enter");
    expect(api.clipCopy).toHaveBeenCalledWith("42");
  } finally {
    await act(async () => root.unmount());
    HTMLElement.prototype.scrollIntoView = scroll;
    vi.unstubAllGlobals();
  }
});
