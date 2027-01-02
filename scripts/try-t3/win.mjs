import { execFileSync, execSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import os from "node:os";
import path from "node:path";
const { chromium } = await import("playwright-core");
const exe = process.argv[2], OUT = "shots", PORT = 9333;
const HELPER = fileURLToPath(new URL("../desktop_win.py", import.meta.url));
const T3 = path.join(os.homedir(), ".t3"), SHOP = path.join(os.homedir(), "My shop"), CLI = path.join(T3, "bin", "t3.cmd");
mkdirSync(OUT, { recursive: true }); mkdirSync(SHOP, { recursive: true });
execFileSync("git", ["init", "-q", SHOP]);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const desktop = (...a) => execFileSync("python", [HELPER, ...a.map(String)], { encoding: "utf8" }).trim();
const until = async (ms, what, fn) => { const end = Date.now() + ms; while (Date.now() < end) { const v = await Promise.resolve().then(fn).catch(() => null); if (v) return v; await sleep(300); } throw new Error(`${what}: not in time`); };
let bad = 0, n = 0;
const check = (name, ok, more = "") => { if (!ok) bad++; console.log(`${ok ? "PASS" : "FAIL"}  ${name}  ${more}`); };
const shot = (name) => desktop("shot", `${OUT}/${String(++n).padStart(2, "0")}-${name}.jpg`);
const part = async (name, fn) => { try { await fn(); } catch (e) { check(name, false, e.message.split("\n").slice(0, 3).join(" ")); } shot(name); };
execFileSync("reg", ["add", "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments", "/v", "aru.exe", "/t", "REG_SZ", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
const app = spawn(exe, [], { stdio: "ignore" });
const browser = await until(60000, "debugging", () => chromium.connectOverCDP(`http://127.0.0.1:${PORT}`));
const pages = () => browser.contexts().flatMap((c) => c.pages());
const notch = await until(30000, "notch", () => pages().find((p) => p.url().includes("w=notch")));
const main = await until(30000, "main", () => pages().find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
for (const p of [notch, main]) { p.setDefaultTimeout(8000); p.on("pageerror", (e) => check("page error", false, e.message)); }
await sleep(3000); await main.keyboard.press("Escape"); await sleep(1000);
await main.evaluate(() => void window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }).catch(() => {}));
const [x, y] = desktop("notch").split(" ").map(Number);
const open = async () => { desktop("move", x, y); await until(8000, "board", () => notch.locator(".board").count()); await sleep(800); };
const close = async () => { desktop("move", x, y + 800); await until(8000, "closed", async () => !(await notch.locator(".board").count())); await sleep(500); };
const press = async (sel) => { await sel.waitFor(); await sel.scrollIntoViewIfNeeded(); await sleep(250); const b = await sel.boundingBox(); const at = await notch.evaluate(() => [screenX, screenY, devicePixelRatio]); desktop("click", Math.round((at[0] + b.x + b.width / 2) * at[2]), Math.round((at[1] + b.y + b.height / 2) * at[2])); await sleep(400); };
const btn = (name, exact = true) => notch.getByRole("button", { name, exact }).first();
const panel = async (t) => { if (!(await notch.locator(".board").count())) await open(); await press(notch.locator("button.apps-btn")); await press(notch.locator(".apps-grid .app-tile").filter({ has: notch.getByText(t, { exact: true }) })); await sleep(600); };
const says = (w) => notch.getByText(w).first().waitFor({ timeout: 15000 });
const t3env = { ...process.env, ANTHROPIC_BASE_URL: "http://127.0.0.1:8097", ANTHROPIC_API_KEY: "stand-in", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1", NO_PROXY: "127.0.0.1" };
spawn("node", [fileURLToPath(new URL("./standin.mjs", import.meta.url))], { stdio: "ignore" });
const dir = readdirSync(path.join(process.env.LOCALAPPDATA, "Programs")).map((d) => path.join(process.env.LOCALAPPDATA, "Programs", d)).find((d) => /t3/i.test(d));
const t3exe = path.join(dir, readdirSync(dir).find((f) => /t3.*\.exe$/i.test(f) && !/uninstall/i.test(f)));
console.log("T3 Code:", t3exe);
const ready = () => existsSync(CLI) && existsSync(path.join(T3, "userdata/server-runtime.json")) && JSON.parse(readFileSync(path.join(T3, "caches/claudeAgent.json"), "utf8")).status === "ready";
let t3;
const startT3 = async () => { t3 = spawn(t3exe, [], { env: t3env, stdio: "ignore" }); await until(120000, "T3 Code's desktop app with Claude ready", ready); await sleep(3000); };
const begin = async (ask) => {
  await panel("Cloud tasks");
  await press(notch.getByRole("group", { name: "Where it runs" }).getByText("T3 Code", { exact: true }));
  await press(notch.getByLabel("Task", { exact: true })); await notch.keyboard.type(ask, { delay: 15 });
  const pick = notch.getByLabel("Agent and model");
  const claude = (await pick.locator("option").allInnerTexts()).find((t) => t.startsWith("Claude")); await pick.selectOption({ label: claude });
  shot("written"); await press(btn("Start on this PC"));
  await btn(`How ${ask} stands`).waitFor({ timeout: 30000 });
};
const look = async (ask, words) => until(40000, `"${words}" for ${ask}`, async () => { await press(btn(`How ${ask} stands`)); await sleep(1500); return notch.locator(".ct-sent li", { hasText: ask }).getByText(words).count(); });

await part("not-there-yet", async () => {
  await panel("Cloud tasks");
  check("without T3 Code there is no switch for it", !(await notch.getByRole("group", { name: "Where it runs" }).count()), (await notch.locator(".board").innerText()).replace(/\s+/g, " ").slice(0, 300));
  await close();
});
await part("t3-open", async () => { await startT3(); console.log(readFileSync(path.join(T3, "userdata/server-runtime.json"), "utf8"), readFileSync(CLI, "utf8")); console.log(execSync(`"${CLI}" project add "${SHOP}"`, { encoding: "utf8", env: t3env })); });
await part("task", async () => {
  await begin("Add a file"); await look("Add a file", "Done."); await says("All sorted");
  check("a task is done and its answer read", existsSync(path.join(SHOP, "by-t3.txt")));
});
await part("question", async () => {
  await begin("Pick one for me"); await look("Pick one for me", "It has a question"); shot("asked");
  await press(notch.getByLabel("Message to Pick one for me")); await notch.keyboard.type("Amber"); await notch.keyboard.press("Enter");
  await says("Message sent"); await look("Pick one for me", "Done.");
  check("a question is answered from the notch", true);
});
await part("agents", async () => {
  await panel("Agents");
  const shows = notch.getByRole("button", { name: /^Show T3 Code/ }); await shows.first().waitFor();
  check("each session is listed once", (await shows.count()) === 2, (await notch.locator(".board").innerText()).replace(/\s+/g, " ").slice(0, 600));
  shot("agents-list"); const pad = spawn("notepad.exe", [], { stdio: "ignore" }); await sleep(3000); shot("notepad-in-front"); await panel("Agents");
  await press(shows.first()); await sleep(4000); console.log("front", desktop("front"));
  check("Show T3 Code brings it forward", /t3 code/i.test(desktop("front")), desktop("front"));
});
await part("project", async () => {
  const garden = path.join(os.homedir(), "garden"), slash = (d) => d.replaceAll("\\", "/"), f = path.join(os.homedir(), ".claude.json");
  mkdirSync(garden, { recursive: true }); execFileSync("git", ["init", "-q", garden]);
  const d = existsSync(f) ? JSON.parse(readFileSync(f, "utf8")) : {};
  writeFileSync(f, JSON.stringify({ ...d, projects: { ...d.projects, [slash(garden)]: {}, [slash(SHOP)]: {} } }));
  writeFileSync(path.join(os.homedir(), ".claude/.credentials.json"), JSON.stringify({ claudeAiOauth: { accessToken: "made-up", refreshToken: "made-up", expiresAt: 4102444800000, scopes: ["user:inference", "user:profile"], subscriptionType: "max" } }));
  console.log(execSync("claude auth status || ver", { encoding: "utf8" }), Object.keys(JSON.parse(readFileSync(f, "utf8")).projects));
  await close(); await panel("Cloud tasks");
  const place = notch.getByRole("group", { name: "Where it runs" }), project = notch.getByLabel("Project", { exact: true }), now = () => project.locator("option:checked").innerText();
  await press(place.getByText("Claude's cloud", { exact: true })); await project.waitFor(); await project.selectOption({ label: "My shop" });
  await press(place.getByText("T3 Code", { exact: true })); const names = await project.locator("option").allInnerTexts();
  check("one folder isn't listed twice", names.filter((n) => n === "My shop").length === 1 && (await now()) === "My shop", names.join("|"));
  await press(place.getByText("Claude's cloud", { exact: true })); await project.selectOption({ label: "garden" });
  await begin("In the garden"); check("the project stays when the place changes", (await now()) === "garden", await now());
  await look("In the garden", "Done."); check("the task ran in that project", existsSync(path.join(garden, "here.txt")));
});
await part("limits", async () => {
  await panel("AI usage"); await notch.getByText("resets in 1h").first().waitFor({ timeout: 75000 });
  const t = (await notch.locator(".board").innerText()).replace(/\s+/g, " "); check("Codex's limits come from T3 Code", /Codex/.test(t), t.slice(0, 400));
});
await part("closed", async () => {
  await close(); execFileSync("taskkill", ["/PID", String(t3.pid), "/T", "/F"], { stdio: "ignore" }); await sleep(3000);
  await panel("Cloud tasks"); await says("T3 Code isn't running"); check("a closed T3 Code says so", true);
});
await part("allow", async () => {
  await panel("Agents"); await press(btn("Connect Claude Code"));
  await until(10000, "Aru's hooks", () => readFileSync(path.join(os.homedir(), ".claude/settings.json"), "utf8").includes("PermissionRequest"));
  const f = path.join(T3, "userdata/settings.json"); writeFileSync(f, JSON.stringify({ ...(existsSync(f) ? JSON.parse(readFileSync(f, "utf8")) : {}), defaultRuntimeMode: "approval-required" }));
  await close(); await startT3(); await begin("Ask me first");
  await panel("Agents"); await btn("Allow once").waitFor({ timeout: 40000 }); shot("asks-to-allow");
  check("nothing ran before Allow", !existsSync(path.join(os.homedir(), "garden", "asked.txt")));
  await press(btn("Allow once")); await until(20000, "the command that was allowed", () => existsSync(path.join(os.homedir(), "garden", "asked.txt")));
  check("Allow reaches Claude Code inside T3 Code", true);
});
console.log(readFileSync(`${process.env.APPDATA}\\dev.aru.app\\aru.log`, "utf8").slice(-3000));
console.log(`${bad} failed`);
for (const p of [app.pid, t3?.pid]) try { execFileSync("taskkill", ["/PID", String(p), "/T", "/F"], { stdio: "ignore" }); } catch {}
process.exit(bad ? 1 : 0);
