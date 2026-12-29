// @vitest-environment jsdom
import { expect, it } from "vitest";
import { matchingSettings, settingsOnPage } from "./settingsSearch";

const page = document.createElement("div");
page.innerHTML = `<section class="group"><div class="group-h"><h2>Water</h2></div>
  <div class="srow"><div class="srow-l">Daily goal</div><div class="srow-h">Glasses to drink</div></div>
  <div class="srow" hidden><div class="srow-l">Hidden</div></div>
  <div class="srow"><div class="srow-l">Reminders</div></div></section>`;
// jsdom has no layout. Give the fixture rows a box.
for (const row of page.querySelectorAll(".srow")) Object.defineProperty(row, "getClientRects", { value: () => [new DOMRect()] });
const rows = settingsOnPage(page);


it("finds visible settings by section", () => {
  expect(matchingSettings(rows, "WATER").map((s) => s.name)).toEqual(["Daily goal", "Reminders"]);
});
it("matches names and hints together regardless of case", () => {
  expect(matchingSettings(rows, "  GOAL  glasses ")[0].target).toBe(page.querySelector(".srow"));
});
it("returns no matches for missing settings", () => {
  expect(matchingSettings(rows, "weather")).toEqual([]);
});
