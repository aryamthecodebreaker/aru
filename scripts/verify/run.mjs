// Runs the checks that fit what you changed, and only those.
//
//   node scripts/verify/run.mjs            check what differs from main (committed or not)
//   node scripts/verify/run.mjs --list     only say what would run, here and on GitHub
//   node scripts/verify/run.mjs --all      everything this computer can check: before a release
//
// While you work, run it as it is, as often as you like. The slow and
// other-system checks are workflows: the ones for your files start by
// themselves on the pull request, and this says which.
// See .claude/skills/aryam-verify/SKILL.md.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, matchesGlob } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("../..", import.meta.url));
process.chdir(ROOT);
const ALL = process.argv.includes("--all");
const LIST = process.argv.includes("--list");
const git = (...a) => execFileSync("git", a, { encoding: "utf8" }).trim();
const lines = (t) => t.split("\n").filter(Boolean);

const main = ["origin/main", "main"].find((b) => spawnSync("git", ["rev-parse", "-q", "--verify", b]).status === 0);
const changed = [...new Set([...(main ? lines(git("diff", "--name-only", git("merge-base", "HEAD", main))) : []), ...lines(git("ls-files", "--others", "--exclude-standard"))])];
const touches = (...globs) => ALL || changed.some((f) => globs.some((g) => matchesGlob(f, g)));

// ---- what runs here
const rust = touches("src-tauri/**");
const face = touches("src/**", "dev/demo/**", "index.html", "scripts/demo-check.mjs", "package.json");
const agents = touches("src-tauri/src/{agents,always,judge,usage,terminal,claude_*,copilot,opencode,antigravity_ask}*", "src/notch/panels/{agents,judge}*", "scripts/verify/claude.py");
const antigravity = touches("src-tauri/src/{agents,antigravity_ask}*", "scripts/verify/antigravity.py") && spawnSync(process.env.AGY ?? "agy", ["--version"]).status === 0;
const google = touches("src-tauri/src/{secrets,signins}.rs", "src-tauri/src/google/**", "src/app/{GoogleSignIn,AddAccount,EmailSetup}.tsx", "scripts/verify/google.py");
const app = rust || google || touches("src/main.tsx", "src/notch/Notch.tsx", "src/styles/{base,notch}.css", "scripts/verify/app.py");
const linux = process.platform === "linux";

// Demo checks by the part they look at; every UI change also gets the basics.
const DEMO = [
  [["src/notch/**", "src/styles/**", "src/ui/**"], "notch-panels,tips-inside"],
  [["src/app/**", "src/styles/**", "src/ui/**"], "main-sections"],
  [["src/notch/Notch.tsx"], "levels,update-,N01,T01"],
  [["src/notch/panels/{agents,judge}*"], "A01,P01-c,P02,P03,P04,P05"],
  [["src/notch/panels/tools*", "src/notch/tools/**", "src/overlay/**"], "tools-"],
  [["src/notch/panels/google*", "src/app/Inbox*", "src/lib/{unread,mail}*"], "M0,I0,mail"],
  [["src/notch/command*"], "B01,B02"],
  [["src/notch/panels/timers*"], "T0,C01"],
  [["src/notch/panels/{media,lyrics}*"], "media,lyrics"],
  [["src/notch/panels/news*"], "N01-news"],
  [["src/notch/panels/notifs*"], "W01"],
  [["src/notch/panels/running*", "src/lib/running*"], "W09"],
  [["src/notch/panels/{system,taskmanager}*"], "W04,levels,system-"],
  [["src/notch/panels/write*"], "write-"],
  [["src/app/Vault*"], "vault-"],
  [["src/app/Calendar*"], "E01,F02"],
  [["src/app/Settings*"], "S01,X01"],
  [["src/app/{Tour,AddAccount,EmailSetup,GoogleSignIn}*"], "F0,P07"],
];
const wanted = ["S01-places", ...DEMO.filter(([globs]) => touches(...globs)).map(([, ids]) => ids)].join(",");

const py = ["python3", "scripts/verify/app.py"];
const steps = [
  { if: face, name: "types", run: ["npx", "tsc", "-b"] },
  { if: face, name: "unit tests", run: ["npx", "vitest", "run"] },
  { if: face, name: ALL ? "every demo check" : `demo checks (${wanted})`, demo: true, run: ["node", "scripts/demo-check.mjs", "--jobs", "4", ...(ALL ? [] : ["--only", wanted])] },
  // The Rust side needs the built interface to compile.
  { if: rust || app || agents, name: "build the interface", run: ["npm", "run", "build"] },
  { if: rust, name: "Rust tests", run: ["cargo", "test", "--manifest-path", "src-tauri/Cargo.toml"] },
  { if: rust, name: "clippy", run: ["cargo", "clippy", "--all-targets", "--manifest-path", "src-tauri/Cargo.toml", "--", "-D", "warnings"] },
  { if: linux && (app || agents), name: "build the app", run: ["cargo", "build", "--features", "tauri/custom-protocol", "--manifest-path", "src-tauri/Cargo.toml"] },
  { if: linux && app, name: "the real app starts", run: [...py, "start"] },
  { if: linux && app, name: "and wakes after a freeze", run: [...py, "freeze", ALL ? "60" : "10"] },
  { if: linux && app, name: "and lasts through a password window", run: [...py, "keyring"] },
  { if: linux && ALL, name: "and doesn't grow", run: [...py, "leaks", "30"] },
  { if: linux && app, name: "and stops", run: [...py, "stop"] },
  { if: linux && agents, name: "real Claude Code asks it", run: ["python3", "scripts/verify/claude.py"] },
  { if: linux && antigravity, name: "real Antigravity asks it", run: ["python3", "scripts/verify/antigravity.py"] },
  { if: linux && google, name: "signs in with (a stand-in for) Google", run: ["python3", "scripts/verify/google.py"] },
].filter((s) => s.if);

// ---- what GitHub runs: read from the workflows themselves, so never stale
function pullRequest(text) {
  const at = text.match(/^ {2}pull_request:(.*)\n((?: {4,}.*\n|\s*\n)*)/m);
  if (!at) return null;
  const inline = at[2].match(/paths:\s*\[(.*)\]/)?.[1];
  const list = inline ? inline.split(",") : [...at[2].matchAll(/^ {6}- (.*)$/gm)].map((m) => m[1]);
  return list.map((p) => p.trim().replace(/^["']|["']$/g, ""));
}
const auto = [];
const byHand = [];
for (const f of readdirSync(".github/workflows").sort()) {
  const text = readFileSync(join(".github/workflows", f), "utf8");
  const paths = pullRequest(text);
  if (paths && (!paths.length || paths.some((g) => changed.some((c) => matchesGlob(c, g))))) auto.push(f);
  else if (/workflow_dispatch/.test(text) && !/^release|winget|store/.test(f)) byHand.push(f);
}

console.log(changed.length ? `${changed.length} file(s) differ from ${main}` : `nothing differs from ${main}`);
console.log(`Here: ${steps.map((s) => s.name).join(", ") || "nothing to run"}`);
console.log(`On the pull request, by themselves: ${auto.join(", ") || "none"}`);
console.log(`By hand if it matters here${ALL ? " (before a release: all)" : ""}: ${byHand.join(", ")}\n`);
if (LIST) process.exit(0);

const env = { ...process.env };
env.NODE_PATH ??= spawnSync("npm", ["root", "-g"], { encoding: "utf8", shell: process.platform === "win32" }).stdout?.trim();
let server;
const up = () => fetch("http://localhost:1420/dev/demo/").then((r) => r.ok, () => false);
if (steps.some((s) => s.demo) && !(await up())) {
  if (!existsSync("node_modules")) throw new Error("run npm ci first");
  server = spawn("npx", ["vite", "--port", "1420", "--strictPort"], { stdio: "ignore", detached: process.platform !== "win32", shell: process.platform === "win32" });
  for (let i = 0; i < 60 && !(await up()); i++) await new Promise((r) => setTimeout(r, 500));
}

const failed = [];
let started = true;
for (const s of steps) {
  // Nothing to learn from an app that didn't build or start.
  if (!started && s.run.includes("scripts/verify/app.py") && !s.run.includes("stop")) continue;
  const t = Date.now();
  const r = spawnSync(s.run[0], s.run.slice(1), { env, encoding: "utf8", maxBuffer: 1 << 28, shell: process.platform === "win32" });
  const ok = r.status === 0;
  console.log(`${ok ? "PASS" : "FAIL"}  ${s.name}  (${Math.round((Date.now() - t) / 1000)} s)`);
  if (!ok) {
    failed.push(s);
    if (/build the app|starts/.test(s.name)) started = false;
    const out = lines(`${r.stdout ?? ""}\n${r.stderr ?? ""}`);
    const telling = out.filter((l) => /^(FAIL|error|\s+(×|FAIL))|panicked|FAILED/.test(l));
    console.log((telling.length ? telling.slice(-25) : out.slice(-25)).map((l) => `      ${l}`).join("\n"));
    console.log(`      again: ${s.run.map((a) => (/[\s,]/.test(a) ? `"${a}"` : a)).join(" ")}`);
  }
}
if (server) process.platform === "win32" ? server.kill() : process.kill(-server.pid);
console.log(failed.length ? `\n${failed.length} of ${steps.length} failed` : `\nAll ${steps.length} passed. Now look at the pictures: demo-check/ and /tmp/aru-verify/shots/`);
process.exit(failed.length ? 1 : 0);
