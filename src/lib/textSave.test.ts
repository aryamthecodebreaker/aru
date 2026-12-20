import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createTextSave } from "./textSave";

describe("text autosave", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("leaves untouched settings alone and coalesces typing", async () => {
    const save = vi.fn(async (_text: string) => {});
    const field = createTextSave(400, save);
    field.leave();
    field.edit("a");
    await vi.advanceTimersByTimeAsync(300);
    field.edit("ab");
    await vi.advanceTimersByTimeAsync(399);
    expect(save).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(save.mock.calls).toEqual([["ab"]]);
    expect(field.draft.get()).toBeNull();
  });

  it("flushes Clear on panel exit even while a previous save is in flight", async () => {
    let finish!: () => void;
    const slow = new Promise<void>((resolve) => { finish = resolve; });
    const save = vi.fn(async (_text: string) => {}).mockReturnValueOnce(slow);
    const field = createTextSave(500, save);
    field.edit("before");
    await vi.advanceTimersByTimeAsync(500);
    field.edit("");
    field.leave();
    expect(save.mock.calls).toEqual([["before"]]);
    expect(field.draft.get()?.text).toBe("");
    finish();
    await vi.runAllTimersAsync();
    expect(save.mock.calls).toEqual([["before"], [""]]);
    expect(field.draft.get()).toBeNull();
  });

  it("keeps an unsuccessful draft for retry without looping", async () => {
    const save = vi.fn(async (_text: string) => {}).mockRejectedValueOnce("busy");
    const field = createTextSave(500, save);
    field.edit("keep me");
    field.leave();
    await vi.runAllTimersAsync();
    expect(field.draft.get()).toEqual({ text: "keep me", status: "failed" });
    field.leave();
    expect(save).toHaveBeenCalledTimes(1);
    field.flush();
    await vi.runAllTimersAsync();
    expect(save.mock.calls).toEqual([["keep me"], ["keep me"]]);
    expect(field.draft.get()).toBeNull();
  });

  it("keeps oversized text copyable and resumes at the UTF-8 byte limit", async () => {
    const save = vi.fn(async (_text: string) => {});
    const field = createTextSave(500, save);
    const limit = "😀".repeat(5000);
    field.edit("previous");
    field.edit(limit + "x");
    field.leave();
    await vi.runAllTimersAsync();
    expect(field.draft.get()).toEqual({ text: limit + "x", status: "oversize" });
    expect(save).not.toHaveBeenCalled();
    field.edit(limit);
    await vi.advanceTimersByTimeAsync(500);
    expect(save.mock.calls).toEqual([[limit]]);
  });
});
