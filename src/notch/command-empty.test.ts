// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { CommandBar } from "./command";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(async () => Promise.reject("No browser found")) }));
vi.mock("./data", () => ({ useNotch: () => ({ agents: [], events: [], accounts: [] }) }));
vi.mock("../lib/hooks", () => ({
  useNow: () => 0,
  useSettings: () => ({ s: {} }),
  useJsonSetting: (key: string, fallback: unknown) => [key === "command.usage" ? { "tool:paste-as": { n: 9, at: 0 } } : fallback, vi.fn().mockResolvedValue(undefined)],
}));
vi.mock("../lib/features", () => ({ useFeatures: () => ({ panelOn: () => true, toolOn: () => true }) }));
vi.mock("../lib/api", async (real) => ({
  ...(await real<typeof import("../lib/api")>()),
  api: { launcherApps: async () => [], chromeProfiles: async () => [], clipHistory: async () => [], notes: async () => [], awakeGet: async () => 0, screensInfo: async () => ({ screens: [], current: null, follow_mouse: false, can_hide: false, can_stay_over: false }) },
}));

let host: HTMLElement;
let root: Root;
const onClose = vi.fn();
beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  HTMLElement.prototype.scrollIntoView = vi.fn();
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(createElement(CommandBar, { onClose, onPanel: vi.fn(), onPickColor: vi.fn(), onPickFont: vi.fn(), flash: vi.fn() })));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("lists the tools used most before anything is typed", () => {
  expect(host.querySelector(".cmd-row")?.textContent).toContain("Paste as");
});

it("says why a link didn't open, and stays open", async () => {
  const input = host.querySelector("input")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "example.org");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await act(async () => {
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  });
  expect(host.textContent).toContain("No browser found");
  expect(onClose).not.toHaveBeenCalled();
});
