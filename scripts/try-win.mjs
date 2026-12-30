import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import http from "node:http";
import { fileURLToPath } from "node:url";
const { chromium } = await import("playwright-core");
const exe = process.argv[2], OUT = "walkthrough", PORT = 9333;
const POLICY = "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments";
const HELPER = fileURLToPath(new URL("./desktop_win.py", import.meta.url));
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const desktop = (...a) => execFileSync("python", [HELPER, ...a.map(String)], { encoding: "utf8" }).trim();
const until = async (ms, what, fn) => { const end = Date.now() + ms; while (Date.now() < end) { const v = await Promise.resolve(fn()).catch(() => null); if (v) return v; await sleep(200); } throw new Error(`${what}: not in time`); };
let bad = 0;
const check = (name, ok, more = "") => { if (!ok) bad++; console.log(`${ok ? "PASS" : "FAIL"}  ${name}  ${more}`); };
const part = async (name, fn) => { try { await fn(); } catch (e) { check(name, false, e.message.split("\n")[0]); desktop("shot", `${OUT}/stuck-${name}.jpg`); } };
const hits = [];
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FABJADveWkH6oAAAAAElFTkSuQmCC", "base64");
http.createServer((q, r) => { hits.push(q.url); r.setHeader("Content-Type", "image/png"); r.end(PNG); }).listen(8799, "127.0.0.1");
const vault = `${process.env.RUNNER_TEMP}\\vault`;
mkdirSync(vault, { recursive: true });
writeFileSync(`${vault}\\Trip.md`, "# Trip\n\n![a](http://127.0.0.1:8799/a.png)\n\n> ```\n> - [ ] sample\n\n- [ ] book train\n- [ ] pack bag\n");
writeFileSync(`${vault}\\Other.md`, "# Other\n\n![b](http://127.0.0.1:8799/b.png)\n");
execFileSync("reg", ["add", POLICY, "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
const app = spawn(exe, [], { stdio: "ignore" });
const browser = await until(60000, "debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const pages = () => browser.contexts().flatMap((c) => c.pages());
const notch = await until(30000, "notch", () => pages().find((p) => p.url().includes("w=notch")));
const main = await until(30000, "main", () => pages().find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
for (const p of [notch, main]) { p.setDefaultTimeout(8000); p.on("pageerror", (e) => check("page error", false, e.message)); }
const all = () => main.evaluate(() => window.__TAURI_INTERNALS__.invoke("settings_all"));
await sleep(3000);
await main.keyboard.press("Escape");
await main.evaluate((v) => window.__TAURI_INTERNALS__.invoke("settings_set", { key: "vault.roots", value: JSON.stringify([v]) }), vault);
const go = (n) => main.locator("nav.rail .rail-btn", { hasText: n }).first().click();
const pic = (p, n) => p.screenshot({ path: `${OUT}/${n}.jpg`, type: "jpeg", quality: 75 });
const pad = (n) => String(n).padStart(2, "0"), hm = (d) => `${pad(d.getHours())}:${pad(d.getMinutes())}`;

await part("meeting", async () => {
  await go("Calendar");
  await main.getByRole("button", { name: "New event" }).click();
  await main.getByLabel("Title").fill("Quick sync");
  const now = new Date();
  await main.getByLabel("Starts").fill(hm(new Date(now - 10 * 60000)));
  await main.getByLabel("Ends").fill(hm(new Date(+now + 40 * 60000)));
  await main.getByLabel("Notes").fill("Join: https://us02web.zoom.us/j/123456?pwd=Ab (bring notes)");
  await pic(main, "event");
  await main.getByRole("button", { name: "Save", exact: true }).click();
  await until(4000, "the editor to close", async () => !(await main.getByLabel("Title").count()));
  await pic(main, "calendar");
});
await part("search", async () => {
  await go("Settings");
  const box = main.getByLabel("Search settings");
  for (const q of ["gmail", "icloud", "color", "next meeting", "crab", "startup", "quit", "zzz"]) {
    await box.fill(q); await sleep(250);
    const names = await main.locator(".setting-result span").allInnerTexts();
    check(`search ${q}`, q === "zzz" ? !names.length : names.length > 0, names.join(" | "));
    if (q === "gmail") await pic(main, "search");
  }
  await box.fill("colour wave"); await box.press("Enter"); await sleep(400);
  check("Enter only jumps", (await main.getByRole("switch", { name: "Colour wave" }).getAttribute("aria-checked")) === "false");
  await pic(main, "search-found");
  await box.fill("quit"); await box.press("Enter"); await sleep(1500);
  check("Enter on Quit doesn't quit", app.exitCode == null);
  await box.press("Escape"); await main.keyboard.press("Escape");
});
await part("dot", async () => {
  await main.getByLabel("Search settings").fill("");
  await main.getByRole("button", { name: "Crab", exact: true }).click();
  await main.locator("#set-dot input[placeholder=Dot]").pressSequentially("Mochi", { delay: 25 });
  await sleep(1500);
  const dot = (await all()).dot;
  check("Dot keeps its name and animal", /Mochi/.test(dot) && /crab/i.test(dot), dot);
  const w = main.getByRole("switch", { name: "Open on click" });
  for (let i = 0; i < 7; i++) await w.click({ delay: 5 });
  await sleep(1200);
  check("seven quick flips stay on", (await w.getAttribute("aria-checked")) === "true"); await w.click();
  await main.locator("#set-dot").screenshot({ path: `${OUT}/dot.jpg`, type: "jpeg" });
});
await part("vault", async () => {
  await go("Vault");
  await main.locator(".tree-row", { hasText: "Trip" }).click(); await sleep(800);
  check("no picture asked for", hits.length === 0, hits.join());
  await pic(main, "vault-hidden");
  await main.locator('.md-read input[type="checkbox"]').nth(1).click(); await sleep(1500);
  const t = readFileSync(`${vault}\\Trip.md`, "utf8");
  check("ticks the right task", t.includes("- [x] pack bag") && t.includes("- [ ] book train") && t.includes("> - [ ] sample"));
  await main.getByRole("button", { name: "Show images" }).click(); await sleep(800);
  check("the picture shows", hits.includes("/a.png") && (await main.locator(".md-read img").evaluate((i) => i.naturalWidth)) > 0);
  await main.locator(".editor .seg button", { hasText: "Edit" }).click();
  await main.locator(".editor .seg button", { hasText: "Read" }).click(); await sleep(300);
  check("still shown after editing", !(await main.getByRole("button", { name: "Show images" }).count()));
  await main.locator(".tree-row", { hasText: "Other" }).click(); await sleep(600);
  check("another note asks again", (await main.getByRole("button", { name: "Show images" }).count()) === 1 && !hits.includes("/b.png"));
});
await main.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }).catch(() => {}));
await sleep(800);
for (let i = 0; i < 40; i++) {
  await sleep(500);
  const s = (await notch.evaluate(() => document.body.innerText + [...document.querySelectorAll("[aria-label]")].map((e) => e.getAttribute("aria-label")).join("|")));
  if (/LEFT/i.test(s)) { desktop("shot", `${OUT}/pill.jpg`); console.log("PILL", s.match(/[^|\n]*LEFT[^|\n]*/i)[0]); break; }
}
const [x, y] = desktop("notch").split(" ").map(Number);
desktop("move", x, y);
await until(6000, "board", () => notch.locator(".board").count()); await sleep(800);
const panel = async (t) => { await notch.locator("button.apps-btn").click(); await notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText(t, { exact: true }) }).click(); await sleep(500); };
const spot = async (sel) => { const b = await sel.boundingBox(); const at = await notch.evaluate(() => [screenX, screenY, devicePixelRatio]); return [Math.round((at[0] + b.x + b.width / 2) * at[2]), Math.round((at[1] + b.y + b.height / 2) * at[2])]; };
const press = async (sel) => desktop("click", ...(await spot(sel)));
await part("home", async () => {
  await panel("Home");
  const t = await notch.locator(".home-cal").innerText();
  check("Home says what's left", /Until .* · (39|40)m left/.test(t), t.replace(/\s+/g, " "));
  check("Home offers Join", /Join/.test(t));
  desktop("shot", `${OUT}/home.jpg`);
});
await part("stopwatch", async () => {
  await panel("Timers");
  const cell = notch.locator(".tp-cell", { hasText: "Stopwatch" });
  const val = async () => { const s = (await cell.innerHTML()).match(/(\d+):(\d\d)\.(\d)/); return s[1] * 60 + +s[2] + s[3] / 10; };
  await press(cell.getByRole("button", { name: "Start" })); await sleep(300);
  const v0 = await val(), t0 = Date.now(); let worst = 0, back = 0, last = v0;
  while (Date.now() - t0 < 8000) { const v = await val(); worst = Math.max(worst, Math.abs(v - v0 - (Date.now() - t0) / 1000)); if (v < last) back++; last = v; await sleep(60); }
  check("stopwatch keeps time", worst < 0.45 && !back, `worst ${worst.toFixed(2)} s, went back ${back}`);
  await press(cell.getByRole("button", { name: "Lap" })); await press(cell.getByRole("button", { name: "Pause" })); await sleep(300);
  desktop("shot", `${OUT}/stopwatch.jpg`);
});
await part("notes", async () => {
  await panel("Notes");
  await press(notch.getByLabel("New note")); await sleep(300);
  await notch.keyboard.type("buy milk"); await press(notch.getByRole("button", { name: "Add note" }));
  await notch.locator(".note-body", { hasText: "buy milk" }).waitFor(); await sleep(300);
  desktop("move", x, y + 700); await until(5000, "closed", async () => !(await notch.locator(".board").count()));
  await sleep(500); desktop("move", x, y); await until(5000, "board", () => notch.locator(".board").count()); await sleep(700);
  if (!(await notch.locator(".note-body").count())) await panel("Notes");
  await press(notch.locator(".note-body", { hasText: "buy milk" })); await sleep(500);
  check("the note has the real keyboard", desktop("front") === "Aru notch" && (await notch.evaluate(() => document.hasFocus() && document.activeElement.tagName === "TEXTAREA")), desktop("front"));
  await notch.keyboard.type(" and tea");
  await press(notch.getByRole("button", { name: "Pin note" })); await sleep(400);
  await press(notch.getByRole("button", { name: "Save" })); await sleep(600);
  check("edit and pin both kept", (await notch.locator(".note.pinned", { hasText: "buy milk and tea" }).count()) === 1);
  desktop("shot", `${OUT}/notes.jpg`);
});
await part("command", async () => {
  await press(notch.getByRole("button", { name: "Search apps and commands" }));
  const box = notch.getByLabel("Command bar", { exact: true });
  for (const [q, want] of [["timer 48h tea", false], ["timer 10m tea", true]]) { await box.fill(q); await sleep(600); const t = await notch.locator(".cmd-row").allInnerTexts(); check(q, t.some((r) => /Start a/.test(r)) === want, t.join(" | ").replace(/\s+/g, " ")); }
  await box.fill("timers"); await sleep(400); await box.press("Enter"); await sleep(400);
  await notch.locator("button.apps-btn").click(); await notch.getByLabel("Back to search").click();
  await box.fill("notes"); await sleep(400); await box.press("Enter"); await sleep(500);
  check("opens the panel picked", (await notch.locator(".board-title h1").innerText()) === "Notes" && !(await notch.locator(".apps-grid").count()));
});
await part("clocks", async () => {
  await panel("Tools"); await notch.locator('[data-tool="world-clock"]').click(); await sleep(500);
  desktop("shot", `${OUT}/clocks.jpg`);
});
console.log(readFileSync(`${process.env.APPDATA}\\dev.aru.app\\aru.log`, "utf8").slice(-3000));
console.log(`${bad} failed`);
await Promise.race([browser.close(), sleep(3000)]);
try { execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" }); } catch {}
process.exit(bad ? 1 : 0);
