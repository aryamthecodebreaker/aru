// How long Aru takes to start, in the real app on Windows: opened by hand
// (pill and main window) and at sign-in (pill only), each with everything
// still in memory from the last start and with nothing in memory, as after
// the PC was off.
//
//   node scripts/start-check.mjs <label>=<path to aru.exe> [more ...] [--runs 5]
//
// Several builds take turns, so a slow spell on the machine hits them all.
// Times come from the pages themselves (their first paint), so this also
// works on a release that is already out. Needs an administrator: it talks to
// the pages over WebView2's debugging port, asked for by policy (HKLM), and
// empties Windows' file cache.
import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const at = process.argv.indexOf("--runs");
const RUNS = at > 0 ? Number(process.argv[at + 1]) : 5;
const BUILDS = process.argv.slice(2, at > 0 ? at : undefined).map((a) => ({ label: a.slice(0, a.indexOf("=")), exe: a.slice(a.indexOf("=") + 1) }));
const PORT = 9335;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const LOG = `${process.env.APPDATA}\\dev.aru.app\\aru.log`;
const D = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
const VARIANTS = {
  base: "",
  quiet: "--disable-background-networking --disable-component-update --no-first-run --disable-sync --disable-default-apps --disable-extensions",
  noproxy: "--no-proxy-server",
  ingpu: "--in-process-gpu",
  noocc: D + ",CalculateNativeWinOcclusion",
  spare: D + " --enable-features=SpareRendererForSitePerProcess",
  nocrash: "--disable-breakpad --disable-crash-reporter",
  nogpu: "--disable-gpu",
};
const KINDS = [
  { name: "opened by hand", args: [], cold: false },
  { name: "at sign-in", args: ["--background"], cold: false },
  { name: "opened by hand, cold", args: [], cold: true },
  { name: "at sign-in, cold", args: ["--background"], cold: true },
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve(fn()).catch(() => null);
    if (v) return v;
    await sleep(100);
  }
  throw new Error(`${what}: not within ${ms / 1000} s`);
}

function stop() {
  try {
    execFileSync("taskkill", ["/F", "/T", "/IM", "aru.exe"], { stdio: "ignore" });
  } catch {
    /* not running */
  }
}

// Windows keeps files it has read in spare memory (the standby list), so a
// second start reads nothing from the disk. This lets go of all of it, after
// writing out what is still waiting to be saved.
const FORGET = `
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Cache {
  [DllImport("ntdll.dll")] static extern int NtSetSystemInformation(int c, ref int v, int n);
  [DllImport("ntdll.dll")] static extern int RtlAdjustPrivilege(int p, bool on, bool thread, out bool was);
  public static void Forget() {
    bool was; RtlAdjustPrivilege(13, true, false, out was);
    foreach (int step in new[] { 2, 3, 4 }) {
      int v = step; int r = NtSetSystemInformation(80, ref v, 4);
      if (r != 0) throw new Exception("memory list command " + step + ": " + r.ToString("x"));
    }
  }
}
'@
[Cache]::Forget()`;
const forget = () => execFileSync("powershell", ["-NoProfile", "-Command", FORGET], { stdio: ["ignore", "ignore", "inherit"] });

/** When the page first drew something, on the wall clock. */
const firstPaint = (page) =>
  page.evaluate(() => {
    const p = performance.getEntriesByName("first-contentful-paint")[0];
    return p ? performance.timeOrigin + p.startTime : null;
  });

async function start(exe, { args, cold }) {
  stop();
  await sleep(1500);
  if (cold) forget();
  const began = Date.now();
  spawn(exe, args, { stdio: "ignore", detached: true }).unref();
  // Looking is left until later, so it doesn't slow the start down.
  await sleep(3000);
  const browser = await until(60_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  try {
    const page = (what, is) => until(30_000, what, () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("tauri.localhost") && is(p.url())));
    const notch = await page("notch page", (u) => u.includes("w=notch"));
    const out = { pill: (await until(20_000, "pill", () => firstPaint(notch))) - began };
    if (!args.length) {
      const main = await page("main window", (u) => !u.includes("w="));
      out["main window"] = (await until(20_000, "main window", () => firstPaint(main))) - began;
    }
    return out;
  } finally {
    await browser.close().catch(() => {});
  }
}

const steps = () => readFileSync(LOG, "utf8").split("\n").filter((l) => l.includes("started in")).at(-1)?.replace(/^.*?started in/, "started in");

const policy = (extra) => execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT} ${extra}`.trim(), "/f"], { stdio: "ignore" });
const got = {};
policy("");
const exe = BUILDS[0].exe;
await start(exe, KINDS[0]);
for (let i = 0; i < 7; i++)
  for (const [name, extra] of Object.entries(VARIANTS)) {
    policy(extra);
    try {
      const r = await start(exe, KINDS[0]);
      (got[name] ??= []).push([r.pill, r["main window"]]);
      console.log(`${name} | ${r.pill.toFixed(0)} ${r["main window"].toFixed(0)} | ${steps()}`);
    } catch (e) { console.log(`${name} | ${e.message}`); }
  }
stop();
for (const [n, v] of Object.entries(got)) console.log(`| ${n} | pill ${median(v.map((x) => x[0])).toFixed(0)} | main ${median(v.map((x) => x[1])).toFixed(0)} |`);
