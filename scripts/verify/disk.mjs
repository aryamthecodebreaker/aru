// What disk.py does in the app: node disk.mjs read|remove|look
import { chromium } from "playwright-core";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(s, name, fn) {
  for (const end = Date.now() + s * 1000; Date.now() < end; await sleep(500)) {
    const v = await Promise.resolve().then(fn).catch(() => null);
    if (v) return v;
  }
  console.log("on screen:", (await text().catch(String)).slice(0, 800));
  throw new Error(`${name}: not within ${s} s`);
}
const browser = await until(60, "Aru", () => chromium.connectOverCDP("http://127.0.0.1:9333"));
const main = await until(40, "the main window", () => browser.contexts().flatMap((c) => c.pages()).find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
const ask = (c, a) => main.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [c, a]);
const text = async () => (await main.locator("body").innerText()).replace(/\s+/g, " ");
const go = (name) => main.getByRole("button", { name: new RegExp(`^${name}`) }).first().click({ timeout: 5000 });
await sleep(8000);
await main.getByRole("button", { name: "Skip tour" }).click({ timeout: 3000 }).catch(() => {});
console.log("accounts:", JSON.stringify((await ask("accounts_list")).map((a) => a.email)));
if (process.argv[2] === "read") {
  await go("Inbox");
  await until(20, "the mail", async () => (await text()).includes("Hello alex"));
  await main.getByText("Hello alex").first().click();
  await sleep(4000);
  const shown = await Promise.all(main.frames().map((f) => f.locator("body").innerText().catch(() => "")));
  console.log("its text was open:", shown.some((t) => t.includes("SecretBodyAlex")));
  await main.getByRole("button", { name: /images|pictures/i }).first().click({ timeout: 2000 }).catch(() => {});
  await go("Calendar");
  await sleep(4000);
  console.log("calendar shown:", (await text()).includes("Lunch of alex"));
  await go("Money");
  await sleep(8000);
  console.log("money shown:", (await text()).includes("ShopAlex"));
} else if (process.argv[2] === "remove") {
  await ask("account_remove", { email: "alex@example.com" });
  await sleep(3000);
  console.log("accounts after:", JSON.stringify((await ask("accounts_list")).map((a) => a.email)));
} else {
  for (const s of ["Inbox", "Calendar", "Money"]) {
    await go(s);
    await sleep(1500);
    console.log(s, "shows alex:", /alex/i.test(await text()));
  }
  console.log("money_list still answers:", JSON.stringify(await ask("money_summary", {}).catch((e) => String(e))).slice(0, 200));
}
await sleep(1000);
process.exit(0);
