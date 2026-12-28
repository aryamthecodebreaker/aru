// "What's running" in the real app on Windows, with odd programs made for it:
// it must point at each one with its reason, leave Windows' own alone, end one
// when told to, and do nothing at all while closed.
//
//   node scripts/running_smoke.mjs <path to aru.exe>
//
// Needs an administrator (as open_main_smoke.mjs does), and adds a scheduled
// task and a startup entry, which it takes away again.
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const exe = process.argv[2];
const OUT = "running-shots";
const PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const RUN = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const MIC = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone\\NonPackaged";
const TASK = "Aru smoke test";
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const quiet = (cmd, ...args) => execFileSync(cmd, args, { stdio: "ignore" });
const tidy = (cmd, ...args) => {
  try {
    quiet(cmd, ...args);
  } catch {}
};
async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve(fn()).catch(() => null);
    if (v) return v;
    await sleep(150);
  }
  throw new Error(`${what}: not within ${ms / 1000} s`);
}
let failed = 0;
const say = (ok, what) => {
  if (!ok) failed++;
  console.log(`${ok ? "PASS" : "FAIL"}  ${what}`);
};

// ---- the odd ones: a program that only waits, made here, so nobody signed it
const dir = join(tmpdir(), "aru-odd");
const pub = "C:\\Users\\Public\\aru-odd";
mkdirSync(dir, { recursive: true });
mkdirSync(pub, { recursive: true });
const src = join(dir, "wait.cs");
const waiter = join(dir, "waiter.exe");
const fake = join(pub, "svchost.exe");
writeFileSync(src, "class P { static void Main() { System.Threading.Thread.Sleep(600000); } }");
quiet("C:\\Windows\\Microsoft.NET\\Framework64\\v4.0.30319\\csc.exe", "/nologo", "/target:winexe", `/out:${waiter}`, src);
copyFileSync(waiter, fake);
const started = [spawn(waiter, [], { stdio: "ignore" }), spawn(fake, [], { stdio: "ignore" }), spawn("powershell.exe", ["-NoProfile", "-WindowStyle", "Hidden", "-Command", "Start-Sleep 600"], { stdio: "ignore" })];
quiet("reg", "add", RUN, "/v", "AruSmoke", "/t", "REG_SZ", "/d", `"${waiter}" /quiet`, "/f");
// Windows' record of a program that has the microphone open: started, not stopped.
const micKey = `${MIC}\\${waiter.replaceAll("\\", "#")}`;
const filetime = (BigInt(Date.now()) + 11644473600000n) * 10000n;
quiet("reg", "add", micKey, "/v", "LastUsedTimeStart", "/t", "REG_QWORD", "/d", String(filetime), "/f");
quiet("reg", "add", micKey, "/v", "LastUsedTimeStop", "/t", "REG_QWORD", "/d", "0", "/f");

quiet("reg", "add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f");
const app = spawn(exe, ["--background"], { stdio: "ignore" });
let browser;
try {
  browser = await until(90_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  const notch = await until(60_000, "notch page", () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("w=notch")));
  const call = (cmd, args = {}) => notch.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  await until(30_000, "Aru's answer", () => call("settings_all"));

  // ---- what Rust says, and how long it takes
  let t = Date.now();
  let look = await call("running_look");
  console.log(`      first look: ${Date.now() - t} ms, ${look.programs.length} programs, ${look.checking} makers to check`);
  t = Date.now();
  let starters = await call("running_starters", { fresh: true });
  console.log(`      what starts by itself: ${Date.now() - t} ms, ${starters.length}`);
  t = Date.now();
  await until(120_000, "every maker checked", async () => {
    look = await call("running_look");
    starters = await call("running_starters", { fresh: false });
    return !look.checking && !starters.some((s) => s.maker.trust === "checking");
  });
  console.log(`      every maker checked: ${Date.now() - t} ms`);
  const times = [];
  for (let i = 0; i < 5; i++) {
    t = Date.now();
    await call("running_look");
    times.push(Date.now() - t);
  }
  console.log(`      a look after that: ${times.join(", ")} ms`);

  const of = (path) => look.programs.find((p) => p.exe?.toLowerCase() === path.toLowerCase());
  const has = (p, ...flags) => !!p && flags.every((f) => p.flags.includes(f));
  say(has(of(waiter), "unsigned", "temp"), `a program in the temp folder nobody signed: ${of(waiter)?.flags}`);
  say(has(of(fake), "unsigned", "pretends"), `svchost.exe outside Windows' folder: ${of(fake)?.flags}`);
  const shell = look.programs.find((p) => p.flags.includes("hidden"));
  say(shell?.file.toLowerCase() === "powershell.exe" && /Start-Sleep/.test(shell.commands[0]), `a hidden script, with its command: ${shell?.commands[0]}`);
  say(of(waiter)?.mic && look.uses.some((u) => u.what === "mic" && !u.to), "what has the microphone open");
  const real = look.programs.find((p) => p.exe?.toLowerCase() === "c:\\windows\\system32\\svchost.exe");
  say(real?.maker.trust === "signed" && /Microsoft/.test(real.maker.name) && !real.flags.length, `the real svchost.exe is Microsoft's: ${JSON.stringify(real?.maker)}`);
  say(look.programs.some((p) => p.me), "Aru is on its own list");
  say(look.programs.some((p) => p.servers.length), "some program is connected to the internet");
  const lost = look.programs.filter((p) => !p.exe && p.maker.trust !== "windows");
  say(!lost.length, `every program's file is known (${lost.map((p) => p.file)})`);
  say(has(starters.find((s) => s.name === "AruSmoke"), "unsigned", "temp"), "what starts when you sign in");
  const others = [...look.programs, ...starters].filter((p) => p.flags.length && !/aru/i.test(p.exe ?? "") && p !== shell);
  console.log(`      also pointed out on this machine (${others.length}):`);
  for (const p of others) console.log(`        ${p.how ?? "running"}  ${p.name}  [${p.flags}]  ${p.maker.name ?? "-"}  ${p.exe ?? p.command}`);
  const unsure = [...look.programs, ...starters].filter((p) => p.maker.trust === "unreadable");
  console.log(`      couldn't be checked (${unsure.length}): ${unsure.map((p) => `${p.name} (${p.command ?? p.file})`).join("; ").slice(0, 2000)}`);

  // ---- the panel, as someone uses it
  const picture = async (name) => notch.screenshot({ path: `${OUT}/${name}.jpg`, type: "jpeg", quality: 75 }).catch((e) => say(false, `${name}: no picture (${e.message.split("\n")[0]})`));
  await notch.evaluate(() => {
    const { invoke } = window.__TAURI_INTERNALS__;
    window.__looks = 0;
    try {
      window.__TAURI_INTERNALS__.invoke = (c, ...a) => ((window.__looks += c === "running_look" ? 1 : 0), invoke(c, ...a));
    } catch {}
  });
  await call("command_open").catch(() => {});
  await until(10_000, "the command bar", () => notch.locator("input").first().isVisible());
  await notch.locator("input").first().fill("what's running");
  await sleep(600);
  await notch.keyboard.press("Enter");
  await until(15_000, "the panel", () => notch.locator(".run-odd").first().isVisible());
  await until(30_000, "both odd programs", async () => (await notch.locator(".run-odd", { hasText: "aru-odd" }).count()) >= 2);
  await picture("worth-a-look");
  const card = notch.locator(".run-odd", { hasText: fake });
  say(/isn't in Windows' folder/.test(await card.innerText()), "the panel says why");
  await card.getByRole("button", { name: "End task" }).click();
  await card.getByRole("button", { name: "Sure? End it" }).click();
  await until(8000, "the impostor ended", () => started[1].exitCode !== null || started[1].signalCode !== null);
  say(true, "End task ends it, though it has a Windows name");
  await until(10_000, "it leaving the list", async () => !(await card.count()));
  // It starts by itself too, so there may be two cards for it.
  const known = notch.locator(".run-odd", { hasText: waiter }).filter({ hasText: "Running now" });
  await known.getByRole("button", { name: "I know this one" }).click();
  await until(5000, "the known one leaving", async () => !(await known.count()));
  say(/waiter/.test((await call("settings_all"))["running.known"] ?? ""), "\"I know this one\" is kept");
  await notch.getByRole("button", { name: "Starts by itself" }).click();
  await until(5000, "the first look's words", () => notch.getByText("This is Aru's first look").isVisible());
  await picture("starts-by-itself");
  await notch.getByRole("button", { name: "Mic, camera, internet" }).click();
  await sleep(400);
  await picture("mic-camera-internet");

  // ---- something new turns up while the panel is closed
  const looks = () => notch.evaluate(() => window.__looks);
  await call("command_close", { refocus: false }).catch(() => {});
  await until(15_000, "the panel closed", async () => !(await notch.locator(".run").count())).catch((e) => say(false, e.message));
  const before = await looks();
  await sleep(8000);
  say(before > 0 && before === (await looks()), `closed, it doesn't look (${before} looks)`);
  quiet("schtasks", "/create", "/tn", TASK, "/tr", `"${waiter}" /task`, "/sc", "onlogon", "/f");
  await call("command_open").catch(() => {});
  await until(10_000, "the command bar again", () => notch.locator("input").first().isVisible());
  await notch.locator("input").first().fill("what's running");
  await sleep(600);
  await notch.keyboard.press("Enter");
  await until(15_000, "the panel again", () => notch.locator(".run").isVisible());
  await notch.getByRole("button", { name: "Starts by itself" }).click();
  const fresh = notch.getByRole("region", { name: "New this week" });
  await until(15_000, "the new task", () => fresh.getByText(TASK).isVisible());
  say((await fresh.getByRole("listitem").count()) === 1, "a task added since the last look is the only new one");
  await picture("new-this-week");
} catch (e) {
  say(false, e.message);
  const page = browser?.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("w=notch"));
  await page?.screenshot({ path: `${OUT}/failed.jpg`, type: "jpeg", quality: 75 }).catch(() => {});
} finally {
  await Promise.race([browser?.close(), sleep(3000)]).catch(() => {});
  for (const p of [app, ...started]) p.kill();
  tidy("schtasks", "/delete", "/tn", TASK, "/f");
  tidy("reg", "delete", RUN, "/v", "AruSmoke", "/f");
  tidy("reg", "delete", micKey, "/f");
  tidy("reg", "delete", POLICY, "/v", "aru.exe", "/f");
  await sleep(500);
  for (const d of [dir, pub])
    try {
      rmSync(d, { recursive: true, force: true });
    } catch {}
}
process.exit(failed ? 1 : 0);
