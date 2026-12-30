// @vitest-environment jsdom
import { expect, it } from "vitest";
import { matchingSettings, settingsOnPage } from "./settingsSearch";

const page = document.createElement("div");
page.innerHTML = `<section class="group"><div class="group-h"><h2>Water</h2></div>
  <div class="srow"><div class="srow-l">Daily goal</div><div class="srow-h">Glasses to drink</div></div>
  <div class="srow" hidden><div class="srow-l">Hidden</div></div>
  <div class="srow"><div class="srow-l">Reminders</div></div></section>
  <section class="group"><div class="group-h"><h2>Email accounts</h2></div><form class="add-account">
    <button class="btn primary">Sign in with Google</button><label><span class="srow-l">Any other email</span><input placeholder="you@icloud.com"></label></form></section>
  <section class="group"><div class="group-h"><h2>Notch</h2></div>
    <div class="srow"><div class="srow-l">Ticker</div><button class="chip">Next meeting</button></div>
    <div class="srow"><div class="srow-l">Colour wave</div></div></section>`;
// jsdom has no layout. Give the fixture rows a box.
for (const row of page.querySelectorAll(".srow, .btn, label")) Object.defineProperty(row, "getClientRects", { value: () => [new DOMRect()] });
const rows = settingsOnPage(page);


it("finds visible settings by section", () => {
  expect(matchingSettings(rows, "WATER").map((s) => s.name)).toEqual(["Daily goal", "Reminders"]);
});
it("matches names and hints together regardless of case", () => {
  expect(matchingSettings(rows, "  GOAL  glasses ")[0].target).toBe(page.querySelector(".srow"));
});
it("finds what people call things, and ways to add an email", () => {
  const names = (q: string) => matchingSettings(rows, q).map((s) => s.name);
  expect(names("gmail")).toEqual(["Sign in with Google"]);
  expect(names("sign in")).toEqual(["Sign in with Google"]);
  expect(names("icloud")).toEqual(["Any other email"]);
  expect(names("next meeting")).toEqual(["Ticker"]);
  expect(names("color")).toEqual(["Colour wave"]);
});
it("returns no matches for missing settings", () => {
  expect(matchingSettings(rows, "weather")).toEqual([]);
});
