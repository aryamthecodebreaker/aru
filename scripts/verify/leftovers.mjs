// The accounts an open Aru shows, for leftovers.ps1. The test installer has port 9222 built in.
import { chromium } from "playwright";
const end = Date.now() + 40_000;
for (;;) {
  try {
    const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
    const page = browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("tauri.localhost"));
    console.log((await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("accounts_list"))).map((a) => a.email).join(","));
    process.exit(0);
  } catch (e) {
    if (Date.now() > end) throw e;
    await new Promise((r) => setTimeout(r, 1000));
  }
}
