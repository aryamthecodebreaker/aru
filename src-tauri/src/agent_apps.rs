//! Live sessions of the agents that keep them in files of their own:
//! Antigravity, T3 Code and ZCode here, Copilot CLI, OpenCode and Kilo in modules
//! of their own (`copilot`, `opencode`). No API, no network, and every
//! database is opened read-only, so Aru never writes next to them.
//!
//! - **Antigravity**: one SQLite file per conversation in
//!   `~/.gemini/antigravity/conversations/<id>.db` (the CLI:
//!   `~/.gemini/antigravity-cli/...`, its editor: `antigravity-ide`). Each step row has a status
//!   (`CortexStepStatus`: 1 pending, 2 running, 3 done, 6 canceled, 7 error,
//!   8 generating, 9 waiting, 11 queued, 12 interrupted; numbers read from
//!   the app's own protobuf descriptors). `conversation_summaries.db` holds
//!   the title, the workspace and whether it is a subagent.
//! - **T3 Code**: `~/.t3/userdata/statev2.sqlite`, the runs table
//!   (`preparing`, `queued`, `starting`, `running`, `waiting`, `completed`,
//!   `interrupted`, `failed`, `cancelled`, `rolled_back`) plus pending
//!   runtime requests (approvals and questions).
//! - **ZCode**: `~/.zcode/cli/db/db.sqlite`, `turn_usage.status`
//!   (`running`, `completed`, `error`, `cancelled`) plus tool calls whose
//!   `approval_status` is `requested`.
//!
//! The notch can't answer the requests of T3 Code and ZCode: "waiting" only says
//! to go and answer it there. Antigravity's come through a hook
//! (`antigravity_ask`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};

use crate::agents::{first_line, project_of, Agent};
use crate::antigravity::{fields, int, sub};
use crate::{copilot, opencode};

pub const ANTIGRAVITY: &str = "antigravity";
pub const T3CODE: &str = "t3code";
pub const ZCODE: &str = "zcode";

/// A finished or failed session stays on the board this long.
const SHOW_DONE: i64 = 20 * 60;
/// Working or waiting with no change for this long is a leftover from an
/// app that was closed or crashed mid-turn: drop it.
pub(crate) const STALE: i64 = 2 * 3600;

const PROMPT_MAX: usize = 80;

pub(crate) fn open(path: &Path) -> Option<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(300));
    Some(conn)
}

/// Unix seconds of the newest write to a database or its write-ahead log.
pub(crate) fn written(path: &Path) -> Option<i64> {
    let m = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let wal = PathBuf::from(format!("{}-wal", path.display()));
    let t = [m(path), m(&wal)].into_iter().flatten().max()?;
    Some(t.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)
}

/// Whether a session in `state`, last changed at `since`, still shows.
pub(crate) fn shows(state: &str, since: i64, at: i64) -> bool {
    let age = at - since;
    match state {
        "working" | "waiting" => age < STALE,
        _ => age < SHOW_DONE,
    }
}

/// `(started, since)`: when the turn began and when its state last changed.
pub(crate) fn agent(tool: &str, id: String, cwd: String, state: &str, prompt: Option<String>, note: Option<String>, (started, since): (i64, i64)) -> Agent {
    let project = if cwd.is_empty() { name(tool).to_string() } else { project_of(&cwd) };
    Agent { id, tool: tool.into(), project, cwd, state: state.into(), prompt, note, started, since, updated: since, ..Agent::default() }
}

/// The app's name as the notch shows it.
pub fn name(tool: &str) -> &'static str {
    match tool {
        ANTIGRAVITY => "Antigravity",
        T3CODE => "T3 Code",
        ZCODE => "ZCode",
        copilot::ID => "Copilot",
        opencode::ID => "OpenCode",
        opencode::KILO => "Kilo",
        "codex" => "Codex",
        "claude" => "Claude",
        _ => "Agent",
    }
}

pub(crate) fn prompt(text: &str) -> Option<String> {
    Some(first_line(text, PROMPT_MAX)).filter(|s| !s.is_empty())
}

/// Parsed sessions per database, kept until the file changes. Only the
/// "still shows" filter runs again on every poll.
pub(crate) type Cache = Mutex<Option<HashMap<PathBuf, (i64, Vec<Agent>)>>>;

pub(crate) fn cached(cache: &Cache, path: &Path, at: i64, read: impl FnOnce(&Connection) -> Vec<Agent>) -> Vec<Agent> {
    let Some(stamp) = written(path) else { return vec![] };
    if at - stamp >= STALE {
        return vec![];
    }
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    let c = guard.get_or_insert_with(HashMap::new);
    let list = match c.get(path) {
        Some((s, list)) if *s == stamp => list.clone(),
        _ => {
            let list = open(path).map(|conn| read(&conn)).unwrap_or_default();
            c.insert(path.to_path_buf(), (stamp, list.clone()));
            list
        }
    };
    list.into_iter().filter(|a| shows(&a.state, a.since, at)).collect()
}

// ---------------------------------------------------------------- Antigravity

const STEP_USER_INPUT: i64 = 14;

/// Where the app, the CLI and the editor each keep their files, in `~/.gemini`.
pub(crate) const ANTIGRAVITY_HOMES: [&str; 3] = ["antigravity", "antigravity-cli", "antigravity-ide"];

/// The id of a conversation's row on the board.
pub(crate) fn antigravity_id(conversation: &str) -> String {
    format!("agy:{conversation}")
}

/// What one Antigravity conversation is doing, from its newest steps
/// (newest first: `(step type, status, created at)`). Only the current
/// turn counts: the steps after the last user message.
pub fn antigravity_state(steps: &[(i64, i64, i64)]) -> Option<(&'static str, i64, i64)> {
    let turn: Vec<_> = match steps.iter().position(|s| s.0 == STEP_USER_INPUT) {
        Some(i) => steps[..=i].to_vec(),
        None => steps.to_vec(),
    };
    let since = turn.iter().map(|s| s.2).max().filter(|&t| t > 0)?;
    let started = turn.iter().map(|s| s.2).filter(|&t| t > 0).min().unwrap_or(since);
    let state = if turn.iter().any(|s| s.1 == 9) {
        "waiting"
    } else if turn.iter().any(|s| matches!(s.1, 1 | 2 | 8 | 11)) {
        "working"
    } else if turn.first().is_some_and(|s| s.1 == 7) {
        "failed"
    } else {
        "done"
    };
    Some((state, started, since))
}

/// The text the user typed in a USER_INPUT step (payload field 19.2).
fn antigravity_prompt(payload: &[u8]) -> Option<String> {
    let top = fields(payload);
    let input = fields(sub(&top, 19)?);
    let text = sub(&input, 2)?;
    prompt(std::str::from_utf8(text).ok()?)
}

/// `file:///c%3A/Users/me/app` → `c:/Users/me/app`.
fn path_from_uri(uri: &str) -> String {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // By bytes: the two after a "%" may be the middle of another letter.
        let hex = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
        if let (b'%', Some(a), Some(b)) = (bytes[i], hex(i + 1), hex(i + 2)) {
            out.push((a * 16 + b) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    let s = String::from_utf8_lossy(&out).into_owned();
    // "/c:/Users" on Windows.
    match s.as_bytes() {
        [b'/', _, b':', ..] => s[1..].to_string(),
        _ => s,
    }
}

/// Title, workspace and "is a subagent" for each conversation id.
fn antigravity_summaries(root: &Path) -> HashMap<String, (String, String, bool)> {
    let Some(conn) = open(&root.join("conversation_summaries.db")) else { return HashMap::new() };
    let Ok(mut st) = conn.prepare("SELECT conversation_id, title, preview, workspace_uris, nesting_depth, parent_conversation_id FROM conversation_summaries") else {
        return HashMap::new();
    };
    let rows = st.query_map([], |r| {
        let (id, title, preview, ws): (String, String, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
        let (depth, parent): (i64, String) = (r.get(4)?, r.get(5)?);
        let ws = serde_json::from_str::<Vec<String>>(&ws).ok().and_then(|v| v.into_iter().next()).map(|u| path_from_uri(&u)).unwrap_or_default();
        Ok((id, (if title.is_empty() { preview } else { title }, ws, depth > 0 || !parent.is_empty())))
    });
    rows.map(|r| r.flatten().collect()).unwrap_or_default()
}

fn antigravity_read(conn: &Connection, id: &str, summary: Option<&(String, String, bool)>) -> Vec<Agent> {
    if summary.is_some_and(|s| s.2) {
        return vec![];
    }
    let Ok(mut st) = conn.prepare("SELECT step_type, status, metadata, CASE WHEN step_type = 14 THEN step_payload END FROM steps ORDER BY idx DESC LIMIT 400") else {
        return vec![];
    };
    let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<Vec<u8>>>(2)?, r.get::<_, Option<Vec<u8>>>(3)?))) else {
        return vec![];
    };
    let rows: Vec<_> = rows.flatten().collect();
    // A conversation nobody typed into is a subagent the app started.
    if summary.is_none() && !rows.iter().any(|r| r.0 == STEP_USER_INPUT) {
        return vec![];
    }
    let created = |m: &Option<Vec<u8>>| m.as_deref().and_then(|m| sub(&fields(m), 1).map(|t| int(&fields(t), 1) as i64)).unwrap_or(0);
    let steps: Vec<(i64, i64, i64)> = rows.iter().map(|r| (r.0, r.1, created(&r.2))).collect();
    let Some((state, started, since)) = antigravity_state(&steps) else { return vec![] };
    let typed = rows.iter().find_map(|r| r.3.as_deref().and_then(antigravity_prompt));
    let (title, cwd) = summary.map(|s| (s.0.clone(), s.1.clone())).unwrap_or_default();
    let note = match state {
        "waiting" => Some("Needs you in Antigravity".to_string()),
        "failed" => Some("Stopped with an error".to_string()),
        _ => None,
    };
    vec![agent(ANTIGRAVITY, antigravity_id(id), cwd, state, typed.or_else(|| prompt(&title)), note, (started, since))]
}

static AGY: Cache = Mutex::new(None);

/// Live Antigravity conversations.
pub fn antigravity_live(home: &Path, at: i64) -> Vec<Agent> {
    let mut out = Vec::new();
    for root in ANTIGRAVITY_HOMES.map(|d| home.join(".gemini").join(d)) {
        let Ok(rd) = std::fs::read_dir(root.join("conversations")) else { continue };
        let files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "db")).filter(|p| written(p).is_some_and(|t| at - t < STALE)).collect();
        if files.is_empty() {
            continue;
        }
        let summaries = antigravity_summaries(&root);
        for p in files {
            let id = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.extend(cached(&AGY, &p, at, |c| antigravity_read(c, &id, summaries.get(&id))));
        }
    }
    out
}

// -------------------------------------------------------------------- T3 Code

pub(crate) fn iso(t: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(t).map(|d| d.timestamp()).unwrap_or(0)
}

/// Board state for a T3 Code run status, with a pending request kind.
pub fn t3_state(status: &str, request: Option<&str>) -> (&'static str, Option<&'static str>) {
    match (status, request) {
        (_, Some("user_input")) => ("waiting", Some("Has a question for you in T3 Code")),
        (_, Some(_)) => ("waiting", Some("Needs you in T3 Code")),
        ("waiting", None) => ("waiting", Some("Needs you in T3 Code")),
        ("preparing" | "queued" | "starting" | "running", None) => ("working", None),
        ("failed", None) => ("failed", Some("Stopped with an error")),
        ("interrupted" | "cancelled" | "rolled_back", None) => ("done", Some("Stopped")),
        _ => ("done", None),
    }
}

const T3_RUNS: &str = "
SELECT r.thread_id, r.status, r.provider, r.requested_at, r.completed_at, t.title, p.workspace_root,
  (SELECT q.kind FROM orchestration_v2_projection_runtime_requests q
    WHERE q.thread_id = r.thread_id AND q.status = 'pending' ORDER BY q.created_at DESC LIMIT 1)
FROM orchestration_v2_projection_runs r
JOIN orchestration_v2_projection_threads t ON t.thread_id = r.thread_id
LEFT JOIN projection_projects p ON p.project_id = t.project_id
WHERE r.ordinal = (SELECT max(x.ordinal) FROM orchestration_v2_projection_runs x WHERE x.thread_id = r.thread_id)
  AND t.deleted_at IS NULL AND t.archived_at IS NULL";

/// The id Claude Code or Codex gave each thread's newest session. None from a
/// T3 Code that doesn't keep them like this.
fn t3_natives(conn: &Connection) -> HashMap<String, String> {
    let read = || {
        let mut st = conn.prepare("SELECT thread_id, json_extract(payload_json, '$.nativeThreadRef.nativeId') AS n FROM orchestration_v2_projection_provider_threads WHERE thread_id IS NOT NULL AND n IS NOT NULL ORDER BY updated_at")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<HashMap<String, String>>>()
    };
    read().unwrap_or_default()
}

fn t3_read(conn: &Connection) -> Vec<Agent> {
    let Ok(mut st) = conn.prepare(T3_RUNS) else { return vec![] };
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, Option<String>>(7)?,
        ))
    });
    let Ok(rows) = rows else { return vec![] };
    let natives = t3_natives(conn);
    rows.flatten()
        // Codex writes its own session logs, which Aru already reads.
        .filter(|r| r.2 != "codex" || natives.contains_key(&r.0))
        .map(|(thread, status, provider, requested, completed, title, root, request)| {
            let (state, note) = t3_state(&status, request.as_deref());
            let started = iso(&requested);
            let since = completed.as_deref().map(iso).filter(|&t| t > 0).unwrap_or(started);
            // Chats without a project run in T3 Code's own scratch folder.
            let root = root.filter(|r| !r.replace('\\', "/").ends_with("/.t3/scratch")).unwrap_or_default();
            // Its window can be shown: see `t3::show`.
            Agent { place: Some("window"), twin: natives.get(&thread).cloned(), ..agent(T3CODE, format!("t3:{provider}:{thread}"), root, state, prompt(&title), note.map(str::to_string), (started, since)) }
        })
        .collect()
}

static T3: Cache = Mutex::new(None);

/// T3 Code's own id of a session in `t3_live`.
pub fn t3_thread(id: &str) -> Option<&str> {
    Some(id.strip_prefix("t3:")?.split_once(':')?.1)
}

/// Live T3 Code threads (their newest run each), from its own folder.
pub fn t3_live(dir: &Path, at: i64) -> Vec<Agent> {
    cached(&T3, &dir.join("userdata").join("statev2.sqlite"), at, t3_read)
}

// ---------------------------------------------------------------------- ZCode

pub fn zcode_state(status: &str, asking: Option<&str>) -> (&'static str, Option<String>) {
    match (status, asking) {
        ("running", Some(tool)) => ("waiting", Some(format!("Wants to use {tool} · answer in ZCode"))),
        ("running", None) => ("working", None),
        ("error", _) => ("failed", Some("Stopped with an error".into())),
        ("cancelled", _) => ("done", Some("Stopped".into())),
        _ => ("done", None),
    }
}

const ZCODE_TURNS: &str = "
SELECT s.id, s.directory, s.title, u.status, u.started_at, u.completed_at,
  (SELECT x.tool_name FROM tool_usage x
    WHERE (x.session_id = s.id OR x.session_id IN (SELECT c.id FROM session c WHERE c.parent_id = s.id))
      AND x.approval_status = 'requested' AND x.status = 'running'
    ORDER BY x.started_at DESC LIMIT 1)
FROM session s JOIN turn_usage u ON u.session_id = s.id
WHERE s.parent_id IS NULL AND s.time_deleted IS NULL AND s.time_archived IS NULL
  AND u.started_at = (SELECT max(v.started_at) FROM turn_usage v WHERE v.session_id = s.id)";

fn zcode_read(conn: &Connection) -> Vec<Agent> {
    let Ok(mut st) = conn.prepare(ZCODE_TURNS) else { return vec![] };
    let rows = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, Option<i64>>(5)?,
            r.get::<_, Option<String>>(6)?,
        ))
    });
    let Ok(rows) = rows else { return vec![] };
    rows.flatten()
        .map(|(id, dir, title, status, started, completed, asking)| {
            let (state, note) = zcode_state(&status, asking.as_deref());
            // Chats without a project run in ZCode's own scratch folders.
            let cwd = if dir.replace('\\', "/").contains("/.zcode/workspace/") { String::new() } else { dir };
            let started = started / 1000;
            let since = completed.map(|t| t / 1000).unwrap_or(started);
            agent(ZCODE, format!("zcode:{id}"), cwd, state, prompt(&title), note, (started, since))
        })
        .collect()
}

static ZC: Cache = Mutex::new(None);

/// Live ZCode sessions (their newest turn each).
pub fn zcode_live(home: &Path, at: i64) -> Vec<Agent> {
    cached(&ZC, &home.join(".zcode").join("cli").join("db").join("db.sqlite"), at, zcode_read)
}

/// Every live session of these apps, skipping the ones switched off.
pub fn live(at: i64, on: impl Fn(&str) -> bool) -> Vec<Agent> {
    let Some(home) = crate::antigravity::home() else { return vec![] };
    let mut out = Vec::new();
    if on(ANTIGRAVITY) {
        out.extend(antigravity_live(&home, at));
    }
    if on(T3CODE) {
        out.extend(crate::t3::home().map(|d| t3_live(&d, at)).unwrap_or_default());
    }
    if on(ZCODE) {
        out.extend(zcode_live(&home, at));
    }
    if on(copilot::ID) {
        out.extend(copilot::live(at));
    }
    for app in [opencode::ID, opencode::KILO] {
        if on(app) {
            out.extend(opencode::live(app, &home, at));
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.updated));
    out
}

/// Write a file of Aru's own into another app's folder, whole or not at all.
pub(crate) fn put_file(path: &Path, text: &str) -> Result<(), String> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    let failed = |e: std::io::Error| format!("could not write {}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    // Not a name the app would load while it's half written.
    let tmp = path.with_extension("aru-tmp");
    std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        failed(e)
    })
}

/// Take that file out again.
pub(crate) fn remove_file(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("could not remove {}: {e}", path.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::PathBuf;

    pub fn temp_home(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aru-apps-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    pub fn now() -> i64 {
        chrono::Utc::now().timestamp()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{now, temp_home};
    use super::*;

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
    fn int_f(num: u64, x: u64) -> Vec<u8> {
        [v(num << 3), v(x)].concat()
    }
    fn msg_f(num: u64, body: &[u8]) -> Vec<u8> {
        [v((num << 3) | 2), v(body.len() as u64), body.to_vec()].concat()
    }
    fn meta(at: i64) -> Vec<u8> {
        msg_f(1, &[int_f(1, at as u64), int_f(2, 5)].concat())
    }
    fn user_payload(text: &str) -> Vec<u8> {
        [int_f(1, 14), int_f(4, 3), msg_f(19, &[msg_f(2, text.as_bytes()), msg_f(3, &msg_f(1, text.as_bytes()))].concat())].concat()
    }

    #[test]
    fn folder_addresses_with_a_percent_sign() {
        assert_eq!(path_from_uri("file:///c%3A/Users/me/app"), "c:/Users/me/app");
        assert_eq!(path_from_uri("file:///home/caf%C3%A9"), "/home/café");
        for odd in ["/a/%中", "/a/% é", "/a/%é", "/a/%4é", "/a/%😀", "/a/%", "/a/%4", "/a/%+5"] {
            assert_eq!(path_from_uri(&format!("file://{odd}")), odd);
        }
    }

    #[test]
    fn antigravity_states_follow_the_current_turn() {
        // Newest first: (type, status, at).
        let waiting = [(21, 9, 50), (15, 3, 40), (14, 3, 30)];
        assert_eq!(antigravity_state(&waiting), Some(("waiting", 30, 50)));
        let working = [(15, 8, 50), (14, 3, 30)];
        assert_eq!(antigravity_state(&working).unwrap().0, "working");
        let failed = [(17, 7, 50), (14, 3, 30)];
        assert_eq!(antigravity_state(&failed).unwrap().0, "failed");
        // A step left "running" in an earlier turn doesn't count any more.
        let done = [(15, 3, 90), (14, 3, 80), (132, 2, 20), (14, 3, 10)];
        assert_eq!(antigravity_state(&done), Some(("done", 80, 90)));
        assert_eq!(antigravity_state(&[]), None);
    }

    #[test]
    fn workspace_uris_become_paths() {
        assert_eq!(path_from_uri("file:///c%3A/Users/aryam/OneDrive/Desktop/Light"), "c:/Users/aryam/OneDrive/Desktop/Light");
        assert_eq!(path_from_uri("file:///home/me/app"), "/home/me/app");
        assert_eq!(project_of(&path_from_uri("file:///C:/Users/me/my%20app")), "my app");
    }

    fn agy_conversation(dir: &Path, id: &str, steps: &[(i64, i64, i64, Option<&str>)]) {
        let c = Connection::open(dir.join(format!("{id}.db"))).unwrap();
        c.execute_batch("CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer NOT NULL DEFAULT 0, status integer NOT NULL DEFAULT 0, metadata blob, step_payload blob);").unwrap();
        for (i, (t, s, at, text)) in steps.iter().enumerate() {
            c.execute("INSERT INTO steps VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![i as i64, t, s, meta(*at), text.map(user_payload)]).unwrap();
        }
    }

    #[test]
    fn reads_antigravity_conversations_and_skips_subagents() {
        let home = temp_home("agy");
        let root = home.join(".gemini").join("antigravity");
        let conv = root.join("conversations");
        std::fs::create_dir_all(&conv).unwrap();
        let t = now();
        agy_conversation(&conv, "main", &[(14, 3, t - 30, Some("fix the login page\nplease")), (15, 3, t - 20, None), (21, 9, t - 10, None)]);
        agy_conversation(&conv, "browser", &[(15, 2, t - 5, None)]);
        agy_conversation(&conv, "old", &[(14, 3, t - 3 * 3600, Some("old")), (15, 3, t - 3 * 3600, None)]);
        let s = Connection::open(root.join("conversation_summaries.db")).unwrap();
        s.execute_batch(
            "CREATE TABLE conversation_summaries (conversation_id text PRIMARY KEY, title text, preview text, workspace_uris text, nesting_depth integer, parent_conversation_id text);
             INSERT INTO conversation_summaries VALUES ('main', 'Login fix', '', '[\"file:///c%3A/code/shop\"]', 0, '');
             INSERT INTO conversation_summaries VALUES ('browser', '', '', '', 1, 'main');",
        )
        .unwrap();
        drop(s);
        let live = antigravity_live(&home, t);
        assert_eq!(live.len(), 1, "{live:?}");
        let a = &live[0];
        assert_eq!((a.tool.as_str(), a.state.as_str(), a.project.as_str()), (ANTIGRAVITY, "waiting", "shop"));
        assert_eq!(a.prompt.as_deref(), Some("fix the login page"));
        assert_eq!(a.note.as_deref(), Some("Needs you in Antigravity"));
        assert!(a.ask.is_none());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_t3_code_runs() {
        let home = temp_home("t3");
        let dir = home.join(".t3").join("userdata");
        std::fs::create_dir_all(&dir).unwrap();
        let c = Connection::open(dir.join("statev2.sqlite")).unwrap();
        let iso = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
        let t = now();
        c.execute_batch(
            "CREATE TABLE projection_projects (project_id TEXT PRIMARY KEY, title TEXT NOT NULL, workspace_root TEXT NOT NULL);
             CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL, archived_at TEXT, deleted_at TEXT);
             CREATE TABLE orchestration_v2_projection_runs (run_id TEXT PRIMARY KEY, thread_id TEXT NOT NULL, ordinal INTEGER NOT NULL, provider TEXT NOT NULL, status TEXT NOT NULL, requested_at TEXT NOT NULL, completed_at TEXT);
             CREATE TABLE orchestration_v2_projection_runtime_requests (runtime_request_id TEXT PRIMARY KEY, thread_id TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL, created_at TEXT NOT NULL);
             INSERT INTO projection_projects VALUES ('p', 'Shop', 'C:\\code\\shop');
             INSERT INTO orchestration_v2_projection_threads VALUES ('a', 'p', 'Add dark mode', NULL, NULL);
             INSERT INTO orchestration_v2_projection_threads VALUES ('b', 'p', 'Codex thread', NULL, NULL);
             INSERT INTO projection_projects VALUES ('s', 'Scratch', 'C:\\Users\\me\\.t3\\scratch');
             INSERT INTO orchestration_v2_projection_threads VALUES ('c', 'p', 'Asked a question', NULL, NULL);
             INSERT INTO orchestration_v2_projection_threads VALUES ('d', 's', 'Quick chat', NULL, NULL);",
        )
        .unwrap();
        let run = |id: &str, thread: &str, ord: i64, provider: &str, status: &str, at: i64, done: Option<i64>| {
            c.execute("INSERT INTO orchestration_v2_projection_runs VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)", rusqlite::params![id, thread, ord, provider, status, iso(at), done.map(iso)]).unwrap();
        };
        run("a1", "a", 1, "opencode", "completed", t - 900, Some(t - 800));
        run("a2", "a", 2, "opencode", "running", t - 60, None);
        run("b1", "b", 1, "codex", "running", t - 60, None);
        run("c1", "c", 1, "claudeAgent", "running", t - 60, None);
        run("d1", "d", 1, "opencode", "completed", t - 100, Some(t - 90));
        run("e1", "zz", 1, "opencode", "running", t - 60, None);
        c.execute("INSERT INTO orchestration_v2_projection_runtime_requests VALUES ('r', 'c', 'user_input', 'pending', ?1)", [iso(t - 30)]).unwrap();
        drop(c);
        let mut live = t3_live(&home.join(".t3"), t);
        live.sort_by(|x, y| x.id.cmp(&y.id));
        let got: Vec<_> = live.iter().map(|a| (a.id.as_str(), a.state.as_str(), a.project.as_str(), a.prompt.as_deref())).collect();
        assert_eq!(got, [("t3:claudeAgent:c", "waiting", "shop", Some("Asked a question")), ("t3:opencode:a", "working", "shop", Some("Add dark mode")), ("t3:opencode:d", "done", "T3 Code", Some("Quick chat"))]);
        assert_eq!(live[0].note.as_deref(), Some("Has a question for you in T3 Code"));
        // With the sessions' own ids, Codex's threads are there to be linked.
        let c = Connection::open(dir.join("statev2.sqlite")).unwrap();
        c.execute_batch(
            r#"CREATE TABLE orchestration_v2_projection_provider_threads (thread_id TEXT, updated_at TEXT, payload_json TEXT);
             INSERT INTO orchestration_v2_projection_provider_threads VALUES ('b', '2', '{"nativeThreadRef":{"nativeId":"new"}}'), ('b', '1', '{"nativeThreadRef":{"nativeId":"old"}}'), ('c', '1', '{"nativeThreadRef":null}');"#,
        )
        .unwrap();
        let linked = t3_read(&c);
        assert_eq!(linked.iter().find(|a| a.id == "t3:codex:b").unwrap().twin.as_deref(), Some("new"));
        assert!(linked.iter().find(|a| a.id == "t3:claudeAgent:c").unwrap().twin.is_none());
        drop(c);
        assert_eq!((t3_thread(&live[0].id), live[0].place), (Some("c"), Some("window")));
        assert_eq!(t3_thread("t3:claudeAgent:mcp:0a"), Some("mcp:0a"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn t3_states() {
        assert_eq!(t3_state("completed", None), ("done", None));
        assert_eq!(t3_state("interrupted", None), ("done", Some("Stopped")));
        assert_eq!(t3_state("failed", None).0, "failed");
        assert_eq!(t3_state("starting", None).0, "working");
        assert_eq!(t3_state("running", Some("approval")).0, "waiting");
    }

    #[test]
    fn reads_zcode_turns_and_approvals() {
        let home = temp_home("zc");
        let dir = home.join(".zcode").join("cli").join("db");
        std::fs::create_dir_all(&dir).unwrap();
        let c = Connection::open(dir.join("db.sqlite")).unwrap();
        let ms = |t: i64| t * 1000;
        let t = now();
        c.execute_batch(
            "CREATE TABLE session (id text primary key, parent_id text, directory text not null, title text not null, time_archived integer, time_deleted integer);
             CREATE TABLE turn_usage (session_id text not null, turn_id text not null, status text not null, started_at integer not null, completed_at integer);
             CREATE TABLE tool_usage (id text primary key, session_id text not null, tool_name text not null, approval_status text, status text not null, started_at integer not null);",
        )
        .unwrap();
        c.execute("INSERT INTO session VALUES ('s1', NULL, 'C:\\code\\api', 'Speed up the tests', NULL, NULL)", []).unwrap();
        c.execute("INSERT INTO session VALUES ('s1-sub', 's1', 'C:\\code\\api', 'Subagent', NULL, NULL)", []).unwrap();
        c.execute("INSERT INTO session VALUES ('s2', NULL, 'C:\\Users\\me\\.zcode\\workspace\\abc', 'Just chatting', NULL, NULL)", []).unwrap();
        for (s, turn, status, at, done) in [("s1", "t1", "completed", t - 600, Some(t - 500)), ("s1", "t2", "running", t - 60, None), ("s1-sub", "t3", "running", t - 50, None), ("s2", "t4", "completed", t - 120, Some(t - 100))] {
            c.execute("INSERT INTO turn_usage VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![s, turn, status, ms(at), done.map(ms)]).unwrap();
        }
        c.execute("INSERT INTO tool_usage VALUES ('x', 's1-sub', 'bash', 'requested', 'running', ?1)", [ms(t - 40)]).unwrap();
        drop(c);
        let mut live = zcode_live(&home, t);
        live.sort_by(|x, y| x.id.cmp(&y.id));
        let got: Vec<_> = live.iter().map(|a| (a.id.as_str(), a.state.as_str(), a.project.as_str())).collect();
        assert_eq!(got, [("zcode:s1", "waiting", "api"), ("zcode:s2", "done", "ZCode")]);
        assert_eq!(live[0].note.as_deref(), Some("Wants to use bash · answer in ZCode"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn finished_sessions_leave_and_stuck_ones_expire() {
        let at = 10_000;
        assert!(shows("done", at - 60, at));
        assert!(!shows("done", at - SHOW_DONE, at));
        assert!(shows("waiting", at - SHOW_DONE - 60, at));
        assert!(!shows("working", at - STALE, at));
    }

    #[test]
    fn missing_apps_show_nothing() {
        let home = temp_home("none");
        assert!(antigravity_live(&home, now()).is_empty());
        assert!(t3_live(&home.join(".t3"), now()).is_empty());
        assert!(zcode_live(&home, now()).is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }
}
