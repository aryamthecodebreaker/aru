// Dot in Claude Code's terminal (src-tauri/src/terminal_cat.rs), on Windows
// and Mac: real Claude Code in a real pseudo-terminal, read back as text. It
// has to show Dot whole, let it type along and cheer, and let it go with the
// next message once it's switched off. No account needed.
// (Linux: scripts/verify/claude.py terminal-cat.)
//
//   node terminal-cat.mjs <lab folder> [path to aru.exe]
//
// With aru.exe (Windows, as an administrator) the switch in the real app's
// Settings puts Dot there and takes it away, and Windows Terminal is
// photographed too. Without, this script does what the switch does.
// Needs: npm install --no-save node-pty @xterm/headless [playwright-core]
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import xterm from "@xterm/headless";
import pty from "node-pty";

const lab = path.resolve(process.argv[2]);
const exe = process.argv[3];
const windows = process.platform === "win32";
const proj = path.join(lab, "shop");
const mod = path.join(homedir(), ".claude/skills/aru-cat");
const repo = fileURLToPath(new URL("../../", import.meta.url));
fs.mkdirSync(proj, { recursive: true });
fs.mkdirSync(path.join(homedir(), ".claude"), { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(s, what, fn) {
  for (const end = Date.now() + s * 1000; Date.now() < end; await sleep(50)) {
    const v = await Promise.resolve(fn()).catch(() => null);
    if (v) return v;
  }
  throw new Error(`${what}: not within ${s} s`);
}

// ---- a stand-in for Anthropic's server: "build" runs one command first
const server = http.createServer((q, s) => {
  let b = "";
  q.on("data", (d) => (b += d));
  q.on("end", () => {
    if (q.method !== "POST" || q.url.includes("count_tokens")) return s.setHeader("content-type", "application/json").end('{"input_tokens":1}');
    const body = JSON.parse(b);
    const said = JSON.stringify(body.messages);
    const run = body.tools?.some((t) => t.name === "Bash") && said.includes("Tidy up the build") && !said.includes('"tool_result"');
    const [block, delta] = run
      ? [{ type: "tool_use", id: "toolu_1", name: "Bash", input: {} }, { type: "input_json_delta", partial_json: JSON.stringify({ command: "sleep 3; echo built", description: "Build" }) }]
      : [{ type: "text", text: "" }, { type: "text_delta", text: "All good." }];
    const message = { id: `msg_${Date.now()}`, type: "message", role: "assistant", model: body.model, content: [], stop_reason: null, stop_sequence: null, usage: { input_tokens: 1, output_tokens: 1 } };
    s.setHeader("content-type", "text/event-stream");
    for (const e of [
      { type: "message_start", message },
      { type: "content_block_start", index: 0, content_block: block },
      { type: "content_block_delta", index: 0, delta },
      { type: "content_block_stop", index: 0 },
      { type: "message_delta", delta: { stop_reason: run ? "tool_use" : "end_turn", stop_sequence: null }, usage: { output_tokens: 1 } },
      { type: "message_stop" },
    ])
      s.write(`event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`);
    s.end();
  });
});
await new Promise((r) => server.listen(8098, "127.0.0.1", r));
const extra = { ANTHROPIC_BASE_URL: "http://127.0.0.1:8098", ANTHROPIC_API_KEY: "stand-in", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1", NO_PROXY: "127.0.0.1" };
const env = { ...process.env, ...extra, TERM: "xterm-256color", COLORTERM: "truecolor" };
for (const k of ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "CI", "GITHUB_ACTIONS"]) delete env[k];

// As on the computer of someone who has used Claude Code in this folder.
const known = path.join(homedir(), ".claude.json");
const was = fs.existsSync(known) ? JSON.parse(fs.readFileSync(known, "utf8")) : {};
const trust = { hasTrustDialogAccepted: true };
fs.writeFileSync(known, JSON.stringify({ ...was, hasCompletedOnboarding: true, theme: "dark", customApiKeyResponses: { approved: ["stand-in"], rejected: [] }, projects: { ...was.projects, [proj]: trust, [proj.replaceAll("\\", "/")]: trust } }));

// ---- the switch
let app, browser;
async function theSwitch() {
  if (exe) {
    const { chromium } = await import("playwright-core");
    execFileSync("reg", ["add", "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments", "/v", "aru.exe", "/t", "REG_SZ", "/d", "--remote-debugging-port=9333", "/f"], { stdio: "ignore" });
    app = spawn(exe, [], { stdio: "ignore" });
    browser = await until(60, "remote debugging", () => chromium.connectOverCDP("http://127.0.0.1:9333"));
    const main = await until(30, "Aru's main window", () => browser.contexts().flatMap((c) => c.pages()).find((p) => !p.url().includes("w=notch") && p.url().includes("tauri.localhost")));
    await main.getByRole("button", { name: "Skip tour" }).click({ timeout: 20_000 });
    await main.locator("nav.rail .rail-btn", { hasText: "Settings" }).first().click();
    const cat = main.locator("#set-dot").getByRole("switch", { name: "Show in the terminal" });
    return async (on) => {
      await cat.click();
      await until(5, `the switch to be ${on ? "on" : "off"}`, async () => (await cat.getAttribute("aria-checked")) === String(on));
      await main.locator("#set-dot").screenshot({ path: path.join(lab, `switch-${on ? "on" : "off"}.png`) });
    };
  } else {
    const stand = ["#.......#", "##.....##", "#########", "##.###.##", "#########", ".#######.", ".##...##."];
    const low = [".........", ...stand.slice(0, 5), stand[6]];
    return async (on) => {
      if (!on) return fs.rmSync(mod, { recursive: true });
      const from = path.join(repo, "src-tauri/src/terminal_cat");
      fs.mkdirSync(path.join(mod, ".claude-plugin"), { recursive: true });
      fs.mkdirSync(path.join(mod, "hooks"), { recursive: true });
      fs.copyFileSync(path.join(from, "plugin.json"), path.join(mod, ".claude-plugin/plugin.json"));
      for (const f of ["hooks.json", "cat.js"]) fs.copyFileSync(path.join(from, f), path.join(mod, "hooks", f));
      fs.writeFileSync(path.join(mod, "dot.json"), JSON.stringify({ name: "", color: "", poses: { stand, step: stand, blink: stand, crouch: low, nap: low } }));
    };
  }
}

// ---- Claude Code in a terminal
const term = new xterm.Terminal({ cols: 100, rows: 34, allowProposedApi: true });
const screen = () => Array.from({ length: 34 }, (_, y) => term.buffer.active.getLine(term.buffer.active.viewportY + y)?.translateToString(true) ?? "").join("\n");
const CAT = /▄ {7}▄.*\n *██▄▄▄▄▄██.*\n *██▄███▄██.*\n *██▀▀▀██/;
let claude;
let wrong = "";
const log = path.join(lab, "claude.log");
try {
  const flip = await theSwitch();
  await flip(true);
  if (!fs.existsSync(path.join(mod, "dot.json"))) throw new Error("switched on, but there is no dot.json");
  const flags = ["--allowedTools", "Bash", "--debug-file", log];
  const [file, args] = windows ? ["cmd.exe", ["/c", "claude", ...flags]] : ["claude", flags];
  claude = pty.spawn(file, args, { cols: 100, rows: 34, cwd: proj, env });
  claude.onData((d) => term.write(d));
  term.onData((d) => claude.write(d)); // the terminal's own answers
  const say = async (text) => {
    claude.write(text);
    await sleep(700);
    claude.write("\r");
  };
  await until(60, "Dot above the prompt", () => CAT.test(screen()));
  await sleep(2500);
  if (!CAT.test(screen())) throw new Error("Dot didn't stay");
  await say("Tidy up the build");
  await until(30, "Dot to type along", () => /██ {2}.*<\/>/.test(screen()));
  await until(30, "Dot to cheer", () => /██ {2}done/.test(screen()));
  console.log(screen());

  if (exe) {
    // The same in Windows Terminal, for a person to look at.
    fs.writeFileSync(path.join(lab, "run.cmd"), `@echo off\r\n${Object.entries(extra).map(([k, v]) => `set ${k}=${v}`).join("\r\n")}\r\nset CI=\r\nset GITHUB_ACTIONS=\r\nclaude --allowedTools Bash "Tidy up the build"\r\n`);
    spawn("wt.exe", ["-w", "cat", "--size", "100,30", "new-tab", "-d", proj, "cmd", "/k", path.join(lab, "run.cmd")], { stdio: "ignore", shell: true });
    for (let i = 1; i <= 8; i++) {
      await sleep(2000);
      execFileSync("python", [path.join(repo, "scripts/desktop_win.py"), "shot", path.join(lab, `windows-terminal-${i}.jpg`)]);
    }
  }

  await flip(false);
  if (fs.existsSync(mod)) throw new Error("switched off, but its folder is still there");
  await say("Anything else?");
  await until(30, "Dot to go", () => /All good\.[\s\S]*All good\./.test(screen()) && !screen().includes("██▄▄▄▄▄██"));
} catch (e) {
  wrong = e.message.split("\n")[0];
  if (exe) execFileSync("python", [path.join(repo, "scripts/desktop_win.py"), "shot", path.join(lab, "failed.jpg")]);
}
console.log(screen());
if (wrong && fs.existsSync(log)) console.log(fs.readFileSync(log, "utf8").split("\n").filter((l) => /aru-cat|hooks (worker|module)|\[ERROR\]|\[WARN\]/.test(l) && !/ cc-plugin/.test(l)).slice(0, 80).join("\n"));
console.log(wrong ? `FAIL  ${wrong}` : "PASS  terminal-cat");
claude?.kill();
app?.kill();
process.exit(wrong ? 1 : 0);
