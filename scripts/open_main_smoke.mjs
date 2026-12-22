// Opens the main window from the notch in the real app on Windows, and checks
// that both pages still get answers from Rust afterwards. Then does the same
// by starting Aru a second time, as the Start menu does. In 0.3.4 to 0.3.16
// this could jam every page until Aru was restarted.
//
//   node scripts/open_main_smoke.mjs <path to aru.exe>
//
// Talks to the pages over WebView2's remote debugging port. The port is asked
// for by policy (HKLM), because WebView2 can ignore the environment variable
// for an app run as administrator, as on CI. Needs an administrator.
import { spawn, execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const exe = process.argv[2];
const PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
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

// Starts Aru with only the notch, runs `open`, and checks both pages after it.
async function check(how, open, isMain) {
  const app = spawn(exe, ["--background"], { stdio: "ignore" });
  let browser;
  try {
    browser = await until(60_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
    const pages = () => browser.contexts().flatMap((c) => c.pages());
    const isNotch = (p) => p.url().includes("w=notch");
    const notch = await until(30_000, "notch page", () => pages().find(isNotch));
    await until(30_000, "notch page ready", () => ask(notch, "notch"));
    if (pages().some((p) => !isNotch(p))) throw new Error("the main window was already there, so this proves nothing");

    await open(notch);
    await sleep(5_000);
    await ask(notch, "notch");
    const main = await until(30_000, "main page", () => pages().find((p) => !isNotch(p) && isMain(p.url())));
    await ask(main, "main");
    await until(30_000, "main page drawn", () => main.evaluate(() => (document.getElementById("root")?.childElementCount ?? 0) > 0));
    console.log(`PASS  ${how}: the notch and the main window both answer`);
    return true;
  } catch (e) {
    console.log(`FAIL  ${how}: ${e.message}`);
    try {
      console.log(execFileSync("tasklist", { encoding: "utf8" }).split("\n").filter((l) => /aru|webview/i.test(l)).join("\n"));
      console.log(readFileSync(`${process.env.APPDATA}\\dev.aru.app\\aru.log`, "utf8").split("\n").slice(-15).join("\n"));
    } catch {}
    return false;
  } finally {
    await within(browser?.close() ?? Promise.resolve(), 5_000, "disconnect").catch(() => {});
    // Aru, its watchdog and its WebView2 processes.
    try {
      execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {}
    await sleep(3_000);
  }
}

execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });

// Not awaited in the page: with the bug, this never answers.
const fromNotch = await check(
  "opened from the notch",
  (notch) => notch.evaluate(() => void window.__TAURI_INTERNALS__.invoke("open_main", { view: "inbox:all" })),
  (url) => url.includes("view=inbox"),
);
const again = await check("started a second time", async () => void spawn(exe, [], { stdio: "ignore" }), (url) => url.includes("index.html") || url.endsWith("/"));
execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
process.exit(fromNotch && again ? 0 : 1);
