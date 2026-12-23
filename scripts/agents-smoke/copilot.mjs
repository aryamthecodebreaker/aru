// Real Copilot CLI, Aru's real hook, nothing else: a stand-in model makes
// Copilot ask to run one command, and a stand-in for the running Aru answers
// it. Proves that on this system Copilot can start the hook command Aru
// writes, that the whole request reaches Aru, and that Copilot obeys. No
// account needed.
//
//   node copilot.mjs <aru.json> <lab folder> <allow|deny>
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { standInAru } from "./aru.mjs";

const [hookFile, lab, answer] = process.argv.slice(2);
const windows = process.platform === "win32";
const home = path.join(lab, "copilot-home");
const proj = path.join(lab, "proj");
const made = path.join(proj, "made.txt");
for (const d of [path.join(home, "hooks"), proj]) fs.mkdirSync(d, { recursive: true });
fs.rmSync(made, { force: true });
fs.copyFileSync(hookFile, path.join(home, "hooks", "aru.json"));

const seen = standInAru(answer === "allow" ? { behavior: "allow" } : { behavior: "deny", message: "Denied from the Aru notch." });

const command = windows ? "New-Item -ItemType File -Force made.txt" : "touch made.txt";
let asked = false;
http
  .createServer((q, s) => {
    let b = "";
    q.on("data", (d) => (b += d));
    q.on("end", () => {
      if (q.method === "GET") return s.setHeader("content-type", "application/json"), s.end('{"object":"list","data":[{"id":"gpt-5","object":"model"}]}');
      const tool = (JSON.parse(b).tools ?? []).map((t) => t.function.name).find((n) => n === "bash" || n === "powershell");
      const send = (delta, finish_reason = null) => s.write(`data: ${JSON.stringify({ id: "x", object: "chat.completion.chunk", created: 1, model: "gpt-5", choices: [{ index: 0, delta, finish_reason }] })}\n\n`);
      s.setHeader("content-type", "text/event-stream");
      send({ role: "assistant", content: "" });
      if (tool && !asked) {
        asked = true;
        send({ tool_calls: [{ index: 0, id: "call_1", type: "function", function: { name: tool, arguments: JSON.stringify({ command, description: "Smoke test" }) } }] });
        send({}, "tool_calls");
      } else {
        send({ content: "DONE" });
        send({}, "stop");
      }
      s.end("data: [DONE]\n\n");
    });
  })
  .listen(8097, "127.0.0.1");

const env = { ...process.env, COPILOT_HOME: home, COPILOT_OFFLINE: "true", COPILOT_PROVIDER_BASE_URL: "http://127.0.0.1:8097/v1", COPILOT_PROVIDER_API_KEY: "x", COPILOT_MODEL: "gpt-5" };
const child = spawn("copilot", ["-p", "hi"], { cwd: proj, shell: windows, env, stdio: ["ignore", "inherit", "inherit"] });
const timer = setTimeout(() => finish("Copilot didn't finish in 90 s"), 90_000);
child.on("exit", () => setTimeout(() => finish(""), 500));

function finish(problem) {
  clearTimeout(timer);
  child.kill();
  console.log(JSON.stringify(seen, null, 1));
  const ask = seen[0];
  const wrong =
    problem ||
    (!asked && "the model was never offered a shell") ||
    (!ask && "the permission request never reached Aru") ||
    (!(ask.path === "/copilot" && ask.token && ask.pid > 0 && ask.command === command) && "the request arrived incomplete") ||
    (fs.existsSync(made) !== (answer === "allow") && `Copilot didn't obey "${answer}"`);
  console.log(wrong ? `FAIL ${answer}: ${wrong}` : `PASS ${answer}`);
  process.exit(wrong ? 1 : 0);
}
