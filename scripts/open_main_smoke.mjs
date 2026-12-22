// Opens the main window from the notch in the real app on Windows, and checks
// that both pages still get answers from Rust afterwards. In 0.3.4 to 0.3.16
// this could jam every page until Aru was restarted.
//
//   node scripts/open_main_smoke.mjs <path to aru.exe>
//
// Talks to the pages over WebView2's remote debugging port.
import { spawn, execFileSync } from "node:child_process";
import { createRequire } from "node:module";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const exe = process.argv[2];
const PORT = 9333;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const within = (p, ms, what) => Promise.race([p, sleep(ms).then(() => Promise.reject(new Error(`${what}: no answer in ${ms / 1000} s`)))]);

async function until(ms, what, fn) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try {
      const v = await fn();
      if (v) return v;
    } catch (e) {
      last = e;
    }
    await sleep(500);
  }
  throw new Error(`${what}: not within ${ms / 1000} s${last ? ` (${last.message})` : ""}`);
}

// Asks Rust something from a page and waits for the answer.
const ask = (page, name) => within(page.evaluate(() => window.__TAURI_INTERNALS__.invoke("notch_hover_ack").then(() => true)), 15_000, `${name} page`);

const app = spawn(exe, ["--background"], {
  stdio: "ignore",
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
});
let code = 0;
try {
  const browser = await until(60_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  const pages = () => browser.contexts().flatMap((c) => c.pages());
  const isNotch = (p) => p.url().includes("w=notch");
  const notch = await until(30_000, "notch page", () => pages().find(isNotch));
  await until(30_000, "notch page ready", () => ask(notch, "notch"));
  if (pages().some((p) => !isNotch(p))) throw new Error("the main window was already there, so this proves nothing");
  console.log("PASS  the notch answers before");

  // Not awaited: with the bug, this never answers.
  await notch.evaluate(() => void window.__TAURI_INTERNALS__.invoke("open_main", { view: "inbox:all" }));
  await sleep(5_000);
  await ask(notch, "notch");
  console.log("PASS  the notch still answers after opening the main window");

  const main = await until(30_000, "main page", () => pages().find((p) => !isNotch(p) && p.url().includes("view=inbox")));
  await ask(main, "main");
  await until(30_000, "main page drawn", () => main.evaluate(() => (document.getElementById("root")?.childElementCount ?? 0) > 0));
  console.log("PASS  the main window loads and answers");
} catch (e) {
  console.log(`FAIL  ${e.message}`);
  code = 1;
} finally {
  // Aru, its watchdog and its WebView2 processes.
  try {
    execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {}
}
process.exit(code);
