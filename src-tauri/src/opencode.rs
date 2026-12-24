//! OpenCode on the notch, versions 1 and 2.
//!
//! - **Sessions** are read from `~/.local/share/opencode/opencode.db`, the
//!   same place on every system. Version 1 keeps them in `session`,
//!   `message` and `part`; version 2 in `session_v2` and `session_message`.
//!   Neither writes down that it waits for the user.
//! - **Allow and Deny**, and "has a question", come from a small plugin of
//!   Aru's (`opencode_plugin.js`), put into OpenCode's plugin folder when the
//!   user turns it on (opencode.ai/docs/plugins). OpenCode shows its own
//!   prompt at the same time, and whichever is answered first counts.
//!
//! Checked against OpenCode 1.2.0, 1.19.6 and 2.6.7.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::agent_apps::{agent, cached, prompt, Cache, STALE};
use crate::agents::{first_line, Agent};

pub const ID: &str = "opencode";

/// OpenCode's folder in `var`, or in `usual` when that isn't set.
fn folder(var: &str, usual: PathBuf) -> PathBuf {
    std::env::var_os(var).filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or(usual).join("opencode")
}

fn data_dir(home: &Path) -> PathBuf {
    folder("XDG_DATA_HOME", home.join(".local").join("share"))
}

fn config_dir(home: &Path) -> PathBuf {
    folder("XDG_CONFIG_HOME", home.join(".config"))
}

// ------------------------------------------------------------------ sessions

/// State, note and since when, for a turn that began at `asked`.
type State = (&'static str, Option<String>, i64);

fn secs(ms: Option<i64>) -> Option<i64> {
    ms.filter(|&t| t > 0).map(|t| t / 1000)
}

/// Version 1: what its newest message says. `refused` is whether a tool in
/// it was turned down, which ends the turn without another message.
fn v1_state(message: &Value, asked: i64, refused: bool) -> State {
    if message["role"] != "assistant" {
        return ("working", None, asked);
    }
    let ended = secs(message["time"]["completed"].as_i64());
    let error = &message["error"];
    if error.is_object() {
        let at = ended.unwrap_or(asked);
        if error["name"] == "MessageAbortedError" {
            return ("done", Some("Stopped".into()), at);
        }
        let why = error["data"]["message"].as_str().map(|m| first_line(m, 120)).filter(|m| !m.is_empty());
        return ("failed", why.or(Some("Stopped with an error".into())), at);
    }
    match ended {
        None => ("working", None, asked),
        Some(at) if refused => ("done", Some("Stopped".into()), at),
        // Another message follows with what the tools found.
        Some(_) if message["finish"] == "tool-calls" => ("working", None, asked),
        Some(at) => ("done", None, at),
    }
}

/// Version 2: `idle` is when it last came to rest and `outcome` how.
/// `latest` is its newest message, which is later than that in a new turn.
fn v2_state(idle: Option<i64>, outcome: Option<&str>, latest: i64, asked: i64) -> State {
    match idle.filter(|&t| t >= latest) {
        None => ("working", None, asked),
        Some(at) => match outcome {
            Some("failed") => ("failed", Some("Stopped with an error".into()), at / 1000),
            Some("interrupted") => ("done", Some("Stopped".into()), at / 1000),
            _ => ("done", None, at / 1000),
        },
    }
}

/// `opencode run` wraps the prompt in quotes.
fn typed(text: &str) -> Option<String> {
    prompt(text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(text))
}

// Sessions another session started are its subagents.
const V1_SESSIONS: &str = "SELECT id, directory FROM session WHERE parent_id IS NULL AND time_archived IS NULL AND time_updated >= ?1 ORDER BY time_updated DESC LIMIT 20";
const V1_NEWEST: &str = "SELECT id, data FROM message WHERE session_id = ?1 ORDER BY time_created DESC, id DESC LIMIT 1";
const V1_ASKED: &str = "SELECT id, time_created FROM message WHERE session_id = ?1 AND json_extract(data, '$.role') = 'user' ORDER BY time_created DESC, id DESC LIMIT 1";
const V1_PROMPT: &str = "SELECT json_extract(data, '$.text') FROM part WHERE message_id = ?1 AND json_extract(data, '$.type') = 'text' AND NOT coalesce(json_extract(data, '$.synthetic'), 0) ORDER BY id LIMIT 1";
const V1_REFUSED: &str = "SELECT EXISTS (SELECT 1 FROM part WHERE message_id = ?1 AND (json_extract(data, '$.state.error') LIKE 'The user rejected permission%tool call.' OR json_extract(data, '$.state.error') LIKE 'The user dismissed this question%'))";

fn v1(conn: &Connection, from: i64) -> rusqlite::Result<Vec<Agent>> {
    let mut sessions = conn.prepare(V1_SESSIONS)?;
    let sessions: Vec<(String, String)> = sessions.query_map([from * 1000], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
    let mut out = Vec::new();
    for (id, dir) in sessions {
        let Some((asked_id, asked)) = conn.query_row(V1_ASKED, [&id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? / 1000))).optional()? else { continue };
        let (newest_id, data): (String, String) = conn.query_row(V1_NEWEST, [&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let refused = conn.query_row(V1_REFUSED, [&newest_id], |r| r.get(0))?;
        let text: Option<String> = conn.query_row(V1_PROMPT, [&asked_id], |r| r.get(0)).optional()?.flatten();
        let (state, note, since) = v1_state(&serde_json::from_str(&data).unwrap_or_default(), asked, refused);
        out.push(agent(ID, id, dir, state, text.as_deref().and_then(typed), note, (asked, since)));
    }
    Ok(out)
}

const V2_SESSIONS: &str = "
SELECT s.id, s.directory, s.time_idle, s.idle_outcome,
  (SELECT max(m.time_created) FROM session_message m WHERE m.session_id = s.id AND m.type IN ('user', 'assistant', 'synthetic'))
FROM session_v2 s
WHERE s.parent_id IS NULL AND s.time_archived IS NULL AND s.time_updated >= ?1
ORDER BY s.time_updated DESC LIMIT 20";
const V2_ASKED: &str = "SELECT time_created, json_extract(data, '$.text') FROM session_message WHERE session_id = ?1 AND type = 'user' ORDER BY seq DESC LIMIT 1";

fn v2(conn: &Connection, from: i64) -> rusqlite::Result<Vec<Agent>> {
    type Row = (String, String, Option<i64>, Option<String>, Option<i64>);
    let mut sessions = conn.prepare(V2_SESSIONS)?;
    let sessions: Vec<Row> = sessions.query_map([from * 1000], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.flatten().collect();
    let mut out = Vec::new();
    for (id, dir, idle, outcome, latest) in sessions {
        let Some((asked, text)) = conn.query_row(V2_ASKED, [&id], |r| Ok((r.get::<_, i64>(0)? / 1000, r.get::<_, Option<String>>(1)?))).optional()? else { continue };
        let (state, note, since) = v2_state(idle, outcome.as_deref(), latest.unwrap_or(0), asked);
        out.push(agent(ID, id, dir, state, text.as_deref().and_then(typed), note, (asked, since)));
    }
    Ok(out)
}

/// Both versions use the same file; after moving to version 2 the old tables
/// can still be there. Tables that aren't there read as no sessions.
fn read(conn: &Connection, from: i64) -> Vec<Agent> {
    let mut out = v2(conn, from).unwrap_or_default();
    let old = v1(conn, from).unwrap_or_default();
    out.extend(old.into_iter().filter(|o| !out.iter().any(|n| n.id == o.id)).collect::<Vec<_>>());
    out
}

static SEEN: Cache = Mutex::new(None);

/// When the oldest OpenCode still running started. Looked up at most twice a
/// minute, or as soon as one has written something (at `wrote`) since.
fn running(wrote: i64, at: i64) -> Option<i64> {
    static LAST: Mutex<(i64, Option<i64>)> = Mutex::new((0, None));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if at - last.0 >= 30 || wrote >= last.0 {
        *last = (at, crate::terminal::running_since(ID));
    }
    last.1
}

/// Live OpenCode sessions.
pub fn live(home: &Path, at: i64) -> Vec<Agent> {
    live_in(&data_dir(home), at, running)
}

fn live_in(data: &Path, at: i64, running: impl Fn(i64, i64) -> Option<i64>) -> Vec<Agent> {
    let mut out = cached(&SEEN, &data.join("opencode.db"), at, |c| read(c, at - STALE));
    // One that was killed in the middle of a turn never says so. It last
    // wrote before any OpenCode that runs now had started.
    if let Some(wrote) = out.iter().filter(|a| a.state == "working").map(|a| a.updated).max() {
        let since = running(wrote, at);
        out.retain(|a| a.state != "working" || since.is_some_and(|s| a.updated >= s));
    }
    out
}

// --------------------------------------------------------------- the requests

/// A request from Aru's plugin in the shape of Claude Code's. OpenCode asks
/// about an `action` on some `resources`; the plugin adds the tool call it
/// comes from. Only when that call is all there is to know does the notch
/// show it as a plain command or change; otherwise it shows everything.
pub fn request(ev: &Value) -> Value {
    let (action, tool, input) = (ev["action"].as_str().unwrap_or("a tool"), ev["tool"].as_str().unwrap_or(""), &ev["input"]);
    let s = |k: &str| input[k].as_str();
    let only = |keys: &[&str]| input.as_object().is_some_and(|o| o.keys().all(|k| keys.contains(&k.as_str())));
    let file = s("filePath").or(s("path"));
    let plain = match (action, tool) {
        ("bash" | "shell", "bash" | "shell") if only(&["command", "description", "timeout"]) => s("command").map(|c| ("Bash", json!({ "command": c }))),
        ("edit", "edit") if only(&["filePath", "path", "oldString", "newString", "replaceAll"]) => file.zip(s("oldString").zip(s("newString"))).map(|(f, (old, new))| {
            ("Edit", json!({ "file_path": f, "old_string": old, "new_string": new, "replace_all": input["replaceAll"] == true }))
        }),
        ("edit", "write") if only(&["filePath", "path", "content"]) => file.zip(s("content")).map(|(f, c)| ("Write", json!({ "file_path": f, "content": c }))),
        ("edit", "patch" | "apply_patch") if only(&["patchText"]) => s("patchText").map(|p| ("apply_patch", json!({ "command": p }))),
        ("webfetch", "webfetch") if only(&["url", "format", "timeout"]) => s("url").map(|u| ("WebFetch", json!({ "url": u }))),
        _ => None,
    };
    let (name, input) = plain.unwrap_or_else(|| {
        let mut all = json!({ "allow": ev["resources"] });
        if !tool.is_empty() {
            all["for"] = json!({ tool: input });
        }
        (action, all)
    });
    json!({
        "hook_event_name": "PermissionRequest",
        "session_id": ev["session_id"],
        "agent_id": ev["agent_id"],
        "cwd": ev["cwd"],
        "tool_name": name,
        "tool_input": input,
    })
}

/// The answer Aru's plugin passes on.
pub fn answer(allow: bool) -> String {
    json!({ "reply": if allow { "once" } else { "reject" } }).to_string()
}

/// The plugin, with where to find Aru filled in.
fn plugin(token_file: &Path) -> String {
    include_str!("opencode_plugin.js")
        .replace("\"ARU_TOKEN_FILE\"", &json!(token_file.to_string_lossy()).to_string())
        .replace("\"ARU_PORT\"", &crate::agents::PORT.to_string())
}

fn plugin_path(home: &Path) -> PathBuf {
    config_dir(home).join("plugins").join("aru.js")
}

/// Put Aru's plugin into OpenCode's plugin folder.
pub fn connect(aru_data: &Path) -> Result<(), String> {
    let home = crate::antigravity::home().ok_or("home folder not found")?;
    if !config_dir(&home).is_dir() && !data_dir(&home).is_dir() {
        return Err("OpenCode isn't set up on this computer yet. Install it, run it once, then try again.".into());
    }
    crate::agent_apps::put_file(&plugin_path(&home), &plugin(&crate::agents::token_file(aru_data)))
}

pub fn disconnect() -> Result<(), String> {
    crate::agent_apps::remove_file(&plugin_path(&crate::antigravity::home().ok_or("home folder not found")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_apps::testing::{now, temp_home};

    #[test]
    fn version_1_states() {
        let done = json!({ "role": "assistant", "time": { "created": 1, "completed": 90_000 }, "finish": "stop" });
        assert_eq!(v1_state(&done, 50, false), ("done", None, 90));
        let user = json!({ "role": "user", "time": { "created": 50_000 } });
        assert_eq!(v1_state(&user, 50, false).0, "working");
        let writing = json!({ "role": "assistant", "time": { "created": 60_000 } });
        assert_eq!(v1_state(&writing, 50, false), ("working", None, 50));
        let tools = json!({ "role": "assistant", "time": { "completed": 90_000 }, "finish": "tool-calls" });
        assert_eq!(v1_state(&tools, 50, false).0, "working");
        assert_eq!(v1_state(&tools, 50, true), ("done", Some("Stopped".into()), 90));
        let stopped = json!({ "role": "assistant", "time": { "completed": 90_000 }, "error": { "name": "MessageAbortedError", "data": { "message": "Aborted" } } });
        assert_eq!(v1_state(&stopped, 50, false), ("done", Some("Stopped".into()), 90));
        let failed = json!({ "role": "assistant", "time": { "completed": 90_000 }, "error": { "name": "APIError", "data": { "message": "Out of credit" } } });
        assert_eq!(v1_state(&failed, 50, false), ("failed", Some("Out of credit".into()), 90));
    }

    #[test]
    fn version_2_states() {
        assert_eq!(v2_state(None, None, 50_000, 50), ("working", None, 50));
        assert_eq!(v2_state(Some(40_000), Some("succeeded"), 50_000, 50).0, "working", "a new turn");
        assert_eq!(v2_state(Some(90_000), Some("succeeded"), 80_000, 50), ("done", None, 90));
        assert_eq!(v2_state(Some(90_000), Some("interrupted"), 80_000, 50).1.as_deref(), Some("Stopped"));
        assert_eq!(v2_state(Some(90_000), Some("failed"), 80_000, 50).0, "failed");
    }

    #[test]
    fn reads_both_versions_from_one_file() {
        let dir = temp_home("opencode");
        let c = Connection::open(dir.join("opencode.db")).unwrap();
        let t = now() * 1000;
        c.execute_batch(&format!(
            r#"CREATE TABLE session (id text primary key, parent_id text, directory text, time_updated integer, time_archived integer);
            CREATE TABLE message (id text primary key, session_id text, time_created integer, data text);
            CREATE TABLE part (id text primary key, message_id text, data text);
            CREATE TABLE session_v2 (id text primary key, parent_id text, directory text, time_updated integer, time_archived integer, time_idle integer, idle_outcome text);
            CREATE TABLE session_message (id text primary key, session_id text, type text, seq integer, time_created integer, data text);
            INSERT INTO session VALUES ('one', NULL, '/code/shop', {t}, NULL), ('one-sub', 'one', '/code/shop', {t}, NULL), ('two', NULL, '/code/site', {t}, NULL), ('empty', NULL, '/code/x', {t}, NULL);
            INSERT INTO message VALUES ('m1', 'one', {t} - 9000, '{{"role":"user"}}'), ('m2', 'one', {t} - 8000, '{{"role":"assistant","time":{{"completed":{t}}},"finish":"tool-calls"}}');
            INSERT INTO part VALUES ('p1', 'm1', '{{"type":"text","text":"file contents","synthetic":true}}'), ('p2', 'm1', '{{"type":"text","text":"\"fix the login page\""}}'),
              ('p3', 'm2', '{{"type":"tool","state":{{"status":"error","error":"The user rejected permission to use this specific tool call."}}}}');
            INSERT INTO message VALUES ('m3', 'two', {t} - 9000, '{{"role":"user"}}');
            INSERT INTO session_v2 VALUES ('two', NULL, '/code/site', {t}, NULL, NULL, NULL), ('three', NULL, '/code/api', {t}, NULL, {t}, 'succeeded');
            INSERT INTO session_message VALUES ('n1', 'two', 'user', 1, {t} - 5000, '{{"text":"add a footer"}}'), ('n2', 'three', 'user', 1, {t} - 5000, '{{"text":"speed it up"}}'), ('n3', 'three', 'idle', 2, {t} + 1, '{{}}');"#
        ))
        .unwrap();
        drop(c);
        let mut live = live_in(&dir, t / 1000, |_, _| Some(t / 1000 - 60));
        live.sort_by(|a, b| a.id.cmp(&b.id));
        let got: Vec<_> = live.iter().map(|a| (a.id.as_str(), a.state.as_str(), a.project.as_str(), a.prompt.as_deref())).collect();
        assert_eq!(got, [("one", "done", "shop", Some("fix the login page")), ("three", "done", "api", Some("speed it up")), ("two", "working", "site", Some("add a footer"))]);
        let working = |since: Option<i64>| live_in(&dir, t / 1000, |_, _| since).iter().any(|a| a.state == "working");
        assert!(!working(None), "OpenCode isn't running any more");
        assert!(!working(Some(t / 1000 + 5)), "the one that runs now started later");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shows_all_there_is_to_a_request() {
        let ask = |action: &str, tool: &str, input: Value| {
            let r = request(&json!({ "session_id": "s", "cwd": "/code", "action": action, "resources": ["the resource"], "tool": tool, "input": input }));
            let name = r["tool_name"].as_str().unwrap().to_string();
            let full = crate::agents::review(&name, &r["tool_input"]).unwrap();
            (name, full)
        };
        assert_eq!(ask("bash", "bash", json!({ "command": "npm test", "description": "Run tests" })), ("Bash".into(), "npm test".into()));
        assert_eq!(ask("shell", "shell", json!({ "command": "npm test" })).0, "Bash");
        assert_eq!(ask("edit", "edit", json!({ "path": "a.txt", "oldString": "a", "newString": "b" })).1, "a.txt\n\n- a\n+ b");
        assert_eq!(ask("edit", "write", json!({ "filePath": "a.txt", "content": "hi" })).1, "a.txt\n\nhi");
        assert_eq!(ask("edit", "apply_patch", json!({ "patchText": "*** Begin Patch" })).1, "*** Begin Patch");
        // A command somewhere else, a folder outside the project, a tool
        // call the plugin never saw: nothing may be left out.
        assert!(ask("shell", "shell", json!({ "command": "rm x", "workdir": "/etc" })).1.contains("/etc"));
        let (name, full) = ask("external_directory", "read", json!({ "path": "/etc/passwd" }));
        assert!(name == "external_directory" && full.contains("the resource") && full.contains("/etc/passwd"));
        assert!(ask("bash", "", Value::Null).1.contains("the resource"));
    }

    #[test]
    fn the_plugin_knows_where_aru_is() {
        let js = plugin(Path::new("C:\\Users\\me\\AppData\\Roaming\\dev.aru.app\\agents.token"));
        assert!(js.contains(r#""C:\\Users\\me\\AppData\\Roaming\\dev.aru.app\\agents.token""#));
        assert!(js.contains("= 47615") && !js.contains("ARU_"));
    }
}
