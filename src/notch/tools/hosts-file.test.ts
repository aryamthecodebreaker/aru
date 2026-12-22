// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { tool } from "./hosts-file";
import { ft } from "./files/shared";

vi.mock("./files/shared", () => ({ ft: vi.fn(), errText: String }));

it("keeps a space while typing a second host and saves only complete names", async () => {
  const entry = { kind: "entry", enabled: true, address: "127.0.0.1", names: ["one.test"], comment: "" };
  vi.mocked(ft).mockResolvedValueOnce({ lines: [entry], stamp: "first", path: "hosts" }).mockResolvedValueOnce("next");
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(tool.Comp!, { go: vi.fn(), pickColor: vi.fn(), pickFont: vi.fn(), fail: vi.fn(), flash: vi.fn() })));
    const input = host.querySelector<HTMLInputElement>('[aria-label="Host names"]')!;
    const append = (suffix: string) => act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, input.value + suffix);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await append(" ");
    expect(input.value).toBe("one.test ");
    await append("two.test ");
    await act(async () => host.querySelector<HTMLButtonElement>("button.primary")!.click());
    expect(ft).toHaveBeenCalledWith("hosts-file", "save", {
      lines: [{ ...entry, names: ["one.test", "two.test"] }], stamp: "first",
    });
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
