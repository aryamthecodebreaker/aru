//! Live coding agents in the notch.
//!
//! - Claude Code reports each session through its hooks: a tiny `curl` posts
//!   the hook's JSON to Aru on `127.0.0.1:PORT`. If Aru isn't running the post
//!   fails quietly (`; exit 0`), so Claude Code never notices. Installed only
//!   when the user clicks "Connect Claude Code".
//! - With "Approve from the notch" on, a `PermissionRequest` hook waits for an
//!   Allow or Deny click in the notch. No click in time = an empty answer, and
//!   Claude Code asks in the terminal as usual.
//!   Allow only counts as sent once the hook writes back "ack" after
//!   printing the answer; if Claude Code hangs up first, the notch says to
//!   answer it where Claude is asking. In the Claude desktop app and other
//!   SDK hosts the hook runs alongside the host's own prompt and whichever
//!   answers first applies (code.claude.com/docs/en/hooks, PermissionRequest),
//!   so the notch offers Allow there too.
//! - Codex sessions are read from `~/.codex/sessions` (no hooks needed).
//! - Antigravity, T3 Code and ZCode are read from their own databases
//!   (`agent_apps`). The notch shows them but can't answer their requests.
//!
//! Everything stays in memory on this PC. Requests need a random token that
//! only Claude Code's settings file and Aru's data folder know.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::notch::alert;
use crate::judge::{self, Mode, Policy};
use crate::AppState;

/// Fixed so the hook URL in Claude Code's settings never needs rewriting.
pub const PORT: u16 = 47_615;
/// Default seconds a permission request waits for a click in the notch.
pub const DEFAULT_HOLD: u64 = 45;
/// A session with no news for this long is dropped from the list.
const FORGET_AFTER: i64 = 3 * 3600;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Ask {
    pub id: u64,
    /// Tool name, e.g. "Bash", "Edit".
    pub tool: String,
    /// What it wants to do: the command, the file, the URL.
    pub detail: String,
    pub at: i64,
    /// Everything the request would do, as it will run: the whole command,
    /// the file and its change. Allow is only offered when this is complete.
    pub full: String,
    /// Unix seconds when the notch stops waiting and the terminal asks.
    pub until: i64,
    /// False once the notch can no longer answer (the wait ran out, Claude
    /// stopped waiting, or the answer didn't arrive).
    pub can_answer: bool,
    /// Why the notch can't answer, in plain words. None while it can.
    pub why: Option<String>,
    pub judge: Option<judge::Decision>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Agent {
    pub id: String,
    /// "claude", "codex", "antigravity", "t3code" or "zcode".
    pub tool: String,
    pub project: String,
    pub cwd: String,
    /// "ready", "working", "waiting" (needs you), "done" or "failed".
    pub state: String,
    /// First line of the last prompt, shortened.
    pub prompt: Option<String>,
    /// What it's waiting for, or why it failed.
    pub note: Option<String>,
    pub started: i64,
    /// When `state` last changed.
    pub since: i64,
    pub updated: i64,
    pub ask: Option<Ask>,
}

#[derive(Default)]
struct Hub {
    claude: Mutex<HashMap<String, Agent>>,
    codex: Mutex<Vec<Agent>>,
    /// Antigravity, T3 Code and ZCode.
    apps: Mutex<Vec<Agent>>,
    waiting: Mutex<HashMap<u64, mpsc::Sender<Reply>>>,
    next: AtomicU64,
    judge: Mutex<judge::State>,
}

fn hub() -> &'static Hub {
    static HUB: OnceLock<Hub> = OnceLock::new();
    HUB.get_or_init(Hub::default)
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Last folder name of a path, whichever slash it uses.
pub fn project_of(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|s| !s.is_empty()).unwrap_or("Claude").to_string()
}

/// First non-empty line, at most `max` characters.
pub fn first_line(text: &str, max: usize) -> String {
    // Prompts sent by tools often arrive wrapped in markup
    // (`<wake ...><message ...>do the thing</message>`): show the words.
    let words: Vec<String> = text.lines().map(strip_tags).collect();
    let line = words.iter().map(|l| l.trim()).find(|l| !l.is_empty()).or_else(|| text.lines().map(str::trim).find(|l| !l.is_empty())).unwrap_or("");
    if line.chars().count() > max {
        format!("{}…", line.chars().take(max - 1).collect::<String>().trim_end())
    } else {
        line.to_string()
    }
}

/// A line with its `<tag ...>` and `</tag>` markup and `<!-- -->` comments taken out.
fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = rest.find('<') {
        let after = &rest[i + 1..];
        let is_tag = after.starts_with('/') || after.starts_with('!') || after.starts_with(|c: char| c.is_ascii_alphabetic());
        match (is_tag, after.find('>')) {
            (true, Some(j)) => {
                out.push_str(&rest[..i]);
                out.push(' ');
                rest = &after[j + 1..];
            }
            _ => {
                out.push_str(&rest[..=i]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One readable line for a tool call: the command, the file or the URL.
pub fn describe(tool: &str, input: &Value) -> String {
    let s = |k: &str| input.get(k).and_then(Value::as_str);
    let text = match tool {
        "Bash" | "PowerShell" => s("command"),
        "Edit" | "Write" | "MultiEdit" | "Read" | "NotebookEdit" => s("file_path").or(s("notebook_path")),
        "WebFetch" => s("url"),
        "WebSearch" => s("query"),
        _ => None,
    };
    let text = text.map(str::to_string).or_else(|| s("description").map(str::to_string)).unwrap_or_else(|| {
        let raw = input.to_string();
        if raw == "{}" || raw == "null" {
            String::new()
        } else {
            raw
        }
    });
    first_line(&text, 160)
}

/// The most the notch shows of one request. Anything longer is answered in
/// the terminal, where it can be read in full.
pub const REVIEW_MAX: usize = 4000;

/// The whole of what a permission request would do, for review before
/// Allow. None when it can't be shown completely (too long, or a tool whose
/// input isn't plain text), so the request goes to the terminal instead.
pub fn review(tool: &str, input: &Value) -> Option<String> {
    let s = |k: &str| input.get(k).and_then(Value::as_str);
    let text = match tool {
        "Bash" | "PowerShell" => s("command")?.to_string(),
        "Read" => s("file_path")?.to_string(),
        "Write" => format!("{}\n\n{}", s("file_path")?, s("content").unwrap_or("")),
        "Edit" => format!("{}\n\n{}", s("file_path")?, diff(s("old_string").unwrap_or(""), s("new_string").unwrap_or(""))),
        "MultiEdit" => {
            let edits = input.get("edits")?.as_array()?;
            let parts: Option<Vec<String>> = edits
                .iter()
                .map(|e| Some(diff(e.get("old_string")?.as_str()?, e.get("new_string")?.as_str()?)))
                .collect();
            format!("{}\n\n{}", s("file_path")?, parts?.join("\n\n"))
        }
        "WebFetch" => s("url")?.to_string(),
        "WebSearch" => s("query")?.to_string(),
        // Any other tool: its input exactly as Claude Code sent it.
        _ => serde_json::to_string_pretty(input).ok()?,
    };
    (!text.trim().is_empty() && text.chars().count() <= REVIEW_MAX).then_some(text)
}

/// An edit as "- old" / "+ new" lines.
fn diff(old: &str, new: &str) -> String {
    let side = |sign: char, t: &str| t.lines().map(|l| format!("{sign} {l}")).collect::<Vec<_>>().join("\n");
    [side('-', old), side('+', new)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Apply one Claude Code hook event to the session list. Returns the alert
/// to show, if any: (title, body).
fn apply(map: &mut HashMap<String, Agent>, ev: &Value, at: i64) -> Option<(String, String)> {
    let id = ev.get("session_id").and_then(Value::as_str)?.to_string();
    let name = ev.get("hook_event_name").and_then(Value::as_str).unwrap_or("");
    let cwd = ev.get("cwd").and_then(Value::as_str).unwrap_or("").to_string();
    if name == "SessionEnd" {
        map.remove(&id);
        return None;
    }
    let a = map.entry(id.clone()).or_insert_with(|| Agent {
        id,
        tool: "claude".into(),
        project: project_of(&cwd),
        cwd: cwd.clone(),
        state: "ready".into(),
        prompt: None,
        note: None,
        started: at,
        since: at,
        updated: at,
        ask: None,
    });
    if !cwd.is_empty() && cwd != a.cwd {
        a.project = project_of(&cwd);
        a.cwd = cwd;
    }
    a.updated = at;
    let set = |a: &mut Agent, state: &str, note: Option<String>| {
        if a.state != state {
            a.state = state.into();
            a.since = at;
        }
        a.note = note;
    };
    match name {
        "SessionStart" => {
            if a.state != "working" {
                set(a, "ready", None);
            }
        }
        "UserPromptSubmit" => {
            a.prompt = ev.get("prompt").and_then(Value::as_str).map(|p| first_line(p, 120)).filter(|p| !p.is_empty());
            a.ask = None;
            set(a, "working", None);
        }
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "SubagentStart" | "SubagentStop" => {
            // Any tool activity means a pending question was answered.
            a.ask = None;
            set(a, "working", None);
        }
        "Notification" => {
            let kind = ev.get("notification_type").and_then(Value::as_str).unwrap_or("");
            let msg = ev.get("message").and_then(Value::as_str).map(|m| first_line(m, 120));
            match kind {
                "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => {
                    let fresh = a.state != "waiting";
                    set(a, "waiting", msg.clone());
                    if fresh {
                        return Some((format!("Claude needs you · {}", a.project), msg.unwrap_or_else(|| "Waiting for your answer".into())));
                    }
                }
                // idle_prompt: done and waiting for the next prompt; already "done".
                _ => {}
            }
        }
        "Stop" => {
            a.ask = None;
            let was_working = a.state == "working" || a.state == "waiting";
            set(a, "done", None);
            if was_working {
                return Some((format!("Claude finished · {}", a.project), a.prompt.clone().unwrap_or_else(|| "Your Claude Code turn is done".into())));
            }
        }
        "StopFailure" => {
            a.ask = None;
            let err = ev.get("error").and_then(Value::as_str).unwrap_or("error").replace('_', " ");
            set(a, "failed", Some(err.clone()));
            return Some((format!("Claude stopped · {}", a.project), format!("It hit an error: {err}")));
        }
        _ => {}
    }
    None
}

/// Every live agent of the apps the user tracks, Claude first, newest
/// activity first.
pub fn visible(app: &AppHandle) -> Vec<Agent> {
    let off = setting(app, crate::features::KEY);
    list().into_iter().filter(|a| crate::features::on_in(off.as_deref(), &crate::features::agent(&a.tool))).collect()
}

/// Every live agent, Claude first, newest activity first.
pub fn list() -> Vec<Agent> {
    let h = hub();
    let at = now();
    let mut out: Vec<Agent> = {
        let mut m = lock(&h.claude);
        m.retain(|_, a| at - a.updated < FORGET_AFTER);
        m.values().cloned().collect()
    };
    out.sort_by_key(|a| std::cmp::Reverse(a.updated));
    out.extend(lock(&h.codex).iter().cloned());
    let apps = lock(&h.apps).clone();
    out.extend(without_hooked(apps, &out));
    out
}

/// T3 Code can drive Claude Code, whose hooks may report the same session.
/// Keep the hook's copy (it can be answered from the notch) and drop T3
/// Code's when a Claude session in the same folder was seen in that time.
fn without_hooked(apps: Vec<Agent>, have: &[Agent]) -> Vec<Agent> {
    apps.into_iter()
        .filter(|a| !(a.id.starts_with("t3:claude") && have.iter().any(|c| c.tool == "claude" && !c.cwd.is_empty() && c.cwd.eq_ignore_ascii_case(&a.cwd))))
        .collect()
}

pub fn changed(app: &AppHandle) {
    let _ = app.emit("agents:changed", visible(app));
}

/// An Allow/Deny click on its way to the waiting hook, plus where to say
/// whether Claude Code really got it.
type Reply = (bool, mpsc::Sender<bool>);

/// What the notch says when an answer can't reach Claude.
pub const NOT_DELIVERED: &str = "Claude didn't get this answer. Answer it where Claude is asking.";
pub const GONE: &str = "Claude stopped waiting for Aru. Answer it where Claude is asking.";
pub const TIMED_OUT: &str = "No answer in time. Answer it where Claude is asking.";

/// Turn this request's card into "answer it there", with the reason.
fn cannot_answer(app: &AppHandle, id: u64, why: &str) {
    for a in lock(&hub().claude).values_mut() {
        if let Some(ask) = a.ask.as_mut().filter(|k| k.id == id) {
            ask.can_answer = false;
            ask.why = Some(why.to_string());
        }
    }
    changed(app);
}

/// The user clicked Allow or Deny. True only once Claude Code's hook has
/// confirmed it received the answer; never claims a send that didn't happen.
pub fn decide(app: &AppHandle, id: u64, allow: bool) -> bool {
    let tx = lock(&hub().waiting).remove(&id);
    let (done_tx, done_rx) = mpsc::channel();
    let handed = tx.is_some_and(|tx| tx.send((allow, done_tx)).is_ok());
    // The waiting thread writes the answer and waits up to ACK_WAIT for the
    // hook to confirm; a little longer here covers the hand-over.
    let delivered = handed && done_rx.recv_timeout(ACK_WAIT + Duration::from_secs(2)).unwrap_or(false);
    if !delivered {
        cannot_answer(app, id, NOT_DELIVERED);
    }
    delivered
}

/// The user chose "Answer in terminal": stop waiting on the notch without
/// sending Allow or Deny, so Claude Code asks in the terminal as usual.
pub fn hand_off(app: &AppHandle, id: u64) {
    // Dropping the sender ends the wait with no answer.
    drop(lock(&hub().waiting).remove(&id));
    for a in lock(&hub().claude).values_mut() {
        if let Some(ask) = a.ask.as_mut().filter(|k| k.id == id) {
            ask.can_answer = false;
        }
    }
    changed(app);
}

fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let st = app.state::<AppState>();
    let db = st.db.lock().ok()?;
    crate::db::get_setting(&db, key)
}

pub fn approve_on(app: &AppHandle) -> bool {
    setting(app, "agents.approve").as_deref() == Some("1")
}

pub fn hold_secs(app: &AppHandle) -> u64 {
    setting(app, "agents.hold").and_then(|s| s.parse().ok()).unwrap_or(DEFAULT_HOLD).clamp(10, 300)
}

#[derive(Serialize)]
pub struct JudgeStatus {
    mode: Mode,
    session: Option<String>,
    cwd: Option<String>,
    history: Vec<judge::Entry>,
}

pub fn judge_status() -> JudgeStatus {
    let state = lock(&hub().judge);
    JudgeStatus {
        mode: state.policy.mode,
        session: state.policy.scope.as_ref().map(|s| s.session.clone()),
        cwd: state.policy.scope.as_ref().map(|s| s.cwd.clone()),
        history: state.history.iter().cloned().collect(),
    }
}

fn judge_changed(app: &AppHandle) {
    let _ = app.emit("judge:changed", ());
}

pub fn judge_clear(app: &AppHandle) {
    lock(&hub().judge).history.clear();
    judge_changed(app);
}

pub fn judge_reset(app: &AppHandle) {
    lock(&hub().judge).policy = Policy::default();
    judge_changed(app);
}

pub fn judge_configure(app: &AppHandle, mode: Mode, session: Option<String>, cwd: Option<String>) -> Result<(), String> {
    if mode == Mode::Manual {
        judge_reset(app);
        return Ok(());
    }
    if !approve_on(app) {
        return Err("Turn on Approve from the notch in Settings first.".into());
    }
    let scope = if mode == Mode::Auto {
        let session = session.filter(|s| !s.trim().is_empty()).ok_or("Select a Claude Code session.")?;
        let cwd = cwd.ok_or("Missing project folder.")?;
        let root = judge::root_for(&cwd).ok_or("Choose a session in a local project folder.")?;
        Some(judge::Scope { session, cwd, root })
    } else {
        None
    };
    {
        let sessions = lock(&hub().claude);
        if let Some(s) = &scope {
            if !sessions.get(&s.session).is_some_and(|a| a.cwd == s.cwd && now() - a.updated < FORGET_AFTER) {
                return Err("This session changed. Select it again.".into());
            }
        }
        lock(&hub().judge).policy = Policy { mode, scope };
    }
    judge_changed(app);
    Ok(())
}

fn record_judge(app: &AppHandle, at: i64, decision: judge::Decision, outcome: &'static str) {
    lock(&hub().judge).record(judge::Entry { at, decision, outcome });
    judge_changed(app);
}

/// How long the hook gets to confirm it received an answer.
const ACK_WAIT: Duration = Duration::from_secs(4);


/// True once the hook on the other end has hung up (Claude Code gave up on
/// it, or it was answered elsewhere and the hook was stopped).
fn gone(stream: &TcpStream) -> bool {
    let mut b = [0u8; 1];
    match stream.peek(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted),
    }
}

fn still_selected(policy: &Policy, sid: &str, cwd: &str) -> bool {
    let sessions = lock(&hub().claude);
    sessions.get(sid).is_some_and(|a| a.cwd == cwd && now() - a.updated < FORGET_AFTER)
        && lock(&hub().judge).policy == *policy
}

fn gone_now(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let closed = gone(stream);
    stream.set_nonblocking(false).is_err() || closed
}

enum End {
    Answer(bool, mpsc::Sender<bool>),
    HandOff,
    TimedOut,
    Gone,
}

/// A permission request: show it, wait for a click, answer Claude Code, and
/// check the answer arrived. Writes the HTTP response itself.
fn permission(app: &AppHandle, ev: &Value, entry: &str, stream: &mut TcpStream) {
    let pass = |stream: &mut TcpStream| respond(stream, "200 OK", "");
    let Some(sid) = ev.get("session_id").and_then(Value::as_str).map(str::to_string) else { return pass(stream) };
    if !approve_on(app) {
        return pass(stream);
    }
    let tool = ev.get("tool_name").and_then(Value::as_str).unwrap_or("a tool").to_string();
    // Questions and plan approvals need a real answer, not a yes/no.
    if tool == "AskUserQuestion" || tool == "ExitPlanMode" {
        return pass(stream);
    }
    let input = ev.get("tool_input").unwrap_or(&Value::Null);
    let detail = describe(&tool, input);
    // Allow is only offered for what can be read in full. Anything else is
    // answered in the terminal straight away, with no wait.
    let Some(full) = review(&tool, input) else { return pass(stream) };
    let id = hub().next.fetch_add(1, Ordering::Relaxed) + 1;
    let at = now();
    let cwd = ev.get("cwd").and_then(Value::as_str).unwrap_or("");
    let policy = lock(&hub().judge).policy.clone();
    let started = Instant::now();
    let advice = policy.applies(&sid, cwd).then(|| {
        judge::evaluate(&tool, input, cwd, policy.scope.as_ref().map(|s| s.root.as_path()))
    });
    if let Some(d) = advice {
        // Only automate explicitly identified CLI requests in the selected
        // session (the Judge's Auto mode is still terminal-only, even though
        // the notch now answers the desktop app by hand). A slow check, stale
        // scope or changed mode stays manual.
        if entry == "cli" && policy.automatic(&sid, cwd, d.verdict)
            && approve_on(app) && still_selected(&policy, &sid, cwd)
            && started.elapsed() < Duration::from_millis(10)
        {
            if gone_now(stream) {
                record_judge(app, at, d, "Disconnected");
                return;
            }
            respond(stream, "200 OK", &decision_message(d.verdict == judge::Verdict::Allow, d.reason));
            let outcome = if acked(stream) { "Auto · sent" } else { "Auto · unconfirmed" };
            record_judge(app, at, d, outcome);
            return;
        }
        record_judge(app, at, d, "For review");
    }
    let hold = hold_secs(app);
    let (tx, rx) = mpsc::channel();
    lock(&hub().waiting).insert(id, tx);
    let project = {
        let mut m = lock(&hub().claude);
        apply(&mut m, &serde_json::json!({ "session_id": sid, "hook_event_name": "PreToolUse", "cwd": ev.get("cwd") }), at);
        let a = m.get_mut(&sid).expect("just inserted");
        a.state = "waiting".into();
        a.since = at;
        a.note = Some(format!("Allow {tool}?"));
        a.ask = Some(Ask {
            id,
            tool: tool.clone(),
            detail: detail.clone(),
            full,
            at,
            until: at + hold as i64,
            can_answer: true,
            why: None,
            judge: advice,
        });
        a.project.clone()
    };
    changed(app);
    alert(app, "agent-ask", format!("Claude asks · {project}"), format!("{tool}: {detail}"), None);

    // Wait for a click, but notice if Claude Code stops waiting first.
    let _ = stream.set_nonblocking(true);
    let deadline = Instant::now() + Duration::from_secs(hold);
    let end = loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok((allow, done)) => break End::Answer(allow, done),
            Err(mpsc::RecvTimeoutError::Disconnected) => break End::HandOff,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if gone(stream) {
                    break End::Gone;
                }
                if Instant::now() >= deadline {
                    break End::TimedOut;
                }
            }
        }
    };
    lock(&hub().waiting).remove(&id);
    let _ = stream.set_nonblocking(false);

    let (delivered, why) = match end {
        End::Answer(allow, done) => {
            respond(stream, "200 OK", &decision_json(allow));
            let ok = acked(stream);
            let _ = done.send(ok);
            (ok, (!ok).then_some(NOT_DELIVERED))
        }
        End::Gone => (false, Some(GONE)),
        End::TimedOut => {
            pass(stream);
            (false, Some(TIMED_OUT))
        }
        End::HandOff => {
            pass(stream);
            (false, None)
        }
    };
    {
        let mut m = lock(&hub().claude);
        if let Some(a) = m.get_mut(&sid) {
            // Only this request's card changes: a newer request from the
            // same session keeps its own.
            let mine = a.ask.as_ref().is_some_and(|k| k.id == id);
            if delivered && mine {
                a.ask = None;
                a.note = None;
                a.state = "working".into();
                a.since = now();
            } else if let Some(k) = a.ask.as_mut().filter(|k| k.id == id) {
                k.can_answer = false;
                k.why = why.map(str::to_string);
            }
        }
    }
    changed(app);
}

/// After the answer is written: did the hook confirm it passed it on?
fn acked(stream: &mut TcpStream) -> bool {
    let _ = stream.set_read_timeout(Some(ACK_WAIT));
    let mut got = Vec::new();
    let _ = (&*stream).take(16).read_to_end(&mut got);
    got.starts_with(ACK)
}

/// What the hook writes back once it has printed Aru's answer for Claude Code.
const ACK: &[u8] = b"ack";

pub fn decision_json(allow: bool) -> String {
    decision_message(allow, "Denied from the Aru notch.")
}

fn decision_message(allow: bool, reason: &str) -> String {
    let decision = if allow {
        serde_json::json!({ "behavior": "allow" })
    } else {
        serde_json::json!({ "behavior": "deny", "message": reason })
    };
    serde_json::json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string()
}

// ------------------------------------------------------------------ server

/// Minimal HTTP/1.1: one POST, Content-Length body, then close.
pub fn read_request(stream: &mut impl Read) -> Option<(String, HashMap<String, String>, Vec<u8>)> {
    let mut r = BufReader::new(stream);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1)?.to_string();
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).ok()? == 0 {
            break;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        if headers.len() > 64 {
            return None;
        }
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > 2 * 1024 * 1024 {
        return None;
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    Some((path, headers, body))
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

fn handle(app: &AppHandle, mut stream: TcpStream, token: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Some((path, headers, body)) = read_request(&mut stream) else { return };
    if !path.starts_with("/claude") || headers.get("x-aru-token").map(String::as_str) != Some(token) {
        respond(&mut stream, "403 Forbidden", "");
        return;
    }
    let Ok(ev) = serde_json::from_slice::<Value>(&body) else {
        respond(&mut stream, "200 OK", "");
        return;
    };
    // Claude Code switched off in Settings: answer at once (a permission
    // request then asks in Claude as usual) and keep nothing.
    if !crate::features::on(app, crate::features::CLAUDE) {
        respond(&mut stream, "200 OK", "");
        lock(&hub().claude).clear();
        changed(app);
        return;
    }
    if ev.get("hook_event_name").and_then(Value::as_str) == Some("PermissionRequest") {
        let entry = headers.get("x-aru-entry").map(String::as_str).unwrap_or("");
        permission(app, &ev, entry, &mut stream);
        return;
    }
    // Answer first: Claude Code shouldn't wait on the notch.
    respond(&mut stream, "200 OK", "");
    let note = apply(&mut lock(&hub().claude), &ev, now());
    let reset = {
        let mut state = lock(&hub().judge);
        let reset = state.policy.scope.as_ref().is_some_and(|s| {
            ev["session_id"].as_str() == Some(s.session.as_str())
                && (matches!(ev["hook_event_name"].as_str(), Some("SessionEnd" | "SessionStart"))
                    || ev["cwd"].as_str().is_some_and(|cwd| !cwd.is_empty() && cwd != s.cwd))
        });
        if reset {
            state.policy = Policy::default();
        }
        reset
    };
    if reset {
        judge_changed(app);
    }
    changed(app);
    if let Some((title, body)) = note {
        let kind = if title.starts_with("Claude needs") { "agent-ask" } else { "agent" };
        alert(app, kind, title, body, None);
    }
}

pub fn token_file(data_dir: &Path) -> PathBuf {
    data_dir.join("agents.token")
}

/// The shared secret for hook requests, made once.
pub fn token(data_dir: &Path) -> String {
    let path = token_file(data_dir);
    if let Ok(t) = fs::read_to_string(&path) {
        let t = t.trim();
        if t.len() >= 32 && t.chars().all(|c| c.is_ascii_alphanumeric()) {
            return t.to_string();
        }
    }
    use rand::Rng;
    let t: String = rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(40).map(char::from).collect();
    let _ = fs::create_dir_all(data_dir);
    let _ = fs::write(&path, &t);
    t
}

pub fn start(app: &AppHandle) {
    // Codex, Antigravity, T3 Code and ZCode: poll their logs and databases.
    // Started first and on its own, so they still show up when the hook
    // port below can't be opened.
    {
        let app = app.clone();
        std::thread::Builder::new()
            .name("aru-agents-poll".into())
            .spawn(move || loop {
                crate::life::guarded(|| {
                    // Switched off in Settings: don't read its logs at all.
                    let fresh = if crate::features::on(&app, crate::features::CODEX) { crate::usage::codex_live(now()) } else { Vec::new() };
                    let apps = crate::agent_apps::live(now(), |tool| crate::features::on(&app, &crate::features::agent(tool)));
                    let differs = *lock(&hub().codex) != fresh || *lock(&hub().apps) != apps;
                    if differs {
                        *lock(&hub().codex) = fresh;
                        *lock(&hub().apps) = apps;
                        changed(&app);
                    }
                });
                std::thread::sleep(Duration::from_secs(4));
            })
            .expect("spawn agents poll");
    }
    let token = token(&app.state::<AppState>().data_dir);
    let listener = match TcpListener::bind(("127.0.0.1", PORT)) {
        Ok(l) => l,
        Err(e) => {
            crate::life::log(&format!("agents: can't listen on 127.0.0.1:{PORT}: {e}"));
            return;
        }
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("aru-agents-http".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let app = app.clone();
                let token = token.clone();
                // Own thread: a permission request can wait for minutes.
                let _ = std::thread::Builder::new().name("aru-agents-req".into()).spawn(move || {
                    crate::life::guarded(|| handle(&app, stream, &token));
                });
            }
        })
        .expect("spawn agents server");
}

// -------------------------------------------------------------- the hook

/// Aru's data folder without a running app (same place Tauri uses).
pub(crate) fn data_dir_guess() -> Option<PathBuf> {
    const ID: &str = "dev.aru.app";
    if let Some(d) = std::env::var_os("APPDATA") {
        return Some(PathBuf::from(d).join(ID));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Library").join("Application Support").join(ID));
    }
    Some(std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local").join("share")).join(ID))
}

/// `aru --aru-hook`: what Claude Code runs for each hook event. Forwards the
/// event to the running Aru and prints its answer. Never fails: if Aru isn't
/// running, Claude Code carries on as if there were no hook.
pub fn run_hook() {
    let mut input = Vec::new();
    let _ = std::io::stdin().take(2 * 1024 * 1024).read_to_end(&mut input);
    let Some(dir) = data_dir_guess() else { return };
    let Ok(token) = fs::read_to_string(token_file(&dir)) else { return };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], PORT));
    let Ok(s) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else { return };
    let _ = s.set_read_timeout(Some(Duration::from_secs(320)));
    // Which Claude host ran this hook, so Aru only offers Allow where the
    // answer is actually read.
    let entry: String = std::env::var("CLAUDE_CODE_ENTRYPOINT")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    let head = format!(
        "POST /claude HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nX-Aru-Token: {}\r\nX-Aru-Entry: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        token.trim(),
        entry,
        input.len()
    );
    if (&s).write_all(head.as_bytes()).and_then(|_| (&s).write_all(&input)).is_err() {
        return;
    }
    let Some(body) = read_response(&mut &s) else { return };
    if body.trim_start().starts_with('{') {
        let mut out = std::io::stdout();
        if write!(out, "{body}").and_then(|_| out.flush()).is_ok() {
            // Tell Aru the answer is in Claude Code's hands now.
            let _ = (&s).write_all(ACK);
        }
    }
}

/// Aru's reply to the hook: the body of a 200, read to its Content-Length
/// (not to the end: Aru keeps the line open for the hook's "ack").
pub fn read_response(stream: &mut impl Read) -> Option<String> {
    let mut r = BufReader::new(stream);
    let mut status = String::new();
    r.read_line(&mut status).ok()?;
    if !status.starts_with("HTTP/1.1 200") {
        return None;
    }
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().ok()?;
            }
        }
    }
    if len > 2 * 1024 * 1024 {
        return None;
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    String::from_utf8(body).ok()
}

/// Events the notch listens to. All run in the background except the
/// permission request, which is the one that waits for an answer.
const EVENTS: [&str; 6] = ["SessionStart", "UserPromptSubmit", "PostToolUse", "Notification", "Stop", "SessionEnd"];

/// One hook command of Aru's (current, or the old stops log).
fn is_ours(hook: &Value) -> bool {
    let s = hook.to_string();
    s.contains("--aru-hook") || s.contains("claude-stops.log")
}

/// Put Aru's hooks into Claude Code's settings (replacing older ones of
/// Aru's, leaving everyone else's alone). `approve`: seconds a permission
/// request may wait for the notch, or None to not ask the notch at all.
pub fn install_hooks(settings: &mut serde_json::Map<String, Value>, exe: &str, approve: Option<u64>) -> Result<(), String> {
    remove_hooks(settings);
    let hooks = settings.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let hooks = hooks.as_object_mut().ok_or("hooks is not an object")?;
    let mut add = |event: &str, hook: Value| -> Result<(), String> {
        let list = hooks.entry(event).or_insert_with(|| serde_json::json!([]));
        list.as_array_mut().ok_or(format!("{event} hooks is not a list"))?.push(serde_json::json!({ "hooks": [hook] }));
        Ok(())
    };
    for ev in EVENTS {
        add(ev, serde_json::json!({ "type": "command", "command": exe, "args": ["--aru-hook"], "async": true, "timeout": 10 }))?;
    }
    if let Some(hold) = approve {
        add("PermissionRequest", serde_json::json!({ "type": "command", "command": exe, "args": ["--aru-hook"], "timeout": hold + 20 }))?;
    }
    Ok(())
}

/// Take every hook of Aru's out of Claude Code's settings.
pub fn remove_hooks(settings: &mut serde_json::Map<String, Value>) {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    for list in hooks.values_mut() {
        let Some(list) = list.as_array_mut() else { continue };
        // A group can hold someone else's hooks next to Aru's: take out
        // only Aru's, and the group only once nothing else is left in it.
        for group in list.iter_mut() {
            if let Some(inner) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                inner.retain(|h| !is_ours(h));
            }
        }
        list.retain(|g| match g.get("hooks").and_then(Value::as_array) {
            Some(inner) => !inner.is_empty(),
            None => !is_ours(g),
        });
    }
    hooks.retain(|_, v| v.as_array().is_none_or(|l| !l.is_empty()));
}

/// True when the installed hooks are this version's (exe path and plan).
pub fn hooks_current(settings: &Value, exe: &str, approve: Option<u64>) -> bool {
    let mut want = settings.as_object().cloned().unwrap_or_default();
    if install_hooks(&mut want, exe, approve).is_err() {
        return false;
    }
    settings.get("hooks") == want.get("hooks")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(name: &str, extra: Value) -> Value {
        let mut v = json!({ "session_id": "s1", "cwd": "C:\\Users\\me\\code\\aru", "hook_event_name": name });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v
    }

    #[test]
    fn session_lifecycle() {
        let mut m = HashMap::new();
        assert!(apply(&mut m, &ev("SessionStart", json!({})), 1).is_none());
        assert_eq!(m["s1"].state, "ready");
        assert_eq!(m["s1"].project, "aru");
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "\n  fix the login bug\nmore" })), 2);
        assert_eq!(m["s1"].state, "working");
        assert_eq!(m["s1"].prompt.as_deref(), Some("fix the login bug"));
        assert_eq!(first_line("<wake reason=\"x\">\n  <message id=\"1\">can you add a test?</message>\n</wake>", 120), "can you add a test?");
        assert_eq!(first_line("is 2 < 3 and a<b>c?", 120), "is 2 < 3 and a c?");
        assert_eq!(first_line("<only/><tags/>", 120), "<only/><tags/>");
        let n = apply(&mut m, &ev("Notification", json!({ "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash" })), 3);
        assert_eq!(n.unwrap().0, "Claude needs you · aru");
        assert_eq!(m["s1"].state, "waiting");
        // A second reminder doesn't alert again.
        assert!(apply(&mut m, &ev("Notification", json!({ "notification_type": "permission_prompt" })), 4).is_none());
        apply(&mut m, &ev("PostToolUse", json!({})), 5);
        assert_eq!(m["s1"].state, "working");
        let n = apply(&mut m, &ev("Stop", json!({})), 6).unwrap();
        assert_eq!(n, ("Claude finished · aru".into(), "fix the login bug".into()));
        assert_eq!(m["s1"].state, "done");
        // Stop twice: no second alert.
        assert!(apply(&mut m, &ev("Stop", json!({})), 7).is_none());
        apply(&mut m, &ev("SessionEnd", json!({})), 8);
        assert!(m.is_empty());
    }

    #[test]
    fn failure_and_idle() {
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go" })), 1);
        assert!(apply(&mut m, &ev("Notification", json!({ "notification_type": "idle_prompt" })), 2).is_none());
        let n = apply(&mut m, &ev("StopFailure", json!({ "error": "rate_limit" })), 3).unwrap();
        assert!(n.1.contains("rate limit"));
        assert_eq!(m["s1"].state, "failed");
    }

    #[test]
    fn describes_tools() {
        assert_eq!(describe("Bash", &json!({ "command": "npm test\n--watch" })), "npm test");
        assert_eq!(describe("Edit", &json!({ "file_path": "/a/b.rs", "old_string": "x" })), "/a/b.rs");
        assert_eq!(describe("mcp__x__y", &json!({ "description": "Do it" })), "Do it");
        assert_eq!(describe("Odd", &json!({})), "");
        assert_eq!(project_of("/home/me/proj/"), "proj");
        assert_eq!(project_of(""), "Claude");
        assert_eq!(first_line(&"x".repeat(10), 5).chars().count(), 5);
    }

    #[test]
    fn review_shows_the_whole_request_or_nothing() {
        // A multi-line command is shown whole, not just its first line.
        assert_eq!(review("Bash", &json!({ "command": "cd x\nrm -rf build" })).as_deref(), Some("cd x\nrm -rf build"));
        // An edit shows the change, not only the file name.
        let e = review("Edit", &json!({ "file_path": "/a/b.rs", "old_string": "let x = 1;", "new_string": "let x = 2;" })).unwrap();
        assert_eq!(e, "/a/b.rs\n\n- let x = 1;\n+ let x = 2;");
        let w = review("Write", &json!({ "file_path": "/a/new.txt", "content": "hello" })).unwrap();
        assert!(w.ends_with("hello"));
        let m = review("MultiEdit", &json!({ "file_path": "/f", "edits": [{ "old_string": "a", "new_string": "b" }, { "old_string": "c", "new_string": "d" }] })).unwrap();
        assert!(m.contains("- a\n+ b") && m.contains("- c\n+ d"));
        // Unknown tools: their input as sent.
        assert!(review("mcp__x__y", &json!({ "q": 1 })).unwrap().contains("\"q\": 1"));
        // Too long, missing or empty: no inline Allow, the terminal asks.
        assert!(review("Bash", &json!({ "command": "x".repeat(REVIEW_MAX + 1) })).is_none());
        assert!(review("Bash", &json!({})).is_none());
        assert!(review("Edit", &json!({ "old_string": "a" })).is_none());
        assert!(review("Odd", &json!({})).is_some_and(|t| t == "{}"));
    }

    #[test]
    fn removing_hooks_keeps_other_hooks_in_a_shared_group() {
        let mut v = json!({ "hooks": { "Stop": [{ "hooks": [
            { "type": "command", "command": "C:/Aru/aru.exe", "args": ["--aru-hook"] },
            { "type": "command", "command": "mine.sh" }
        ] }] } });
        remove_hooks(v.as_object_mut().unwrap());
        assert_eq!(v["hooks"]["Stop"][0]["hooks"], json!([{ "type": "command", "command": "mine.sh" }]));
    }

    #[test]
    fn parses_http_post() {
        let raw = b"POST /claude HTTP/1.1\r\nHost: x\r\nX-Aru-Token: abc\r\nContent-Length: 2\r\n\r\n{}";
        let (path, h, body) = read_request(&mut &raw[..]).unwrap();
        assert_eq!(path, "/claude");
        assert_eq!(h["x-aru-token"], "abc");
        assert_eq!(body, b"{}");
    }

    #[test]
    fn hooks_install_and_remove() {
        let mut v = json!({
            "model": "x",
            "hooks": {
                "Stop": [
                    { "hooks": [{ "type": "command", "command": "bash -c 'echo 1 >> \"C:/a/claude-stops.log\"'" }] },
                    { "hooks": [{ "type": "command", "command": "mine.sh" }] }
                ]
            }
        });
        let o = v.as_object_mut().unwrap();
        install_hooks(o, "C:\\Aru\\aru.exe", None).unwrap();
        let stop = o["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2, "old Aru hook replaced, user's kept");
        assert!(stop[0].to_string().contains("mine.sh"));
        assert!(o["hooks"].get("PermissionRequest").is_none());
        assert!(hooks_current(&v, "C:\\Aru\\aru.exe", None));
        assert!(!hooks_current(&v, "C:\\Aru\\aru.exe", Some(45)));
        let o = v.as_object_mut().unwrap();
        install_hooks(o, "C:\\Aru\\aru.exe", Some(45)).unwrap();
        assert_eq!(o["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 65);
        assert_eq!(o["hooks"]["Stop"].as_array().unwrap().len(), 2, "installing twice doesn't duplicate");
        remove_hooks(o);
        assert_eq!(o["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert!(o["hooks"].get("SessionStart").is_none());
        assert_eq!(o["model"], "x");
    }

    fn pair() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (srv, _) = l.accept().unwrap();
        (srv, c)
    }

    #[test]
    fn hook_reads_answer_and_acks() {
        let (mut srv, cli) = pair();
        let t = std::thread::spawn(move || {
            let body = read_response(&mut &cli).unwrap();
            (&cli).write_all(ACK).unwrap();
            body
        });
        respond(&mut srv, "200 OK", &decision_json(true));
        assert!(acked(&mut srv), "server must see the hook's ack");
        assert!(t.join().unwrap().contains("\"allow\""));
    }

    #[test]
    fn judge_denial_carries_only_the_rule_reason() {
        let input = serde_json::json!({"file_path": "/private/example/.env"});
        let d = judge::evaluate("Read", &input, "/private/example", None);
        assert_eq!(d.verdict, judge::Verdict::Block);
        let (mut srv, cli) = pair();
        let t = std::thread::spawn(move || {
            let body = read_response(&mut &cli).unwrap();
            (&cli).write_all(ACK).unwrap();
            body
        });
        assert!(!gone_now(&srv));
        respond(&mut srv, "200 OK", &decision_message(false, d.reason));
        assert!(acked(&mut srv));
        let body = t.join().unwrap();
        assert!(!body.contains("/private/example"));
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert_eq!(v["hookSpecificOutput"]["decision"]["message"], d.reason);
    }

    #[test]
    fn no_ack_means_not_delivered() {
        // The hook was killed (Claude Code gave up): nothing comes back.
        let (mut srv, cli) = pair();
        drop(cli);
        respond(&mut srv, "200 OK", &decision_json(true));
        assert!(!acked(&mut srv));
    }

    #[test]
    fn notices_when_hook_hangs_up() {
        let (srv, cli) = pair();
        srv.set_nonblocking(true).unwrap();
        assert!(!gone(&srv), "live hook is still waiting");
        drop(cli);
        std::thread::sleep(Duration::from_millis(100));
        assert!(gone(&srv));
    }

    #[test]
    fn decision_shape() {
        let v: Value = serde_json::from_str(&decision_json(true)).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let v: Value = serde_json::from_str(&decision_json(false)).unwrap();
        assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "deny");
    }
}
