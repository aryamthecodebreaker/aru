// Drives an installed Aru through a failed install, the recovery the notch
// offers, and a real update to the latest release. Windows only; run by
// .github/workflows/update-smoke.yml with LATEST set to that release.
//
// The failure is real too: Tauri unpacks the installer into the temp folder,
// so hiding that folder makes the install fail before the installer starts.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright";

const { APPDATA, LOCALAPPDATA, LATEST, RUNNER_TEMP } = process.env;
if (!LATEST) throw new Error("LATEST is not set");
const EXE = join(LOCALAPPDATA, "Aru", "aru.exe");
const DATA = join(APPDATA, "dev.aru.app");
const TEMP = join(RUNNER_TEMP, "aru-temp");
const PORT = 9222;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, seconds, probe) {
  const end = Date.now() + seconds * 1000;
  let last;
  while (Date.now() < end) {
    try {
      const v = await probe();
      if (v) return v;
      last = v;
    } catch (e) {
      last = e.message;
    }
    await sleep(1000);
  }
  throw new Error(`timed out waiting for: ${what} (last: ${last})`);
}

const powershell = (cmd) => execFileSync("powershell", ["-NoProfile", "-Command", cmd], { encoding: "utf8" }).trim();
const fileVersion = () => powershell(`(Get-Item '${EXE}').VersionInfo.ProductVersion`);
// The watchdog is a second aru.exe; count only the app itself.
const running = () => Number(powershell(`@(Get-CimInstance Win32_Process -Filter "Name='aru.exe'" | Where-Object { $_.CommandLine -notmatch '--watchdog' }).Count`));

const installed = fileVersion();
if (!installed.startsWith("0.0.1")) throw new Error(`expected 0.0.1 to start from, found ${installed}`);

mkdirSync(TEMP, { recursive: true });
spawn(EXE, [], {
  detached: true,
  stdio: "ignore",
  env: { ...process.env, TEMP, TMP: TEMP, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
}).unref();

const browser = await until("Aru's web view", 60, () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const notch = await until("the notch page", 30, () => browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("w=notch")));

// The cursor isn't on the notch, so ask for the board each time it's needed.
const button = async () => {
  await notch.evaluate(() => window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "notch:hover", payload: true }));
  return notch.locator("button.ver").first();
};
const label = (text, seconds) =>
  until(`the version button to say "${text}"`, seconds, async () => {
    const now = await (await button()).textContent({ timeout: 2000 });
    if (now.includes(text)) return true;
    throw new Error(`it says "${now}"`);
  });
const press = async () => (await button()).evaluate((b) => b.click());

await label(`Update to v${LATEST}`, 240);
console.log(`PASS  found, downloaded and verified ${LATEST}`);

renameSync(TEMP, `${TEMP}-hidden`);
await press();
await label("Install failed", 30);
if (running() !== 1) throw new Error("Aru stopped after the failed install");
if (existsSync(join(DATA, "relaunch-quiet"))) throw new Error("the failed install left its relaunch note behind");
console.log("PASS  a failed install is reported and Aru keeps running");

renameSync(`${TEMP}-hidden`, TEMP);
await press();
await label(`Update to v${LATEST}`, 120);
console.log("PASS  the notch downloads the update again");

await press();
await until(`version ${LATEST} on disk`, 180, () => fileVersion().startsWith(LATEST));
await until("the new version to start", 60, () => running() === 1 && !existsSync(join(DATA, "relaunch-quiet")));
await sleep(10_000);
if (running() !== 1) throw new Error("the new version didn't stay running");
const log = readFileSync(join(DATA, "aru.log"), "utf8");
if (!log.includes(`installing update ${LATEST}`)) throw new Error("the log doesn't show the update being installed");
console.log(`PASS  updated to ${LATEST}, and it is running`);
process.exit(0);
