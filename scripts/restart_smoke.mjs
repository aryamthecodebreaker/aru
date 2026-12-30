// Restart (System panel) in the real app on Windows, on programs made for it
// and on the browsers this machine has: what was running really ends, it comes
// back as it was started, and nothing unsaved goes without a yes.
//
//   node scripts/restart_smoke.mjs <path to aru.exe>
//
// Needs an administrator (as open_main_smoke.mjs does). Restarts Explorer at the end.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";

const { chromium } = await import("playwright-core").catch(() => createRequire(import.meta.url)("playwright-core"));

const exe = process.argv[2];
const OUT = "running-shots";
const PORT = 9334;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const quiet = (cmd, ...args) => execFileSync(cmd, args, { stdio: "ignore" });
const ps = (script) => execFileSync("powershell.exe", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();
async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve().then(fn).catch(() => null);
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

// ---- a program with a window, a helper without one, and work to lose
const dir = join(tmpdir(), "aru restart");
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const file = (n) => join(dir, n);
writeFileSync(
  file("pad.cs"),
  `using System; using System.Diagnostics; using System.IO; using System.Windows.Forms;
class Pad : Form {
  static string dir = AppDomain.CurrentDomain.BaseDirectory;
  static bool Has(string f) { return File.Exists(Path.Combine(dir, f)); }
  [STAThread] static void Main(string[] args) {
    File.WriteAllText(Path.Combine(dir, "pad-" + Process.GetCurrentProcess().Id + ".txt"), string.Join("|", args) + "\\n" + Environment.CurrentDirectory);
    var h = new ProcessStartInfo(Path.Combine(dir, "padhelper.exe")) { UseShellExecute = false };
    Process.Start(h);
    Application.Run(new Pad());
  }
  Pad() {
    Text = "Pad"; Width = 500; Height = 300;
    FormClosing += (s, e) => {
      if (Has("stuck")) System.Threading.Thread.Sleep(600000);
      if (!Has("dirty")) return;
      // The person answers this one: here, by a file turning up.
      var ask = new Form { Text = "Save changes?", Width = 300, Height = 150, Owner = this };
      var t = new Timer { Interval = 100 };
      t.Tick += (a, b) => { if (Has("saved")) { File.Delete(Path.Combine(dir, "dirty")); File.Delete(Path.Combine(dir, "saved")); ask.DialogResult = DialogResult.OK; } if (Has("cancel")) { File.Delete(Path.Combine(dir, "cancel")); ask.DialogResult = DialogResult.Cancel; } };
      t.Start();
      e.Cancel = ask.ShowDialog(this) != DialogResult.OK;
      t.Stop();
    };
  }
}`,
);
writeFileSync(file("helper.cs"), "class P { static void Main() { System.Threading.Thread.Sleep(600000); } }");
const csc = "C:\\Windows\\Microsoft.NET\\Framework64\\v4.0.30319\\csc.exe";
quiet(csc, "/nologo", "/target:winexe", "/r:System.Windows.Forms.dll", `/out:${file("pad.exe")}`, file("pad.cs"));
quiet(csc, "/nologo", "/target:winexe", `/out:${file("padhelper.exe")}`, file("helper.cs"));
const pids = (name) => ps(`(Get-Process ${name} -ErrorAction SilentlyContinue).Id -join ','`).split(",").filter(Boolean).map(Number);

quiet("reg", "add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f");
const app = spawn(exe, ["--background"], { stdio: "ignore" });
let browser, notch;
const picture = (name) => notch?.screenshot({ path: `${OUT}/${name}.jpg`, type: "jpeg", quality: 75 }).catch((e) => console.log(`      ${name}: no picture (${e.message.split("\n")[0]})`));
const hits = [];
const server = createServer((q, r) => {
  hits.push({ path: q.url, cookie: q.headers.cookie ?? "" });
  if (q.url === "/big.js") return r.writeHead(200, { "cache-control": "max-age=99999", "content-type": "text/javascript" }).end(`//${"x".repeat(5e6)}`);
  r.writeHead(200, { "cache-control": "no-store", "content-type": "text/html", "set-cookie": "signed=in; max-age=99999" }).end(`<title>Page ${q.url}</title><script src="/big.js"></script>`);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const site = `http://127.0.0.1:${server.address().port}`;

try {
  browser = await until(90_000, "remote debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  notch = await until(60_000, "notch page", () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("w=notch")));
  const call = (cmd, args = {}) => notch.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  await until(30_000, "Aru's answer", () => call("settings_all"));
  await call("settings_set", { key: "notch.pinned", value: "1" });
  await call("settings_set", { key: "notch.panel", value: "stats" });
  await until(15_000, "the System panel", () => notch.locator(".tm-row").first().isVisible());

  const listed = async (path) => (await call("procs_snapshot")).groups.find((g) => g.exe?.toLowerCase() === path.toLowerCase());
  const search = notch.getByLabel("Search processes");
  const click = async (path) => {
    const g = await until(20_000, `${path} on the list`, () => listed(path));
    await search.fill(path);
    const li = notch.locator("li.tm-li").first();
    await until(8000, `${g.name}'s row`, async () => (await li.innerText()).startsWith(g.name));
    await li.hover().catch(() => {});
    await li.getByRole("button", { name: /^Restart / }).click({ timeout: 5000 });
    return g;
  };
  const said = () => notch.locator(".tm-msg").innerText({ timeout: 500 }).catch(() => "");
  const done = (ms = 40_000) => until(ms, "Restarted", async () => /^(Restarted|.*(closed, but|wouldn't|can't))/.test(await said()) && said());
  const ask = notch.getByRole("alertdialog");
  const pad = file("pad.exe");

  // ---- one click, nothing to lose
  const args = ["--note", "two words", 'say "hi"', "C:\\ends with\\"];
  spawn(pad, args, { cwd: "C:\\Windows\\Temp", stdio: "ignore" });
  await until(15_000, "Pad's window", () => /Pad/.test(ps("(Get-Process pad).MainWindowTitle")));
  let [old] = pids("pad");
  const [helper] = pids("padhelper");
  let t = Date.now();
  await click(pad);
  let end = await done();
  let [fresh] = pids("pad");
  say(/^Restarted/.test(end) && fresh && fresh !== old, `one click restarts it (${Date.now() - t} ms, ${old} -> ${fresh}): ${end}`);
  say(!pids("padhelper").includes(helper), "the helper it left behind is gone too");
  await until(5000, "its note", () => existsSync(file(`pad-${fresh}.txt`)));
  const [was, now] = [old, fresh].map((p) => readFileSync(file(`pad-${p}.txt`), "utf8"));
  say(was === now, `started as before: ${JSON.stringify(now)}`);
  const parent = ps(`(Get-Process -Id (Get-CimInstance Win32_Process -Filter 'ProcessId=${fresh}').ParentProcessId).ProcessName`);
  say(parent === "explorer", `started by the desktop, not by Aru: ${parent}`);

  // ---- unsaved work: no
  writeFileSync(file("dirty"), "");
  old = fresh;
  t = Date.now();
  await click(pad);
  await ask.waitFor({ timeout: 10_000 });
  console.log(`      the question took ${Date.now() - t} ms`);
  say(/unsaved work/.test(await ask.innerText()), `it asks first: ${(await ask.innerText()).replaceAll("\n", " / ")}`);
  await sleep(500);
  await picture("restart-question");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await sleep(1500);
  say(pids("pad").includes(old) && !(await ask.count()), "Cancel leaves it open");
  writeFileSync(file("cancel"), "");
  await sleep(500);

  // ---- saving first
  await click(pad);
  await ask.getByRole("button", { name: "Save first" }).click({ timeout: 10_000 });
  await until(5000, "the question leaving", async () => !(await ask.count()));
  await sleep(1500);
  say(pids("pad").includes(old), `it waits while you save: ${await said()}`);
  const front = ps(`Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);'; $s = New-Object Text.StringBuilder 200; [void][W.U]::GetWindowText([W.U]::GetForegroundWindow(), $s, 200); "$s"`);
  say(/Save changes/.test(front), `its own question is in front: ${front}`);
  writeFileSync(file("saved"), "");
  end = await done();
  [fresh] = pids("pad");
  say(/^Restarted/.test(end) && fresh && fresh !== old, `saved, so it restarts by itself (${old} -> ${fresh})`);

  // ---- unsaved work: yes; and one that is stuck
  for (const [mark, words] of [["dirty", /unsaved work/], ["stuck", /isn't answering|unsaved work/]]) {
    writeFileSync(file(mark), "");
    old = pids("pad")[0];
    await click(pad);
    await ask.waitFor({ timeout: 10_000 });
    const text = await ask.innerText();
    rmSync(file(mark));
    await ask.getByRole("button", { name: "Yes, restart anyway" }).click();
    end = await done();
    [fresh] = pids("pad");
    say(words.test(text) && /^Restarted/.test(end) && fresh !== old && pids("pad").length === 1, `${mark}: yes restarts it (${old} -> ${fresh})`);
  }

  // ---- a program without a window
  await click(file("padhelper.exe"));
  await ask.waitFor({ timeout: 10_000 });
  say(/can't ask you to save/.test(await ask.innerText()), "one in the background asks first");
  await ask.getByRole("button", { name: "Cancel" }).click();
  await until(5000, "the question leaving", async () => !(await ask.count()));
  quiet("taskkill", "/im", "pad.exe", "/f");

  // ---- Notepad, with its file
  writeFileSync(file("note.txt"), "hello");
  spawn("notepad.exe", [file("note.txt")], { stdio: "ignore" });
  const title = () => ps("(Get-Process notepad -ErrorAction SilentlyContinue).MainWindowTitle");
  await until(20_000, "Notepad", () => /note/.test(title()));
  [old] = pids("notepad");
  await click(ps("(Get-Process notepad).Path"));
  end = await done();
  await until(10_000, "the note", () => /note/.test(title())).catch(() => {});
  say(/^Restarted/.test(end) && pids("notepad")[0] !== old && /note/.test(title()), `Notepad comes back with its file: ${title()}`);
  quiet("taskkill", "/im", "notepad.exe", "/f");

  // ---- browsers: every window back, still signed in, without the cache
  const program = (...p) => p.find((x) => existsSync(x));
  const browsers = {
    chrome: program("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"),
    msedge: program("C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"),
    firefox: program("C:\\Program Files\\Mozilla Firefox\\firefox.exe"),
  };
  for (const [name, path] of Object.entries(browsers)) {
    if (!path) {
      console.log(`      ${name} isn't here`);
      continue;
    }
    for (const windows of [1, 2]) {
      const what = `${name}, ${windows} window${windows > 1 ? "s" : ""}`;
      try {
        const data = file(`${name} ${windows}`);
        mkdirSync(data);
        if (name === "firefox") writeFileSync(join(data, "user.js"), ["loglevel", "log.appender.file.level"].map((k) => `user_pref("browser.sessionstore.${k}", "Debug");`).join("\n") + '\nuser_pref("browser.sessionstore.log.appender.file.logOnSuccess", true);\nuser_pref("browser.sessionstore.logFlushIntervalSeconds", 5);');
        const open = name === "firefox" ? (u) => spawn(path, ["-profile", data, "-new-window", u], { stdio: "ignore" }) : (u) => spawn(path, [`--user-data-dir=${data}`, "--no-first-run", "--no-default-browser-check", "--new-window", u], { stdio: "ignore" });
        const pages = ["a", "b"].slice(0, windows).map((p) => `/${name}${windows}${p}`);
        for (const p of pages) {
          open(site + p);
          await until(45_000, `${p} opened`, () => hits.some((h) => h.path === p));
          await sleep(3000);
        }
        await sleep(4000);
        const before = pids(name);
        const from = hits.length;
        t = Date.now();
        const seen = [];
        const look = setInterval(() => {
          try {
            const now = readdirSync(data).filter((f) => /^session/.test(f)).join(" ") + " | " + readFileSync(join(data, "prefs.js"), "utf8").split("\n").filter((l) => /resum/.test(l)).join(" ");
            if (now !== seen.at(-1)) seen.push(now);
          } catch {}
        }, 20);
        await click(path);
        end = await done(60_000);
        console.log(`      ${what}: ${end} (${Date.now() - t} ms)`);
        const left = before.filter((p) => pids(name).includes(p));
        // A browser new to a slow machine takes its time to open its pages.
        await until(30_000, "its pages", () => pages.every((p) => hits.slice(from).some((h) => h.path === p))).catch(() => {});
        clearInterval(look);
        const again = hits.slice(from);
        say(/^Restarted/.test(end) && !left.length, `${what}: everything it ran ended (${before.length} processes)`);
        const back = pages.filter((p) => again.some((h) => h.path === p));
        say(back.length === windows, `${what}: its pages come back (${back.join(" ") || "none"})`);
        if (back.length !== windows) {
          console.log(ps(`Get-CimInstance Win32_Process -Filter "Name='${name}.exe'" | Where-Object { $_.CommandLine -notmatch 'contentproc|--type=' } | ForEach-Object { "      $($_.ProcessId) $($_.CommandLine)" }; Get-Process ${name} | Where-Object MainWindowTitle | ForEach-Object { "      window: $($_.MainWindowTitle)" }`));
          if (name === "firefox") {
            console.log(seen.map((l) => `      saw: ${l}`).join("\n"));
            const logs = join(data, "sessionstore-logs");
            for (const f of existsSync(logs) ? readdirSync(logs) : []) console.log(`      ${f}\n${readFileSync(join(logs, f), "utf8").slice(0, 9000)}`);
            console.log(ps(`Get-ChildItem '${data}\\session*' -Recurse | ForEach-Object { "      $($_.LastWriteTime.ToString('HH:mm:ss')) $($_.Length) $($_.Name)" }; "      now $(Get-Date -Format HH:mm:ss)"`));
            for (const f of ["prefs.js", "sessionCheckpoints.json"]) if (existsSync(join(data, f))) console.log(readFileSync(join(data, f), "utf8").split("\n").filter((l) => /sessionstore|startup\.|page/.test(l)).join("\n"));
          }
        }
        say(again.some((h) => pages.includes(h.path) && /signed=in/.test(h.cookie)), `${what}: still signed in`);
        if (name !== "firefox") say(again.some((h) => h.path === "/big.js"), `${what}: the cache was cleared`);
      } catch (e) {
        say(false, `${what}: ${e.message}`);
        await picture(`failed-${name}-${windows}`);
        await call("procs_restart_now").then((r) => r && call("procs_restart_answer", { id: r.id, answer: "stop" })).catch(() => {});
      }
      quiet("taskkill", "/im", `${name}.exe`, "/f", "/t");
      await sleep(1500);
    }
  }

  // ---- a Store app, where there is one
  spawn("explorer.exe", ["ms-settings:"], { stdio: "ignore" });
  const settings = await until(20_000, "Settings", () => pids("SystemSettings")[0]).catch(() => null);
  if (settings) {
    await sleep(3000);
    await click(ps("(Get-Process SystemSettings).Path"));
    end = await done();
    say(/^Restarted/.test(end) && !pids("SystemSettings").includes(settings), `a Store app (Settings): ${end}`);
  } else console.log("      no Store app to try");

  // ---- the desktop itself
  const desk = pids("explorer");
  await click("C:\\Windows\\explorer.exe");
  end = await done();
  await sleep(2000);
  say(/^Restarted/.test(end) && pids("explorer").length && !pids("explorer").some((p) => desk.includes(p)), `Explorer: ${end}`);
  await search.fill("");
  await notch.locator("li.tm-li").first().hover().catch(() => {});
  await picture("restart-row");
} catch (e) {
  say(false, e.message);
  await picture("restart-failed");
} finally {
  await Promise.race([browser?.close(), sleep(3000)]).catch(() => {});
  app.kill();
  server.close();
  for (const n of ["pad.exe", "padhelper.exe", "notepad.exe", "SystemSettings.exe"])
    try {
      quiet("taskkill", "/im", n, "/f");
    } catch {}
  quiet("reg", "delete", POLICY, "/v", "aru.exe", "/f");
  const log = join(process.env.APPDATA, "dev.aru.app", "aru.log");
  if (existsSync(log)) console.log(readFileSync(log, "utf8").split("\n").filter((l) => /restart|panic/.test(l)).join("\n"));
  await sleep(500);
  try {
    rmSync(dir, { recursive: true, force: true });
  } catch {}
}
process.exit(failed ? 1 : 0);
