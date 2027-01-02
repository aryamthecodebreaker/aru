//! Live coding agents in the notch.
//!
//! - Claude Code reports each session through its hooks: `aru --aru-hook` hands
//!   the hook's JSON to Aru on `127.0.0.1:PORT`. If Aru isn't running it ends
//!   quietly, so Claude Code never notices. Installed only when the user
//!   clicks "Connect Claude Code".
//! - With "Approve from the notch" on, a `PermissionRequest` hook waits for an
//!   Allow or Deny click in the notch. No click in time = an empty answer, and
//!   Claude Code asks in the terminal as usual.
//!   Allow only counts as sent once the hook writes back "ack" after
//!   printing the answer; if Claude Code hangs up first, the notch says to
//!   answer it where Claude is asking. In the Claude desktop app and other
//!   SDK hosts the hook runs alongside the host's own prompt and whichever
//!   answers first applies (code.claude.com/docs/en/hooks, PermissionRequest),
//!   so the notch offers Allow there too.
//! - "Always allow" hands Claude Code's own suggested rule back with the
//!   answer (`always`), after showing what the rule covers.
//! - Claude's own questions (`AskUserQuestion`) and plans (`ExitPlanMode`)
//!   come through the same hook. They are answered by handing back the tool's
//!   input with the answers filled in; a plain "allow" is ignored for them.
//! - Codex sessions are read from `~/.codex/sessions` (no hooks needed). With
//!   "Approve Codex from the notch" on, Codex's own hooks bring its permission
//!   requests here too. Codex shows its prompt only after the hook is done.
//! - Copilot CLI (`copilot`), OpenCode and Kilo (`opencode`) are read from their
//!   own files. With "Approve from the notch" on for them, a hook of Copilot's and
//!   a small plugin in the other two bring their permission requests here too.
//! - Antigravity is read from its own databases (`agent_apps`), and answered
//!   through a hook that runs before each tool it uses (`antigravity_ask`).
//! - T3 Code and ZCode are read from their own databases (`agent_apps`). The
//!   notch shows them but can't answer their requests.
//!
//! Everything stays in memory on this PC. A hook and Aru each prove that they
//! know a secret in Aru's data folder before anything is said (`agent_line`).

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::agent_line;
use crate::always::{self, Always};
use crate::notch::alert;
use crate::judge::{self, Mode, Policy};
use crate::terminal::{self, Host};
use crate::AppState;

/// Fixed so the hook URL in Claude Code's settings never needs rewriting.
pub const PORT: u16 = 47_615;
/// Default seconds a permission request waits for a click in the notch.
pub const DEFAULT_HOLD: u64 = 45;
/// Questions and plans take longer to read than a command. Claude Code shows
/// its own prompt at the same time, so a longer wait holds nobody up.
pub const READING_HOLD: u64 = 180;
/// The timeout in Codex's hooks. Always the same: Codex asks the user to
/// trust a hook again whenever anything about it changes.
const CODEX_TIMEOUT: u64 = 320;
/// Seconds within which requests of one agent were made side by side.
const TOGETHER: i64 = 2;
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
    /// "tool" (Allow or Deny), "question" (Claude asks you something) or
    /// "plan" (Claude shows its plan before starting).
    pub kind: Kind,
    /// Claude's questions, for "question".
    pub questions: Vec<Question>,
    /// What "Always allow" would cover. None when it isn't offered.
    pub always: Option<Always>,
    /// Which of the session's agents asks; empty for the main one.
    #[serde(skip)]
    pub agent: String,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Tool,
    Question,
    Plan,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Question {
    pub question: String,
    #[serde(default)]
    pub header: String,
    #[serde(default, rename(deserialize = "multiSelect"))]
    pub multi: bool,
    pub options: Vec<Choice>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
pub struct Choice {
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// A sketch of what this choice looks like, when Claude made one.
    #[serde(default)]
    pub preview: Option<String>,
}

impl Ask {
    /// The board's note while this is what the agent waits for.
    fn note(&self) -> String {
        match self.kind {
            Kind::Tool => format!("Allow {}?", self.tool),
            Kind::Question => self.detail.clone(),
            Kind::Plan => "Read its plan".into(),
        }
    }

    /// A tool ran with exactly this input, so this request was answered.
    fn settled_by(&self, ev: &Value) -> bool {
        ev.get("tool_name").and_then(Value::as_str) == Some(&self.tool)
            && ev.get("agent_id").and_then(Value::as_str).unwrap_or("") == self.agent
            && card(&self.tool, ev.get("tool_input").unwrap_or(&Value::Null)).is_some_and(|(_, full, questions)| full == self.full && questions == self.questions)
    }
}

/// Where Claude Code writes a session down, and when its turn began. The one
/// place that tells of a turn stopped with Esc: no hook runs for that.
#[derive(Debug, Clone, PartialEq)]
pub struct Transcript {
    path: PathBuf,
    turn: i64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Agent {
    pub id: String,
    /// "claude", "codex", "copilot", "opencode", "kilo", "antigravity",
    /// "t3code" or "zcode".
    pub tool: String,
    pub project: String,
    pub cwd: String,
    /// What the session is called, when it has a name of its own.
    pub title: Option<String>,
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
    /// More requests from the same session, oldest first: agents it started
    /// can each ask at once. The notch shows one at a time.
    #[serde(skip)]
    pub queued: Vec<Ask>,
    /// What "Show ..." brings forward: "terminal", "app" or "window". None
    /// when Aru doesn't know where the agent runs.
    pub place: Option<&'static str>,
    /// The app it runs in when that is another agent app: "t3code".
    pub inside: Option<&'static str>,
    /// The same session as the other app knows it: on a T3 Code row the id
    /// Claude Code or Codex gave it, and on theirs the id of T3 Code's row.
    #[serde(skip)]
    pub twin: Option<String>,
    #[serde(skip)]
    pub host: Option<Host>,
    #[serde(skip)]
    pub transcript: Option<Transcript>,
    /// It's done and its process has gone.
    #[serde(skip)]
    pub over: bool,
}

impl Agent {
    /// What to call it, in alerts and in the list alike: its own name, else
    /// the folder it works in.
    fn label(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.project)
    }

    fn set(&mut self, state: &str, note: Option<String>, at: i64) {
        if self.state != state {
            self.state = state.into();
            self.since = at;
        }
        self.note = note;
    }

    /// Show a request, or line it up behind the others. One agent can ask
    /// several things at once: every agent runs tools side by side, and waits
    /// for an answer to each.
    ///
    /// Claude Code leaves the hook running when a request is allowed in the
    /// terminal, so one that has been there for a while may be over. The new
    /// one goes in front of it; news of the tool it was for takes it away.
    fn add_ask(&mut self, ask: Ask, at: i64) {
        self.queued.retain(|k| k.can_answer || k.agent != ask.agent);
        self.ask.take_if(|k| !k.can_answer && k.agent == ask.agent);
        if self.tool == "claude" && self.ask.as_ref().is_some_and(|k| k.agent == ask.agent && ask.at - k.at > TOGETHER) {
            self.queued.extend(self.ask.take());
            self.queued.insert(0, ask);
        } else {
            self.queued.push(ask);
        }
        self.next_ask(at);
    }

    /// Bring the next request forward once the shown one is over. One that
    /// can still be answered here goes before one that can't.
    fn next_ask(&mut self, at: i64) {
        if self.ask.as_ref().is_some_and(|k| k.can_answer) {
            return;
        }
        let next = match self.queued.iter().position(|k| k.can_answer) {
            Some(i) => i,
            None if self.ask.is_none() && !self.queued.is_empty() => 0,
            None => return,
        };
        let next = self.queued.remove(next);
        self.set("waiting", Some(next.note()), at);
        self.since = next.at;
        self.queued.extend(self.ask.replace(next));
    }

    /// Forget the requests that are over. True when none is left.
    fn drop_asks(&mut self, over: impl Fn(&Ask) -> bool, at: i64) -> bool {
        self.queued.retain(|k| !over(k));
        if self.ask.as_ref().is_some_and(&over) {
            self.ask = None;
        }
        self.next_ask(at);
        self.ask.is_none()
    }
}

/// A permission request the notch can still answer.
struct Waiting {
    who: Who,
    tx: mpsc::Sender<Reply>,
    kind: Kind,
    /// The tool's input as it came, to hand back with the answers in it.
    input: Value,
    /// The rule to hand back for "Always allow", as Claude Code sent it.
    /// Only there when the user was shown what it covers.
    rule: Option<Value>,
}

#[derive(Default)]
struct Hub {
    /// Claude Code sessions as its hooks report them; `claude_files` is what
    /// the files of the running ones say.
    claude: Mutex<HashMap<String, Agent>>,
    claude_files: Mutex<Vec<Agent>>,
    /// Codex sessions as its hooks report them; `codex` is what its logs say.
    codex_hooked: Mutex<HashMap<String, Agent>>,
    codex: Mutex<Vec<Agent>>,
    /// The same for Copilot, Antigravity, OpenCode and Kilo; `apps` is what
    /// their files say.
    copilot_hooked: Mutex<HashMap<String, Agent>>,
    antigravity_hooked: Mutex<HashMap<String, Agent>>,
    opencode_hooked: Mutex<HashMap<String, Agent>>,
    kilo_hooked: Mutex<HashMap<String, Agent>>,
    /// Copilot, OpenCode, Kilo, Antigravity, T3 Code and ZCode.
    apps: Mutex<Vec<Agent>>,
    waiting: Mutex<HashMap<u64, Waiting>>,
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
    // The Claude app gives a chat without a folder one with a made-up name.
    if cwd.replace('\\', "/").contains("/scratch-workspaces/") {
        return "Chat".into();
    }
    cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|s| !s.is_empty()).unwrap_or("Claude").to_string()
}

/// Whether a prompt is the user's own words, not what Claude Code puts in
/// their place: slash commands, news from what runs in the background, and
/// what a project's threads tell each other.
pub(crate) fn typed(prompt: &str) -> bool {
    const NOT: [&str; 9] = ["<task-notification", "<command-", "<local-command", "<bash-input", "<bash-stdout", "<bash-stderr", "<relay", "<coordinator-relay", "[Request interrupted"];
    !NOT.iter().any(|t| prompt.trim_start().starts_with(t))
}

/// First non-empty line, at most `max` characters.
pub fn first_line(text: &str, max: usize) -> String {
    // Prompts sent by tools often arrive wrapped in markup
    // (`<wake ...><message ...>do the thing</message>`): show the words.
    // T3 Code starts one that came through its command with a note of its own,
    // which Claude Code's list of last prompts keeps on the same line.
    let text = text.strip_prefix("[T3 Code: ").and_then(|t| t.split_once(']')).map_or(text, |(_, rest)| rest);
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
        // Codex's file edits: the patch names its files.
        "apply_patch" => s("command").and_then(|p| p.lines().find(|l| l.starts_with("*** ") && l.contains(" File: "))).map(|l| &l[4..]),
        "Edit" | "Write" | "MultiEdit" | "Read" | "NotebookEdit" => s("file_path").or(s("notebook_path")),
        "WebFetch" => s("url"),
        "WebSearch" => s("query"),
        "AskUserQuestion" => input.pointer("/questions/0/question").and_then(Value::as_str),
        "ExitPlanMode" => s("plan").and_then(|p| p.lines().map(|l| l.trim_start_matches('#').trim()).find(|l| !l.is_empty())),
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
    first_line(&honest(&text), 160)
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
        "Bash" | "PowerShell" | "apply_patch" => format!("{}{}", s("command")?, besides(input)),
        "Read" => {
            let n = |k: &str| input.get(k).and_then(Value::as_u64);
            let part = match (n("offset"), n("limit")) {
                (None, None) => String::new(),
                (from, None) => format!("\n\nFrom line {}", from.unwrap_or(1)),
                (from, Some(count)) => format!("\n\n{count} lines from line {}", from.unwrap_or(1)),
            };
            format!("{}{part}", s("file_path")?)
        }
        "Write" => format!("{}\n\n{}", s("file_path")?, s("content").unwrap_or("")),
        // Copilot sends its edits as a patch.
        "Edit" if s("diff").is_some() => format!("{}\n\n{}", s("file_path")?, hunks(s("diff")?)?),
        "Edit" => format!("{}\n\n{}{}", s("file_path")?, everywhere(input), diff(s("old_string").unwrap_or(""), s("new_string").unwrap_or(""))),
        "MultiEdit" => {
            let edits = input.get("edits")?.as_array()?;
            let parts: Option<Vec<String>> = edits
                .iter()
                .map(|e| Some(format!("{}{}", everywhere(e), diff(e.get("old_string")?.as_str()?, e.get("new_string")?.as_str()?))))
                .collect();
            format!("{}\n\n{}", s("file_path")?, parts?.join("\n\n"))
        }
        "WebFetch" => s("url")?.to_string(),
        "WebSearch" => s("query")?.to_string(),
        // Any other tool: its input exactly as Claude Code sent it.
        _ => serde_json::to_string_pretty(input).ok()?,
    };
    let text = honest(&text);
    (!text.trim().is_empty() && text.chars().count() <= REVIEW_MAX).then_some(text)
}

/// What a command's request says besides the command and what it's for, such
/// as Claude Code asking to run it outside its sandbox.
fn besides(input: &Value) -> String {
    let mut out = String::new();
    for (k, v) in input.as_object().into_iter().flatten() {
        match k.as_str() {
            "command" | "description" | "timeout" | "run_in_background" => {}
            _ if v.is_null() || *v == Value::Bool(false) => {}
            UNBOXED => out.push_str("\n\nRuns outside the sandbox"),
            // Codex says the same this way.
            "sandbox_permissions" if v == "require_escalated" => out.push_str("\n\nRuns outside the sandbox"),
            _ => out.push_str(&format!("\n\n{k}: {}", v.as_str().map_or_else(|| v.to_string(), str::to_string))),
        }
    }
    out
}

/// Claude Code's name for running a command without its sandbox.
const UNBOXED: &str = "dangerouslyDisableSandbox";

/// Text as it is, with the characters that hide or reorder what's written
/// spelled out: a command must not read as another one.
fn honest(text: &str) -> String {
    let odd = |c: char| (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{200b}' | '\u{2060}'..='\u{2064}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
    let text = text.replace("\r\n", "\n");
    if !text.contains(odd) {
        return text;
    }
    text.chars().fold(String::new(), |mut out, c| {
        if odd(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
        out
    })
}

/// The longest plan the notch shows. Plans are text to scroll through, so
/// this is far above `REVIEW_MAX`.
pub const PLAN_MAX: usize = 20_000;

/// What the notch needs to show one request in full. None when it can't.
fn card(tool: &str, input: &Value) -> Option<(Kind, String, Vec<Question>)> {
    match tool {
        "AskUserQuestion" => {
            let questions: Vec<Question> = serde_json::from_value(input.get("questions")?.clone()).ok()?;
            // The question's text is the key of its answer: two alike can't
            // both be answered.
            let unique = questions.iter().enumerate().all(|(i, q)| !q.question.is_empty() && questions[..i].iter().all(|p| p.question != q.question));
            (!questions.is_empty() && unique).then(|| (Kind::Question, String::new(), questions))
        }
        "ExitPlanMode" => {
            let plan = input.get("plan")?.as_str()?.trim();
            (!plan.is_empty() && plan.chars().count() <= PLAN_MAX).then(|| (Kind::Plan, plan.to_string(), Vec::new()))
        }
        _ => review(tool, input).map(|full| (Kind::Tool, full, Vec::new())),
    }
}

/// Says so when an edit changes every match in the file, not just one.
fn everywhere(edit: &Value) -> &'static str {
    if edit.get("replace_all").and_then(Value::as_bool) == Some(true) {
        "Everywhere in the file:\n"
    } else {
        ""
    }
}

/// The changes in a patch, without its header lines.
fn hunks(patch: &str) -> Option<&str> {
    let from = if patch.starts_with("@@") { 0 } else { patch.find("\n@@")? + 1 };
    Some(patch[from..].trim_end_matches('\n'))
}

/// An edit as "- old" / "+ new" lines.
fn diff(old: &str, new: &str) -> String {
    let side = |sign: char, t: &str| t.lines().map(|l| format!("{sign} {l}")).collect::<Vec<_>>().join("\n");
    [side('-', old), side('+', new)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Apply one Claude Code hook event to the session list. Returns the alert
/// to show, if any: (title, body).
fn apply(map: &mut HashMap<String, Agent>, ev: &Value, at: i64) -> Option<(String, String)> {
    apply_for(map, "claude", ev, at)
}

fn apply_for(map: &mut HashMap<String, Agent>, tool: &str, ev: &Value, at: i64) -> Option<(String, String)> {
    let id = ev.get("session_id").and_then(Value::as_str)?.to_string();
    let name = ev.get("hook_event_name").and_then(Value::as_str).unwrap_or("");
    let cwd = ev.get("cwd").and_then(Value::as_str).unwrap_or("").to_string();
    if name == "SessionEnd" {
        end(map, &id);
        return None;
    }
    let a = map.entry(id.clone()).or_insert_with(|| Agent {
        id,
        tool: tool.into(),
        project: project_of(&cwd),
        cwd: cwd.clone(),
        state: "ready".into(),
        started: at,
        since: at,
        updated: at,
        ..Agent::default()
    });
    if !cwd.is_empty() && cwd != a.cwd {
        a.project = project_of(&cwd);
        a.cwd = cwd;
    }
    a.updated = at;
    a.over = false;
    if let Some(path) = ev.get("transcript_path").and_then(Value::as_str).filter(|p| !p.is_empty()) {
        let turn = a.transcript.as_ref().filter(|_| name != "UserPromptSubmit").map_or(at, |t| t.turn);
        a.transcript = Some(Transcript { path: path.into(), turn });
    }
    // A turn starting or ending settles what the main agent asked. Agents it
    // left running in the background can still be asking.
    let main_over = |k: &Ask| k.agent.is_empty() || !k.can_answer;
    match name {
        "SessionStart" => {
            if a.state != "working" {
                a.set("ready", None, at);
            }
        }
        "UserPromptSubmit" => {
            // News from elsewhere also starts a turn. It isn't something the
            // user asked for.
            let prompt = ev.get("prompt").and_then(Value::as_str).unwrap_or("");
            if typed(prompt) {
                a.prompt = Some(first_line(prompt, 120)).filter(|p| !p.is_empty());
            }
            if a.drop_asks(main_over, at) {
                a.set("working", None, at);
            }
        }
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" | "SubagentStart" | "SubagentStop" => {
            // Tool activity means what was asked outside the notch is
            // answered. A request the notch still holds stays: this can be
            // late news of the tool before it, or another of its agents.
            if a.drop_asks(|k| !k.can_answer || k.settled_by(ev), at) {
                a.set("working", None, at);
            }
        }
        "Notification" => {
            let kind = ev.get("notification_type").and_then(Value::as_str).unwrap_or("");
            let msg = ev.get("message").and_then(Value::as_str).map(|m| first_line(m, 120));
            match kind {
                "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => {
                    // Its request is already here, with more to say.
                    if a.ask.as_ref().is_some_and(|k| k.can_answer) {
                        return None;
                    }
                    let fresh = a.state != "waiting";
                    a.set("waiting", msg.clone(), at);
                    if fresh {
                        return Some((format!("{} needs you · {}", crate::agent_apps::name(tool), a.label()), msg.unwrap_or_else(|| "Waiting for your answer".into())));
                    }
                }
                // Waiting for the next prompt. Mostly it's "done" already;
                // still "working" means the end of the turn was missed.
                "idle_prompt" if a.state == "working" => a.set("ready", None, at),
                _ => {}
            }
        }
        "Stop" => {
            if !a.drop_asks(main_over, at) {
                return None;
            }
            let was_working = a.state == "working" || a.state == "waiting";
            a.set("done", None, at);
            if was_working {
                return Some((format!("Claude finished · {}", a.label()), a.prompt.clone().unwrap_or_else(|| "Your Claude Code turn is done".into())));
            }
        }
        "StopFailure" => {
            let quiet = a.drop_asks(main_over, at);
            let err = ev.get("error").and_then(Value::as_str).unwrap_or("error").replace('_', " ");
            if quiet {
                a.set("failed", Some(err.clone()), at);
            }
            return Some((format!("Claude stopped · {}", a.label()), format!("It hit an error: {err}")));
        }
        _ => {}
    }
    None
}

/// Take a session that ended off the list. One that did its work in an app
/// closes by itself right after: it stays as done for a while, so the list
/// still shows what the alert was about. A closed terminal is the user's doing.
fn end(map: &mut HashMap<String, Agent>, id: &str) {
    if let Some(a) = map.get_mut(id).filter(|a| a.state == "done" && a.place == Some("app")) {
        a.host = None;
        a.place = None;
        a.over = true;
    } else {
        map.remove(id);
    }
}

/// Aru's hooks are out of Claude Code's settings: from now on only the
/// sessions' own files tell how they're doing. One with a request still open
/// stays until that is over.
pub fn forget_hooked(app: &AppHandle) {
    drop_unasked(&mut lock(&hub().claude));
    changed(app);
}

fn drop_unasked(map: &mut HashMap<String, Agent>) {
    map.retain(|_, a| a.ask.is_some());
}

/// Whether a session still belongs on the list.
fn kept(a: &Agent, at: i64) -> bool {
    if a.over {
        return crate::agent_apps::shows("done", a.since, at);
    }
    at - a.updated < FORGET_AFTER
}

/// Whether the last thing in a Claude Code transcript is the user stopping
/// the turn that began at `turn`.
pub(crate) fn interrupted(tail: &str, turn: i64) -> bool {
    for line in tail.lines().rev() {
        if !line.contains("\"type\":\"user\"") && !line.contains("\"type\":\"assistant\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let kind = v.get("type").and_then(Value::as_str);
        if !matches!(kind, Some("user" | "assistant")) || v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let said = v.pointer("/message/content/0/text").or_else(|| v.pointer("/message/content")).and_then(Value::as_str);
        return kind == Some("user")
            && said.is_some_and(|t| t.starts_with("[Request interrupted by user"))
            && v.get("timestamp").and_then(crate::usage::epoch_of).is_some_and(|t| t >= turn);
    }
    false
}

/// Catch what Claude Code's hooks don't tell: a turn stopped with Esc, and a
/// session whose process is gone without a goodbye (killed, or a crash).
/// `read` is when each transcript was last looked at. True when a row changed.
fn catch_up(map: &Mutex<HashMap<String, Agent>>, read: &mut HashMap<String, SystemTime>, at: i64) -> bool {
    let hosts: Vec<(String, Host)> = lock(map).values().filter_map(|a| Some((a.id.clone(), a.host?))).collect();
    let dead = terminal::ended(hosts);
    let busy: Vec<(String, Transcript)> =
        lock(map).values().filter(|a| matches!(a.state.as_str(), "working" | "waiting")).filter_map(|a| Some((a.id.clone(), a.transcript.clone()?))).collect();
    read.retain(|id, _| busy.iter().any(|(b, _)| b == id));
    let stopped: Vec<(String, Transcript)> = busy
        .into_iter()
        .filter(|(id, t)| {
            let Ok(saved) = fs::metadata(&t.path).and_then(|m| m.modified()) else { return false };
            read.insert(id.clone(), saved) != Some(saved) && interrupted(&crate::usage::tail(&t.path, 256 * 1024), t.turn)
        })
        .collect();
    if dead.is_empty() && stopped.is_empty() {
        return false;
    }
    let mut m = lock(map);
    for (id, host) in dead {
        // Unless it was picked up again somewhere else meanwhile.
        if m.get(&id).is_some_and(|a| a.host == Some(host)) {
            end(&mut m, &id);
        }
    }
    for (id, t) in stopped {
        if let Some(a) = m.get_mut(&id).filter(|a| a.transcript.as_ref() == Some(&t)) {
            if a.drop_asks(|k| !k.can_answer, at) {
                a.set("ready", None, at);
            } else {
                // Its hook is still hanging up: look again next time.
                read.remove(&id);
            }
        }
    }
    true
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
        m.retain(|_, a| kept(a, at));
        m.values().cloned().collect()
    };
    let unheard: Vec<Agent> = lock(&h.claude_files).iter().filter(|f| !out.iter().any(|a| a.id == f.id)).cloned().collect();
    out.extend(unheard);
    out.sort_by_key(|a| std::cmp::Reverse(a.updated));
    let logs = lock(&h.codex).clone();
    let hooked = |who: Who| {
        let mut m = lock(who.map());
        m.retain(|_, a| at - a.updated < FORGET_AFTER);
        m.clone()
    };
    out.extend(merge_hooked(logs, hooked(Who::Codex), at));
    let mut apps = lock(&h.apps).clone();
    for who in [Who::Copilot, Who::Antigravity, Who::OpenCode, Who::Kilo] {
        let (own, rest) = apps.into_iter().partition(|a| a.tool == who.id());
        apps = rest;
        out.extend(merge_hooked(own, hooked(who), at));
    }
    link_t3(&mut out, &apps);
    out.extend(without_hooked(apps, &out));
    out
}

/// An agent's own files say when a turn ends; its hooks say what was asked,
/// what needs an answer and where it runs. One row per session, from both.
fn merge_hooked(logs: Vec<Agent>, mut hooked: HashMap<String, Agent>, at: i64) -> Vec<Agent> {
    let mut out: Vec<Agent> = logs
        .into_iter()
        .map(|mut a| {
            let Some(h) = hooked.remove(&a.id) else { return a };
            a.prompt = h.prompt.or(a.prompt);
            if h.host.is_some() {
                a.place = h.place;
                a.host = h.host;
            }
            // A turn that ended after the request answered it there.
            let asked = h.ask.as_ref().map(|k| k.at).or((h.state == "waiting").then_some(h.since));
            if asked.is_some_and(|t| a.state == "working" || a.since < t) {
                a.state = h.state;
                a.note = h.note;
                a.since = h.since;
                a.ask = h.ask;
            }
            a
        })
        .collect();
    // A session whose log isn't there yet, or isn't among the newest.
    out.extend(hooked.into_values().filter(|h| h.ask.is_some() || at - h.updated < 120));
    out.sort_by_key(|a| std::cmp::Reverse(a.updated));
    out
}

/// Claude Code and Codex sessions that T3 Code runs are shown there.
fn link_t3(rows: &mut [Agent], apps: &[Agent]) {
    for t in apps.iter().filter(|a| a.tool == crate::agent_apps::T3CODE) {
        if let Some(r) = rows.iter_mut().find(|r| Some(&r.id) == t.twin.as_ref()) {
            r.place = Some("window");
            r.inside = Some(crate::agent_apps::T3CODE);
            r.twin = Some(t.id.clone());
        }
    }
}

/// T3 Code can drive Claude Code, whose hooks may report the same session.
/// Keep the hook's copy (it can be answered from the notch) and drop T3
/// Code's when a Claude session in the same folder was seen in that time.
/// One in a terminal is another session. Codex's own logs tell of every Codex
/// session, so T3 Code's rows of those are only there for `link_t3`.
fn without_hooked(apps: Vec<Agent>, have: &[Agent]) -> Vec<Agent> {
    apps.into_iter()
        .filter(|a| !a.id.starts_with("t3:codex:") && !have.iter().any(|h| a.tool == crate::agent_apps::T3CODE && Some(&h.id) == a.twin.as_ref()))
        .filter(|a| !(a.twin.is_none() && a.id.starts_with("t3:claude") && have.iter().any(|c| c.tool == "claude" && c.place != Some("terminal") && !c.cwd.is_empty() && c.cwd.eq_ignore_ascii_case(&a.cwd))))
        .collect()
}

/// Alerts for the agents read from their own files: what each one that just
/// finished, stopped or started waiting has to say, as (kind, title, body).
/// `hooked` holds Copilot's and Antigravity's requests: one that was on the
/// notch until a moment ago isn't news when they go on to ask themselves.
fn news(before: &[Agent], after: &[Agent], hooked: &HashMap<String, Agent>, at: i64) -> Vec<(&'static str, String, String)> {
    after
        .iter()
        // Not what happened before Aru started, or while it slept.
        .filter(|a| at - a.since < NEWS && !before.iter().any(|b| b.id == a.id && b.state == a.state && b.since == a.since))
        .filter_map(|a| {
            let who = crate::agent_apps::name(&a.tool);
            match a.state.as_str() {
                "waiting" if hooked.get(&a.id).is_none_or(|h| at - h.updated >= NEWS) => {
                    Some(("agent-ask", format!("{who} needs you · {}", a.label()), a.note.clone().unwrap_or_else(|| "Waiting for your answer".into())))
                }
                // With a note, the user stopped it.
                "done" if a.note.is_none() => Some(("agent", format!("{who} finished · {}", a.label()), a.prompt.clone().unwrap_or_else(|| format!("Your {who} task is done")))),
                "failed" => Some(("agent", format!("{who} stopped · {}", a.label()), a.note.clone().unwrap_or_else(|| "It hit an error".into()))),
                _ => None,
            }
        })
        .collect()
}

/// Seconds a hook may take to tell what a session's file says already.
const LATE: i64 = 8;

/// Put what the sessions' files say next to what the hooks said: names, and
/// sessions the hooks never mentioned. One that is done and whose file went
/// away stays for a while, as in `end`.
fn settle_files(before: &[Agent], mut files: Vec<Agent>, hooked: &mut HashMap<String, Agent>, at: i64) -> Vec<Agent> {
    for f in &files {
        if let Some(a) = hooked.get_mut(&f.id) {
            a.title = f.title.clone().or(a.title.take());
            a.prompt = a.prompt.take().or_else(|| f.prompt.clone());
            if a.host.is_none() {
                a.host = f.host;
                a.place = f.place;
            }
            // The end of the turn never got here.
            if a.state == "working" && f.state == "done" && f.since >= a.since && at - f.since >= LATE {
                a.set("done", None, f.since);
            }
        }
    }
    let mut left: HashMap<String, Agent> = before.iter().filter(|b| !files.iter().any(|f| f.id == b.id)).map(|b| (b.id.clone(), b.clone())).collect();
    for b in before.iter().filter(|b| !b.over) {
        end(&mut left, &b.id);
    }
    files.extend(left.into_values().filter(|a| kept(a, at)));
    files.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.id.cmp(&b.id)));
    files
}

/// Seconds in which a change is still worth an alert.
const NEWS: i64 = 15;

pub fn changed(app: &AppHandle) {
    let _ = app.emit("agents:changed", visible(app));
}

/// An answer on its way to the waiting hook (the JSON to print), plus where
/// to say whether the agent really got it.
type Reply = (String, mpsc::Sender<bool>);

/// Which agent a hook speaks for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Who {
    Claude,
    Codex,
    Copilot,
    Antigravity,
    OpenCode,
    Kilo,
}

impl Who {
    const ALL: [Who; 6] = [Who::Claude, Who::Codex, Who::Copilot, Who::Antigravity, Who::OpenCode, Who::Kilo];

    /// `Agent::tool`, and the path its hook posts to.
    fn id(self) -> &'static str {
        match self {
            Who::Claude => "claude",
            Who::Codex => "codex",
            Who::Copilot => crate::copilot::ID,
            Who::Antigravity => crate::agent_apps::ANTIGRAVITY,
            Who::OpenCode => crate::opencode::ID,
            Who::Kilo => crate::opencode::KILO,
        }
    }
    /// Speaks through Aru's plugin, which runs inside the agent itself.
    fn plugged(self) -> bool {
        matches!(self, Who::OpenCode | Who::Kilo)
    }
    fn name(self) -> &'static str {
        crate::agent_apps::name(self.id())
    }
    /// Whether it shows its own prompt while the notch holds the request, so
    /// a hook that hangs up means the request was answered there. The others
    /// ask only once the hook is done.
    fn asks_too(self) -> bool {
        self == Who::Claude || self.plugged()
    }
    /// Allow or Deny, in the words its hook reads.
    fn decision(self, allow: bool) -> String {
        match self {
            Who::Claude | Who::Codex => decision_json(allow),
            Who::Copilot => crate::copilot::answer(allow),
            Who::Antigravity => crate::antigravity_ask::answer(allow),
            Who::OpenCode | Who::Kilo => crate::opencode::answer(allow),
        }
    }
    fn map(self) -> &'static Mutex<HashMap<String, Agent>> {
        match self {
            Who::Claude => &hub().claude,
            Who::Codex => &hub().codex_hooked,
            Who::Copilot => &hub().copilot_hooked,
            Who::Antigravity => &hub().antigravity_hooked,
            Who::OpenCode => &hub().opencode_hooked,
            Who::Kilo => &hub().kilo_hooked,
        }
    }
    // What the notch says when an answer can't reach the agent.
    fn not_delivered(self) -> String {
        format!("{0} didn't get this answer. Answer it where {0} is asking.", self.name())
    }
    fn gone(self) -> String {
        format!("{0} stopped waiting for Aru. Answer it where {0} is asking.", self.name())
    }
    fn timed_out(self) -> String {
        format!("No answer in time. Answer it where {} is asking.", self.name())
    }
}

/// Change the card of one request, whichever agent it came from.
fn with_ask(id: u64, f: impl Fn(Who, &mut Ask)) {
    for who in Who::ALL {
        for a in lock(who.map()).values_mut() {
            if let Some(ask) = a.ask.iter_mut().chain(&mut a.queued).find(|k| k.id == id) {
                f(who, ask);
                a.next_ask(now());
            }
        }
    }
}

/// Hand an answer to the waiting hook. True only once the hook has confirmed
/// it received it; never claims a send that didn't happen.
fn deliver(app: &AppHandle, id: u64, w: Option<Waiting>, answer: String) -> bool {
    let (done_tx, done_rx) = mpsc::channel();
    let handed = w.is_some_and(|w| w.tx.send((answer, done_tx)).is_ok());
    // The waiting thread writes the answer and waits up to ACK_WAIT for the
    // hook to confirm; a little longer here covers the hand-over.
    let delivered = handed && done_rx.recv_timeout(ACK_WAIT + Duration::from_secs(2)).unwrap_or(false);
    if !delivered {
        with_ask(id, |who, ask| {
            ask.can_answer = false;
            ask.why = Some(who.not_delivered());
        });
        changed(app);
    }
    delivered
}

/// Take a request off the waiting list, but only for the kind of answer it
/// needs: "allow" alone does nothing for a question or a plan.
fn take(id: u64, kinds: &[Kind]) -> Option<Waiting> {
    let mut w = lock(&hub().waiting);
    w.get(&id).is_some_and(|x| kinds.contains(&x.kind)).then(|| w.remove(&id)).flatten()
}

/// The user clicked Allow or Deny.
pub fn decide(app: &AppHandle, id: u64, allow: bool) -> bool {
    let w = take(id, &[Kind::Tool]);
    let answer = w.as_ref().map(|w| w.who.decision(allow)).unwrap_or_default();
    deliver(app, id, w, answer)
}

/// The user read what "Always allow" covers and clicked it: allow this
/// request and have Claude Code keep the rule.
pub fn decide_always(app: &AppHandle, id: u64) -> Result<bool, String> {
    let rule = match lock(&hub().waiting).get(&id) {
        Some(w) => Some(w.rule.clone().ok_or("This request can only be allowed once.")?),
        None => None,
    };
    let body = rule.map(always_json).unwrap_or_default();
    Ok(deliver(app, id, take(id, &[Kind::Tool]), body))
}

/// The user answered Claude's questions: the chosen labels, or their own
/// words, for each question. An answer that is missing is an error, and the
/// request keeps waiting.
pub fn answer(app: &AppHandle, id: u64, answers: &HashMap<String, Vec<String>>) -> Result<bool, String> {
    let body = {
        let w = lock(&hub().waiting);
        match w.get(&id) {
            Some(x) if x.kind == Kind::Question => Some(question_json(&x.input, answers)?),
            _ => None,
        }
    };
    let Some(body) = body else { return Ok(deliver(app, id, None, String::new())) };
    Ok(deliver(app, id, take(id, &[Kind::Question]), body))
}

/// What to do with Claude's plan.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanChoice {
    /// Start, and ask before each edit as usual.
    Ask,
    /// Start, and make edits without asking (Claude Code's "accept edits").
    Edits,
    /// Not yet: keep planning, with the user's note.
    Keep,
}

pub fn answer_plan(app: &AppHandle, id: u64, choice: PlanChoice, note: &str) -> bool {
    let w = take(id, &[Kind::Plan]);
    let body = w.as_ref().map(|w| plan_json(&w.input, choice, note)).unwrap_or_default();
    deliver(app, id, w, body)
}

/// The user chose "Answer in terminal": stop waiting on the notch without
/// sending an answer, so the agent asks in the terminal as usual.
pub fn hand_off(app: &AppHandle, id: u64) {
    // Dropping the sender ends the wait with no answer.
    drop(lock(&hub().waiting).remove(&id));
    with_ask(id, |_, ask| ask.can_answer = false);
    changed(app);
}

/// Bring forward the terminal, editor or app an agent runs in.
pub fn show(app: &AppHandle, id: &str) -> Result<(), String> {
    let a = list().into_iter().find(|a| a.id == id).ok_or("That session has ended.")?;
    if let Some(thread) = crate::agent_apps::t3_thread(a.inside.and(a.twin.as_deref()).unwrap_or(&a.id)) {
        return crate::t3::show(app, thread, &a.cwd);
    }
    let host = a.host.ok_or("Aru doesn't know where this one runs yet.")?;
    if a.tool == "codex" {
        // The hooks' own start: the log only knows when the turn began.
        let started = lock(&hub().codex_hooked).get(id).map_or(a.started, |h| h.started);
        return terminal::show_codex(host, &a.project, &a.cwd, started);
    }
    terminal::show(host, &a.project)
}

fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let st = app.state::<AppState>();
    let db = st.db.lock().ok()?;
    crate::db::get_setting(&db, key)
}

pub fn approve_on(app: &AppHandle) -> bool {
    setting(app, "agents.approve").as_deref() == Some("1")
}

/// The setting for another agent's "approve from the notch".
pub fn approve_key(tool: &str) -> String {
    format!("agents.{tool}")
}

/// Whether that one is on: "codex", "copilot", "antigravity", "opencode" or
/// "kilo".
pub fn approve_on_for(app: &AppHandle, tool: &str) -> bool {
    setting(app, &approve_key(tool)).as_deref() == Some("1")
}

pub fn codex_approve_on(app: &AppHandle) -> bool {
    approve_on_for(app, "codex")
}

/// Whether Codex has run Aru's hooks since they were added. Until the user
/// trusts them in Codex, it doesn't.
pub const CODEX_HEARD: &str = "agents.codex_heard";

fn heard_codex(app: &AppHandle) {
    static KNOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if KNOWN.swap(true, Ordering::Relaxed) && setting(app, CODEX_HEARD).as_deref() == Some("1") {
        return;
    }
    {
        let st = app.state::<AppState>();
        let Ok(db) = st.db.lock() else { return };
        let _ = crate::db::set_setting(&db, CODEX_HEARD, "1");
    }
    let _ = app.emit("settings:changed", (CODEX_HEARD, "1"));
}

/// Set to "1" when an agent was just connected. Sessions open by then don't
/// ask here, and the board says so until a newer one is heard.
pub fn fresh_key(tool: &str) -> String {
    format!("agents.{tool}_fresh")
}

fn heard_link(app: &AppHandle, tool: &str) {
    let key = fresh_key(tool);
    if setting(app, &key).as_deref() != Some("1") {
        return;
    }
    {
        let st = app.state::<AppState>();
        let Ok(db) = st.db.lock() else { return };
        let _ = crate::db::set_setting(&db, &key, "0");
    }
    let _ = app.emit("settings:changed", (key, "0"));
}

pub fn hold_secs(app: &AppHandle) -> u64 {
    setting(app, "agents.hold").and_then(|s| s.parse().ok()).unwrap_or(DEFAULT_HOLD).clamp(10, 300)
}

#[derive(Serialize)]
pub struct JudgeStatus {
    mode: Mode,
    /// Suggestions are on, also for when Auto ends.
    assist: bool,
    session: Option<String>,
    cwd: Option<String>,
    history: Vec<judge::Entry>,
}

pub fn judge_status() -> JudgeStatus {
    let state = lock(&hub().judge);
    JudgeStatus {
        mode: state.policy.mode(),
        assist: state.policy.assist,
        session: state.policy.auto.as_ref().map(|s| s.session.clone()),
        cwd: state.policy.auto.as_ref().map(|s| s.cwd.clone()),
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

/// Whether Judge suggests on every request. Kept between starts, since Aru
/// restarts for each update; Auto never is.
const JUDGE_ASSIST: &str = "agents.judge";

fn keep_assist(app: &AppHandle, on: bool) {
    let st = app.state::<AppState>();
    let Ok(db) = st.db.lock() else { return };
    if let Err(e) = crate::db::set_setting(&db, JUDGE_ASSIST, if on { "1" } else { "0" }) {
        crate::life::log(&format!("judge: can't keep the setting: {e}"));
    }
}

/// Back to Manual, for good.
pub fn judge_reset(app: &AppHandle) {
    lock(&hub().judge).policy = Policy::default();
    keep_assist(app, false);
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
    if mode == Mode::Assisted {
        lock(&hub().judge).policy = Policy { assist: true, auto: None };
        keep_assist(app, true);
        judge_changed(app);
        return Ok(());
    }
    let session = session.filter(|s| !s.trim().is_empty()).ok_or("Select a Claude Code session.")?;
    let cwd = cwd.ok_or("Missing project folder.")?;
    let root = judge::root_for(&cwd).ok_or("Auto needs a session in a project folder on this computer.")?;
    if !list().iter().any(|a| a.tool == "claude" && !a.over && a.id == session && a.cwd == cwd) {
        return Err("This session changed. Select it again.".into());
    }
    // Suggestions stay as they were, for every other session and for
    // when Auto ends.
    lock(&hub().judge).policy.auto = Some(judge::Scope { session, cwd, root });
    judge_changed(app);
    Ok(())
}

/// Auto ends with its session. True when it just did.
fn end_auto(over: impl Fn(&judge::Scope) -> bool) -> bool {
    lock(&hub().judge).policy.auto.take_if(|s| over(s)).is_some()
}

/// Whether this event means the session Auto was given to is over. Claude
/// Code also "starts" a session when it only shortened its own history.
fn ends_session(ev: &Value) -> bool {
    match ev["hook_event_name"].as_str() {
        Some("SessionEnd") => true,
        Some("SessionStart") => ev["source"].as_str() != Some("compact"),
        _ => false,
    }
}

fn record_judge(app: &AppHandle, at: i64, decision: judge::Decision, outcome: &'static str) {
    lock(&hub().judge).record(judge::Entry { at, decision, outcome });
    judge_changed(app);
}

/// How long Judge's look at a file may take and still count.
const JUDGE_WAIT: Duration = Duration::from_millis(500);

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

fn still_selected(policy: &Policy, sid: &str) -> bool {
    let sessions = lock(&hub().claude);
    sessions.get(sid).is_some_and(|a| now() - a.updated < FORGET_AFTER)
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
    Answer(String, mpsc::Sender<bool>),
    HandOff,
    TimedOut,
    Gone,
}

/// A permission request: show it, wait for a click, answer Claude Code, and
/// check the answer arrived. Writes the HTTP response itself.
fn permission(app: &AppHandle, who: Who, ev: &Value, entry: &str, from: Option<Host>, stream: &mut TcpStream) {
    let pass = |stream: &mut TcpStream| respond(stream, "200 OK", "");
    let Some(sid) = ev.get("session_id").and_then(Value::as_str).map(str::to_string) else { return pass(stream) };
    let on = match who {
        Who::Claude => approve_on(app),
        _ => approve_on_for(app, who.id()),
    };
    if !on {
        return pass(stream);
    }
    let tool = ev.get("tool_name").and_then(Value::as_str).unwrap_or("a tool").to_string();
    let input = ev.get("tool_input").unwrap_or(&Value::Null);
    let detail = describe(&tool, input);
    // Allow is only offered for what can be read in full. Anything else is
    // answered in the terminal straight away, with no wait.
    let Some((kind, mut full, questions)) = card(&tool, input) else { return pass(stream) };
    // Codex's request names the folder its command runs in, which can be
    // another one than the session's.
    let home = if who == Who::Codex { codex_folder(&sid) } else { None };
    if let Some(dir) = home.as_deref().and_then(|h| elsewhere(h, ev)) {
        full.push_str(&format!("\n\nIn {}", honest(dir)));
    }
    let folder = home.map(Value::String).unwrap_or_else(|| ev["cwd"].clone());
    let id = hub().next.fetch_add(1, Ordering::Relaxed) + 1;
    let at = now();
    let cwd = ev.get("cwd").and_then(Value::as_str).unwrap_or("");
    let policy = lock(&hub().judge).policy.clone();
    let started = Instant::now();
    // The Judge's rules are about Claude Code's tools, not its questions.
    let advice = (who == Who::Claude && kind == Kind::Tool && policy.applies(&sid, cwd)).then(|| {
        // Auto's folder is the one it was given, wherever Claude is in it.
        let scope = policy.scope_of(&sid, cwd);
        let d = judge::evaluate(&tool, input, scope.map_or(cwd, |s| s.cwd.as_str()), scope.map(|s| s.root.as_path()));
        if ev.get("permission_mode").and_then(Value::as_str) == Some("plan") { judge::while_planning(d) } else { d }
    });
    if let Some(d) = advice {
        // Only the selected session is automated. A stale scope, a changed
        // mode or a check that hangs (a sleeping drive) stays manual.
        if policy.automatic(&sid, cwd, d.verdict)
            && approve_on(app) && still_selected(&policy, &sid)
            && started.elapsed() < JUDGE_WAIT
        {
            if gone_now(stream) {
                record_judge(app, at, d, "Disconnected");
                return;
            }
            respond(stream, "200 OK", &decision_message(d.verdict == judge::Verdict::Allow, &judge::denial(d)));
            let outcome = if acked(stream) { "Auto · sent" } else { "Auto · unconfirmed" };
            record_judge(app, at, d, outcome);
            return;
        }
        record_judge(app, at, d, "For review");
    }
    let hold = if kind == Kind::Tool { hold_secs(app) } else { hold_secs(app).max(READING_HOLD) };
    let (tx, rx) = mpsc::channel();
    // Only Claude Code sends such rules, and what the Judge would block isn't offered.
    let suggested = ev.get("permission_suggestions").filter(|_| {
        // A rule for a command also lets it out of the sandbox later on.
        who == Who::Claude && kind == Kind::Tool && input[UNBOXED] != true && advice.is_none_or(|d| d.verdict != judge::Verdict::Block)
    });
    let always = always::read(suggested);
    let rule = always.as_ref().and(suggested).cloned();
    lock(&hub().waiting).insert(id, Waiting { who, tx, kind, input: input.clone(), rule });
    let project = {
        let mut m = lock(who.map());
        apply_for(&mut m, who.id(), &serde_json::json!({ "session_id": sid, "hook_event_name": "PreToolUse", "cwd": folder }), at);
        let a = m.get_mut(&sid).expect("just inserted");
        settle_place(a, who, entry, from);
        let ask = Ask {
            id,
            tool: tool.clone(),
            detail: detail.clone(),
            full,
            at,
            until: at + hold as i64,
            can_answer: true,
            why: None,
            judge: advice,
            kind,
            questions,
            always,
            agent: ev.get("agent_id").and_then(Value::as_str).unwrap_or("").to_string(),
        };
        a.add_ask(ask, at);
        a.label().to_string()
    };
    changed(app);
    let what = match kind {
        Kind::Tool => format!("{tool}: {detail}"),
        Kind::Question => detail,
        Kind::Plan => format!("Plan ready: {detail}"),
    };
    alert(app, "agent-ask", format!("{} asks · {project}", who.name()), what, None);

    // Wait for a click, but notice if Claude Code stops waiting first.
    let _ = stream.set_nonblocking(true);
    let deadline = Instant::now() + Duration::from_secs(hold);
    let end = loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok((answer, done)) => break End::Answer(answer, done),
            Err(mpsc::RecvTimeoutError::Disconnected) => break End::HandOff,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if gone(stream) {
                    break End::Gone;
                }
                // Nobody can answer on a notch that was hidden on purpose.
                if Instant::now() >= deadline || crate::notch::hidden() {
                    break End::TimedOut;
                }
            }
        }
    };
    lock(&hub().waiting).remove(&id);
    let _ = stream.set_nonblocking(false);

    // Claude Code stops the hook when its own prompt is dismissed (and a
    // question or plan when it's answered there), so "gone" means it's
    // settled, not that it went wrong. The plugin in OpenCode and Kilo does the same.
    let answered_there = matches!(end, End::Gone) && who.asks_too();
    let (delivered, why) = match end {
        End::Answer(answer, done) => {
            respond(stream, "200 OK", &answer);
            let ok = acked(stream);
            let _ = done.send(ok);
            (ok, (!ok).then(|| who.not_delivered()))
        }
        End::Gone => (false, Some(who.gone())),
        End::TimedOut => {
            pass(stream);
            (false, Some(who.timed_out()))
        }
        End::HandOff => {
            pass(stream);
            (false, None)
        }
    };
    {
        let mut m = lock(who.map());
        if let Some(a) = m.get_mut(&sid) {
            // Only this request changes: others from the same session stay.
            let at = now();
            if delivered || answered_there {
                let mine = a.ask.as_ref().is_some_and(|k| k.id == id);
                if a.drop_asks(|k| k.id == id, at) && mine {
                    // After its own question or plan it may also have been
                    // told to stop. If it goes on, its next event says so.
                    a.set(if delivered || kind == Kind::Tool { "working" } else { "ready" }, None, at);
                    a.since = at;
                }
            } else if matches!(who, Who::Copilot | Who::Antigravity) {
                // It asks in its own window now, and its files say so.
                a.drop_asks(|k| k.id == id, at);
                a.set("working", None, at);
                a.updated = at;
            } else if let Some(k) = a.ask.iter_mut().chain(&mut a.queued).find(|k| k.id == id) {
                k.can_answer = false;
                k.why = why;
                a.next_ask(at);
            }
        }
    }
    changed(app);
}

/// The folder a Codex session works in, as its log or its hooks told.
fn codex_folder(sid: &str) -> Option<String> {
    let logged = lock(&hub().codex).iter().find(|a| a.id == sid).map(|a| a.cwd.clone());
    logged.or_else(|| lock(&hub().codex_hooked).get(sid).map(|a| a.cwd.clone())).filter(|c| !c.is_empty())
}

/// The folder a request is for, when that isn't the session's.
fn elsewhere<'a>(home: &str, ev: &'a Value) -> Option<&'a str> {
    ev["cwd"].as_str().filter(|c| !c.is_empty() && *c != home)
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

fn always_json(rule: Value) -> String {
    serde_json::json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow", "updatedPermissions": rule } } }).to_string()
}

fn allow_with(input: Value, permissions: Option<Value>) -> String {
    let mut decision = serde_json::json!({ "behavior": "allow", "updatedInput": input });
    if let Some(p) = permissions {
        decision["updatedPermissions"] = p;
    }
    serde_json::json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string()
}

/// Claude's questions with the user's answers filled in: question text to
/// the chosen labels (or the user's own words), several joined with ", ".
fn question_json(input: &Value, answers: &HashMap<String, Vec<String>>) -> Result<String, String> {
    let asked = input.get("questions").and_then(Value::as_array).ok_or("No questions to answer.")?;
    let mut out = serde_json::Map::new();
    for q in asked {
        let text = q.get("question").and_then(Value::as_str).unwrap_or("");
        let picked: Vec<&str> = answers.get(text).into_iter().flatten().map(|a| a.trim()).filter(|a| !a.is_empty()).collect();
        if picked.is_empty() {
            return Err("Answer every question first.".into());
        }
        out.insert(text.to_string(), Value::String(picked.join(", ")));
    }
    let mut input = input.clone();
    input["answers"] = Value::Object(out);
    Ok(allow_with(input, None))
}

fn plan_json(input: &Value, choice: PlanChoice, note: &str) -> String {
    let note = note.trim();
    match choice {
        PlanChoice::Ask => allow_with(input.clone(), None),
        PlanChoice::Edits => allow_with(input.clone(), Some(serde_json::json!([{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }]))),
        PlanChoice::Keep if note.is_empty() => decision_message(false, "The user wants to keep planning. Ask what they would like to change."),
        PlanChoice::Keep => decision_message(false, &format!("The user wants to change the plan: {note}")),
    }
}

/// `X-Aru-Entry` of a program that serves sessions shown somewhere else.
const SERVICE: &str = "service";

/// Remember where an agent runs, from the hook that just reported.
fn settle_place(a: &mut Agent, who: Who, entry: &str, from: Option<Host>) {
    if from.is_some() {
        a.host = from;
        a.place = Some(match (who, entry) {
            (Who::Claude, "cli" | "") => "terminal",
            (Who::Claude, _) => "app",
            // They don't say whether it's the terminal or the app.
            _ => "window",
        });
        // OpenCode's background service has no window of its own.
        if entry == SERVICE {
            a.place = None;
        }
    }
}

/// Events worth looking up the process for: a session starting (or first
/// seen), moving to another terminal, or asking something.
fn wants_place(name: &str) -> bool {
    matches!(name, "SessionStart" | "UserPromptSubmit" | "PermissionRequest" | "Notification")
}

// ------------------------------------------------------------------ server

/// The longest request or header line; Aru's own are far shorter.
const LINE_MAX: u64 = 8 * 1024;

/// Requests that haven't shown the token yet, oldest first. Only a few at a
/// time get a thread; one that has may wait for minutes and no longer counts.
static UNPROVED: Mutex<Vec<(u64, TcpStream)>> = Mutex::new(Vec::new());
const UNPROVED_MAX: usize = 32;

struct Unproved(u64);
impl Unproved {
    /// When there are too many, the oldest is hung up on: a hook proves itself
    /// at once, so the ones that linger aren't hooks.
    fn enter(stream: &TcpStream) -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let (id, stream) = (NEXT.fetch_add(1, Ordering::Relaxed), stream.try_clone().ok()?);
        let mut all = lock(&UNPROVED);
        if all.len() >= UNPROVED_MAX {
            let _ = all.remove(0).1.shutdown(std::net::Shutdown::Both);
        }
        all.push((id, stream));
        Some(Self(id))
    }
}
impl Drop for Unproved {
    fn drop(&mut self) {
        lock(&UNPROVED).retain(|(id, _)| *id != self.0);
    }
}

/// Reads until a moment, however slowly the bytes come: a socket's own timeout
/// starts again with each one.
pub(crate) struct Until<'a>(pub &'a TcpStream, pub Instant);
impl Read for Until<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.1.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.0.set_read_timeout(Some(left))?;
        self.0.read(buf)
    }
}

/// Minimal HTTP/1.1: one POST, Content-Length body, then close.
pub fn read_request(stream: &mut impl Read) -> Option<(String, HashMap<String, String>, Vec<u8>)> {
    let mut r = BufReader::new(stream);
    // Callers are unknown until their token is read, so no endless lines.
    let mut next = || {
        let mut l = String::new();
        r.by_ref().take(LINE_MAX).read_line(&mut l).ok()?;
        (l.is_empty() || l.ends_with('\n')).then_some(l)
    };
    let line = next()?;
    let path = line.split_whitespace().nth(1)?.to_string();
    let mut headers = HashMap::new();
    loop {
        let h = next()?;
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

fn handle(app: &AppHandle, mut stream: TcpStream, secrets: &Secrets, unproved: Unproved) {
    let Some(first) = read_request(&mut Until(&stream, Instant::now() + Duration::from_secs(5))) else { return };
    let greeted = first.0 == agent_line::HELLO;
    let request = if greeted { agent_line::welcome(&mut stream, &secrets.token, &first.1) } else { Some(first) };
    let Some((path, headers, body)) = request else {
        respond(&mut stream, "403 Forbidden", "");
        return;
    };
    let Some(who) = Who::ALL.into_iter().find(|w| path.strip_prefix('/') == Some(w.id())) else {
        respond(&mut stream, "404 Not Found", "");
        return;
    };
    if !greeted && !secrets.old_plugin(who, &headers) {
        respond(&mut stream, "403 Forbidden", "");
        return;
    }
    drop(unproved);
    let Ok(ev) = serde_json::from_slice::<Value>(&body) else {
        respond(&mut stream, "200 OK", "");
        return;
    };
    // Switched off in Settings: answer at once (a permission request then
    // asks in the agent as usual) and keep nothing.
    if !crate::features::on(app, &crate::features::agent(who.id())) {
        respond(&mut stream, "200 OK", "");
        lock(who.map()).clear();
        changed(app);
        return;
    }
    if who == Who::Codex {
        heard_codex(app);
    }
    // A plugin or hook stays loaded in the sessions that were open when it
    // was switched off.
    if (who.plugged() || who == Who::Antigravity) && !approve_on_for(app, who.id()) {
        respond(&mut stream, "200 OK", "");
        return;
    }
    if !matches!(who, Who::Claude | Who::Codex) {
        heard_link(app, who.id());
    }
    let ev = match who {
        Who::Copilot => crate::copilot::request(&ev),
        // Its hook runs before every tool, asked about or not.
        Who::Antigravity => match crate::antigravity_ask::request(&ev) {
            Some(ev) => ev,
            None => return respond(&mut stream, "200 OK", ""),
        },
        _ if who.plugged() && ev["hook_event_name"] == "PermissionRequest" => crate::opencode::request(&ev),
        _ => ev,
    };
    let name = ev.get("hook_event_name").and_then(Value::as_str).unwrap_or("");
    let entry = headers.get("x-aru-entry").map(String::as_str).unwrap_or("");
    // Looked up while the hook is still running and waiting for the answer.
    let from = wants_place(name).then(|| headers.get("x-aru-pid").and_then(|p| p.parse().ok())).flatten().and_then(|pid| match who {
        _ if who.plugged() => terminal::running(pid),
        _ => terminal::host_of(pid),
    });
    if name == "PermissionRequest" {
        permission(app, who, &ev, entry, from, &mut stream);
        return;
    }
    // Answer first: the agent shouldn't wait on the notch.
    respond(&mut stream, "200 OK", "");
    if who != Who::Claude {
        let mut m = lock(who.map());
        // Its finished turns are announced from its own files.
        let news = apply_for(&mut m, who.id(), &ev, now());
        if let Some(a) = ev.get("session_id").and_then(Value::as_str).and_then(|id| m.get_mut(id)) {
            settle_place(a, who, entry, from);
        }
        drop(m);
        changed(app);
        if let Some((title, body)) = news {
            alert(app, "agent-ask", title, body, None);
        }
        return;
    }
    let note = {
        let mut m = lock(&hub().claude);
        let note = apply(&mut m, &ev, now());
        if let Some(a) = ev.get("session_id").and_then(Value::as_str).and_then(|id| m.get_mut(id)) {
            settle_place(a, who, entry, from);
        }
        note
    };
    if ends_session(&ev) && end_auto(|s| ev["session_id"].as_str() == Some(s.session.as_str())) {
        judge_changed(app);
    }
    changed(app);
    if let Some((title, body)) = note {
        let kind = if title.starts_with("Claude needs") { "agent-ask" } else { "agent" };
        alert(app, kind, title, body, None);
    }
}

/// What proves who is on the other end of a line.
#[derive(Clone)]
struct Secrets {
    token: String,
    /// Aru up to 0.3.46 had this one, and its plugin sends it along. OpenCode
    /// and Kilo keep the plugin they started with until they're restarted, so
    /// theirs still counts. Never made anew, and never used for a proof.
    old: Option<String>,
}

impl Secrets {
    fn read(data_dir: &Path) -> Self {
        let old = data_dir.join("agents.token");
        Self { token: token(data_dir), old: read_token(&old) }
    }

    /// A plugin of an older Aru. The other agents run this Aru for each hook.
    fn old_plugin(&self, who: Who, headers: &HashMap<String, String>) -> bool {
        who.plugged() && self.old.is_some() && headers.get("x-aru-token") == self.old.as_ref()
    }
}

pub fn token_file(data_dir: &Path) -> PathBuf {
    data_dir.join("agents.key")
}

fn read_token(path: &Path) -> Option<String> {
    let t = fs::read_to_string(path).ok()?;
    let t = t.trim();
    (t.len() >= 32 && t.chars().all(|c| c.is_ascii_alphanumeric())).then(|| {
        only_mine(path);
        t.to_string()
    })
}

/// The secret a hook and Aru share, made once. It never leaves this file.
pub fn token(data_dir: &Path) -> String {
    let path = token_file(data_dir);
    if let Some(t) = read_token(&path) {
        return t;
    }
    use rand::Rng;
    let t: String = rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(40).map(char::from).collect();
    let _ = fs::create_dir_all(data_dir);
    // Private from the moment it exists, so nobody can read it in between.
    let mut open = fs::OpenOptions::new();
    open.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let _ = open.open(&path).and_then(|mut f| {
        only_mine(&path);
        f.write_all(t.as_bytes())
    });
    t
}

/// Keep other people with an account on this computer out of a file. On
/// Windows the folder it's in already does that.
fn only_mine(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Open the hooks' port. It can be taken for a while: by the Aru that is just
/// ending after an update, or by one of someone else signed in here.
fn listen() -> TcpListener {
    let mut tries = 0u32;
    loop {
        match TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => {
                if tries > 0 {
                    crate::life::log(&format!("agents: listening on 127.0.0.1:{PORT} now"));
                }
                return l;
            }
            Err(e) if tries == 0 => crate::life::log(&format!("agents: can't listen on 127.0.0.1:{PORT} yet: {e}")),
            Err(_) => {}
        }
        tries += 1;
        std::thread::sleep(Duration::from_secs(if tries < 30 { 1 } else { 15 }));
    }
}

pub fn start(app: &AppHandle) {
    // Every agent but Claude Code: poll their logs and databases.
    // For Claude Code, only what its hooks don't tell.
    // Started first and on its own, so they still show up when the hook
    // port below can't be opened.
    {
        let app = app.clone();
        let mut read = HashMap::new();
        std::thread::Builder::new()
            .name("aru-agents-poll".into())
            .spawn(move || loop {
                crate::life::guarded(|| {
                    // Claude Code, and the OpenCode and Kilo sessions that asked
                    // something: gone when their process is.
                    let caught = catch_up(&hub().claude, &mut read, now()) | catch_up(&hub().opencode_hooked, &mut HashMap::new(), now()) | catch_up(&hub().kilo_hooked, &mut HashMap::new(), now());
                    // Switched off in Settings: don't read its logs at all.
                    let fresh = if crate::features::on(&app, crate::features::CODEX) { crate::usage::codex_live(now()) } else { Vec::new() };
                    let apps = crate::agent_apps::live(now(), |tool| crate::features::on(&app, &crate::features::agent(tool)));
                    let before = lock(&hub().apps).clone();
                    let claude_on = crate::features::on(&app, crate::features::CLAUDE);
                    let files_before = lock(&hub().claude_files).clone();
                    let files = if claude_on { crate::claude_sessions::live(now()) } else { Vec::new() };
                    let files = if claude_on { settle_files(&files_before, files, &mut lock(&hub().claude), now()) } else { files };
                    let differs = caught || *lock(&hub().codex) != fresh || before != apps || files_before != files;
                    if differs {
                        *lock(&hub().claude_files) = files.clone();
                        *lock(&hub().codex) = fresh;
                        *lock(&hub().apps) = apps.clone();
                        changed(&app);
                    }
                    let claude: Vec<Agent> = lock(&hub().claude).values().cloned().collect();
                    // A session that was closed or killed takes Auto with it.
                    let live = |id: &str| claude.iter().chain(&files).any(|a| a.id == id && !a.over);
                    if differs && end_auto(|s| !live(&s.session)) {
                        judge_changed(&app);
                    }
                    let mut asked = lock(&hub().copilot_hooked).clone();
                    asked.extend(lock(&hub().antigravity_hooked).clone());
                    let mut told = news(&before, &without_hooked(apps, &[claude.as_slice(), &files].concat()), &asked, now());
                    // The hooks tell it first where they're connected.
                    if !crate::usage::claude_connected(&app.state::<AppState>().data_dir) {
                        let unheard: Vec<Agent> = files.into_iter().filter(|f| !claude.iter().any(|a| a.id == f.id)).collect();
                        told.extend(news(&files_before, &unheard, &HashMap::new(), now()));
                    }
                    for (kind, title, body) in told {
                        alert(&app, kind, title, body, None);
                    }
                });
                std::thread::sleep(Duration::from_secs(4));
            })
            .expect("spawn agents poll");
    }
    lock(&hub().judge).policy.assist = approve_on(app) && setting(app, JUDGE_ASSIST).as_deref() == Some("1");
    let secrets = Secrets::read(&app.state::<AppState>().data_dir);
    let app = app.clone();
    std::thread::Builder::new()
        .name("aru-agents-http".into())
        .spawn(move || {
            let listener = listen();
            for stream in listener.incoming().flatten() {
                let Some(unproved) = Unproved::enter(&stream) else { continue };
                let app = app.clone();
                let secrets = secrets.clone();
                // Own thread: a permission request can wait for minutes.
                let _ = std::thread::Builder::new().name("aru-agents-req".into()).spawn(move || {
                    crate::life::guarded(|| handle(&app, stream, &secrets, unproved));
                });
            }
        })
        .expect("spawn agents server");
}

// -------------------------------------------------------------- the hook

/// Aru's data folder without a running app (same place Tauri uses).
pub(crate) fn data_dir_guess() -> Option<PathBuf> {
    const ID: &str = "dev.aru.app";
    if cfg!(windows) {
        return Some(PathBuf::from(std::env::var_os("APPDATA")?).join(ID));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Library").join("Application Support").join(ID));
    }
    Some(std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".local").join("share")).join(ID))
}

/// `aru --aru-hook`: what Claude Code runs for each hook event. Forwards the
/// event to the running Aru and prints its answer. Never fails: if Aru isn't
/// running, Claude Code carries on as if there were no hook.
pub fn run_hook() {
    forward_hook("/claude");
}

/// Whether this `aru` was started by an agent to run a hook. Claude Code sets
/// this variable for its hooks, and not for the commands it runs.
pub fn started_as_hook() -> bool {
    use std::io::IsTerminal;
    std::env::var_os("CLAUDE_PROJECT_DIR").is_some() && !std::io::stdin().is_terminal()
}

/// `aru --aru-codex-hook`: the same for Codex.
pub fn run_codex_hook() {
    forward_hook("/codex");
}

/// `aru --aru-copilot-hook`: the same for Copilot CLI.
pub fn run_copilot_hook() {
    forward_hook("/copilot");
}

/// `aru --aru-antigravity-hook`: the same for Antigravity.
pub fn run_antigravity_hook() {
    forward_hook("/antigravity");
}

fn forward_hook(path: &str) {
    let mut input = Vec::new();
    let _ = std::io::stdin().take(2 * 1024 * 1024).read_to_end(&mut input);
    let Some(dir) = data_dir_guess() else { return };
    let Ok(token) = fs::read_to_string(token_file(&dir)) else { return };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], PORT));
    let Ok(s) = TcpStream::connect_timeout(&addr, Duration::from_millis(400)) else { return };
    let Some(proof) = agent_line::greet(&s, token.trim()) else { return };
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
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nX-Aru-Proof: {proof}\r\nX-Aru-Entry: {}\r\nX-Aru-Pid: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        entry,
        std::process::id(),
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
    read_reply(stream).map(|(_, body)| body)
}

/// The same with its headers.
pub fn read_reply(stream: &mut impl Read) -> Option<(HashMap<String, String>, String)> {
    let mut r = BufReader::new(stream);
    let mut status = String::new();
    r.by_ref().take(LINE_MAX).read_line(&mut status).ok()?;
    if !status.starts_with("HTTP/1.1 200") {
        return None;
    }
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if r.by_ref().take(LINE_MAX).read_line(&mut h).ok()? == 0 || !h.ends_with('\n') || headers.len() > 64 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let len: usize = headers.get("content-length").map_or(Some(0), |v| v.parse().ok())?;
    if len > 2 * 1024 * 1024 {
        return None;
    }
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    Some((headers, String::from_utf8(body).ok()?))
}

/// Events the notch listens to. All run in the background except the
/// permission request, which is the one that waits for an answer.
const EVENTS: [&str; 8] = ["SessionStart", "UserPromptSubmit", "PostToolUse", "PostToolUseFailure", "Notification", "Stop", "StopFailure", "SessionEnd"];

/// One hook command of Aru's (current, or the old stops log).
fn is_ours(hook: &Value) -> bool {
    let s = hook.to_string();
    s.contains("--aru-hook") || s.contains(CODEX_FLAG) || s.contains("claude-stops.log")
}

/// The path in single quotes, for sh.
fn sh_quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// One of Aru's hooks for Claude Code. There is nothing to run on a Mac or
/// Linux to remove Aru: people just delete it. Claude Code would then say
/// "hook failed" under every message, so there the hook looks for Aru first.
/// On Windows the uninstaller takes the hooks out (goodbye.rs), except for
/// the Store build, which Windows removes without asking it.
fn claude_hook(exe: &str, timeout: u64, windows: bool) -> Value {
    if windows && crate::startup::is_alias(exe) {
        // cmd takes a folder with spaces without quotes, which Claude Code
        // would escape in a way cmd can't read. Going there first also means
        // no other aru.exe, such as one in the project, is ever run.
        let line = r"cd /d %LOCALAPPDATA%\Microsoft\WindowsApps && aru.exe --aru-hook 2>nul & exit 0";
        return serde_json::json!({ "type": "command", "command": system_cmd(), "args": ["/d", "/c", line], "timeout": timeout });
    }
    if windows {
        return serde_json::json!({ "type": "command", "command": exe, "args": ["--aru-hook"], "timeout": timeout });
    }
    let exe = sh_quoted(exe);
    // No "args" here: a Claude Code from before it knew them would leave them out.
    serde_json::json!({ "type": "command", "command": format!("[ ! -x {exe} ] || exec {exe} --aru-hook"), "timeout": timeout })
}

/// Put Aru's hooks into Claude Code's settings (replacing older ones of
/// Aru's, leaving everyone else's alone). `approve`: seconds a permission
/// request may wait for the notch, or None to not ask the notch at all.
pub fn install_hooks(settings: &mut serde_json::Map<String, Value>, exe: &str, approve: Option<u64>) -> Result<(), String> {
    install_hooks_for(settings, exe, approve, cfg!(windows))
}

fn install_hooks_for(settings: &mut serde_json::Map<String, Value>, exe: &str, approve: Option<u64>, windows: bool) -> Result<(), String> {
    remove_hooks(settings);
    let hooks = settings.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let hooks = hooks.as_object_mut().ok_or("hooks is not an object")?;
    let mut add = |event: &str, hook: Value| -> Result<(), String> {
        let list = hooks.entry(event).or_insert_with(|| serde_json::json!([]));
        list.as_array_mut().ok_or(format!("{event} hooks is not a list"))?.push(serde_json::json!({ "hooks": [hook] }));
        Ok(())
    };
    for ev in EVENTS {
        let mut hook = claude_hook(exe, 10, windows);
        hook["async"] = true.into();
        add(ev, hook)?;
    }
    if let Some(hold) = approve {
        add("PermissionRequest", claude_hook(exe, hold.max(READING_HOLD) + 20, windows))?;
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

// ------------------------------------------------------------ Codex's hooks

const CODEX_FLAG: &str = "--aru-codex-hook";

/// The hook command for Codex, which runs it through a shell: PowerShell or
/// cmd on Windows, sh elsewhere. Checked against the real program by
/// agents-smoke.yml.
pub fn codex_command(exe: &str, windows: bool) -> String {
    // Quiet once a Store copy is removed: nobody takes this out then.
    if windows && crate::startup::is_alias(exe) {
        if reads_the_same(exe, true) {
            return format!("{} /d /c if exist {exe} {exe} {CODEX_FLAG}", system_cmd());
        }
        let exe = exe.replace('\'', "''");
        return format!("if (Test-Path -LiteralPath '{exe}') {{ & '{exe}' {CODEX_FLAG} }}");
    }
    if windows {
        return codex_plain(exe, true);
    }
    // Quiet once Aru is deleted, as with Claude Code.
    format!("[ ! -x {} ] || {}", sh_quoted(exe), codex_plain(exe, false))
}

fn system_cmd() -> String {
    format!(r"{}\System32\cmd.exe", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))
}

/// Whether every shell reads this path the same, without quotes.
fn reads_the_same(exe: &str, windows: bool) -> bool {
    exe.chars().all(|c| c.is_alphanumeric() || "/:._-".contains(c) || (windows && "\\~".contains(c)))
}

/// The same without looking for Aru first, as up to 0.3.42.
fn codex_plain(exe: &str, windows: bool) -> String {
    if reads_the_same(exe, windows) {
        return format!("{exe} {CODEX_FLAG}");
    }
    if windows {
        return format!("& '{}' {CODEX_FLAG}", exe.replace('\'', "''"));
    }
    format!("{} {CODEX_FLAG}", sh_quoted(exe))
}

fn codex_hook(event: &str, exe: &str, windows: bool) -> Value {
    let mut h = serde_json::json!({ "type": "command", "command": codex_command(exe, windows), "timeout": CODEX_TIMEOUT });
    // Only the request itself has to wait for the notch.
    if event != "PermissionRequest" {
        h["timeout"] = 10.into();
    }
    if event == "PostToolUse" {
        h["async"] = true.into();
    }
    h
}

const CODEX_EVENTS: [&str; 4] = ["SessionStart", "UserPromptSubmit", "PermissionRequest", "PostToolUse"];

/// Put Aru's hooks into Codex's hooks.json, after everyone else's: Codex
/// remembers which hooks are trusted by their place in the list.
pub fn install_codex_hooks(file: &mut serde_json::Map<String, Value>, exe: &str, windows: bool) -> Result<(), String> {
    remove_hooks(file);
    let hooks = file.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let hooks = hooks.as_object_mut().ok_or("hooks is not an object")?;
    for ev in CODEX_EVENTS {
        let list = hooks.entry(ev).or_insert_with(|| serde_json::json!([]));
        list.as_array_mut().ok_or(format!("{ev} hooks is not a list"))?.push(serde_json::json!({ "hooks": [codex_hook(ev, exe, windows)] }));
    }
    Ok(())
}

/// Whether this version's hooks are all there, wherever they are in the list
/// (moving them would make Codex ask about them again).
pub fn codex_hooks_current(file: &Value, exe: &str, windows: bool) -> bool {
    CODEX_EVENTS.iter().all(|ev| {
        let ours: Vec<&Value> = file["hooks"][*ev]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g.get("hooks").and_then(Value::as_array))
            .flatten()
            .filter(|h| is_ours(h))
            .collect();
        let now = codex_hook(ev, exe, windows);
        // Those from 0.3.42 and before stay: Codex asks people to trust any
        // hook that changed.
        let mut older = now.clone();
        older["command"] = codex_plain(exe, windows).into();
        // No Store copy was ever out with those.
        ours == [&now] || (ours == [&older] && !(windows && crate::startup::is_alias(exe)))
    })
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
    fn sessions_t3_code_runs_are_shown_there() {
        let row = |id: &str, tool: &str, twin: Option<&str>| Agent { id: id.into(), tool: tool.into(), cwd: "/work/shop".into(), twin: twin.map(str::to_string), ..Agent::default() };
        let apps = vec![row("t3:claudeAgent:a", "t3code", Some("s1")), row("t3:codex:b", "t3code", Some("s2")), row("t3:claudeAgent:c", "t3code", Some("gone")), row("t3:codex:d", "t3code", Some("gone"))];
        let mut out = vec![row("s1", "claude", None), row("s2", "codex", None), row("s3", "claude", None)];
        link_t3(&mut out, &apps);
        let shown: Vec<_> = out.iter().map(|a| (a.inside, a.twin.as_deref())).collect();
        assert_eq!(shown, [(Some("t3code"), Some("t3:claudeAgent:a")), (Some("t3code"), Some("t3:codex:b")), (None, None)]);
        // One whose session has gone still has T3 Code's own row.
        assert_eq!(without_hooked(apps, &out).iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["t3:claudeAgent:c"]);
        assert_eq!(first_line("[T3 Code: this message came through T3 Code's tools, not from the user typing in this chat.]\n\nAdd a test", 80), "Add a test");
        assert_eq!(first_line("[T3 Code: this message came through T3 Code's tools, not from the user typing in this chat.]  Add a test", 80), "Add a test");
    }

    #[test]
    fn disconnecting_leaves_only_open_requests() {
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "fix it" })), 1);
        apply(&mut m, &ev("UserPromptSubmit", json!({ "session_id": "s2", "prompt": "ship it" })), 1);
        m.get_mut("s2").unwrap().ask = Some(ask(1, "Bash", &json!({ "command": "ls" })));
        drop_unasked(&mut m);
        assert_eq!(m.keys().collect::<Vec<_>>(), ["s2"]);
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
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "<relay from=\"x\">another thread's words</relay>" })), 2);
        assert_eq!(m["s1"].prompt.as_deref(), Some("fix the login bug"));
        assert_eq!(project_of("C:\\Data\\scratch-workspaces\\1\\2\\scratch-2026-12-23-e4"), "Chat");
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
    fn a_finished_app_session_stays_for_a_while() {
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go" })), 1);
        m.get_mut("s1").unwrap().place = Some("app");
        apply(&mut m, &ev("Stop", json!({})), 2);
        apply(&mut m, &ev("SessionEnd", json!({})), 60);
        let a = &m["s1"];
        assert_eq!((a.state.as_str(), a.place, a.over), ("done", None, true));
        assert!(kept(a, 2 + 19 * 60) && !kept(a, 2 + 21 * 60));
        // Stopped halfway: nothing to show for it.
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "more" })), 70);
        assert!(!m["s1"].over, "picked up again");
        m.get_mut("s1").unwrap().place = Some("app");
        apply(&mut m, &ev("SessionEnd", json!({})), 80);
        assert!(m.is_empty());
    }

    #[test]
    fn files_name_the_sessions_and_fill_in_the_rest() {
        let row = |id: &str, state: &str, since: i64| Agent { id: id.into(), tool: "claude".into(), project: "shop".into(), state: state.into(), since, updated: since, place: Some("app"), ..Agent::default() };
        let mut hooked = HashMap::from([("a".to_string(), row("a", "working", 1))]);
        let named = Agent { title: Some("Fix the cart".into()), prompt: Some("go".into()), ..row("a", "working", 1) };
        let before = [row("b", "done", 100), row("c", "working", 100), named.clone()];
        let files = settle_files(&before, vec![named.clone()], &mut hooked, 160);
        assert_eq!(hooked["a"].label(), "Fix the cart");
        assert_eq!((hooked["a"].prompt.as_deref(), hooked["a"].state.as_str()), (Some("go"), "working"));
        let mut missed = hooked.clone();
        settle_files(&[], vec![row("a", "done", 150)], &mut missed, 155);
        assert_eq!(missed["a"].state, "working", "its hook may still come");
        settle_files(&[], vec![row("a", "done", 150)], &mut missed, 160);
        assert_eq!((missed["a"].state.as_str(), missed["a"].since), ("done", 150));
        assert_eq!(files.iter().map(|a| (a.id.as_str(), a.over)).collect::<Vec<_>>(), [("b", true), ("a", false)], "done ones stay, others go");
        assert_eq!(settle_files(&files, vec![named.clone()], &mut hooked, 170).len(), 2);
        assert_eq!(settle_files(&files, vec![named], &mut hooked, 100 + 21 * 60).len(), 1, "but not for ever");
    }

    #[test]
    fn failure_and_idle() {
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go" })), 1);
        assert!(apply(&mut m, &ev("Notification", json!({ "notification_type": "idle_prompt" })), 2).is_none());
        // Waiting for a prompt while "working": the turn's end was missed.
        assert_eq!(m["s1"].state, "ready");
        let n = apply(&mut m, &ev("StopFailure", json!({ "error": "rate_limit" })), 3).unwrap();
        assert!(n.1.contains("rate limit"));
        assert_eq!(m["s1"].state, "failed");
    }

    fn ask(id: u64, tool: &str, input: &Value) -> Ask {
        let (kind, full, questions) = card(tool, input).unwrap();
        Ask { id, tool: tool.into(), detail: describe(tool, input), at: id as i64, full, until: 99, can_answer: true, why: None, judge: None, kind, questions, always: None, agent: format!("a{id}") }
    }

    #[test]
    fn late_news_does_not_wipe_a_new_request() {
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go" })), 1);
        // Claude asks for the second edit while the first one's news is on its way.
        let (first, second) = (json!({ "file_path": "a.rs", "old_string": "1", "new_string": "2" }), json!({ "file_path": "a.rs", "old_string": "3", "new_string": "4" }));
        m.get_mut("s1").unwrap().add_ask(ask(1, "Edit", &second), 2);
        apply(&mut m, &ev("PostToolUse", json!({ "tool_name": "Edit", "tool_input": first })), 3);
        assert_eq!((m["s1"].state.as_str(), m["s1"].ask.is_some()), ("waiting", true));
        // Another of its agents did the same: this one still asks.
        apply(&mut m, &ev("PostToolUse", json!({ "tool_name": "Edit", "tool_input": second, "agent_id": "a9" })), 3);
        assert!(m["s1"].ask.is_some());
        // Its own news means it was answered elsewhere.
        apply(&mut m, &ev("PostToolUseFailure", json!({ "tool_name": "Edit", "tool_input": second, "agent_id": "a1" })), 4);
        assert_eq!((m["s1"].state.as_str(), m["s1"].ask.is_some()), ("working", false));
        // One the notch can't answer any more ends with the next tool.
        let mut old = ask(2, "Bash", &json!({ "command": "ls" }));
        old.can_answer = false;
        m.get_mut("s1").unwrap().add_ask(old, 5);
        apply(&mut m, &ev("PostToolUse", json!({ "tool_name": "Read", "tool_input": {} })), 6);
        assert!(m["s1"].ask.is_none());
    }

    #[test]
    fn requests_from_one_session_wait_in_line() {
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go" })), 1);
        let a = m.get_mut("s1").unwrap();
        for (id, cmd) in [(1, "one"), (2, "two"), (3, "three")] {
            a.add_ask(ask(id, "Bash", &json!({ "command": cmd })), id as i64);
        }
        let shown = |a: &Agent| a.ask.as_ref().map(|k| k.id);
        assert_eq!(shown(a), Some(1));
        // The second ends behind the scenes, the first is answered.
        assert!(!a.drop_asks(|k| k.id == 2, 5));
        assert_eq!(shown(a), Some(1));
        assert!(!a.drop_asks(|k| k.id == 1, 6));
        assert_eq!((shown(a), a.state.as_str(), a.note.as_deref()), (Some(3), "waiting", Some("Allow Bash?")));
        // One that can still be answered goes before one that ran out.
        a.ask.as_mut().unwrap().can_answer = false;
        a.add_ask(ask(4, "Bash", &json!({ "command": "four" })), 7);
        assert_eq!(shown(a), Some(4));
        assert!(!a.drop_asks(|k| k.id == 4, 8));
        assert_eq!(shown(a), Some(3));
        assert!(a.drop_asks(|k| k.id == 3, 9));
        // The same agent asking again later: the first was probably allowed
        // in the terminal, so the new one is in front. Its news ends it.
        a.add_ask(ask(6, "Bash", &json!({ "command": "six" })), 10);
        a.add_ask(Ask { id: 7, at: 20, ..ask(6, "Bash", &json!({ "command": "seven" })) }, 20);
        assert_eq!((shown(a), a.queued.len()), (Some(7), 1));
        apply(&mut m, &ev("PostToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "six" }, "agent_id": "a6" })), 20);
        let a = m.get_mut("s1").unwrap();
        assert_eq!((shown(a), a.queued.len()), (Some(7), 0));
        assert!(a.drop_asks(|k| k.id == 7, 10));
        // Tools side by side: each of its requests waits for an answer.
        a.add_ask(ask(6, "Read", &json!({ "file_path": "/a" })), 10);
        a.add_ask(Ask { id: 7, ..ask(6, "Read", &json!({ "file_path": "/b" })) }, 10);
        assert_eq!((shown(a), a.queued.len()), (Some(6), 1));
        assert!(!a.drop_asks(|k| k.id == 6, 10));
        assert_eq!(shown(a), Some(7));
        assert!(a.drop_asks(|k| k.id == 7, 10));
        // The turn's end waits for an agent in the background that still asks.
        a.add_ask(ask(5, "Bash", &json!({ "command": "five" })), 10);
        assert!(apply(&mut m, &ev("Stop", json!({})), 11).is_none());
        assert_eq!(m["s1"].state, "waiting");
        // Another one finishing starts a turn, which isn't the user's.
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "<task-notification>\n<task-id>a73c</task-id>" })), 12);
        assert_eq!((m["s1"].state.as_str(), m["s1"].ask.is_some(), m["s1"].prompt.as_deref()), ("waiting", true, Some("go")));
        // The main agent's own request ends with its turn.
        let a = m.get_mut("s1").unwrap();
        assert!(a.drop_asks(|_| true, 13));
        a.add_ask(Ask { agent: String::new(), ..ask(8, "Bash", &json!({ "command": "eight" })) }, 13);
        assert!(apply(&mut m, &ev("Stop", json!({})), 14).is_some());
        assert!(m["s1"].ask.is_none());
    }

    #[test]
    fn a_command_in_another_folder_says_so() {
        // Codex 0.180.0 sends the command's folder as "cwd".
        assert_eq!(elsewhere("/code/shop", &json!({ "cwd": "/tmp" })), Some("/tmp"));
        assert_eq!(elsewhere("/code/shop", &json!({ "cwd": "/code/shop" })), None);
        assert_eq!(elsewhere("/code/shop", &json!({})), None);
    }

    #[test]
    fn a_command_shows_all_it_would_do() {
        let full = |v: Value| review("Bash", &v).unwrap();
        assert_eq!(full(json!({ "command": "npm test", "description": "Test", "timeout": 5, "dangerouslyDisableSandbox": false })), "npm test");
        assert_eq!(full(json!({ "command": "npm test", "dangerouslyDisableSandbox": true })), "npm test\n\nRuns outside the sandbox");
        assert_eq!(full(json!({ "command": "npm test", "sandbox_permissions": "require_escalated" })), "npm test\n\nRuns outside the sandbox");
        assert_eq!(full(json!({ "command": "ls", "workdir": "/etc" })), "ls\n\nworkdir: /etc");
        // Shown the other way round, or not at all, by the letters in it.
        assert_eq!(full(json!({ "command": "rm \u{202e}txt.a\u{200b}\r\u{1b}[2K" })), "rm \\u{202e}txt.a\\u{200b}\\u{d}\\u{1b}[2K");
        assert_eq!(full(json!({ "command": "echo नमस्ते 👩‍💻\r\n\tls" })), "echo नमस्ते 👩‍💻\n\tls");
    }

    #[test]
    fn a_turn_stopped_with_esc_is_not_working() {
        // As Claude Code 2.1.357 writes it, with its own lines after it.
        let stop = r#"{"isSidechain":false,"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]},"timestamp":"2026-12-23T09:41:53.522Z"}"#;
        let rest = r#"{"type":"mode","mode":"normal"}"#;
        let at = chrono::DateTime::parse_from_rfc3339("2026-12-23T09:41:53Z").unwrap().timestamp();
        let text = format!("{stop}\n{rest}\n");
        assert!(interrupted(&text, at - 30));
        // Left over from the turn before.
        assert!(!interrupted(&text, at + 1));
        let on = r#"{"isSidechain":false,"type":"user","message":{"role":"user","content":"go on"},"timestamp":"2026-12-23T09:42:00Z"}"#;
        assert!(!interrupted(&format!("{text}{on}"), at - 30));

        let path = std::env::temp_dir().join(format!("aru-transcript-{}.jsonl", std::process::id()));
        fs::write(&path, &text).unwrap();
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go", "transcript_path": path })), at - 30);
        apply(&mut m, &ev("PostToolUse", json!({ "transcript_path": path })), at - 5);
        let (m, mut read) = (Mutex::new(m), HashMap::new());
        assert!(catch_up(&m, &mut read, at + 2));
        assert_eq!(lock(&m)["s1"].state, "ready");
        assert!(!catch_up(&m, &mut read, at + 6));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_session_whose_process_died_goes_away() {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--list").stdout(std::process::Stdio::null()).spawn().unwrap();
        let gone = Host { pid: child.id(), started: 1 };
        child.wait().unwrap();
        let mut m = HashMap::new();
        apply(&mut m, &ev("UserPromptSubmit", json!({ "prompt": "go" })), 1);
        let m = Mutex::new(m);
        // Not known where it runs: nothing to go by.
        assert!(!catch_up(&m, &mut HashMap::new(), 2));
        lock(&m).get_mut("s1").unwrap().host = Some(gone);
        assert!(catch_up(&m, &mut HashMap::new(), 3));
        assert!(lock(&m).is_empty());
    }

    #[test]
    fn describes_tools() {
        assert_eq!(describe("Bash", &json!({ "command": "npm test\n--watch" })), "npm test");
        assert_eq!(describe("Edit", &json!({ "file_path": "/a/b.rs", "old_string": "x" })), "/a/b.rs");
        assert_eq!(describe("mcp__x__y", &json!({ "description": "Do it" })), "Do it");
        assert_eq!(describe("Odd", &json!({})), "");
        let patch = json!({ "command": "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-x\n+y\n*** End Patch" });
        assert_eq!(describe("apply_patch", &patch), "Update File: src/a.rs");
        assert!(review("apply_patch", &patch).unwrap().contains("-x\n+y"));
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
        let all = review("Edit", &json!({ "file_path": "/a/b.rs", "old_string": "x", "new_string": "y", "replace_all": true })).unwrap();
        assert_eq!(all, "/a/b.rs\n\nEverywhere in the file:\n- x\n+ y");
        assert_eq!(review("Read", &json!({ "file_path": "/a", "offset": 40, "limit": 20 })).as_deref(), Some("/a\n\n20 lines from line 40"));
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

    /// Connections that never prove themselves, or send a byte now and then,
    /// can't keep a hook out.
    #[test]
    fn slow_connections_make_room() {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let pair = || {
            let far = TcpStream::connect(l.local_addr().unwrap()).unwrap();
            (l.accept().unwrap().0, far)
        };
        let slow: Vec<_> = (0..UNPROVED_MAX).map(|_| pair()).collect();
        let held: Vec<_> = slow.iter().map(|(near, _)| Unproved::enter(near).unwrap()).collect();
        let (near, _far) = pair();
        let new = Unproved::enter(&near).unwrap();
        assert_eq!((&slow[0].0).read(&mut [0; 8]).unwrap(), 0, "the oldest is hung up on");
        assert_eq!(lock(&UNPROVED).len(), UNPROVED_MAX);
        drop((held, new));
        assert!(lock(&UNPROVED).is_empty());

        let (near, mut far) = pair();
        let started = Instant::now();
        std::thread::spawn(move || while far.write_all(b"G").is_ok() { std::thread::sleep(Duration::from_millis(50)) });
        assert!(read_request(&mut Until(&near, started + Duration::from_millis(300))).is_none());
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn parses_http_post() {
        let raw = b"POST /claude HTTP/1.1\r\nHost: x\r\nX-Aru-Token: abc\r\nContent-Length: 2\r\n\r\n{}";
        let (path, h, body) = read_request(&mut &raw[..]).unwrap();
        assert_eq!(path, "/claude");
        assert_eq!(h["x-aru-token"], "abc");
        assert_eq!(body, b"{}");
        // A line with no end is refused, not read for ever.
        assert!(read_request(&mut std::io::repeat(b'a')).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_reads_the_token() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("aru-token-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let t = token(&dir);
        let f = token_file(&dir);
        let mode = || fs::metadata(&f).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(), 0o600);
        // One made by an older Aru is kept, and closed off.
        fs::set_permissions(&f, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(token(&dir), t);
        assert_eq!(mode(), 0o600);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_plugin_of_an_older_aru_still_counts() {
        let dir = std::env::temp_dir().join(format!("aru-old-token-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let old = "o".repeat(40);
        let sent = HashMap::from([("x-aru-token".to_string(), old.clone())]);
        // Nobody who never had it gets it, and saying nothing isn't enough.
        let new = Secrets::read(&dir);
        assert!(!dir.join("agents.token").exists());
        assert!(!new.old_plugin(Who::OpenCode, &sent) && !new.old_plugin(Who::OpenCode, &HashMap::new()));
        fs::write(dir.join("agents.token"), &old).unwrap();
        let both = Secrets::read(&dir);
        assert!(both.token == new.token && both.token != old);
        assert!(both.old_plugin(Who::OpenCode, &sent) && both.old_plugin(Who::Kilo, &sent));
        assert!(!both.old_plugin(Who::Claude, &sent) && !both.old_plugin(Who::Kilo, &HashMap::new()));
        fs::remove_dir_all(&dir).unwrap();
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
        assert_eq!(o["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], READING_HOLD + 20);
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
        respond(&mut srv, "200 OK", &decision_message(false, &judge::denial(d)));
        assert!(acked(&mut srv));
        let body = t.join().unwrap();
        assert!(!body.contains("/private/example"));
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert_eq!(v["hookSpecificOutput"]["decision"]["message"], judge::denial(d));
        assert!(judge::denial(d).contains(d.reason));
    }

    #[test]
    fn auto_outlives_a_shortened_history_but_not_the_session() {
        let ends = |name: &str, source: &str| ends_session(&serde_json::json!({ "hook_event_name": name, "source": source, "cwd": "/elsewhere" }));
        assert!(ends("SessionEnd", "") && ends("SessionStart", "startup") && ends("SessionStart", "resume") && ends("SessionStart", "clear"));
        assert!(!ends("SessionStart", "compact") && !ends("PreToolUse", "") && !ends("UserPromptSubmit", ""));
    }

    #[test]
    fn always_allow_hands_back_the_rule_as_it_came() {
        let rule = serde_json::json!([{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm test *" }], "behavior": "allow", "destination": "localSettings" }]);
        let v: Value = serde_json::from_str(&always_json(rule.clone())).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"], serde_json::json!({ "behavior": "allow", "updatedPermissions": rule }));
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

    fn asked() -> Value {
        json!({ "questions": [
            { "question": "Which database?", "header": "DB", "multiSelect": false, "options": [{ "label": "Postgres", "description": "big" }, { "label": "SQLite", "description": "small" }] },
            { "question": "Which extras?", "header": "Extras", "multiSelect": true, "options": [{ "label": "Auth", "description": "a" }, { "label": "CI", "description": "b" }] }
        ] })
    }

    #[test]
    fn questions_go_back_with_their_answers() {
        let input = asked();
        let (kind, _, q) = card("AskUserQuestion", &input).unwrap();
        assert_eq!((kind, q.len(), q[1].multi, q[0].options[1].label.as_str()), (Kind::Question, 2, true, "SQLite"));
        assert_eq!(describe("AskUserQuestion", &input), "Which database?");
        let mut a = HashMap::from([("Which database?".to_string(), vec!["SQLite".to_string()])]);
        assert!(question_json(&input, &a).is_err(), "one question is still open");
        a.insert("Which extras?".into(), vec!["  ".into()]);
        assert!(question_json(&input, &a).is_err(), "blank is not an answer");
        a.insert("Which extras?".into(), vec!["Auth".into(), "my own idea".into()]);
        let v: Value = serde_json::from_str(&question_json(&input, &a).unwrap()).unwrap();
        let d = &v["hookSpecificOutput"]["decision"];
        assert_eq!(d["behavior"], "allow");
        assert_eq!(d["updatedInput"]["questions"], input["questions"], "the questions go back untouched");
        assert_eq!(d["updatedInput"]["answers"], json!({ "Which database?": "SQLite", "Which extras?": "Auth, my own idea" }));
        // Two questions with the same text can't be told apart: Claude asks.
        let twice = json!({ "questions": [input["questions"][0], input["questions"][0]] });
        assert!(card("AskUserQuestion", &twice).is_none());
        assert!(card("AskUserQuestion", &json!({ "questions": [] })).is_none());
        assert!(card("AskUserQuestion", &json!({})).is_none());
    }

    #[test]
    fn plans_start_or_go_back_with_a_note() {
        let input = json!({ "plan": "# Add login\n\n1. Form", "planFilePath": "/p.md" });
        let (kind, full, _) = card("ExitPlanMode", &input).unwrap();
        assert_eq!((kind, full.as_str()), (Kind::Plan, "# Add login\n\n1. Form"));
        assert_eq!(describe("ExitPlanMode", &input), "Add login");
        let d = |c, note| serde_json::from_str::<Value>(&plan_json(&input, c, note)).unwrap()["hookSpecificOutput"]["decision"].clone();
        // Claude Code ignores an "allow" for a plan that has no updatedInput.
        assert_eq!(d(PlanChoice::Ask, ""), json!({ "behavior": "allow", "updatedInput": input }));
        assert_eq!(d(PlanChoice::Edits, "")["updatedPermissions"][0]["mode"], "acceptEdits");
        assert_eq!(d(PlanChoice::Keep, " use SQLite ")["message"], "The user wants to change the plan: use SQLite");
        assert_eq!(d(PlanChoice::Keep, "")["behavior"], "deny");
        assert!(card("ExitPlanMode", &json!({ "plan": "x".repeat(PLAN_MAX + 1) })).is_none());
        assert!(card("ExitPlanMode", &json!({})).is_none());
    }

    #[test]
    fn codex_command_reads_the_same_in_any_shell() {
        assert_eq!(codex_command("C:\\Users\\me\\AppData\\Local\\Aru\\aru.exe", true), "C:\\Users\\me\\AppData\\Local\\Aru\\aru.exe --aru-codex-hook");
        assert_eq!(codex_command("C:\\Users\\Jo O'Neil\\aru.exe", true), "& 'C:\\Users\\Jo O''Neil\\aru.exe' --aru-codex-hook");
        assert_eq!(codex_command("/usr/bin/aru", false), "[ ! -x '/usr/bin/aru' ] || /usr/bin/aru --aru-codex-hook");
        assert_eq!(codex_command("/Applications/My Apps/aru", false), "[ ! -x '/Applications/My Apps/aru' ] || '/Applications/My Apps/aru' --aru-codex-hook");
        assert_eq!(codex_command("/tmp/$(x)/aru", false), "[ ! -x '/tmp/$(x)/aru' ] || '/tmp/$(x)/aru' --aru-codex-hook");
        // What 0.3.42 wrote is still fine: Codex would ask to trust a new one.
        let mut old = json!({ "hooks": {} });
        install_codex_hooks(old.as_object_mut().unwrap(), "/usr/bin/aru", false).unwrap();
        for ev in CODEX_EVENTS {
            old["hooks"][ev][0]["hooks"][0]["command"] = "/usr/bin/aru --aru-codex-hook".into();
        }
        assert!(codex_hooks_current(&old, "/usr/bin/aru", false));
    }

    /// Aru deleted, its hooks still there: Claude Code said "hook failed"
    /// under every message (0.3.42).
    #[cfg(unix)]
    #[test]
    fn hooks_are_quiet_once_aru_is_deleted() {
        let run = |command: &str| std::process::Command::new("sh").args(["-c", command]).output().unwrap();
        let of = |exe: &str| claude_hook(exe, 10, false)["command"].as_str().unwrap().to_string();
        for command in [of("/gone/it's/aru"), codex_command("/gone/it's/aru", false)] {
            let out = run(&command);
            assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{command}: {out:?}");
        }
        let there = run(&of("/bin/echo"));
        assert_eq!(String::from_utf8_lossy(&there.stdout), "--aru-hook\n");
    }

    /// Windows takes the Store build away without running anything of Aru's.
    #[test]
    fn store_hooks_are_quiet_once_aru_is_gone() {
        let hook = claude_hook(r"C:\Users\Jo Li\AppData\Local\Microsoft\WindowsApps\aru.exe", 10, true);
        assert!(hook["command"].as_str().unwrap().ends_with(r"\System32\cmd.exe"));
        let line = hook["args"][2].as_str().unwrap();
        assert!(line.ends_with("& exit 0") && !line.contains('"'), "{line}");
        assert!(is_ours(&hook));
        let own = claude_hook(r"C:\Users\Jo Li\AppData\Local\Aru\aru.exe", 10, true);
        assert_eq!(own["args"], json!(["--aru-hook"]));

        let exe = r"C:\Users\me\AppData\Local\Microsoft\WindowsApps\aru.exe";
        let codex = codex_command(exe, true);
        assert!(codex.ends_with(&format!(r"\System32\cmd.exe /d /c if exist {exe} {exe} --aru-codex-hook")), "{codex}");
        let spaced = codex_command(r"C:\Users\Jo Li\AppData\Local\Microsoft\WindowsApps\aru.exe", true);
        assert!(spaced.starts_with("if (Test-Path"), "{spaced}");
        // One without the look is replaced.
        let mut v = json!({});
        install_codex_hooks(v.as_object_mut().unwrap(), exe, true).unwrap();
        assert!(codex_hooks_current(&v, exe, true));
        v["hooks"]["SessionStart"][0]["hooks"][0]["command"] = codex_plain(exe, true).into();
        assert!(!codex_hooks_current(&v, exe, true));
    }

    #[test]
    fn codex_hooks_leave_others_where_they_are() {
        let mine = json!({ "hooks": [{ "type": "command", "command": "mine.sh" }] });
        let mut v = json!({ "hooks": { "PermissionRequest": [mine] } });
        install_codex_hooks(v.as_object_mut().unwrap(), "/usr/bin/aru", false).unwrap();
        assert_eq!(v["hooks"]["PermissionRequest"][0], mine);
        assert_eq!(v["hooks"]["PermissionRequest"][1]["hooks"][0]["timeout"], CODEX_TIMEOUT);
        assert!(codex_hooks_current(&v, "/usr/bin/aru", false));
        assert!(!codex_hooks_current(&v, "/opt/aru", false));
        // The user added one after ours: still current, so nothing moves.
        v["hooks"]["PermissionRequest"].as_array_mut().unwrap().push(mine.clone());
        assert!(codex_hooks_current(&v, "/usr/bin/aru", false));
        remove_hooks(v.as_object_mut().unwrap());
        assert_eq!(v, json!({ "hooks": { "PermissionRequest": [mine, mine] } }));
        assert!(!codex_hooks_current(&json!({}), "/usr/bin/aru", false));
    }

    #[test]
    fn codex_rows_join_logs_and_hooks() {
        let mut hooked = HashMap::new();
        let ev = |name: &str| json!({ "session_id": "c1", "cwd": "/code/api", "hook_event_name": name, "prompt": "add a test" });
        apply_for(&mut hooked, "codex", &ev("UserPromptSubmit"), 100);
        let mut log = hooked["c1"].clone();
        log.prompt = None;
        log.updated = 90;
        let row = |log: &Agent, hooked: &HashMap<String, Agent>| merge_hooked(vec![log.clone()], hooked.clone(), 130);
        let r = row(&log, &hooked);
        assert_eq!((r.len(), r[0].tool.as_str(), r[0].prompt.as_deref(), r[0].state.as_str()), (1, "codex", Some("add a test"), "working"));
        // A request shows as "needs you" until Codex's turn ends after it.
        let a = hooked.get_mut("c1").unwrap();
        a.state = "waiting".into();
        a.ask = Some(Ask { id: 1, tool: "Bash".into(), detail: "ls".into(), at: 110, full: "ls".into(), until: 155, can_answer: true, why: None, judge: None, kind: Kind::Tool, questions: vec![], always: None, agent: String::new() });
        assert_eq!(row(&log, &hooked)[0].state, "waiting");
        log.state = "done".into();
        log.since = 105;
        assert!(row(&log, &hooked)[0].ask.is_some(), "that turn ended before the request");
        log.since = 120;
        let r = row(&log, &hooked);
        assert_eq!((r[0].state.as_str(), r[0].ask.is_none()), ("done", true));
        // No log yet: the hook's word is enough, for a while.
        assert_eq!(merge_hooked(vec![], hooked.clone(), 9_000).len(), 1, "it still asks");
        hooked.get_mut("c1").unwrap().ask = None;
        assert_eq!(merge_hooked(vec![], hooked.clone(), 130).len(), 1);
        assert!(merge_hooked(vec![], hooked, 9_000).is_empty());
    }

    #[test]
    fn a_question_from_a_hook_shows_until_the_turn_moves_on() {
        let mut hooked = HashMap::new();
        let ask = json!({ "session_id": "s", "cwd": "/code/shop", "hook_event_name": "Notification", "notification_type": "elicitation_dialog", "message": "Which one?" });
        let alert = apply_for(&mut hooked, "opencode", &ask, 100);
        assert_eq!(alert, Some(("OpenCode needs you · shop".into(), "Which one?".into())));
        let log = |state: &str, since: i64| Agent { id: "s".into(), tool: "opencode".into(), state: state.into(), prompt: Some("fix it".into()), since, ..Agent::default() };
        let row = |log: Agent, hooked: &HashMap<String, Agent>| merge_hooked(vec![log], hooked.clone(), 130).remove(0);
        let r = row(log("working", 90), &hooked);
        assert_eq!((r.state.as_str(), r.note.as_deref(), r.prompt.as_deref()), ("waiting", Some("Which one?"), Some("fix it")));
        assert_eq!(row(log("done", 120), &hooked).state, "done", "stopped in OpenCode");
        apply_for(&mut hooked, "opencode", &json!({ "session_id": "s", "cwd": "/code/shop", "hook_event_name": "PostToolUse" }), 110);
        assert_eq!(row(log("working", 90), &hooked).state, "working");
    }

    #[test]
    fn alerts_once_for_what_just_happened() {
        let a = |state: &str, since: i64, note: Option<&str>| Agent { id: "s".into(), tool: "copilot".into(), project: "shop".into(), state: state.into(), since, note: note.map(str::to_string), prompt: Some("fix it".into()), ..Agent::default() };
        let none = HashMap::new();
        let titles = |b: &[Agent], n: Agent, hooked: &HashMap<String, Agent>| news(b, &[n], hooked, 100).into_iter().map(|x| (x.0, x.1, x.2)).collect::<Vec<_>>();
        assert_eq!(titles(&[a("working", 50, None)], a("done", 98, None), &none), [("agent", "Copilot finished · shop".to_string(), "fix it".to_string())]);
        assert!(titles(&[a("done", 98, None)], a("done", 98, None), &none).is_empty(), "only once");
        assert!(titles(&[], a("done", 40, None), &none).is_empty(), "old news");
        assert!(titles(&[], a("done", 98, Some("Stopped")), &none).is_empty(), "the user stopped it");
        assert!(titles(&[], a("working", 98, None), &none).is_empty());
        let asks = a("waiting", 98, Some("Wants to run a command"));
        assert_eq!(titles(&[], asks.clone(), &none)[0].0, "agent-ask");
        let was_on_the_notch = HashMap::from([("s".to_string(), Agent { updated: 97, ..a("working", 97, None) })]);
        assert!(titles(&[], asks, &was_on_the_notch).is_empty());
    }

    #[test]
    fn each_agent_gets_its_own_words() {
        assert!(Who::Claude.decision(true).contains("hookSpecificOutput"));
        assert_eq!(Who::Copilot.decision(true), r#"{"behavior":"allow"}"#);
        assert!(Who::Copilot.decision(false).contains(r#""behavior":"deny""#));
        assert_eq!((Who::OpenCode.decision(true), Who::OpenCode.decision(false)), (r#"{"reply":"once"}"#.into(), r#"{"reply":"reject"}"#.into()));
        for w in Who::ALL {
            assert_ne!(w.name(), "Agent");
            assert_eq!(crate::features::agent(w.id()), format!("track.agents.{}", w.id()));
        }
    }
}
