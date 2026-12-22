// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { tool } from "./key-remapper";

const { persist } = vi.hoisted(() => ({ persist: vi.fn() }));
vi.mock("../../lib/api", () => ({ api: { tool: async () => [] }, errText: String }));
vi.mock("../../lib/hooks", async () => {
  const { useState } = await import("react");
  return {
    useSettings: () => ({ s: {} }),
    useJsonSetting: () => {
      const [rules, setRules] = useState(["Insert", "CapsLock", "Home"].map((key) => ({
        from: { key }, to: { key: "Escape" }, app: "", on: true,
      })));
      return [rules, async (next: typeof rules) => {
        setRules(next);
        await persist(next);
      }];
    },
  };
});

it("keeps the edited rule selected when an earlier rule is deleted", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const fail = vi.fn();
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(tool.Comp!, { go: vi.fn(), pickColor: vi.fn(), pickFont: vi.fn(), fail, flash: vi.fn() })));
    const click = (selector: string, index = 0) => act(async () => {
      host.querySelectorAll<HTMLButtonElement>(selector)[index].click();
    });
    await click(".kr-rule-body", 1);
    await click(".kr-rule .icon-btn");
    await click("button.primary");
    expect(persist).toHaveBeenCalledTimes(2);
    expect(persist).toHaveBeenLastCalledWith([
      expect.objectContaining({ from: { key: "CapsLock" } }),
      expect.objectContaining({ from: { key: "Home" } }),
    ]);
    persist.mockRejectedValueOnce(new Error("Save failed"));
    await click(".kr-rule-body");
    await click(".kr-rule .icon-btn");
    expect(fail).toHaveBeenCalledWith(new Error("Save failed"));
    expect(host.querySelector("button.primary")?.textContent).toContain("Add");
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
