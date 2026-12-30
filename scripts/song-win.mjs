// The song bar with Chrome playing, in the real app on Windows.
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
const until = async (ms, what, fn) => { const end = Date.now() + ms; while (Date.now() < end) { const v = await Promise.resolve(fn()).catch(() => null); if (v) return v; await sleep(200); } throw new Error(`${what}: not in time`); };
let bad = 0; const check = (n, ok, more = "") => { if (!ok) bad++; console.log(`${ok ? "PASS" : "FAIL"}  ${n}  ${more}`); };
const rate = 8000, secs = 200, d = Buffer.alloc(44 + rate * secs * 2);
d.write("RIFF"); d.writeInt32LE(36 + rate * secs * 2, 4); d.write("WAVEfmt ", 8); d.writeInt32LE(16, 16); d.writeInt16LE(1, 20); d.writeInt16LE(1, 22); d.writeInt32LE(rate, 24); d.writeInt32LE(rate * 2, 28); d.writeInt16LE(2, 32); d.writeInt16LE(16, 34); d.write("data", 36); d.writeInt32LE(rate * secs * 2, 40);
for (let i = 0; i < rate * secs; i++) d.writeInt16LE(Math.round(800 * Math.sin(i / 3)), 44 + i * 2);
writeFileSync(`${tmp}\\one.wav`, d);
writeFileSync(`${tmp}\\play.html`, `<!doctype html><title>Player</title><audio id=a src="one.wav" loop autoplay></audio><script>navigator.mediaSession.metadata=new MediaMetadata({title:'Browser Song',artist:'Test Band',album:'Web'});if(location.hash=='#handler')navigator.mediaSession.setActionHandler('seekto',d=>{a.currentTime=d.seekTime});a.play()</script>`);
execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
const app = spawn(exe, [], { stdio: "ignore" });
const web = await until(60000, "debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const pages = () => web.contexts().flatMap((c) => c.pages());
const notch = await until(30000, "notch", () => pages().find((p) => p.url().includes("w=notch")));
const main = await until(30000, "main", () => pages().find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
notch.setDefaultTimeout(8000); await sleep(3000); await main.keyboard.press("Escape"); await sleep(500);
await main.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }).catch(() => {}));
const chrome = "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
for (const tag of ["plain", "handler"]) {
  try {
    const c = spawn(chrome, [`--user-data-dir=${tmp}\\prof-${tag}`, "--remote-debugging-port=9444", "--no-first-run", "--autoplay-policy=no-user-gesture-required", "--allow-file-access-from-files", "--window-position=300,560", "--window-size=600,200", `file:///${tmp.replace(/\\/g, "/")}/play.html#${tag}`], { stdio: "ignore" });
    const cb = await until(30000, "chrome", () => chromium.connectOverCDP("http://127.0.0.1:9444"));
    const song = await until(10000, "song page", () => cb.contexts()[0].pages().find((p) => p.url().includes("play.html")));
    await sleep(6000);
    const pos = () => song.evaluate(() => document.getElementById("a").currentTime);
    console.log(tag, "Aru reads", JSON.stringify({ ...(await notch.evaluate(() => window.__TAURI_INTERNALS__.invoke("media_now"))), art: undefined }));
    const [x, y] = desktop("notch").split(" ").map(Number); desktop("move", x, y);
    await until(6000, "board", () => notch.locator(".board").count()); await sleep(800);
    await notch.locator("button.apps-btn").click(); await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText("Now playing", { exact: true }) }).click(); await sleep(1500);
    desktop("shot", `${OUT}/song-${tag}.jpg`);
    const bar = notch.locator("input.np-bar"); const slider = await bar.count(); console.log(tag, "slider", slider);
    if (slider) {
      const b = await bar.boundingBox(), at = await notch.evaluate(() => [screenX, screenY, devicePixelRatio]);
      const pt = (f, dy = 0) => [Math.round((at[0] + b.x + b.width * f) * at[2]), Math.round((at[1] + b.y + b.height / 2 + dy) * at[2])];
      const near = async (n, want) => { const p = await pos(); check(`${tag}: ${n}`, Math.abs(p - want) < 5, `at ${p.toFixed(1)}, want about ${want}`); };
      desktop("click", ...pt(0.75)); await sleep(1500); await near("click", 151);
      desktop("drag", ...pt(0.75), ...pt(0.5), ...pt(0.25, 60)); await sleep(1500); await near("drag", 51);
      await notch.getByLabel("Forward 10 seconds").click(); await sleep(1000); await near("+10", 62);
      desktop("click", ...pt(0.5)); await sleep(500); for (let i = 0; i < 3; i++) await notch.keyboard.press("ArrowRight"); await sleep(1000); await near("3 arrows", 105);
      check("Aru agrees", Math.abs((await bar.evaluate((e) => +e.value)) - (await pos())) < 2.5);
      await notch.getByLabel("Pause").click(); await sleep(800); desktop("click", ...pt(0.1)); await sleep(3500); await near("paused, click", 20);
      check("bar stays there while paused", Math.abs((await bar.evaluate((e) => +e.value)) - 20) < 4, await bar.evaluate((e) => e.value)); desktop("shot", `${OUT}/song-${tag}-paused.jpg`);
    }
    desktop("move", x, y + 700); await sleep(1500);
    await Promise.race([cb.close(), sleep(1000)]); try { execFileSync("taskkill", ["/PID", String(c.pid), "/T", "/F"], { stdio: "ignore" }); } catch {} await sleep(2000);
  } catch (e) { check(tag, false, e.message.split("\n")[0]); desktop("shot", `${OUT}/stuck-${tag}.jpg`); }
}
console.log(`${bad} failed`); try { execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" }); } catch {}
process.exit(bad ? 1 : 0);
