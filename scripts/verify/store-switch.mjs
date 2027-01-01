// Opens an installed Aru on Windows and prints what it shows of whom, for store-switch.ps1:
//   node scripts/verify/store-switch.mjs exe <path> | store <package family name>!Aru <round>
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { chromium } from "playwright-core";

const PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const [how, what, round = ""] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
mkdirSync("store-check", { recursive: true });
const shot = (n) => execFileSync("python", ["scripts/desktop_win.py", "shot", `store-check/switch-${how}${round}-${n}.jpg`]);
async function until(s, name, fn) {
  for (const end = Date.now() + s * 1000; Date.now() < end; await sleep(500)) {
    const v = await Promise.resolve().then(fn).catch(() => null);
    if (v) return v;
  }
  shot("stuck");
  throw new Error(`${name}: not within ${s} s`);
}

execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
if (how === "exe") spawn(what, { detached: true, stdio: "ignore" }).unref();
else
  try {
    execFileSync("explorer.exe", [`shell:AppsFolder\\${what}`], { stdio: "ignore" });
  } catch {} // explorer always says it failed
const browser = await until(60, "Aru to open", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const main = await until(40, "the main window", () => browser.contexts().flatMap((c) => c.pages()).find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
const ask = (cmd) => main.evaluate((c) => window.__TAURI_INTERNALS__.invoke(c), cmd);
await sleep(25_000); // the first round of the calendar
console.log("  accounts:", JSON.stringify((await ask("accounts_list")).map((a) => a.email)));
console.log("  events:  ", JSON.stringify((await ask("calendar_upcoming")).map((e) => e.title)));
console.log("  notes:   ", JSON.stringify((await ask("notes_list")).map((n) => n.body)));
await main.keyboard.press("Escape");
await main.getByRole("button", { name: "Calendar", exact: true }).first().click({ timeout: 5000 }).catch((e) => console.log("  (Calendar:", String(e).split("\n")[0], ")"));
await sleep(3000);
shot("calendar");
execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
process.exit(0);
