// How long Aru takes to start, open the board, open each panel and open the
// main window, in the real app on Windows.
//
//   node scripts/speed-check.mjs <path to aru.exe> [--label name] [--runs 3]
//
// Everything is timed by the page itself (its own paint times), so it also
// works on a release that is already out: build two, run it on both, compare.
// It talks to the pages over WebView2's debugging port, asked for by policy
// (HKLM), so it needs an administrator. Don't run it while measuring memory.
import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const arg = (k, d) => {
  const i = process.argv.indexOf(k);
  return i > 0 ? process.argv[i + 1] : d;
};
const exe = process.argv[2];
const LABEL = arg("--label", "Aru");
const RUNS = Number(arg("--runs", "3"));
const PORT = 9334;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";

const LOG = `${process.env.APPDATA}\\dev.aru.app\\aru.log`;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve(fn()).catch(() => null);
    if (v) return v;
    await sleep(50);
  }
  throw new Error(`${what}: not within ${ms / 1000} s`);
}

const stop = () => {
  // The tree, so the WebView2 processes go too; the watchdog is a child as well.
  try {
    execFileSync("taskkill", ["/F", "/T", "/IM", "aru.exe"], { stdio: "ignore" });
  } catch {
    /* not running */
  }
};

/** When the page first drew something, on the wall clock. */
const firstPaint = (page) =>
  page.evaluate(() => {
    const p = performance.getEntriesByName("first-contentful-paint")[0];
    return p ? performance.timeOrigin + p.startTime : null;
  });

/** From `act` to the frame in which `sel` is there with something in it. */
const timed = (page, act, sel) =>
  page.evaluate(
    ([act, sel]) =>
      new Promise((done, fail) => {
        const start = performance.now();
        const look = () => {
          const el = document.querySelector(sel);
          if (el?.childElementCount) return requestAnimationFrame(() => done(performance.now() - start));
          if (performance.now() - start > 8000) return fail(new Error(`${sel} never drew`));
          requestAnimationFrame(look);
        };
        if (act.click) document.querySelectorAll(act.click)[act.nth ?? 0].click();
        else void window.__TAURI_INTERNALS__.invoke(act.invoke, act.args ?? {});
        requestAnimationFrame(look);
      }),
    [act, sel],
  );

async function run() {
  stop();
  await sleep(1500);
  const began = Date.now();
  spawn(exe, ["--background"], { stdio: "ignore", detached: true }).unref();
  const browser = await until(60_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  const pages = () => browser.contexts().flatMap((c) => c.pages());
  const notch = await until(30_000, "notch page", () => pages().find((p) => p.url().includes("w=notch")));
  const out = { panels: {}, again: {} };
  out["pill drawn after start"] = (await until(20_000, "pill", () => firstPaint(notch))) - began;
  out["page began after start"] = (await notch.evaluate(() => performance.timeOrigin)) - began;
  await sleep(5000);
  const cdp = await notch.context().newCDPSession(notch);
  const heap = async () => {
    await cdp.send("HeapProfiler.collectGarbage");
    return (await cdp.send("Runtime.getHeapUsage")).usedSize / 1048576;
  };
  out["notch page heap, pill only (MB)"] = await heap();

  // Held open by its pin, so the pointer's place doesn't matter.
  out["board, first opening"] = await timed(notch, { invoke: "settings_set", args: { key: "notch.pinned", value: "1" } }, ".board .board-body");
  await sleep(1500);
  await notch.evaluate(() => document.querySelector("button.apps-btn").click());
  await sleep(300);
  const titles = await notch.locator(".apps-grid .app-tile span").allInnerTexts();
  await notch.evaluate(() => document.querySelector("button.apps-btn").click());
  await sleep(300);
  for (const round of ["panels", "again"]) {
    for (const [i, t] of titles.entries()) {
      await notch.evaluate(() => document.querySelector("button.apps-btn").click());
      await sleep(150);
      out[round][t] = await timed(notch, { click: ".apps-grid .app-tile", nth: i }, `.board-body[aria-label$="${t}" i]`);
      await sleep(150);
    }
  }
  out["notch page heap, after every panel (MB)"] = await heap();
  await notch.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "notch.pinned", value: "0" }));
  await sleep(500);

  const asked = Date.now();
  await notch.evaluate(() => void window.__TAURI_INTERNALS__.invoke("open_main", { view: null }).catch(() => {}));
  const main = await until(30_000, "main page", () => pages().find((p) => !p.url().includes("w=") && p.url().includes("tauri.localhost")));
  out["main window drawn"] = (await until(20_000, "main window", () => firstPaint(main))) - asked;
  // Closed the way the X does; let go a minute later.
  await main.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }).catch(() => {}));
  await browser.close().catch(() => {});
  return out;
}

execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
const runs = [];
try {
  // The first start after an install also fills WebView2's own caches.
  for (let i = 0; i <= RUNS; i++) {
    const r = await run();
    if (i) runs.push(r);
  }
} finally {
  // --keep: leave it running, to measure what using it leaves in memory.
  if (!process.argv.includes("--keep")) stop();
  execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
}

const rows = Object.keys(runs[0])
  .filter((k) => typeof runs[0][k] === "number")
  .map((k) => [k, median(runs.map((r) => r[k])).toFixed(k.includes("MB") ? 1 : 0)]);
for (const [round, name] of [["panels", "panel, first time"], ["again", "panel, second time"]]) {
  const each = Object.keys(runs[0][round]).map((t) => [t, median(runs.map((r) => r[round][t]))]).sort((a, b) => b[1] - a[1]);
  rows.push([`${name}: typical`, median(each.map((e) => e[1])).toFixed(0)]);
  rows.push([`${name}: slowest three`, each.slice(0, 3).map(([t, ms]) => `${t} ${ms.toFixed(0)}`).join(", ")]);
}
const md = `### Speed: ${LABEL}\n\nMedian of ${RUNS} starts, in ms unless it says MB.\n\n| What | Result |\n|---|---|\n${rows.map(([k, v]) => `| ${k} | ${v} |`).join("\n")}\n`;
console.log(md);
// From 0.3.22 Aru writes down each start, step by step.
const starts = readFileSync(LOG, "utf8").split("\n").filter((l) => l.includes("started in"));
console.log(starts.slice(-RUNS - 1).join("\n"));
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, md);
