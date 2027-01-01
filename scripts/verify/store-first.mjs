// Opens the Store's Aru as the Start menu does and prints what each section
// shows a new user, for store-first.yml: node store-first.mjs <family name>!Aru
import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { chromium } from "playwright-core";

const PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
mkdirSync("store-check", { recursive: true });
const shot = (n) => execFileSync("python", ["scripts/desktop_win.py", "shot", `store-check/first-${n}.jpg`]);
async function until(s, name, fn) {
  for (const end = Date.now() + s * 1000; Date.now() < end; await sleep(500)) {
    const v = await Promise.resolve().then(fn).catch(() => null);
    if (v) return v;
  }
  shot("stuck");
  throw new Error(`${name}: not within ${s} s`);
}
execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
try {
  execFileSync("explorer.exe", [`shell:AppsFolder\\${process.argv[2]}`], { stdio: "ignore" });
} catch {} // explorer always says it failed
const browser = await until(60, "Aru to open", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const main = await until(40, "the main window", () => browser.contexts().flatMap((c) => c.pages()).find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
const ask = (cmd, args) => main.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a).then(JSON.stringify, String), [cmd, args]);
await sleep(20_000);
for (const c of ["accounts_list", "calendar_upcoming", "mail_unread", "notes_list", "vault_list", "settings_all"]) console.log(`  ${c}: ${(await ask(c)).slice(0, 600)}`);
console.log(`  google_client_ready: ${await ask("google_client_ready", { email: null })}`);
await main.keyboard.press("Escape");
for (const name of ["Inbox", "Calendar", "Money", "Vault", "Settings"]) {
  await main.getByRole("button", { name, exact: true }).first().click({ timeout: 5000 }).catch((e) => console.log("  ", name, String(e).split("\n")[0]));
  await sleep(1500);
  console.log(`-- ${name}: ${(await main.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 500)}`);
}
await main.getByRole("button", { name: "Inbox", exact: true }).first().click({ timeout: 5000 }).catch(() => {});
await main.getByRole("button", { name: "Connect email" }).click({ timeout: 5000 }).catch((e) => console.log("  connect", String(e).split("\n")[0]));
await sleep(1500);
console.log(`-- Connect email: ${(await main.locator("body").innerText()).replace(/\s+/g, " ").slice(0, 900)}`);
shot("connect-email");
execFileSync("reg", ["delete", POLICY, "/v", "aru.exe", "/f"], { stdio: "ignore" });
process.exit(0);
