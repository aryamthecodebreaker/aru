//! Claude Code sessions, read from the small file each one keeps while it
//! runs: `~/.claude/sessions/<pid>.json`. It says where the session works and
//! whether it's busy, waiting for the user or idle, so sessions show up with
//! nothing connected, and also those that were open before Aru started.
//!
//! The hooks (`agents`) tell more and tell it sooner, so what they say about a
//! session wins. The file is what `claude agents --json` prints; Claude Code
//! doesn't promise its shape, so anything unknown in it is left out.
//!
//! Checked against Claude Code 2.1.355 (desktop app, Windows) and 2.1.357.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Deserialize;
use serde_json::Value;

use crate::agent_apps::{agent, prompt};
use crate::agents::{interrupted, typed, Agent};
use crate::terminal::{self, Host};

pub const ID: &str = "claude";

/// How much of the end of a transcript is searched for the last prompt.
const TAIL: u64 = 256 * 1024;
/// An idle session shows this long, as with the hooks.
const SHOW_IDLE: i64 = 3 * 3600;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    pid: u32,
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    entrypoint: String,
    #[serde(default)]
    status: String,
    waiting_for: Option<String>,
    /// The name of the Claude app's own file about it, when it runs there.
    host_session_id: Option<String>,
    name: Option<String>,
    /// "derived" when Claude Code made the name up from the folder.
    name_source: Option<String>,
    /// Unix milliseconds, like the other times.
    started_at: i64,
    #[serde(default)]
    status_updated_at: i64,
    /// Not there until something was asked, nor in every session of the app.
    prompted_at: Option<i64>,
}

impl Saved {
    fn row(&self, said: Said, host: Host) -> Option<Agent> {
        let since = self.status_updated_at.max(self.started_at) / 1000;
        let (state, note) = match self.status.as_str() {
            "busy" => ("working", None),
            "waiting" => ("waiting", Some(waits(self.waiting_for.as_deref()).to_string())),
            "idle" if (self.prompted_at.is_some() || said.prompt.is_some()) && !said.stopped => ("done", None),
            "idle" => ("ready", None),
            _ => return None,
        };
        let started = self.prompted_at.unwrap_or(self.started_at) / 1000;
        let mut a = agent(ID, self.session_id.clone(), self.cwd.clone(), state, said.prompt, note, (started, since));
        a.title = self.name.clone().filter(|_| self.name_source.as_deref() != Some("derived")).or(said.title);
        a.place = Some(if matches!(self.entrypoint.as_str(), "cli" | "") { "terminal" } else { "app" });
        a.host = Some(host);
        Some(a)
    }
}

/// `waitingFor` in plain words.
fn waits(what: Option<&str>) -> &'static str {
    match what {
        Some("permission prompt" | "sandbox request" | "worker request") => "Needs your permission",
        Some("input needed") => "Has a question for you",
        _ => "Waiting for your answer",
    }
}

/// What a transcript tells about a session.
#[derive(Debug, Clone, Default, PartialEq)]
struct Said {
    /// The last thing the user asked.
    prompt: Option<String>,
    /// The name the user or Claude gave the session.
    title: Option<String>,
    /// The user stopped the last turn.
    stopped: bool,
}

/// Read the end of a transcript. `turn` is when the last turn began.
fn said(log: &str, turn: i64) -> Said {
    let mut out = Said { stopped: interrupted(log, turn), ..Said::default() };
    let mut made_up = None;
    for line in log.lines().rev() {
        if !["\"last-prompt\"", "\"type\":\"user\"", "\"custom-title\"", "\"ai-title\""].iter().any(|k| line.contains(k)) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let raw = |key: &str| v.pointer(key).and_then(Value::as_str);
        let text = |key: &str| raw(key).and_then(prompt);
        let asked = |key: &str| raw(key).filter(|t| typed(t)).and_then(prompt);
        match v["type"].as_str() {
            Some("custom-title") => out.title = out.title.or_else(|| text("/customTitle")),
            Some("ai-title") => made_up = made_up.or_else(|| text("/aiTitle")),
            Some("last-prompt") => out.prompt = out.prompt.or_else(|| asked("/lastPrompt")),
            Some("user") if v["isSidechain"] != true && v["isMeta"] != true => out.prompt = out.prompt.or_else(|| asked("/message/content")),
            _ => {}
        }
    }
    out.title = out.title.or(made_up);
    out
}

/// What the Claude app calls a session that a project's thread opened here.
const THREAD: &str = "Local session (from a project)";

/// The name the Claude app shows for a session, from the app's own file.
fn app_title(saved: &str) -> Option<String> {
    let v: Value = serde_json::from_str(saved).ok()?;
    let title = v["title"].as_str().filter(|t| *t != THREAD).and_then(prompt);
    let thread = v.pointer("/remoteControlSpawn/projectThreadChild") == Some(&Value::Bool(true));
    title.or_else(|| thread.then(|| "Project thread".into()))
}

/// Where the Claude app may keep its files. A Windows install from the Store
/// has them in a folder of its own.
fn app_dirs() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut out: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        out.extend(var("APPDATA").map(|d| d.join("Claude")));
        out.extend(var("LOCALAPPDATA").into_iter().flat_map(|d| folders(&d.join("Claude-Data"))));
    } else if cfg!(target_os = "macos") {
        out.extend(var("HOME").map(|d| d.join("Library").join("Application Support").join("Claude")));
    } else {
        out.extend(var("HOME").map(|d| d.join(".config").join("Claude")));
    }
    out
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

/// The app's file about the session it calls `id`.
fn app_file(dirs: &[PathBuf], id: &str) -> Option<PathBuf> {
    let name = format!("{id}.json");
    dirs.iter().flat_map(|d| folders(&d.join("claude-code-sessions"))).flat_map(|d| folders(&d)).map(|d| d.join(&name)).find(|p| p.is_file())
}

/// Claude Code names a project's folder after its path.
fn folder_of(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Transcripts and the app's files already read, until they change.
#[derive(Default)]
struct Known {
    said: HashMap<String, (SystemTime, Said)>,
    titles: HashMap<String, (PathBuf, SystemTime, Option<String>)>,
}

/// The app's name for a session.
fn title_in(dirs: &[PathBuf], s: &Saved, known: &mut Known) -> Option<String> {
    let id = s.host_session_id.as_deref()?;
    let before = known.titles.remove(&s.session_id);
    let path = before.as_ref().map(|b| b.0.clone()).or_else(|| app_file(dirs, id))?;
    let saved = fs::metadata(&path).ok()?.modified().ok()?;
    let title = match before {
        Some((_, t, title)) if t == saved => title,
        _ => app_title(&fs::read_to_string(&path).ok()?),
    };
    known.titles.insert(s.session_id.clone(), (path, saved, title.clone()));
    title
}

fn said_in(claude: &Path, s: &Saved, known: &mut Known) -> Said {
    let path = claude.join("projects").join(folder_of(&s.cwd)).join(format!("{}.jsonl", s.session_id));
    let Ok(saved) = fs::metadata(&path).and_then(|m| m.modified()) else { return Said::default() };
    let before = known.said.remove(&s.session_id);
    let now = match before {
        Some((t, said)) if t == saved => said,
        before => {
            let mut now = said(&crate::usage::tail(&path, TAIL), s.prompted_at.unwrap_or(0) / 1000);
            // A long turn pushes them out of the part that's read.
            if let Some((_, old)) = before {
                now.prompt = now.prompt.or(old.prompt);
                now.title = now.title.or(old.title);
            }
            now
        }
    };
    known.said.insert(s.session_id.clone(), (saved, now.clone()));
    now
}

/// Every session that runs now.
pub fn live(at: i64) -> Vec<Agent> {
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let Some(claude) = crate::usage::claude_dir() else { return vec![] };
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    live_in(&claude, &app_dirs(), at, known.get_or_insert_default(), terminal::running_of)
}

fn live_in(claude: &Path, app: &[PathBuf], at: i64, known: &mut Known, running: impl Fn(Vec<u32>) -> Vec<Host>) -> Vec<Agent> {
    let Ok(dir) = fs::read_dir(claude.join("sessions")) else { return vec![] };
    let mut all: Vec<Saved> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| serde_json::from_str(&fs::read_to_string(p).ok()?).ok())
        .collect();
    all.retain(|s| s.status != "idle" || at - s.status_updated_at / 1000 < SHOW_IDLE);
    // One that crashed leaves its file behind, and its process id can go to
    // another program. That one started later.
    let hosts = running(all.iter().map(|s| s.pid).collect());
    known.said.retain(|id, _| all.iter().any(|s| s.session_id == *id));
    known.titles.retain(|id, _| all.iter().any(|s| s.session_id == *id));
    all.iter()
        .filter_map(|s| {
            let host = *hosts.iter().find(|h| h.pid == s.pid && h.started as i64 <= s.started_at / 1000 + 60)?;
            let mut said = said_in(claude, s, known);
            said.title = said.title.or_else(|| title_in(app, s, known));
            s.row(said, host)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_apps::testing::{now, temp_home};
    use serde_json::json;

    #[test]
    fn shows_sessions_from_their_files() {
        let home = temp_home("claude-sessions");
        let t = now();
        let folder = home.join("projects").join("-code-my-shop");
        fs::create_dir_all(home.join("sessions")).unwrap();
        fs::create_dir_all(&folder).unwrap();
        let save = |pid: u32, more: Value| {
            let mut v = json!({ "pid": pid, "sessionId": format!("s{pid}"), "cwd": "/code/my.shop", "entrypoint": "cli", "startedAt": (t - 60) * 1000, "statusUpdatedAt": (t - 5) * 1000 });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            fs::write(home.join("sessions").join(format!("{pid}.json")), v.to_string()).unwrap();
        };
        save(1, json!({ "status": "busy", "promptedAt": (t - 5) * 1000, "hostSessionId": "local_1" }));
        save(2, json!({ "status": "waiting", "waitingFor": "permission prompt", "entrypoint": "claude-desktop", "name": "Fix the cart", "nameSource": "user" }));
        save(3, json!({ "status": "idle", "name": "shop-bf", "nameSource": "derived" }));
        save(4, json!({ "status": "idle", "promptedAt": (t - 50) * 1000 }));
        let app = home.join("app").join("claude-code-sessions").join("a").join("b");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join("local_1.json"), json!({ "title": THREAD, "remoteControlSpawn": { "projectThreadChild": true } }).to_string()).unwrap();
        save(5, json!({ "status": "idle", "statusUpdatedAt": (t - 4 * 3600) * 1000 }));
        save(6, json!({ "status": "busy" }));
        save(10, json!({ "status": "busy", "name": "x" }));
        save(7, json!({ "status": "something new" }));
        fs::write(home.join("sessions").join("8.json"), "{").unwrap();
        fs::write(home.join("sessions").join("9.abc.key"), "secret").unwrap();
        fs::write(folder.join("s1.jsonl"), [json!({ "type": "user", "message": { "content": "fix the login page" } }), json!({ "type": "user", "message": { "content": "<task-notification>" } })].map(|v| v.to_string()).join("\n")).unwrap();
        let mut got = live_in(&home, &[home.join("app")], t, &mut Known::default(), |pids| {
            // 6 crashed, and 10 is another program by now.
            pids.into_iter().filter(|&p| p != 6).map(|pid| Host { pid, started: (t - if pid == 10 { -300 } else { 70 }) as u64 }).collect()
        });
        got.sort_by(|a, b| a.id.cmp(&b.id));
        let rows: Vec<_> = got.iter().map(|a| (a.id.as_str(), a.title.as_deref(), a.state.as_str(), a.note.as_deref(), a.prompt.as_deref(), a.place)).collect();
        assert_eq!(
            rows,
            [
                ("s1", Some("Project thread"), "working", None, Some("fix the login page"), Some("terminal")),
                ("s2", Some("Fix the cart"), "waiting", Some("Needs your permission"), None, Some("app")),
                ("s3", None, "ready", None, None, Some("terminal")),
                ("s4", None, "done", None, None, Some("terminal")),
            ]
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_the_end_of_a_transcript() {
        let line = |v: Value| v.to_string();
        let log = [
            line(json!({ "type": "user", "message": { "content": "first" } })),
            line(json!({ "type": "custom-title", "customTitle": "Shop" })),
            line(json!({ "type": "ai-title", "aiTitle": "Made up" })),
            line(json!({ "type": "last-prompt", "lastPrompt": "second" })),
            line(json!({ "type": "user", "isSidechain": true, "message": { "content": "a subagent's" } })),
            line(json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "content": "ok" }] } })),
            line(json!({ "type": "user", "message": { "content": "<bash-input>npm test</bash-input>" } })),
            line(json!({ "type": "user", "message": { "content": "<bash-stdout>FAIL src/cart.test.ts\n  1 failing</bash-stdout><bash-stderr></bash-stderr>" } })),
        ];
        assert_eq!(said(&log.join("\n"), 0), Said { prompt: Some("second".into()), title: Some("Shop".into()), stopped: false });
        assert_eq!(said(&log[2], 0).title.as_deref(), Some("Made up"));
        assert_eq!(said("", 0), Said::default());
        assert_eq!(app_title(r#"{"title":"Plan a trip"}"#).as_deref(), Some("Plan a trip"));
        assert_eq!(app_title(&json!({ "title": THREAD }).to_string()), None);
        let esc = line(json!({ "type": "user", "timestamp": "2026-12-20T10:00:05Z", "message": { "content": [{ "type": "text", "text": "[Request interrupted by user]" }] } }));
        assert!(said(&esc, 1_700_000_000).stopped);
    }
}
