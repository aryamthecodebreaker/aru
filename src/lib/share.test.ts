import { expect, it } from "vitest";
import { shouldAskShare } from "./share";

it("asks once, about a call, where hiding works", () => {
  expect(shouldAskShare(undefined, true, 1)).toBe(true);
  expect(shouldAskShare("", true, 2)).toBe(true);
  expect(shouldAskShare(undefined, true, 0)).toBe(false);
  expect(shouldAskShare(undefined, false, 1)).toBe(false);
  // Either answer is final.
  expect(shouldAskShare("0", true, 1)).toBe(false);
  expect(shouldAskShare("1", true, 1)).toBe(false);
});
