// The shortcut that hides the notch, in the real app on Windows, with real keys.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
const { chromium } = await import("playwright-core");
const exe = process.argv[2], OUT = "walkthrough", PORT = 9333, tmp = process.env.RUNNER_TEMP;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const HELPER = fileURLToPath(new URL("./desktop_win.py", import.meta.url));
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const desktop = (...a) => execFileSync("python", [HELPER, ...a.map(String)], { encoding: "utf8" }).trim();
writeFileSync(`${tmp}\\k.py`, `import ctypes,sys,time
u=ctypes.windll.user32
if sys.argv[1]=="seen": print(int(bool(u.IsWindowVisible(u.FindWindowW(None,"Aru notch")))))
elif sys.argv[1]=="grab": print(u.RegisterHotKey(None,1,6,0x48),flush=True); time.sleep(300)
else:
    v={"ctrl":17,"alt":18,"shift":16}; k=[v.get(x) or ord(x.upper()) for x in sys.argv[1].split("+")]
    for x in k: u.keybd_event(x,0,0,0); time.sleep(.03)
    time.sleep(.05)
    for x in k[::-1]: u.keybd_event(x,0,2,0); time.sleep(.03)
`);
const k = (...a) => execFileSync("python", [`${tmp}\\k.py`, ...a], { encoding: "utf8" }).trim();
const seen = () => k("seen") === "1";
const press = async (s) => { k(s); await sleep(1000); };
const until = async (ms, what, fn) => { const end = Date.now() + ms; while (Date.now() < end) { const v = await Promise.resolve(fn()).catch(() => null); if (v) return v; await sleep(200); } throw new Error(`${what}: not in time`); };
let bad = 0; const check = (n, ok, more = "") => { if (!ok) bad++; console.log(`${ok ? "PASS" : "FAIL"}  ${n}  ${more}`); };
execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
let app, web, main;
const pages = () => web.contexts().flatMap((c) => c.pages());
const start = async () => {
  app = spawn(exe, [], { stdio: "ignore" });
  web = await until(60000, "debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
  await until(30000, "notch", () => pages().find((p) => p.url().includes("w=notch"))); await sleep(3000);
};
const settings = async () => {
  spawn(exe, [], { stdio: "ignore" }); await sleep(2500);
  main = await until(30000, "main", () => pages().find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
  main.setDefaultTimeout(8000); await main.keyboard.press("Escape"); await sleep(600);
  await main.getByRole("button", { name: "Settings", exact: true }).first().click(); await sleep(800);
};
const pick = async (i) => { await main.getByRole("group", { name: "Show or hide the notch" }).locator("button").nth(i).click(); await sleep(1200); };
const taken = () => main.getByText("already taken").count();
let grab;
try {
  await start(); await settings();
  await press("ctrl+alt+n"); check("off at first: keys do nothing", seen());
  await pick(1); check("picked, no warning", !(await taken())); await press("ctrl+alt+n"); check("keys hide it", !seen()); desktop("shot", `${OUT}/hide-1.jpg`);
  const [x, y] = desktop("notch").split(" ").map(Number); desktop("move", x, y); await sleep(1500); check("pointer at the top doesn't bring it back", !seen()); desktop("move", x, y + 500);
  await main.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "agents.approve", value: "1" }));
  const tok = readFileSync(`${process.env.APPDATA}\\dev.aru.app\\agents.token`, "utf8").trim(), t0 = Date.now();
  const r = await fetch("http://127.0.0.1:47615/claude", { method: "POST", headers: { "x-aru-token": tok, "content-type": "application/json" }, body: JSON.stringify({ hook_event_name: "PermissionRequest", session_id: "s1", cwd: "C:\\", tool_name: "Bash", tool_input: { command: "ls -la" }, permission_mode: "default" }) });
  const body = await r.text(); check("an agent isn't kept waiting", Date.now() - t0 < 3000 && !body.includes("behavior"), `${Date.now() - t0} ms`); await sleep(1500); check("still hidden after it asked", !seen());
  await main.getByRole("button", { name: /^Alerts \(/ }).click(); await sleep(500); check("the alert waits in the window", await main.getByText("ls -la").count()); desktop("shot", `${OUT}/hide-2.jpg`);
  await main.getByRole("button", { name: "Clear alerts" }).click(); await sleep(500); check("cleared", !(await main.getByRole("button", { name: /^Alerts \(/ }).count()));
  await press("ctrl+alt+n"); check("keys bring it back", seen()); desktop("move", x, y); await sleep(1800); desktop("shot", `${OUT}/hide-3.jpg`);
  await press("ctrl+alt+n"); check("hidden while open", !seen()); desktop("move", x, y + 500);
  spawn(exe, [], { stdio: "ignore" }); await sleep(2500); check("opening Aru again brings it back", seen());
  grab = spawn("python", [`${tmp}\\k.py`, "grab"]); await sleep(1500); await pick(2); check("a taken one is refused", await taken()); desktop("shot", `${OUT}/hide-4.jpg`);
  await press("ctrl+alt+n"); check("the old one still works", !seen()); await press("ctrl+alt+n");
  grab.kill(); await sleep(1000); await pick(2); check("free now: accepted", !(await taken())); await press("ctrl+shift+h"); check("new keys hide it", !seen());
  await Promise.race([web.close(), sleep(1000)]); execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" }); await sleep(4000);
  await start(); check("a restart brings it back", seen()); await press("ctrl+shift+h"); check("keys work after a restart", !seen());
  await settings(); check("opening the window brings it back", seen()); await press("ctrl+shift+h"); await pick(0); check("Off brings it back", seen()); await press("ctrl+shift+h"); check("Off: keys do nothing", seen());
} catch (e) { check("ran to the end", false, e.message.split("\n")[0]); desktop("shot", `${OUT}/hide-stuck.jpg`); }
grab?.kill();
console.log(readFileSync(`${process.env.APPDATA}\\dev.aru.app\\aru.log`, "utf8").slice(-1500)); console.log(`${bad} failed`);
try { execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" }); } catch {}
process.exit(bad ? 1 : 0);
