// Uses the Store copy of Aru as a new user would, for store.ps1: opens it as
// the Start menu does, connects Claude Code in the tour, answers it from the
// notch with the real mouse, and disconnects it.
//
//   node scripts/verify/store.mjs <package family name>!Aru
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { fileURLToPath } from "node:url";
const { chromium } = await import("playwright-core");

const OUT = "store-check", PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const HELPER = fileURLToPath(new URL("../desktop_win.py", import.meta.url));
const settings = `${homedir()}/.claude/settings.json`;
mkdirSync(OUT, { recursive: true });
mkdirSync(`${homedir()}/.claude`, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const desktop = (...a) => execFileSync("python", [HELPER, ...a.map(String)], { encoding: "utf8" }).trim();
const hooks = () => (existsSync(settings) ? readFileSync(settings, "utf8") : "");
async function until(ms, what, fn) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const v = await Promise.resolve().then(fn).catch(() => null);
    if (v) return v;
    await sleep(250);
  }
  desktop("shot", `${OUT}/stuck.jpg`);
  throw new Error(`${what}: not within ${ms / 1000} s`);
}

execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
try {
  execFileSync("explorer.exe", [`shell:AppsFolder\\${process.argv[2]}`], { stdio: "ignore" });
} catch {} // explorer always says it failed
const browser = await until(60_000, "Aru to open", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const pages = () => browser.contexts().flatMap((c) => c.pages());
const notch = await until(30_000, "the notch", () => pages().find((p) => p.url().includes("w=notch")));
const main = await until(30_000, "the main window", () => pages().find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
await sleep(4000);
desktop("shot", `${OUT}/first-start.jpg`);
console.log("PASS  opens, with its notch and main window");

const tour = main.locator(".tour");
const connect = tour.getByRole("button", { name: "Connect Claude Code" });
for (let i = 0; i < (await main.locator(".tour-dots button").count()) && !(await connect.count()); i++) {
  await main.locator(".tour-dots button").nth(i).click();
  await sleep(500);
}
await connect.click();
await until(10_000, "Aru in Claude Code's settings", () => hooks().includes("PermissionRequest"));
desktop("shot", `${OUT}/connected.jpg`);
console.log("PASS  connects Claude Code");
console.log(hooks());
await main.keyboard.press("Escape");
await main.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }).catch(() => {}));
await sleep(1000);

const [x, y] = desktop("notch").split(" ").map(Number);
desktop("move", x, y);
await until(6000, "the board", () => notch.locator(".board").count());
await sleep(1000);
await notch.locator("button.apps-btn").click();
await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText("Agents", { exact: true }) }).click();
const asking = spawn(process.execPath, [fileURLToPath(new URL("../agents-smoke/claude.mjs", import.meta.url)), `${OUT}/work`], { stdio: "inherit" });
const ended = new Promise((r) => asking.on("exit", r));
const allow = notch.getByRole("button", { name: "Allow once" });
await until(60_000, "Claude Code's request on the notch", () => allow.count());
await sleep(800);
desktop("shot", `${OUT}/claude-asks.jpg`);
const box = await allow.boundingBox();
const at = await notch.evaluate(() => [screenX, screenY, devicePixelRatio]);
desktop("click", Math.round((at[0] + box.x + box.width / 2) * at[2]), Math.round((at[1] + box.y + box.height / 2) * at[2]));
if (await ended) throw new Error("Allow was pressed, but Claude Code didn't run its command");
console.log("PASS  Claude Code is answered from the notch");
execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
await Promise.race([browser.close(), sleep(3000)]);
process.exit(0);
