// @vitest-environment jsdom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createUndo, UndoBar } from "./feedback";

type UndoHook = ReturnType<typeof createUndo<string>>;
const mounted = new Set<ReturnType<typeof createRoot>>();

function mount(useUndo: UndoHook, restore: (value: string) => unknown) {
  let controls!: ReturnType<UndoHook>;
  const host = document.createElement("div");
  const root = createRoot(host);
  function Panel() {
    controls = useUndo(restore);
    return createElement(UndoBar, { undo: controls.undo });
  }
  mounted.add(root);
  act(() => root.render(createElement(Panel)));
  return {
    host,
    offer: (value: string) => act(() => controls.offerUndo("Deleted.", value)),
    clear: () => act(controls.clearUndo),
    current: () => controls.undo,
    click: () => act(() => host.querySelector("button")?.click()),
    close: () => {
      act(() => root.unmount());
      mounted.delete(root);
    },
  };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
});
afterEach(() => {
  for (const root of mounted) act(() => root.unmount());
  mounted.clear();
  vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("keeps an offer after folding and restores through the newly mounted panel", () => {
  const useUndo = createUndo<string>();
  const original = vi.fn();
  const first = mount(useUndo, original);
  first.offer("draft");
  expect(first.host.textContent).toContain("Deleted.");
  first.close();

  act(() => vi.advanceTimersByTime(2000));
  const restore = vi.fn();
  const reopened = mount(useUndo, restore);
  expect(reopened.host.textContent).toContain("Deleted.");
  reopened.click();
  expect(restore).toHaveBeenCalledExactlyOnceWith("draft");
  expect(original).not.toHaveBeenCalled();
  expect(reopened.host.querySelector("button")).toBeNull();
  reopened.click();
  expect(restore).toHaveBeenCalledTimes(1);
});

it("does not restart the original eight-second deadline after folding", () => {
  const useUndo = createUndo<string>();
  const first = mount(useUndo, vi.fn());
  first.offer("old");
  first.close();

  act(() => vi.advanceTimersByTime(7999));
  const restore = vi.fn();
  const reopened = mount(useUndo, restore);
  expect(reopened.current()).not.toBeNull();
  act(() => vi.advanceTimersByTime(1));
  expect(reopened.current()).toBeNull();
  expect(reopened.host.querySelector("button")).toBeNull();
  expect(restore).not.toHaveBeenCalled();
});

it("replaces an offer without letting the old timer or callback undo the new one", () => {
  const useUndo = createUndo<string>();
  const restore = vi.fn();
  const panel = mount(useUndo, restore);
  panel.offer("old");
  const old = panel.current()!;
  act(() => vi.advanceTimersByTime(4000));
  panel.offer("new");
  act(() => old.run());
  expect(restore).not.toHaveBeenCalled();
  act(() => vi.advanceTimersByTime(4000));
  expect(panel.current()).not.toBeNull();
  panel.click();
  expect(restore).toHaveBeenCalledExactlyOnceWith("new");
});

it("keeps panel offers independent and clears only the requested offer", () => {
  const scratch = mount(createUndo<string>(), vi.fn());
  const restore = vi.fn();
  const shelf = mount(createUndo<string>(), restore);
  scratch.offer("scratch");
  shelf.offer("shelf");
  const stale = scratch.current()!;
  scratch.clear();
  act(() => stale.run());
  expect(scratch.current()).toBeNull();
  expect(shelf.current()).not.toBeNull();
  shelf.click();
  expect(restore).toHaveBeenCalledExactlyOnceWith("shelf");
});
