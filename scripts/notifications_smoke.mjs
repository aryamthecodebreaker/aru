// Real Windows notifications on the notch, in the real app: off until turned
// on, shown when one arrives, quiet during Do not disturb, only from the apps
// picked, and never written down.
//
//   node scripts/notifications_smoke.mjs <path to aru.exe>
//
// Needs Windows 11 (Windows Server refuses access to notifications) and an
// administrator, as open_main_smoke.mjs does. Switches Do not disturb: don't
// run it on a computer in use.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const exe = process.argv[2];
const PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const SENDER = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";
const SENDER_KEY = `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\${SENDER}`;
const DATA = `${process.env.APPDATA}\\dev.aru.app`;
const MARK = "zebra-lantern";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (...args) => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", fileURLToPath(new URL("./toast.ps1", import.meta.url)), ...args], { stdio: "inherit" });

async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve(fn()).catch(() => null);
    if (v) return v;
    await sleep(100);
  }
  throw new Error(`${what}: not within ${ms / 1000} s`);
}

let failed = 0;
const say = (ok, what) => {
  if (!ok) failed++;
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
};

/** Windows' own record of who sent something, and when. */
const senders = () => execFileSync("reg", ["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings", "/s", "/v", "LastNotificationAddedTime"], { encoding: "utf8" });

/** A website's notification, through Edge started the ordinary way: started
 *  by Playwright it keeps notifications to itself. */
async function website(alerts) {
  const body = `${MARK} website`;
  const server = createServer((_, res) => res.end("<!doctype html><title>Chat</title>")).listen(0, "127.0.0.1");
  await new Promise((r) => server.once("listening", r));
  const url = `http://127.0.0.1:${server.address().port}`;
  const profile = mkdtempSync(join(tmpdir(), "aru-edge-"));
  const path = ["ProgramFiles(x86)", "ProgramFiles"].map((v) => join(process.env[v] ?? "", "Microsoft\\Edge\\Application\\msedge.exe")).find(existsSync);
  const edge = spawn(path, [`--user-data-dir=${profile}`, "--remote-debugging-port=9444", "--no-first-run", url], { stdio: "ignore" });
  let cdp;
  try {
    cdp = await until(30_000, "Edge", () => chromium.connectOverCDP("http://127.0.0.1:9444"));
    const context = cdp.contexts()[0];
    await context.grantPermissions(["notifications"], { origin: url });
    const page = await until(10_000, "the page", () => context.pages().find((p) => p.url().startsWith(url)));
    const before = senders();
    const outcome = await page.evaluate(
      (text) =>
        new Promise((done) => {
          const n = new Notification("Maya", { body: text });
          n.onshow = () => done("shown");
          n.onerror = () => done("refused");
          setTimeout(() => done("no answer"), 5000);
        }),
      body,
    );
    const hit = await until(8000, "website", async () => (await alerts(body))[0]).catch(() => null);
    const viaWindows = senders() !== before;
    console.log(`      Edge says: ${outcome}; Windows was given it: ${viaWindows}; from ${JSON.stringify(hit?.from)}, icon ${hit?.art ? "yes" : "no"}`);
    if (!viaWindows) console.log("SKIP  a website's notification: Edge drew it itself, so there was nothing for Aru to see");
    else say(hit, "a website's notification shows");
  } finally {
    await Promise.race([cdp?.close(), sleep(3000)]).catch(() => {});
    try {
      execFileSync("taskkill", ["/PID", String(edge.pid), "/T", "/F"], { stdio: "ignore" });
    } catch {}
    server.close();
  }
}

execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
const app = spawn(exe, ["--background"], { stdio: "ignore" });
let browser;
try {
  browser = await until(90_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  const notch = await until(60_000, "notch page", () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("w=notch")));
  const call = (cmd, args = {}) => notch.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  await until(30_000, "notch ready", () => call("notifs_state"));
  // Every alert the notch is told about, with when.
  await notch.evaluate(async () => {
    window.__alerts = [];
    const { transformCallback, invoke } = window.__TAURI_INTERNALS__;
    await invoke("plugin:event|listen", { event: "notch:alert", target: { kind: "Any" }, handler: transformCallback((e) => window.__alerts.push(e.payload)) });
  });
  const alerts = (body) => notch.evaluate((b) => window.__alerts.filter((a) => a.kind === "notif" && a.body.includes(b)), body);
  let n = 0;
  /** Sends one, and gives back the alert it caused, if any. */
  const send = async (wait = 3000) => {
    const body = `${MARK} ${++n}`;
    ps("-Title", "Maya", "-Body", body);
    const t = Date.now();
    const hit = await until(wait, "alert", async () => (await alerts(body))[0]).catch(() => null);
    if (hit) console.log(`      told ${Date.now() - t} ms after it was sent: ${hit.title} / ${hit.body} / icon ${hit.art ? "yes" : "no"}`);
    return hit;
  };

  ps("-Dnd", "off");
  const start = await call("notifs_state");
  say(start.support === "ok" && !start.on && !start.items.length, `off on a fresh install (${JSON.stringify(start)})`);
  say(!(await send()), "nothing shows while it's off");

  const on = await call("notifs_set_on", { on: true });
  say(on.on && on.items.length > 0, `turned on, and lists the one waiting (${on.items.length})`);
  await sleep(1500);
  say(!(await alerts(MARK)).length, "the one already waiting doesn't pop up");
  const first = await send();
  say(first?.title === "Maya" && first.body === `${MARK} ${n}` && first.from, "a new one shows on the notch");
  say(await notch.locator(".notif-peek-body", { hasText: MARK }).count(), "and can be read there");
  say(first?.art, "with the app's own icon");
  const told = (what, wait = 4000) => until(wait, what, async () => (await alerts(what)).length).catch(() => 0);
  ps("-Title", "Maya", "-Body", `${MARK} burst a`);
  ps("-Title", "Maya", "-Body", `${MARK} burst b`);
  say((await told("burst a")) === 1 && (await told("burst b")) === 1, "one right after another: both, once each");
  ps("-Title", "Maya", "-Body", `${MARK} tag a`, "-Tag", "chat");
  say(await told("tag a"), "one with a tag shows");
  ps("-Title", "Maya", "-Body", `${MARK} tag b`, "-Tag", "chat");
  say(await told("tag b"), "and so does the one that takes its place");
  ps("-Title", "Maya", "-Body", `${MARK} old layout`, "-Layout", "old");
  say(await told("old layout"), "an older app's layout can be read");
  // An app Windows was never told about. Windows may refuse it altogether.
  ps("-Title", "Maya", "-Body", `${MARK} stranger`, "-App", "Aru.Test.Stranger");
  console.log(`      an app Windows doesn't know: ${(await told("stranger")) ? "shown" : "not shown"}`);
  await website(alerts);
  const system = (await call("notifs_state")).apps.filter((a) => a.system);
  say(system.every((a) => !a.shown), `Windows' own notices start hidden (${system.map((a) => a.name).join(", ") || "none here"})`);

  ps("-Dnd", "on");
  say(!(await send()), "Do not disturb: nothing shows");
  const quiet = await call("notifs_state");
  say(quiet.quiet && quiet.items[0]?.body === `${MARK} ${n}`, "but it waits in the list");
  // Someone who keeps Do not disturb on reads everything in the list.
  const before = quiet.items.length;
  for (const x of ["a", "b", "c"]) ps("-Title", "Maya", "-Body", `${MARK} quiet ${x}`);
  const listed = await until(5000, "quiet list", async () => {
    const { items } = await call("notifs_state");
    return items.length === before + 3 && ["c", "b", "a"].every((x, i) => items[i].body === `${MARK} quiet ${x}`);
  }).catch(() => false);
  say(listed && !(await alerts(`${MARK} quiet`)).length, "several during Do not disturb: all in the list, newest first, none on the notch");
  ps("-Dnd", "off");
  say(await send(), "Do not disturb off: they show again");

  execFileSync("reg", ["add", SENDER_KEY, "/v", "ShowBanner", "/t", "REG_DWORD", "/d", "0", "/f"], { stdio: "ignore" });
  await sleep(1000);
  say(await send(), "Windows' own banner off for that app: the notch still shows it");
  execFileSync("reg", ["delete", SENDER_KEY, "/v", "ShowBanner", "/f"], { stdio: "ignore" });

  await call("settings_set", { key: "notifs.text", value: "0" });
  ps("-Title", "Maya", "-Body", `${MARK} hidden`);
  say(await until(3000, "hidden", async () => (await alerts("New notification")).length).catch(() => false), "text switched off: only the app is named");
  await call("settings_set", { key: "notifs.text", value: "1" });

  const off = await call("notifs_set_app", { id: SENDER, shown: false });
  // (Windows has some of its own waiting, such as AutoPlay's.)
  say(!off.items.some((i) => i.app.id === SENDER) && off.apps.some((a) => a.id === SENDER && !a.shown), "an app switched off leaves the list");
  say(!(await send()), "and no longer shows");
  const back = await call("notifs_set_app", { id: SENDER, shown: true });
  const left = await call("notifs_dismiss", { ids: [back.items[0].id] });
  say(left.items.length === back.items.length - 1, "dismissing one takes it off Windows' list");

  // "Clear all" from a list that is a moment behind: one is already gone.
  await send();
  const both = (await call("notifs_state")).items.filter((i) => i.app.id === SENDER).map((i) => i.id);
  await call("notifs_dismiss", { ids: [both[0]] });
  const cleared = await call("notifs_dismiss", { ids: both }).catch((e) => String(e));
  const kept = (await call("notifs_state")).items.filter((i) => i.app.id === SENDER).length;
  say(both.length > 1 && typeof cleared === "object" && !kept, `clearing ${both.length} when one is already gone clears the rest (${typeof cleared === "string" ? cleared : "no error"}, ${kept} left)`);

  await call("notifs_set_on", { on: false });
  say(!(await send()), "turned off: nothing shows");
  await call("notifs_set_on", { on: true });
  say(await send(), "and on again: they show");

  const leaks = readdirSync(DATA, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile())
    .map((f) => `${f.parentPath}\\${f.name}`)
    .filter((f) => {
      try {
        const b = readFileSync(f);
        return b.includes(MARK) || b.includes(Buffer.from(MARK, "utf16le"));
      } catch {
        return false;
      }
    });
  say(!leaks.length, `nothing they said was written down ${leaks.join(", ")}`);
  console.log(readFileSync(`${DATA}\\aru.log`, "utf8").split("\n").filter((l) => /notif/i.test(l)).join("\n"));
} catch (e) {
  say(false, e.message);
  try {
    console.log(readFileSync(`${DATA}\\aru.log`, "utf8").split("\n").slice(-15).join("\n"));
  } catch {}
} finally {
  await Promise.race([browser?.close(), sleep(5000)]).catch(() => {});
  try {
    execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {}
}
process.exit(failed ? 1 : 0);
