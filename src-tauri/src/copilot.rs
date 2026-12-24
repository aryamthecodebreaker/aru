//! GitHub Copilot CLI on the notch.
//!
//! - **Sessions** are read from the log Copilot keeps for each one,
//!   `~/.copilot/session-state/<id>/events.jsonl` (its event types are in the
//!   `session-events.schema.json` that ships with it). A file
//!   `inuse.<pid>.lock` next to the log names the process it runs in.
//! - **Allow and Deny** come through Copilot's `permissionRequest` hook
//!   (docs.github.com/en/copilot/reference/hooks-reference), from a hook file
//!   of Aru's own, `~/.copilot/hooks/aru.json`. Copilot shows its own prompt
//!   only after the hook is done. It doesn't run the hook for reading files
//!   outside the project; the log still says that it asks.
//!
//! Checked against Copilot CLI 1.0.129.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::agent_apps::{agent, prompt, shows, written, STALE};
use crate::agents::{first_line, Agent};
use crate::terminal::{self, Host};

pub const ID: &str = "copilot";
pub const HOOK_FLAG: &str = "--aru-copilot-hook";

/// Only the sessions opened last are looked at: old ones pile up for good.
const NEWEST: usize = 20;
/// How much of the end of a log is read. A turn's file contents and command
/// output are in there too.
const TAIL: u64 = 512 * 1024;

fn root() -> Option<PathBuf> {
    std::env::var_os("COPILOT_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| Some(crate::antigravity::home()?.join(".copilot")))
}

// ------------------------------------------------------------------ sessions

/// What a session's log says about it.
#[derive(Debug, Clone, Default, PartialEq)]
struct Session {
    cwd: String,
    /// None until something was asked, and after Copilot was closed.
    state: Option<&'static str>,
    note: Option<String>,
    prompt: Option<String>,
    started: i64,
    since: i64,
}

impl Session {
    fn set(&mut self, state: &'static str, note: Option<String>, at: i64) {
        self.state = Some(state);
        self.note = note;
        self.since = at;
    }

    /// Bring the session up to date with the end of its log. `self` is what
    /// was known before: the prompt can be further back than the tail.
    fn read(mut self, log: &str) -> Self {
        // What Copilot waits for: requests and questions still open.
        let mut open: Vec<(String, String, i64)> = Vec::new();
        for line in log.lines() {
            // The first line of the tail is usually cut in half.
            let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
            let kind = ev["type"].as_str().unwrap_or("");
            let data = &ev["data"];
            let at = ev["timestamp"].as_str().map(crate::agent_apps::iso).unwrap_or(0);
            // Agents it started write to the same log. Only what they ask
            // the user matters here.
            let main = ev["agentId"].as_str().is_none_or(str::is_empty);
            match kind {
                "session.start" | "session.resume" | "session.context_changed" => {
                    let context = if data["context"].is_object() { &data["context"] } else { data };
                    if let Some(cwd) = context["cwd"].as_str() {
                        self.cwd = cwd.into();
                    }
                }
                "user.message" if main => {
                    open.clear();
                    // Messages Copilot sends itself name their source.
                    if data["source"].as_str().is_none_or(|s| s == "user") {
                        self.prompt = data["content"].as_str().and_then(prompt);
                    }
                    self.started = at;
                    self.set("working", None, at);
                }
                "assistant.turn_start" if main && self.state != Some("working") => self.set("working", None, at),
                // The last message of a turn asks for no more tools.
                "assistant.message" if main && data["toolRequests"].as_array().is_none_or(Vec::is_empty) => self.set("done", None, at),
                "permission.requested" => open.push((text(&data["requestId"]), wants(&data["permissionRequest"]), at)),
                "permission.completed" => open.retain(|o| o.0 != text(&data["requestId"])),
                "tool.execution_start" => match data["toolName"].as_str() {
                    Some("ask_user") => {
                        let args = &data["arguments"];
                        let asked = args["message"].as_str().or(args["question"].as_str()).unwrap_or("Has a question for you");
                        open.push((text(&data["toolCallId"]), first_line(asked, 120), at));
                    }
                    Some("exit_plan_mode") => open.push((text(&data["toolCallId"]), "Read its plan in Copilot".into(), at)),
                    _ => {}
                },
                "tool.execution_complete" => open.retain(|o| o.0 != text(&data["toolCallId"])),
                "abort" if main => {
                    open.clear();
                    self.set("done", Some("Stopped".into()), at);
                }
                "session.error" if main => {
                    let why = data["message"].as_str().map(|m| first_line(m, 120)).filter(|m| !m.is_empty());
                    self.set("failed", why.or(Some("Stopped with an error".into())), at);
                }
                "session.shutdown" => {
                    open.clear();
                    self.state = None;
                }
                _ => {}
            }
        }
        if let (Some(_), Some((_, note, at))) = (self.state, open.first()) {
            self.set("waiting", Some(note.clone()), *at);
        }
        self
    }
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// The board's note for a request that has to be answered in Copilot.
fn wants(request: &Value) -> String {
    let what = match request["kind"].as_str().unwrap_or("") {
        "shell" => "run a command".to_string(),
        "write" => "change a file".into(),
        "read" => "read a file".into(),
        "url" => "open a web page".into(),
        "mcp" | "custom-tool" => match request["toolName"].as_str() {
            Some(tool) => format!("use {tool}"),
            None => "use a tool".into(),
        },
        _ => "go on".into(),
    };
    format!("Wants to {what} · answer in Copilot")
}

/// The process ids of a session's `inuse.<pid>.lock` files.
fn lock_pid(name: &str) -> Option<u32> {
    name.strip_prefix("inuse.")?.strip_suffix(".lock")?.parse().ok()
}

fn host_in(dir: &Path) -> Option<Host> {
    let pids = fs::read_dir(dir).ok()?.flatten().filter_map(|e| lock_pid(e.file_name().to_str()?));
    pids.filter_map(terminal::running).max_by_key(|h| h.started)
}

/// Read so far, until the log changes: when it was written, and what it said.
static SEEN: Mutex<Option<HashMap<PathBuf, (std::time::SystemTime, Session)>>> = Mutex::new(None);

/// Live Copilot sessions.
pub fn live(at: i64) -> Vec<Agent> {
    root().map(|r| live_in(&r, at, host_in)).unwrap_or_default()
}

fn live_in(root: &Path, at: i64, host_in: impl Fn(&Path) -> Option<Host>) -> Vec<Agent> {
    let Ok(dirs) = fs::read_dir(root.join("session-state")) else { return vec![] };
    // A folder's own time changes when a session is opened in it.
    let mut dirs: Vec<_> = dirs.flatten().filter_map(|d| Some((d.metadata().ok().filter(|m| m.is_dir())?.modified().ok()?, d.path()))).collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.0));
    dirs.truncate(NEWEST);
    let mut guard = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = guard.get_or_insert_with(HashMap::new);
    seen.retain(|p, _| dirs.iter().any(|d| d.1 == *p));
    dirs.into_iter()
        .filter_map(|(_, dir)| {
            let log = dir.join("events.jsonl");
            if at - written(&log)? >= STALE {
                return None;
            }
            let stamp = fs::metadata(&log).ok()?.modified().ok()?;
            let before = seen.get(&dir).cloned();
            let s = match before {
                Some((saved, s)) if saved == stamp => s,
                before => {
                    // The folder it runs in is on the first line.
                    let known = before.map(|b| b.1).unwrap_or_else(|| Session::default().read(&crate::usage::first_line_of(&log)));
                    let s = known.read(&crate::usage::tail(&log, TAIL));
                    seen.insert(dir.clone(), (stamp, s.clone()));
                    s
                }
            };
            let state = s.state?;
            if !shows(state, s.since, at) {
                return None;
            }
            let host = host_in(&dir);
            // Killed, or crashed: nothing was written down about it.
            if host.is_none() && matches!(state, "working" | "waiting") {
                return None;
            }
            let id = dir.file_name()?.to_str()?.to_string();
            let mut a = agent(ID, id, s.cwd, state, s.prompt, s.note, (s.started, s.since));
            a.host = host;
            // The terminal, or the editor or app Copilot runs inside.
            a.place = host.map(|_| "window");
            Some(a)
        })
        .collect()
}

// --------------------------------------------------------------- the requests

/// Copilot's permission request in the shape of Claude Code's. A tool whose
/// input has anything unexpected in it keeps its own name, so the notch
/// shows that input as it is and nothing goes unsaid.
pub fn request(ev: &Value) -> Value {
    let input = &ev["toolInput"];
    let only = |keys: &[&str]| input.as_object().is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())));
    let tool = match ev["toolName"].as_str().unwrap_or("a tool") {
        "bash" if only(&["command", "description"]) => "Bash",
        "powershell" if only(&["command", "description"]) => "PowerShell",
        "edit" if only(&["file_path", "diff"]) => "Edit",
        other => other,
    };
    json!({
        "hook_event_name": "PermissionRequest",
        "session_id": ev["sessionId"],
        "cwd": ev["cwd"],
        "tool_name": tool,
        "tool_input": input,
    })
}

/// The answer Copilot reads from its hook.
pub fn answer(allow: bool) -> String {
    if allow { json!({ "behavior": "allow" }) } else { json!({ "behavior": "deny", "message": "Denied from the Aru notch." }) }.to_string()
}

/// Aru's hook file. One command per kind of shell, since Copilot picks by
/// system. The timeout is longer than the notch ever waits. Copilot refuses
/// whatever it asked about when its hook fails, so this one never does: with
/// Aru gone from the computer, Copilot must ask as if there were no hook.
fn hook_file(exe: &str) -> Value {
    let (sh, ps) = (exe.replace('\'', "'\\''"), exe.replace('\'', "''"));
    json!({
        "version": 1,
        "hooks": { "permissionRequest": [{
            "type": "command",
            "bash": format!("[ ! -x '{sh}' ] || '{sh}' {HOOK_FLAG}; exit 0"),
            "powershell": format!("if (Test-Path -LiteralPath '{ps}') {{ & '{ps}' {HOOK_FLAG} }}; exit 0"),
            "timeoutSec": 320,
        }] },
    })
}

fn hook_path(root: &Path) -> PathBuf {
    root.join("hooks").join("aru.json")
}

/// Add Aru's hook file. Nobody else's file is touched.
pub fn connect(exe: &str) -> Result<(), String> {
    connect_in(&root().ok_or("home folder not found")?, exe)
}

fn connect_in(root: &Path, exe: &str) -> Result<(), String> {
    if !root.is_dir() {
        return Err("Copilot CLI isn't set up on this computer yet. Install it, run it once, then try again.".into());
    }
    let want = serde_json::to_string_pretty(&hook_file(exe)).map_err(|e| e.to_string())?;
    crate::agent_apps::put_file(&hook_path(root), &want)
}

pub fn disconnect() -> Result<(), String> {
    crate::agent_apps::remove_file(&hook_path(&root().ok_or("home folder not found")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_apps::testing::temp_home;

    fn line(kind: &str, sec: u32, data: Value) -> String {
        json!({ "type": kind, "timestamp": format!("2026-12-23T18:00:{sec:02}.500Z"), "data": data }).to_string()
    }
    fn at(sec: u32) -> i64 {
        crate::agent_apps::iso(&format!("2026-12-23T18:00:{sec:02}.500Z"))
    }
    fn read(lines: &[String]) -> Session {
        Session::default().read(&lines.join("\n"))
    }

    /// The events of one turn, as Copilot CLI 1.0.129 wrote them.
    fn turn() -> Vec<String> {
        vec![
            line("session.start", 1, json!({ "sessionId": "s", "context": { "cwd": "/code/shop" } })),
            line("user.message", 2, json!({ "content": "fix the login page\nplease", "transformedContent": "<now/>fix" })),
            line("assistant.turn_start", 3, json!({ "turnId": "0" })),
            line("assistant.message", 4, json!({ "content": "", "toolRequests": [{ "name": "bash" }] })),
            line("tool.execution_start", 5, json!({ "toolCallId": "c1", "toolName": "bash", "arguments": { "command": "ls" } })),
            line("permission.requested", 6, json!({ "requestId": "r1", "permissionRequest": { "kind": "shell", "toolCallId": "c1" } })),
            line("permission.completed", 7, json!({ "requestId": "r1", "result": { "kind": "approved" } })),
            line("tool.execution_complete", 8, json!({ "toolCallId": "c1", "success": true })),
            line("assistant.turn_end", 9, json!({ "turnId": "0" })),
            line("assistant.turn_start", 10, json!({ "turnId": "1" })),
            line("assistant.message", 11, json!({ "content": "All done.", "toolRequests": [] })),
            line("assistant.turn_end", 12, json!({ "turnId": "1" })),
        ]
    }

    #[test]
    fn follows_a_turn() {
        let t = turn();
        assert_eq!(read(&t[..1]).state, None, "opened, nothing asked yet");
        let working = read(&t[..5]);
        assert_eq!((working.state, working.cwd.as_str(), working.prompt.as_deref()), (Some("working"), "/code/shop", Some("fix the login page")));
        let asks = read(&t[..6]);
        assert_eq!((asks.state, asks.since), (Some("waiting"), at(6)));
        assert_eq!(asks.note.as_deref(), Some("Wants to run a command · answer in Copilot"));
        for n in 7..=10 {
            assert_eq!(read(&t[..n]).state, Some("working"), "after {n} events");
        }
        let done = read(&t);
        assert_eq!((done.state, done.started, done.since, done.note), (Some("done"), at(2), at(11), None));
    }

    #[test]
    fn a_stopped_failed_or_closed_session_says_so() {
        let with = |n: usize, last: String| read(&[&turn()[..n], &[last]].concat());
        let stopped = with(6, line("abort", 20, json!({ "reason": "user_initiated" })));
        assert_eq!((stopped.state, stopped.note.as_deref()), (Some("done"), Some("Stopped")));
        let failed = with(3, line("session.error", 20, json!({ "errorType": "quota", "message": "You have run out of requests.\nMore" })));
        assert_eq!((failed.state, failed.note.as_deref()), (Some("failed"), Some("You have run out of requests.")));
        assert_eq!(with(12, line("session.shutdown", 20, json!({}))).state, None);
    }

    #[test]
    fn questions_and_plans_wait_for_the_user() {
        let ask = |tool: &str, args: Value| read(&[&turn()[..4], &[line("tool.execution_start", 20, json!({ "toolCallId": "q", "toolName": tool, "arguments": args }))]].concat());
        assert_eq!(ask("ask_user", json!({ "message": "Which database?", "requestedSchema": {} })).note.as_deref(), Some("Which database?"));
        assert_eq!(ask("ask_user", json!({ "question": "Which one?" })).note.as_deref(), Some("Which one?"));
        assert_eq!(ask("exit_plan_mode", json!({})).state, Some("waiting"));
    }

    #[test]
    fn agents_it_started_only_matter_when_they_ask() {
        let sub = |kind: &str, sec: u32, data: Value| {
            let mut v: Value = serde_json::from_str(&line(kind, sec, data)).unwrap();
            v["agentId"] = "sub".into();
            v.to_string()
        };
        let mut t = turn()[..5].to_vec();
        t.push(sub("user.message", 20, json!({ "content": "look around" })));
        t.push(sub("assistant.message", 21, json!({ "content": "Found it.", "toolRequests": [] })));
        let s = read(&t);
        assert_eq!((s.state, s.prompt.as_deref()), (Some("working"), Some("fix the login page")));
        t.push(sub("permission.requested", 22, json!({ "requestId": "r2", "permissionRequest": { "kind": "mcp", "toolName": "search" } })));
        assert_eq!(read(&t).note.as_deref(), Some("Wants to use search · answer in Copilot"));
    }

    #[test]
    fn keeps_what_the_tail_no_longer_holds() {
        let before = read(&turn()[..5]);
        let s = before.read(&format!("ut\":\"half a line\"}}\n{}", turn()[5]));
        assert_eq!((s.state, s.cwd.as_str(), s.prompt.as_deref()), (Some("waiting"), "/code/shop", Some("fix the login page")));
    }

    #[test]
    fn reads_the_sessions_that_still_run() {
        let home = temp_home("copilot");
        let put = |id: &str, lines: &[String]| {
            let d = home.join("session-state").join(id);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("events.jsonl"), lines.join("\n")).unwrap();
        };
        let t = turn();
        put("runs", &t[..6]);
        put("killed", &t[..6]);
        put("finished", &t);
        put("old", &t[..6]);
        // A day before the made-up now, not before today: that would drift past it.
        let day_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at(30) as u64) - std::time::Duration::from_secs(86_400);
        fs::File::options().write(true).open(home.join("session-state/old/events.jsonl")).unwrap().set_modified(day_ago).unwrap();
        let host = Host { pid: 7, started: 1 };
        let mut live = live_in(&home, at(30), |d| (d.ends_with("runs") || d.ends_with("old")).then_some(host));
        live.sort_by(|a, b| a.id.cmp(&b.id));
        let got: Vec<_> = live.iter().map(|a| (a.id.as_str(), a.state.as_str(), a.project.as_str(), a.place)).collect();
        assert_eq!(got, [("finished", "done", "shop", None), ("runs", "waiting", "shop", Some("window"))]);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn finds_the_process_in_the_lock_files() {
        assert_eq!(lock_pid("inuse.1786.lock"), Some(1786));
        assert_eq!(lock_pid("inuse.1786.hold"), None);
        assert_eq!(lock_pid("events.jsonl"), None);
    }

    #[test]
    fn requests_read_like_claudes() {
        let ask = |tool: &str, input: Value| request(&json!({ "hookName": "permissionRequest", "sessionId": "s", "cwd": "/code/shop", "toolName": tool, "toolInput": input }));
        let bash = ask("bash", json!({ "command": "npm test" }));
        assert_eq!((bash["tool_name"].as_str(), bash["session_id"].as_str()), (Some("Bash"), Some("s")));
        assert_eq!(crate::agents::review("Bash", &bash["tool_input"]).as_deref(), Some("npm test"));
        let edit = ask("edit", json!({ "file_path": "/code/shop/a.txt", "diff": "\ndiff --git a/a.txt b/a.txt\nindex 0..0\n--- a/a.txt\n+++ b/a.txt\n@@ -1,2 +1,2 @@\n-aaa\n+bbb\n \n" }));
        assert_eq!(crate::agents::review("Edit", &edit["tool_input"]).as_deref(), Some("/code/shop/a.txt\n\n@@ -1,2 +1,2 @@\n-aaa\n+bbb\n "));
        // Something Aru doesn't know about must be on show.
        let odd = ask("bash", json!({ "command": "ls", "elevated": true }));
        assert_eq!(odd["tool_name"], "bash");
        assert!(crate::agents::review("bash", &odd["tool_input"]).unwrap().contains("elevated"));
    }

    #[test]
    fn hook_file_comes_and_goes() {
        let home = temp_home("copilot-hook");
        let theirs = home.join("hooks").join("theirs.json");
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        fs::write(&theirs, "{}").unwrap();
        connect_in(&home, "/opt/it's/aru").unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(hook_path(&home)).unwrap()).unwrap();
        let hook = &v["hooks"]["permissionRequest"][0];
        assert_eq!(hook["bash"], r"[ ! -x '/opt/it'\''s/aru' ] || '/opt/it'\''s/aru' --aru-copilot-hook; exit 0");
        assert_eq!(hook["powershell"], "if (Test-Path -LiteralPath '/opt/it''s/aru') { & '/opt/it''s/aru' --aru-copilot-hook }; exit 0");
        crate::agent_apps::remove_file(&hook_path(&home)).unwrap();
        crate::agent_apps::remove_file(&hook_path(&home)).unwrap();
        assert!(theirs.exists() && !hook_path(&home).exists());
        assert!(connect_in(&home.join("missing"), "aru").is_err());
        let _ = fs::remove_dir_all(&home);
    }

    /// For agents-smoke.yml: the hook file, for the Aru it built.
    #[test]
    #[ignore]
    fn prints_copilot_hook() {
        let env = |k| std::env::var(k).unwrap();
        fs::write(env("ARU_SMOKE_OUT"), hook_file(&env("ARU_SMOKE_EXE")).to_string()).unwrap();
    }
}
