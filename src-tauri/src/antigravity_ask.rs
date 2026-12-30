//! Allow and Deny for Antigravity, from the notch.
//!
//! Antigravity has a hook that runs before every tool it uses
//! (antigravity.google/docs/hooks), not one for when it asks. A hook that
//! says `auto_approve` answers the question before it's asked; one that says
//! nothing leaves it to Antigravity. So Aru has to know which tools would be
//! asked about, or the notch would ask about everything. What a conversation
//! may do is in its own database, next to each model call, along with the
//! user's rules. Whenever that doesn't make it certain that Antigravity asks,
//! Aru says nothing and Antigravity carries on as if there were no hook.
//!
//! The rules the user wrote still count: `auto_approve` doesn't get past a
//! "deny" or "ask" rule, strict mode or a protected file like `.env`.
//!
//! Checked against Antigravity CLI 1.6.4.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::agent_apps::{open, ANTIGRAVITY_HOMES};
use crate::antigravity::{fields, home, int, sub, Val};

pub const HOOK_FLAG: &str = "--aru-antigravity-hook";
/// Aru's group in Antigravity's hooks.json.
const GROUP: &str = "aru";
/// The tools Antigravity can ask about. Reading files is left out: it's by far
/// the most common, and hardly ever asked about.
const TOOLS: &str = "run_command|call_mcp_tool|mcp_.*|write_file|edit_file";
/// Longer than the notch ever waits.
const TIMEOUT: u64 = 320;

// -------------------------------------------------- what it would ask about

/// What a conversation may do without asking.
#[derive(Debug, Clone, Default, PartialEq)]
struct Rules {
    /// It asks at all: not in "always proceed", nor where a sandbox decides.
    asks: bool,
    /// It asks before each change to a file in the project too. False in
    /// "accept edits" mode, and when that can't be told.
    edits: bool,
    /// `command(git)`, `mcp(server/tool)`, ... that need no question.
    allow: Vec<String>,
    /// Rules to always ask or refuse. Antigravity keeps to those itself.
    hard: Vec<String>,
}

fn texts<'a>(message: &'a [u8], field: u64) -> impl Iterator<Item = String> + 'a {
    fields(message).into_iter().filter_map(move |(n, v)| match v {
        Val::Bytes(b) if n == field => String::from_utf8(b.to_vec()).ok(),
        _ => None,
    })
}

/// Follow a path of field numbers into a message.
fn at<'a>(message: &'a [u8], path: &[u64]) -> Option<&'a [u8]> {
    path.iter().try_fold(message, |m, n| sub(&fields(m), *n))
}

impl Rules {
    /// From a model call's record: how it was set up. Field numbers found by
    /// comparing conversations with each setting on and off.
    fn of_call(data: &[u8]) -> Option<Self> {
        let setup = at(data, &[3, 13])?;
        let shell = at(setup, &[8])?;
        // 1: ask first. 3: always proceed.
        let policy = int(&fields(at(shell, &[3])?), 6);
        let sandboxed = int(&fields(shell), 15) != 0;
        let user = at(setup, &[42, 2]).unwrap_or_default();
        Some(Self { asks: policy == 1 && !sandboxed, edits: false, allow: texts(user, 1).collect(), hard: texts(user, 2).chain(texts(user, 3)).collect() })
    }

    /// "Always allow in this conversation", kept with the request it answered.
    fn add_granted(&mut self, step: &[u8]) {
        let Some(asked) = at(step, &[147]) else { return };
        for (n, v) in fields(asked) {
            let (2, Val::Bytes(answer)) = (n, v) else { continue };
            for (_, v) in fields(answer) {
                if let Val::Bytes(b) = v {
                    self.allow.extend(at(b, &[4]).into_iter().flat_map(|g| texts(g, 1)));
                }
            }
        }
    }

    /// Rules saved since the turn began.
    fn add_saved(&mut self, settings: &Value) {
        let list = |k: &str| settings["permissions"][k].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
        self.allow.extend(list("allow"));
        self.hard.extend(list("ask"));
        self.hard.extend(list("deny"));
    }

    fn read(conn: &Connection) -> Option<Self> {
        let data: Vec<u8> = conn.query_row("SELECT data FROM gen_metadata ORDER BY idx DESC LIMIT 1", [], |r| r.get(0)).ok()?;
        let mut rules = Self::of_call(&data)?;
        let mut st = conn.prepare("SELECT step_payload FROM steps WHERE instr(step_payload, CAST('command(' AS BLOB)) OR instr(step_payload, CAST('mcp(' AS BLOB)) OR instr(step_payload, CAST('_file(' AS BLOB))").ok()?;
        for step in st.query_map([], |r| r.get::<_, Vec<u8>>(0)).ok()?.flatten() {
            rules.add_granted(&step);
        }
        Some(rules)
    }

    /// Whether Antigravity is sure to ask before this tool, and would take
    /// the notch's word for it.
    fn would_ask(&self, tool: &str, args: &Value, folders: &[&str], home: &Path) -> bool {
        if !self.asks {
            return false;
        }
        let of = |rules: &[String], kind: &str| rules.iter().filter_map(|r| Some(r.strip_prefix(kind)?.strip_prefix('(')?.strip_suffix(')')?.to_string())).collect::<Vec<_>>();
        match tool {
            "run_command" => {
                let Some(line) = args["CommandLine"].as_str() else { return false };
                let parts = commands(line);
                let covers = |rules: &[String], part: &str| rules.iter().any(|r| covers(r, part));
                let (allow, hard) = (of(&self.allow, "command"), of(&self.hard, "command"));
                !parts.iter().any(|p| covers(&hard, p)) && (allow.is_empty() || parts.iter().any(|p| !covers(&allow, p)))
            }
            "write_file" | "edit_file" => {
                let asked = args["Path"].as_str().and_then(|p| place(p, folders, home)).is_some_and(|w| w == Place::Outside || self.edits);
                // "Always allow non-workspace access" is one of these.
                let rules = [&self.allow, &self.hard].into_iter().any(|r| !of(r, "write_file").is_empty() || !of(r, "read_file").is_empty());
                asked && !rules
            }
            _ => {
                let target = match (tool, args["ServerName"].as_str(), args["ToolName"].as_str()) {
                    ("call_mcp_tool", Some(server), Some(name)) => format!("{server}/{name}"),
                    // Its name joins server and tool with "_", which either can have too.
                    (t, ..) if t.starts_with("mcp_") => t[4..].to_string(),
                    _ => return false,
                };
                let same = |r: &String| {
                    let r = r.strip_suffix("/*").unwrap_or(r);
                    r == "*" || r.starts_with("regex:") || target.replace('/', "_").starts_with(&r.replace('/', "_"))
                };
                !of(&self.allow, "mcp").iter().chain(&of(&self.hard, "mcp")).any(same)
            }
        }
    }
}

/// The commands in a line of shell, one by one. Each needs a rule of its own.
fn commands(line: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        let part = parts.last_mut().expect("never empty");
        match (quote, c) {
            (Some(q), _) => {
                part.push(c);
                if c == q {
                    quote = None;
                }
            }
            (None, '\\') => {
                part.push(c);
                part.extend(chars.next());
            }
            (None, '"' | '\'') => {
                part.push(c);
                quote = Some(c);
            }
            (None, ';' | '&' | '|' | '\n') => parts.push(String::new()),
            _ => part.push(c),
        }
    }
    let kept = parts.iter().filter_map(|p| {
        // `do git status` is `git status`; `A=1 git status` too.
        let own = |w: &&str| matches!(*w, "do" | "then" | "else" | "if" | "while" | "until" | "!" | "{" | "(") || w.split_once('=').is_some_and(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_'));
        let words: Vec<&str> = p.split_whitespace().skip_while(own).collect();
        // Nothing to ask about on their own.
        (!matches!(words.first(), None | Some(&("cd" | "for" | "done" | "fi" | "}" | ")")))).then(|| words.join(" "))
    });
    kept.collect()
}

/// Whether a `command(...)` rule can be about this command: it starts with
/// the same words. One that isn't plain words counts as "maybe".
fn covers(rule: &str, command: &str) -> bool {
    let rule = rule.split_whitespace().collect::<Vec<_>>();
    rule.first().is_none_or(|w| w.starts_with("regex:") || *w == "*") || command.split(' ').collect::<Vec<_>>().starts_with(&rule)
}

#[derive(Debug, PartialEq)]
enum Place {
    Project,
    Outside,
}

/// Whether a file is in one of the conversation's folders, or elsewhere among
/// the user's. None for temporary files, which need no question, and for
/// Antigravity's own and hidden ones, which can't be answered from here.
fn place(path: &str, folders: &[&str], home: &Path) -> Option<Place> {
    let plain = |p: &str| {
        let p = p.replace('\\', "/").trim_end_matches('/').to_string();
        if cfg!(any(windows, target_os = "macos")) { p.to_lowercase() } else { p }
    };
    let file = plain(path);
    let within = |dir: &str| file.strip_prefix(dir).filter(|r| r.starts_with('/'));
    let hidden = |rest: &str| rest.split('/').any(|part| part.starts_with('.'));
    let temp = plain(&std::env::temp_dir().to_string_lossy());
    if within(&temp).is_some() || within("/tmp").is_some() || within("/private/tmp").is_some() {
        return None;
    }
    if let Some(rest) = folders.iter().find_map(|f| within(&plain(f))) {
        return (!hidden(rest)).then_some(Place::Project);
    }
    let rest = within(&plain(&home.to_string_lossy()))?;
    (!hidden(rest) && !folders.is_empty()).then_some(Place::Outside)
}

/// Whether changes to the project's files are asked about, going by the log
/// the terminal version keeps: the only place its mode is written down
/// (Shift+Tab, `--mode`, settings.json). False without a log that says so:
/// the desktop app has none, and shows its changes for review instead.
fn asks_for_edits(root: &Path, id: &str) -> bool {
    let mut logs: Vec<_> = std::fs::read_dir(root.join("log"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let known = f.metadata().ok()?;
            (known.is_file() && known.len() < 32 << 20).then(|| (known.modified().ok(), f.path()))
        })
        .collect();
    logs.sort_by(|a, b| b.cmp(a));
    let here = format!("Streaming conversation {id}");
    // The newest that has this conversation open.
    let Some(log) = logs.iter().take(8).filter_map(|(_, p)| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).find(|l| l.contains(&here)) else { return false };
    let since = log.rfind("SetCycleMode called:").map_or(&log[..], |i| &log[i..]);
    !since.contains("accept-edits")
}

/// The conversation's database, and the folder of the Antigravity it's from.
fn database(home: &Path, id: &str) -> Option<(PathBuf, PathBuf)> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    ANTIGRAVITY_HOMES.iter().map(|d| home.join(".gemini").join(d)).map(|root| (root.join("conversations").join(format!("{id}.db")), root)).find(|(db, _)| db.is_file())
}

fn rules(home: &Path, id: &str, root_id: &str) -> Option<Rules> {
    // The hook can be here a moment before the model call is written down.
    for wait in [0, 100, 200, 400] {
        std::thread::sleep(Duration::from_millis(wait));
        let Some((db, root)) = database(home, id) else { continue };
        let Some(mut rules) = open(&db).and_then(|c| Rules::read(&c)) else { continue };
        if let Some(saved) = std::fs::read_to_string(root.join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()) {
            rules.add_saved(&saved);
        }
        rules.edits = asks_for_edits(&root, root_id);
        return Some(rules);
    }
    None
}

// --------------------------------------------------------------- the request

/// What Antigravity is about to do, in the shape of Claude Code's permission
/// request. None when it wouldn't ask, or that isn't certain.
pub fn request(ev: &Value) -> Option<Value> {
    request_in(&home()?, ev)
}

fn request_in(home: &Path, ev: &Value) -> Option<Value> {
    let id = ev["conversationId"].as_str()?;
    let tool = ev["toolCall"]["name"].as_str()?;
    let args = &ev["toolCall"]["args"];
    let folders: Vec<&str> = ev["workspacePaths"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    // Agents it started have conversations of their own. The board shows the
    // one the user is in.
    let root = ev["rootConversationId"].as_str().filter(|r| !r.is_empty()).unwrap_or(id);
    if !rules(home, id, root)?.would_ask(tool, args, &folders, home) {
        return None;
    }
    let (tool, input) = in_claudes_words(tool, args);
    Some(json!({
        "hook_event_name": "PermissionRequest",
        "session_id": crate::agent_apps::antigravity_id(root),
        "cwd": ev["cwd"].as_str().filter(|c| !c.is_empty()).or(folders.first().copied()).unwrap_or(""),
        "agent_id": if root == id { "" } else { id },
        "tool_name": tool,
        "tool_input": input,
    }))
}

/// The tool and its input as Claude Code would send them. One with anything
/// unexpected in it stays as it is, so the notch shows all of it.
fn in_claudes_words(tool: &str, args: &Value) -> (String, Value) {
    let empty = Map::new();
    let given = args.as_object().unwrap_or(&empty);
    let only = |keys: &[&str]| given.keys().all(|k| keys.contains(&k.as_str()));
    let edit = |e: &Value| Some(json!({ "old_string": e["Target"].as_str()?, "new_string": e["Replacement"].as_str()?, "replace_all": true }));
    let told = match tool {
        "run_command" if args["CommandLine"].is_string() => {
            let mut input = Map::new();
            for (k, v) in given {
                match k.as_str() {
                    "CommandLine" => input.insert("command".into(), v.clone()),
                    "toolSummary" => input.insert("description".into(), v.clone()),
                    "IsDaemon" => input.insert("run_in_background".into(), v.clone()),
                    "BypassSandbox" => input.insert("dangerouslyDisableSandbox".into(), v.clone()),
                    // How long it waits before it looks at something else.
                    "WaitMsBeforeAsync" | "NotificationTimeoutSeconds" => None,
                    _ => input.insert(k.clone(), v.clone()),
                };
            }
            Some((if cfg!(windows) { "PowerShell" } else { "Bash" }.to_string(), Value::Object(input)))
        }
        "write_file" if only(&["Path", "Content", "Overwrite"]) => Some(("Write".into(), json!({ "file_path": args["Path"], "content": args["Content"] }))),
        "edit_file" if only(&["Path", "Target", "Replacement"]) => edit(args).map(|mut e| {
            e["file_path"] = args["Path"].clone();
            ("Edit".into(), e)
        }),
        "edit_file" if only(&["Path", "Edits"]) => {
            let edits: Option<Vec<Value>> = args["Edits"].as_array().map(|l| l.iter().map(edit).collect()).unwrap_or(None);
            edits.map(|e| ("MultiEdit".into(), json!({ "file_path": args["Path"], "edits": e })))
        }
        "call_mcp_tool" if only(&["ServerName", "ToolName", "Arguments"]) => {
            Some((format!("{}/{}", args["ServerName"].as_str().unwrap_or("?"), args["ToolName"].as_str().unwrap_or("?")), args["Arguments"].clone()))
        }
        _ => None,
    };
    told.unwrap_or_else(|| (tool.to_string(), args.clone()))
}

/// The answer Antigravity reads from its hook.
pub fn answer(allow: bool) -> String {
    if allow { json!({ "decision": "auto_approve" }) } else { json!({ "decision": "deny", "reason": "Denied from the Aru notch." }) }.to_string()
}

// ------------------------------------------------------------------ the hook

/// The hook command: Antigravity runs it with sh, or cmd on Windows. With Aru
/// gone from the computer it does nothing.
fn command(exe: &str, windows: bool) -> String {
    if windows {
        let plain = exe.chars().all(|c| c.is_alphanumeric() || "/:._-\\~".contains(c));
        return if plain { format!("{exe} {HOOK_FLAG}") } else { format!("\"{exe}\" {HOOK_FLAG}") };
    }
    let exe = exe.replace('\'', "'\\''");
    format!("[ ! -x '{exe}' ] || '{exe}' {HOOK_FLAG}; exit 0")
}

fn group(exe: &str, windows: bool) -> Value {
    json!({ "PreToolUse": [{ "matcher": TOOLS, "hooks": [{ "type": "command", "command": command(exe, windows), "timeout": TIMEOUT }] }] })
}

fn hooks_path(home: &Path) -> PathBuf {
    home.join(".gemini").join("config").join("hooks.json")
}

/// Whether it has been run on this computer.
pub fn here() -> bool {
    home().is_some_and(|h| here_in(&h))
}

fn here_in(home: &Path) -> bool {
    ANTIGRAVITY_HOMES.iter().any(|d| home.join(".gemini").join(d).is_dir())
}

/// Add Aru's group to Antigravity's hooks.json. The others stay as they are.
pub fn connect(exe: &str) -> Result<(), String> {
    connect_in(&home().ok_or("home folder not found")?, exe, cfg!(windows))
}

fn connect_in(home: &Path, exe: &str, windows: bool) -> Result<(), String> {
    if !here_in(home) {
        return Err("Antigravity isn't set up on this computer yet. Install it, run it once, then try again.".into());
    }
    crate::usage::change_hooks(&hooks_path(home), "Antigravity", |hooks| {
        hooks.insert(GROUP.into(), group(exe, windows));
    })
}

pub fn disconnect() -> Result<(), String> {
    disconnect_in(&home().ok_or("home folder not found")?)
}

fn disconnect_in(home: &Path) -> Result<(), String> {
    crate::usage::change_hooks(&hooks_path(home), "Antigravity", |hooks| {
        hooks.shift_remove(GROUP);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_apps::testing::temp_home;

    fn v(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (n & 0x7f) as u8;
            n >>= 7;
            if n == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }
    fn num(field: u64, x: u64) -> Vec<u8> {
        [v(field << 3), v(x)].concat()
    }
    fn msg(field: u64, body: &[u8]) -> Vec<u8> {
        [v((field << 3) | 2), v(body.len() as u64), body.to_vec()].concat()
    }

    /// A model call's record, laid out as CLI 1.6.4 wrote it.
    fn call(policy: u64, sandbox: u64, user: &[(u64, &str)]) -> Vec<u8> {
        let shell = [num(1, 8192), msg(3, &[msg(4, b"cd"), num(6, policy), msg(9, b"ls")].concat()), num(15, sandbox)].concat();
        let own: Vec<u8> = user.iter().flat_map(|(kind, rule)| msg(*kind, rule.as_bytes())).collect();
        let access = [msg(1, &num(1, 1)), msg(2, &own), msg(3, &msg(3, b"command(*)"))].concat();
        msg(3, &msg(13, &[msg(8, &shell), msg(42, &access)].concat()))
    }
    /// A step the user answered with "always allow in this conversation".
    fn granted(rule: &str) -> Vec<u8> {
        let answer = msg(21, &[num(1, 1), msg(4, &msg(1, rule.as_bytes()))].concat());
        msg(147, &[msg(1, b"asked"), msg(2, &[msg(1, b"id"), num(2, 2), answer].concat())].concat())
    }
    fn runs(rules: &Rules, line: &str) -> bool {
        !rules.would_ask("run_command", &json!({ "CommandLine": line }), &["/home/me/shop"], Path::new("/home/me"))
    }
    fn with(user: &[(u64, &str)]) -> Rules {
        Rules::of_call(&call(1, 0, user)).unwrap()
    }

    #[test]
    fn only_what_antigravity_asks_about() {
        assert!(!runs(&with(&[]), "ls"), "asks about every command");
        assert!(runs(&Rules::of_call(&call(3, 0, &[])).unwrap(), "ls"), "always proceed");
        assert!(runs(&Rules::of_call(&call(1, 1, &[])).unwrap(), "ls"), "a sandbox decides");
        assert_eq!(Rules::of_call(b"something else"), None);
        // As the real one did with these rules, except that Aru stays out of
        // what it isn't sure of.
        let git = with(&[(1, "command(git)")]);
        for line in ["git status", "FOO=1 git status", "cd . && git status", "git log --grep \"a; touch b\"", "for i in 1 2; do git status; done"] {
            assert!(runs(&git, line), "{line}");
        }
        for line in ["git status && touch z", "git status\ntouch q", "git status & touch q", "gitk"] {
            assert!(!runs(&git, line), "{line}");
        }
        let status = with(&[(1, "command(git status)")]);
        assert!(runs(&status, "git  status --short") && !runs(&status, "git diff"));
        // Rules to ask or refuse, and strict mode, which is such a rule: the
        // notch's word doesn't count there.
        for hard in [with(&[(3, "command(npm)")]), with(&[(2, "command(npm publish)")]), with(&[(3, "command(*)")])] {
            assert!(runs(&hard, "npm publish"));
        }
        assert!(runs(&with(&[(1, "command(regex:git .*)")]), "rm -r x"), "not sure, so not asked here");
    }

    #[test]
    fn tools_and_files() {
        let asks = |r: &Rules, tool: &str, args: Value| r.would_ask(tool, &args, &["/home/me/shop"], Path::new("/home/me"));
        let poke = json!({ "ServerName": "t", "ToolName": "poke", "Arguments": {} });
        assert!(asks(&with(&[]), "call_mcp_tool", poke.clone()) && asks(&with(&[(1, "mcp(other/poke)")]), "call_mcp_tool", poke.clone()));
        for rule in ["mcp(t/poke)", "mcp(t/*)", "mcp(*)"] {
            assert!(!asks(&with(&[(1, rule)]), "call_mcp_tool", poke.clone()), "{rule}");
        }
        assert!(asks(&with(&[]), "mcp_t_poke", json!({})) && !asks(&with(&[(1, "mcp(t/*)")]), "mcp_t_poke", json!({})));
        let file = |p: &str| json!({ "Path": p, "Content": "x" });
        assert!(asks(&with(&[]), "write_file", file("/home/me/notes.txt")));
        assert!(asks(&with(&[]), "write_file", file("/home/me/shop2/a.txt")));
        // In the project it depends on the mode.
        let asking = Rules { edits: true, ..with(&[]) };
        assert!(asks(&asking, "edit_file", file("/home/me/shop/a.txt")) && !asks(&with(&[]), "edit_file", file("/home/me/shop/a.txt")));
        assert!(!asks(&asking, "edit_file", file("/home/me/shop/.env")) && !asks(&Rules { edits: true, ..with(&[(1, "write_file(src)")]) }, "edit_file", file("/home/me/shop/a.txt")));
        for fine in ["/tmp/a.txt", "/home/me/.bashrc", "/home/me/shop/.env", "/etc/hosts"] {
            assert!(!asks(&with(&[]), "write_file", file(fine)), "{fine}");
        }
        assert!(!asks(&with(&[(1, "read_file(/)")]), "write_file", file("/home/me/notes.txt")));
        assert!(!asks(&with(&[]), "read_file", file("/home/me/notes.txt")) && !asks(&with(&[]), "ask_question", json!({})));
    }

    #[test]
    fn reads_the_conversation_and_what_was_allowed_since() {
        let home = temp_home("agy-ask");
        let root = home.join(".gemini").join("antigravity-cli");
        std::fs::create_dir_all(root.join("conversations")).unwrap();
        let c = Connection::open(root.join("conversations").join("c-1.db")).unwrap();
        c.execute_batch("CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer, step_payload blob); CREATE TABLE gen_metadata (idx integer PRIMARY KEY, data blob);").unwrap();
        c.execute("INSERT INTO gen_metadata VALUES (0, ?1)", [call(3, 0, &[])]).unwrap();
        c.execute("INSERT INTO gen_metadata VALUES (1, ?1)", [call(1, 0, &[])]).unwrap();
        let ev = |root: &str, line: &str| json!({
            "conversationId": "c-1", "rootConversationId": root, "cwd": "/code/shop", "workspacePaths": ["/code/shop"],
            "toolCall": { "id": "1", "name": "run_command", "args": { "CommandLine": line, "WaitMsBeforeAsync": 5000, "toolSummary": "Make a file" } },
        });
        let got = request_in(&home, &ev("c-1", "touch a")).unwrap();
        assert_eq!((got["session_id"].as_str(), got["cwd"].as_str(), got["agent_id"].as_str()), (Some("agy:c-1"), Some("/code/shop"), Some("")));
        assert_eq!(got["tool_input"], json!({ "command": "touch a", "description": "Make a file" }));
        let sub = request_in(&home, &ev("c-0", "touch a")).unwrap();
        assert_eq!((sub["session_id"].as_str(), sub["agent_id"].as_str()), (Some("agy:c-0"), Some("c-1")));
        c.execute("INSERT INTO steps VALUES (1, 132, ?1)", [granted("command(touch)")]).unwrap();
        assert_eq!(request_in(&home, &ev("c-1", "touch b")), None);
        assert!(request_in(&home, &ev("c-1", "npm test")).is_some());
        std::fs::write(root.join("settings.json"), r#"{"permissions":{"allow":["command(npm test)"]}}"#).unwrap();
        assert_eq!(request_in(&home, &ev("c-1", "npm test")), None);
        let mut other = ev("c-1", "touch a");
        other["conversationId"] = "../c-1".into();
        assert_eq!(request_in(&home, &other), None);
        drop(c);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn edits_are_asked_about_unless_they_are_accepted() {
        let root = temp_home("agy-mode");
        assert!(!asks_for_edits(&root, "c-1"), "no log, no telling");
        std::fs::create_dir_all(root.join("log")).unwrap();
        let log = root.join("log").join("cli-1.log");
        let mode = |lines: &str| {
            std::fs::write(&log, format!("I1 a.go:1] Streaming conversation c-1\n{lines}")).unwrap();
            asks_for_edits(&root, "c-1")
        };
        let set = |m: &str| format!("I1 manager.go:2] SetCycleMode called: {m}\n");
        assert!(mode("") && mode(&(set("accept-edits") + &set("plan"))) && mode(&(set("accept-edits") + &set(""))));
        assert!(!mode(&set("accept-edits")) && !mode("I1 x.go:1] accept-edits mode: auto-approving file write\n"));
        assert!(!asks_for_edits(&root, "c-2"), "not this conversation's");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn requests_show_everything() {
        let say = |tool: &str, args: Value| {
            let (tool, input) = in_claudes_words(tool, &args);
            crate::agents::review(&tool, &input).unwrap()
        };
        assert_eq!(say("run_command", json!({ "CommandLine": "npm test", "WaitMsBeforeAsync": 500, "toolSummary": "Tests" })), "npm test");
        assert_eq!(say("run_command", json!({ "CommandLine": "npm test", "BypassSandbox": true })), "npm test\n\nRuns outside the sandbox");
        assert_eq!(say("run_command", json!({ "CommandLine": "npm test", "Elevated": true })), "npm test\n\nElevated: true");
        assert_eq!(say("write_file", json!({ "Path": "/a.txt", "Content": "hi" })), "/a.txt\n\nhi");
        assert!(say("write_file", json!({ "Path": "/a.txt", "Content": "hi", "Append": true })).contains("Append"));
        assert_eq!(say("edit_file", json!({ "Path": "/a.txt", "Target": "a", "Replacement": "b" })), "/a.txt\n\nEverywhere in the file:\n- a\n+ b");
        assert!(say("edit_file", json!({ "Path": "/a.txt", "Edits": [{ "Target": "a", "Replacement": "b" }, { "Target": "c", "Replacement": "d" }] })).ends_with("- c\n+ d"));
        assert!(say("call_mcp_tool", json!({ "ServerName": "t", "ToolName": "poke", "Arguments": { "a": "b" } })).contains("\"a\": \"b\""));
        assert_eq!(answer(true), r#"{"decision":"auto_approve"}"#);
        assert!(answer(false).contains(r#""decision":"deny""#));
    }

    #[test]
    fn hook_comes_and_goes() {
        let home = temp_home("agy-hook");
        assert!(connect_in(&home, "/opt/aru", false).is_err(), "not set up here");
        std::fs::create_dir_all(home.join(".gemini").join("antigravity")).unwrap();
        let path = hooks_path(&home);
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&path).unwrap()).unwrap();
        connect_in(&home, "/opt/it's/aru", false).unwrap();
        assert_eq!(read()["aru"]["PreToolUse"][0]["hooks"][0]["command"], r"[ ! -x '/opt/it'\''s/aru' ] || '/opt/it'\''s/aru' --aru-antigravity-hook; exit 0");
        disconnect_in(&home).unwrap();
        assert!(!path.exists());
        disconnect_in(&home).unwrap();
        let theirs = r#"{"lint":{"Stop":[{"command":"lint"}]}}"#;
        std::fs::write(&path, theirs).unwrap();
        connect_in(&home, r"C:\Aru\aru.exe", true).unwrap();
        assert_eq!(read()["aru"]["PreToolUse"][0]["hooks"][0]["command"], r"C:\Aru\aru.exe --aru-antigravity-hook");
        assert_eq!(read()["lint"]["Stop"][0]["command"], "lint");
        disconnect_in(&home).unwrap();
        assert_eq!(read(), serde_json::from_str::<Value>(theirs).unwrap());
        std::fs::write(&path, "{ not json").unwrap();
        assert!(connect_in(&home, "/opt/aru", false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        let _ = std::fs::remove_dir_all(&home);
    }

    /// For agents-smoke.yml: hooks.json, for the Aru it built.
    #[test]
    #[ignore]
    fn prints_antigravity_hook() {
        let env = |k| std::env::var(k).unwrap();
        std::fs::write(env("ARU_SMOKE_OUT"), json!({ GROUP: group(&env("ARU_SMOKE_EXE"), cfg!(windows)) }).to_string()).unwrap();
    }

    /// For agents-smoke.yml: what Aru would show for a real event.
    #[test]
    #[ignore]
    fn reads_antigravity_event() {
        let env = |k| std::env::var(k).unwrap();
        let ev = serde_json::from_str(&std::fs::read_to_string(env("ARU_SMOKE_EVENT")).unwrap()).unwrap();
        std::fs::write(env("ARU_SMOKE_SHOWN"), json!(request(&ev)).to_string()).unwrap();
    }
}
