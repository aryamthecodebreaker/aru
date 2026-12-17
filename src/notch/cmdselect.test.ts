import { describe, expect, it } from "vitest";
import { NO_PICK, reconcile, selectedIndex, step } from "./cmdselect";

describe("command bar selection", () => {
  it("defaults to the top row", () => {
    expect(selectedIndex(["a", "b"], NO_PICK)).toBe(0);
  });

  it("keeps Enter on the picked row when a new result arrives above it (review p.16)", () => {
    const before = ["agent:claude:website", "join:a/primary/design/100"];
    const picked = step(before, NO_PICK, 1);
    expect(before[selectedIndex(before, picked)]).toBe("join:a/primary/design/100");
    // Another session starts waiting and ranks above the call.
    const after = ["agent:claude:website", "agent:claude:aru", "join:a/primary/design/100"];
    const p = reconcile(after, picked);
    expect(after[selectedIndex(after, p)]).toBe("join:a/primary/design/100");
  });

  it("when the picked row disappears, nothing is selected until a new choice", () => {
    const p = reconcile(["x", "y"], { id: "gone", lost: false });
    expect(p).toEqual({ id: null, lost: true });
    expect(selectedIndex(["x", "y"], p)).toBe(-1);
    expect(step(["x", "y"], p, 1)).toEqual({ id: "x", lost: false });
    expect(step(["x", "y"], p, -1)).toEqual({ id: "y", lost: false });
  });

  it("arrow keys stop at the ends", () => {
    expect(step(["a", "b"], { id: "b", lost: false }, 1).id).toBe("b");
    expect(step(["a", "b"], { id: "a", lost: false }, -1).id).toBe("a");
  });
});
