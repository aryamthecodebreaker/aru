import { expect, it } from "vitest";
import { appName } from "./apps";

it("names apps the way people do", () => {
  expect(appName("msedge")).toBe("Microsoft Edge");
  expect(appName("WINWORD")).toBe("Word");
  expect(appName("firefox")).toBe("Firefox");
  expect(appName("")).toBe("Other");
});
