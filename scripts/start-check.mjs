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

// Says when the main window, drawn or still empty, comes on the screen. A
// process of its own, up before Aru is started, as nothing in Aru can tell.
const WATCH = `
Add-Type @'
using System; using System.Text; using System.Threading; using System.Runtime.InteropServices;
public static class Watch {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  public static long Wait() {
    for (int i = 0; i < 12000; i++) {
      IntPtr h = FindWindow(null, "Aru");
      if (h != IntPtr.Zero && IsWindowVisible(h)) return DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
      Thread.Sleep(5);
    }
    return 0;
  }
}
'@
"ready"
[Watch]::Wait()`;
async function watchWindow() {
  const ps = spawn("powershell", ["-NoProfile", "-Command", WATCH], { stdio: ["ignore", "pipe", "inherit"] });
  let said = "";
  ps.stdout.on("data", (d) => (said += d));
  await until(30_000, "window watcher", () => said.includes("ready"));
  return () => until(60_000, "main window", () => Number(said.match(/\d{13}/)?.[0]));
}

/** When the page first drew something, on the wall clock. */
const firstPaint = (page) =>
  page.evaluate(() => {
    const p = performance.getEntriesByName("first-contentful-paint")[0];
    return p ? performance.timeOrigin + p.startTime : null;
  });

async function start(exe, { args, cold }) {
  stop();
  await sleep(2000);
  const byHand = !args.length;
  const shown = byHand && (await watchWindow());
  if (cold) forget();
  const began = Date.now();
  spawn(exe, args, { stdio: "ignore", detached: true }).unref();
  // Looking is left until later, so it doesn't slow the start down.
  await sleep(cold ? 12000 : 4000);
  const browser = await until(60_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  try {
    const page = (what, is) => until(30_000, what, () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("tauri.localhost") && is(p.url())));
    const notch = await page("notch page", (u) => u.includes("w=notch"));
    const out = { "pill drawn": (await until(20_000, "pill", () => firstPaint(notch))) - began };
    if (byHand) {
      const main = await page("main window", (u) => !u.includes("w="));
      out["window shown"] = (await shown()) - began;
      if (!(await main.evaluate(() => document.hasFocus()))) console.log("the main window's page doesn't have the keyboard");
      out["window drawn"] = (await until(20_000, "main window", () => firstPaint(main))) - began;
    }
    return out;
  } finally {
    await browser.close().catch(() => {});
  }
}

const steps = () => readFileSync(LOG, "utf8").split("\n").filter((l) => l.includes("started in")).at(-1)?.replace(/^.*?started in/, "started in");

const results = new Map();
execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
try {
  // The first start after an install also fills WebView2's own caches.
  for (const { exe } of BUILDS) await start(exe, KINDS[0]);
  for (const kind of KINDS) {
    for (let i = 0; i < RUNS; i++) {
      for (const { label, exe } of BUILDS) {
        const r = await start(exe, kind);
        console.log(`${kind.name} | ${label} | ${Object.entries(r).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")} | ${steps()}`);
        for (const [what, ms] of Object.entries(r)) {
          const key = `${kind.name}: ${what}`;
          if (!results.has(key)) results.set(key, {});
          (results.get(key)[label] ??= []).push(ms);
        }
      }
    }
  }
} finally {
  stop();
  execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
}

const labels = BUILDS.map((b) => b.label);
const rows = [...results].map(([key, by]) => `| ${key} | ${labels.map((l) => (by[l] ? `${median(by[l]).toFixed(0)} (${Math.min(...by[l]).toFixed(0)}-${Math.max(...by[l]).toFixed(0)})` : "")).join(" | ")} |`);
const md = `### Start time\n\nMedian of ${RUNS} starts in ms (fastest-slowest).\n\n| What | ${labels.join(" | ")} |\n|---|${labels.map(() => "---|").join("")}\n${rows.join("\n")}\n`;
console.log(md);
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, md);
