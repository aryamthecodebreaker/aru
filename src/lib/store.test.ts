import { useSyncExternalStore } from "react";
import { describe, expect, it, vi } from "vitest";
import { createStore } from "./store";

vi.mock("react", () => ({ useSyncExternalStore: vi.fn() }));

describe("createStore", () => {
  it("returns its initial value and accepts direct and functional updates", () => {
    const store = createStore(1);
    expect(store.get()).toBe(1);
    store.set(3);
    expect(store.get()).toBe(3);
    store.set((current) => current * 2);
    expect(store.get()).toBe(6);
  });

  it("notifies subscribers after updating the snapshot, and stops after unsubscribe", () => {
    const store = createStore(0);
    const hook = vi.mocked(useSyncExternalStore);
    hook.mockClear();
    store.use();
    const [subscribe, getSnapshot] = hook.mock.calls[0];
    const first = vi.fn(() => getSnapshot());
    const second = vi.fn(() => getSnapshot());
    const unsubscribeFirst = subscribe(first);
    const unsubscribeSecond = subscribe(second);

    expect(getSnapshot()).toBe(0);
    store.set(7);
    expect(first).toHaveReturnedWith(7);
    expect(second).toHaveReturnedWith(7);
    unsubscribeFirst();
    store.set((current) => current + 1);
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).toHaveBeenCalledTimes(2);
    expect(second).toHaveLastReturnedWith(8);
    unsubscribeSecond();
  });
});
