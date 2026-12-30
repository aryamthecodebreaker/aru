// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fileDragOut = vi.hoisted(() => vi.fn());
vi.mock("../lib/api", () => ({ api: { fileDragOut } }));
import { draggingOut, pressFile } from "./dragout";

const press = { button: 0, pointerType: "mouse", clientX: 100, clientY: 100 };
const move = (x: number, buttons = 1) => window.dispatchEvent(new MouseEvent("pointermove", { clientX: x, clientY: 100, buttons }));

describe("dragging a file out of the Shelf", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    fileDragOut.mockReset().mockResolvedValue(undefined);
  });
  afterEach(() => vi.useRealTimers());

  it("starts once the pointer has really moved, and only once", async () => {
    const start = vi.fn();
    pressFile(press, "/a/b.txt", start, vi.fn());
    move(103);
    expect(fileDragOut).not.toHaveBeenCalled();
    move(110);
    move(130);
    expect(fileDragOut.mock.calls).toEqual([["/a/b.txt"]]);
    expect(start).toHaveBeenCalledOnce();
    // A drop on the notch itself can be told just after the end.
    await vi.advanceTimersByTimeAsync(100);
    expect(draggingOut()).toBe(true);
    await vi.advanceTimersByTimeAsync(1000);
    expect(draggingOut()).toBe(false);
  });

  it("stays a click when the button is let go, seen or not", () => {
    pressFile(press, "/a/b.txt", vi.fn(), vi.fn());
    window.dispatchEvent(new MouseEvent("pointerup"));
    move(130);
    pressFile(press, "/a/b.txt", vi.fn(), vi.fn());
    move(130, 0);
    move(160);
    expect(fileDragOut).not.toHaveBeenCalled();
  });

  it("says why when the file is gone, and can drag again", async () => {
    const wrong = vi.fn();
    fileDragOut.mockRejectedValue("That file is no longer there.");
    pressFile(press, "/a/gone.txt", vi.fn(), wrong);
    move(120);
    await vi.advanceTimersByTimeAsync(1000);
    expect(wrong).toHaveBeenCalledWith("That file is no longer there.");
    expect(draggingOut()).toBe(false);
  });
});
