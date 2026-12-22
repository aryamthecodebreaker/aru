// Real Codex, Aru's real hook, nothing else: a stand-in for OpenAI's server
// makes Codex ask to run one command, and a stand-in for the running Aru
// answers it. Proves that on this system Codex can start the hook command
// Aru writes, that the whole request reaches Aru, and that Codex obeys.
//
//   node codex.mjs <hooks.json> <lab folder> <allow|deny>
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const [hooksFile, lab, answer] = process.argv.slice(2);
const home = path.join(lab, "codex-home");
const proj = path.join(lab, "proj");
const made = path.join(lab, "made.txt");
for (const d of [home, proj]) fs.mkdirSync(d, { recursive: true });
fs.rmSync(made, { force: true });
fs.copyFileSync(hooksFile, path.join(home, "hooks.json"));
fs.writeFileSync(
  path.join(home, "config.toml"),
  `model = "gpt-6-sol"\nmodel_provider = "stand-in"\napproval_policy = "on-request"\nsandbox_mode = "read-only"\n[model_providers.stand-in]\nname = "stand-in"\nbase_url = "http://127.0.0.1:8098/v1"\nwire_api = "responses"\nenv_key = "STAND_IN_KEY"\n[projects.'${proj}']\ntrust_level = "trusted"\n`,
);

const data = process.platform === "win32" ? process.env.APPDATA : process.platform === "darwin" ? path.join(os.homedir(), "Library/Application Support") : (process.env.XDG_DATA_HOME ?? path.join(os.homedir(), ".local/share"));
const dir = path.join(data, "dev.aru.app");
fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(dir, "agents.token"), "a".repeat(40));

const seen = [];
const aru = http.createServer((q, s) => {
  let b = "";
  q.on("data", (d) => (b += d));
  q.on("end", () => {
    const ev = JSON.parse(b);
    seen.push({ path: q.url, event: ev.hook_event_name, token: q.headers["x-aru-token"] === "a".repeat(40), pid: Number(q.headers["x-aru-pid"]), command: ev.tool_input?.command });
    const decision = answer === "allow" ? { behavior: "allow" } : { behavior: "deny", message: "Denied from the Aru notch." };
    s.end(ev.hook_event_name === "PermissionRequest" ? JSON.stringify({ hookSpecificOutput: { hookEventName: "PermissionRequest", decision } }) : "");
  });
});
aru.listen(47615, "127.0.0.1");

const run = process.platform === "win32" ? `New-Item -ItemType File -Force '${made}'` : `touch '${made}'`;
let asked = false;
const model = http.createServer((q, s) => {
  let b = "";
  q.on("data", (d) => (b += d));
  q.on("end", () => {
    if (q.method === "GET") return s.setHeader("content-type", "application/json"), s.end('{"models":[]}');
    const call = { type: "custom_tool_call", id: "ct1", call_id: "c1", name: "exec", input: `const r = await tools.exec_command(${JSON.stringify({ cmd: run, sandbox_permissions: "require_escalated", justification: "Smoke test" })}); text(r.output ?? "");` };
    const say = { type: "message", id: "m1", role: "assistant", content: [{ type: "output_text", text: "DONE" }] };
    const item = asked ? say : call;
    asked = true;
    const events = [{ type: "response.created", response: { id: "r1" } }, { type: "response.output_item.done", output_index: 0, item }, { type: "response.completed", response: { id: "r1", usage: { input_tokens: 1, output_tokens: 1, total_tokens: 2 } } }];
    s.setHeader("content-type", "text/event-stream");
    s.end(events.map((e) => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`).join(""));
  });
});
model.listen(8098, "127.0.0.1");

// The hooks here are ours, in a throwaway Codex home: no need to review them.
const child = spawn("codex", ["exec", "--skip-git-repo-check", "--dangerously-bypass-hook-trust", "hi"], { cwd: proj, shell: process.platform === "win32", env: { ...process.env, CODEX_HOME: home, STAND_IN_KEY: "x" }, stdio: ["ignore", "inherit", "inherit"] });
const timer = setTimeout(() => finish("Codex didn't finish in 90 s"), 90_000);
child.on("exit", () => setTimeout(() => finish(""), 500));

function finish(problem) {
  clearTimeout(timer);
  child.kill();
  console.log(JSON.stringify(seen, null, 1));
  const ask = seen.find((e) => e.event === "PermissionRequest");
  const wrong =
    problem ||
    (!seen.some((e) => e.event === "UserPromptSubmit") && "no prompt event reached Aru") ||
    (!ask && "the permission request never reached Aru") ||
    (!(ask.path === "/codex" && ask.token && ask.pid > 0 && ask.command?.includes("made.txt")) && "the request arrived incomplete") ||
    (fs.existsSync(made) !== (answer === "allow") && `Codex didn't obey "${answer}"`);
  console.log(wrong ? `FAIL ${answer}: ${wrong}` : `PASS ${answer}`);
  process.exit(wrong ? 1 : 0);
}
