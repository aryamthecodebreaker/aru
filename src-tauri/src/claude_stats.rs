//! Claude Code activity from its local logs (~/.claude/projects/**/*.jsonl):
//! messages, tokens, cache reads, tool calls, sessions and projects per day.
//!
//! The logs are large (gigabytes) and append-only, so each file is read from
//! the byte offset where the last pass stopped and per-day totals are kept in
//! SQLite. Claude Code writes one line per content block, all sharing the
//! message id; a message is counted once, tool calls once per block.

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{params, Connection, ErrorCode};
use serde::{Deserialize, Serialize};

/// Only logs touched in this many days are indexed (the heatmap's span).
pub const DAYS: i64 = 112;

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
    #[serde(rename = "sessionId")]
    session_id: Option<String>,
    message: Option<Msg>,
}

#[derive(Deserialize)]
struct Msg {
    id: Option<String>,
    usage: Option<Usage>,
    content: Option<Vec<Block>>,
}

#[derive(Deserialize, Default, Clone, Copy)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Counts {
    pub messages: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub tool_calls: u64,
}

/// What one pass over a chunk of a log produced.
#[derive(Default, Debug)]
pub struct Chunk {
    /// (day, project) -> counts
    pub usage: HashMap<(String, String), Counts>,
    /// (day, session)
    pub sessions: Vec<(String, String)>,
    pub last_id: Option<String>,
}

fn project_of(cwd: &str) -> String {
    cwd.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(cwd).to_string()
}

/// Parse log lines. `last_id` is the message id the previous chunk ended
/// on, so a message split across two passes isn't counted twice.
pub fn scan<I: Iterator<Item = String>>(lines: I, last_id: Option<String>) -> Chunk {
    let mut out = Chunk { last_id, ..Default::default() };
    let mut seen_sessions = std::collections::HashSet::new();
    // Tokens of the message currently being read; its last line carries the
    // final usage, so it's committed when the id changes.
    let mut pending: Option<((String, String), Usage)> = None;
    let flush = |out: &mut Chunk, p: &mut Option<((String, String), Usage)>| {
        if let Some((key, u)) = p.take() {
            let c = out.usage.entry(key).or_default();
            c.input += u.input_tokens + u.cache_creation_input_tokens;
            c.output += u.output_tokens;
            c.cache_read += u.cache_read_input_tokens;
        }
    };
    for line in lines {
        if !line.contains("\"type\":\"assistant\"") {
            continue;
        }
        let Ok(l) = serde_json::from_str::<Line>(&line) else { continue };
        if l.kind.as_deref() != Some("assistant") {
            continue;
        }
        let (Some(ts), Some(msg)) = (l.timestamp, l.message) else { continue };
        let Ok(t) = chrono::DateTime::parse_from_rfc3339(&ts) else { continue };
        let day = t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        let project = l.cwd.as_deref().map(project_of).unwrap_or_else(|| "Unknown".into());
        let key = (day.clone(), project);
        let tools = msg.content.as_ref().map(|c| c.iter().filter(|b| b.kind.as_deref() == Some("tool_use")).count()).unwrap_or(0) as u64;
        out.usage.entry(key.clone()).or_default().tool_calls += tools;
        if let Some(sid) = l.session_id {
            if seen_sessions.insert((day.clone(), sid.clone())) {
                out.sessions.push((day.clone(), sid));
            }
        }
        let id = msg.id.unwrap_or_default();
        let same = !id.is_empty() && out.last_id.as_deref() == Some(id.as_str());
        if !same {
            flush(&mut out, &mut pending);
            out.usage.entry(key.clone()).or_default().messages += 1;
            out.last_id = Some(id);
            pending = Some((key, msg.usage.unwrap_or_default()));
        } else if let (Some(p), Some(u)) = (pending.as_mut(), msg.usage) {
            p.1 = u;
        }
    }
    flush(&mut out, &mut pending);
    out
}

fn logs_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join(".claude").join("projects"))
}

fn recent_logs(dir: &Path) -> Vec<(PathBuf, u64)> {
    let cutoff = SystemTime::now() - Duration::from_secs(DAYS as u64 * 86_400);
    walkdir::WalkDir::new(dir)
        .max_depth(4)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            (m.modified().ok()? >= cutoff).then(|| (e.path().to_path_buf(), m.len()))
        })
        .collect()
}

/// What was read from one log, not yet in the database.
struct Read {
    path: String,
    /// Where the next pass goes on.
    offset: u64,
    chunk: Chunk,
}

/// Totals and offset go in together or not at all, so nothing counts twice.
fn save(conn: &mut Connection, path: &str, offset: u64, chunk: &Chunk) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    save_in(&tx, path, offset, chunk)?;
    tx.commit()
}

/// Write many logs in one commit: a disk flush for each is slow, and
/// everything else that needs the database waits for it.
fn save_all(conn: &mut Connection, batch: &mut Vec<Read>) {
    let all = |conn: &mut Connection| {
        let tx = conn.transaction()?;
        batch.iter().try_for_each(|r| save_in(&tx, &r.path, r.offset, &r.chunk))?;
        tx.commit()
    };
    match all(conn) {
        Ok(()) => {}
        // Someone else is writing: nothing was saved, so try again later.
        Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => return,
        // One log's rows were refused: don't let it hold back the others.
        Err(_) => {
            for r in batch.iter() {
                let _ = save(conn, &r.path, r.offset, &r.chunk);
            }
        }
    }
    batch.clear();
}

fn save_in(tx: &Connection, path: &str, offset: u64, chunk: &Chunk) -> rusqlite::Result<()> {
    for ((day, project), c) in &chunk.usage {
        tx.execute(
            "INSERT INTO claude_usage(day, project, messages, input, output, cache_read, tool_calls)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(day, project) DO UPDATE SET
               messages = messages + excluded.messages, input = input + excluded.input,
               output = output + excluded.output, cache_read = cache_read + excluded.cache_read,
               tool_calls = tool_calls + excluded.tool_calls",
            params![day, project, c.messages as i64, c.input as i64, c.output as i64, c.cache_read as i64, c.tool_calls as i64],
        )?;
    }
    for (day, s) in &chunk.sessions {
        tx.execute("INSERT OR IGNORE INTO claude_sessions(day, session) VALUES (?1, ?2)", params![day, s])?;
    }
    tx.execute(
        "INSERT INTO claude_files(path, offset, last_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(path) DO UPDATE SET offset = excluded.offset, last_id = excluded.last_id",
        params![path, offset as i64, chunk.last_id],
    )?;
    Ok(())
}

/// How far each log has been read, and the message id it stopped on.
fn offsets(conn: &Connection) -> rusqlite::Result<HashMap<String, (u64, Option<String>)>> {
    let mut s = conn.prepare("SELECT path, offset, last_id FROM claude_files")?;
    let rows = s.query_map([], |r| Ok((r.get(0)?, (r.get::<_, i64>(1)? as u64, r.get(2)?))))?;
    rows.collect()
}

/// Read whatever is new in every recent log. The database lock is only held
/// while writing totals, about once a second, never while reading the logs.
pub fn index(db: &std::sync::Mutex<Connection>) {
    if let Some(dir) = logs_dir() {
        index_dir(db, &dir);
    }
}

fn index_dir(db: &std::sync::Mutex<Connection>, dir: &Path) {
    let mut known = {
        let Ok(c) = db.lock() else { return };
        // Without the offsets every log would be counted again from its start.
        let Ok(known) = offsets(&c) else { return };
        known
    };
    let mut batch = Vec::new();
    let mut saved = Instant::now();
    for (path, len) in recent_logs(dir) {
        if !batch.is_empty() && saved.elapsed() >= Duration::from_secs(1) {
            let Ok(mut c) = db.lock() else { return };
            save_all(&mut c, &mut batch);
            saved = Instant::now();
        }
        let key = path.to_string_lossy().to_string();
        let (offset, last_id) = known.remove(&key).unwrap_or((0, None));
        // Shrunk means rewritten: start over is wrong (totals would double),
        // so just follow the new end.
        if len < offset {
            batch.push(Read { path: key, offset: len, chunk: Chunk { last_id, ..Default::default() } });
            continue;
        }
        if len == offset {
            continue;
        }
        let Ok(mut f) = fs::File::open(&path) else { continue };
        if f.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        // Stop at the last complete line; a half-written line is read next time.
        let mut reader = BufReader::new(f);
        // One line in memory at a time: the first pass over a long session's
        // log can be hundreds of megabytes.
        let mut consumed = 0u64;
        let lines = std::iter::from_fn(|| {
            let mut buf = String::new();
            let n = reader.read_line(&mut buf).ok()?;
            if !buf.ends_with('\n') {
                return None;
            }
            consumed += n as u64;
            Some(buf)
        });
        let chunk = scan(lines, last_id);
        batch.push(Read { path: key, offset: offset + consumed, chunk });
    }
    if !batch.is_empty() {
        let Ok(mut c) = db.lock() else { return };
        save_all(&mut c, &mut batch);
    }
}

#[derive(Serialize, Debug, Default)]
pub struct ProjectShare {
    pub project: String,
    pub messages: u64,
}

#[derive(Serialize, Debug, Default)]
pub struct DayCount {
    pub day: String,
    pub messages: u64,
}

#[derive(Serialize, Debug, Default)]
pub struct ClaudeStats {
    pub today: Counts,
    pub sessions_today: u64,
    /// Oldest first, DAYS long, zero-filled.
    pub days: Vec<DayCount>,
    pub streak: u64,
    pub active_days: u64,
    pub busiest: Option<DayCount>,
    pub projects_today: Vec<ProjectShare>,
    pub projects_week: Vec<ProjectShare>,
}

fn projects_since(conn: &Connection, from: &str) -> rusqlite::Result<Vec<ProjectShare>> {
    let mut s = conn.prepare(
        "SELECT project, SUM(messages) m FROM claude_usage WHERE day >= ?1 GROUP BY project HAVING m > 0 ORDER BY m DESC LIMIT 8",
    )?;
    let rows = s.query_map([from], |r| Ok(ProjectShare { project: r.get(0)?, messages: r.get::<_, i64>(1)? as u64 }))?;
    rows.collect()
}

pub fn stats(conn: &Connection, today: chrono::NaiveDate) -> rusqlite::Result<ClaudeStats> {
    let fmt = |d: chrono::NaiveDate| d.format("%Y-%m-%d").to_string();
    let t = fmt(today);
    let today_counts = conn
        .query_row(
            "SELECT COALESCE(SUM(messages),0), COALESCE(SUM(input),0), COALESCE(SUM(output),0),
                    COALESCE(SUM(cache_read),0), COALESCE(SUM(tool_calls),0) FROM claude_usage WHERE day = ?1",
            [&t],
            |r| {
                Ok(Counts {
                    messages: r.get::<_, i64>(0)? as u64,
                    input: r.get::<_, i64>(1)? as u64,
                    output: r.get::<_, i64>(2)? as u64,
                    cache_read: r.get::<_, i64>(3)? as u64,
                    tool_calls: r.get::<_, i64>(4)? as u64,
                })
            },
        )?;
    let mut out = ClaudeStats { today: today_counts, ..Default::default() };
    out.sessions_today = conn.query_row("SELECT COUNT(*) FROM claude_sessions WHERE day = ?1", [&t], |r| r.get::<_, i64>(0))? as u64;
    let first = today - chrono::Duration::days(DAYS - 1);
    let mut per_day: HashMap<String, u64> = HashMap::new();
    {
        let mut s = conn.prepare("SELECT day, SUM(messages) FROM claude_usage WHERE day >= ?1 GROUP BY day")?;
        for row in s.query_map([fmt(first)], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))? {
            let (d, m) = row?;
            per_day.insert(d, m);
        }
    }
    out.days = (0..DAYS)
        .map(|i| {
            let day = fmt(first + chrono::Duration::days(i));
            let messages = per_day.get(&day).copied().unwrap_or(0);
            DayCount { day, messages }
        })
        .collect();
    out.active_days = out.days.iter().filter(|d| d.messages > 0).count() as u64;
    // A streak survives a quiet today until the day is over.
    let mut it = out.days.iter().rev().peekable();
    if it.peek().is_some_and(|d| d.messages == 0) {
        it.next();
    }
    out.streak = it.take_while(|d| d.messages > 0).count() as u64;
    out.busiest = out.days.iter().filter(|d| d.messages > 0).max_by_key(|d| d.messages).map(|d| DayCount { day: d.day.clone(), messages: d.messages });
    out.projects_today = projects_since(conn, &t)?;
    out.projects_week = projects_since(conn, &fmt(today - chrono::Duration::days(6)))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, ts: &str, cwd: &str, out: u64, tool: bool) -> String {
        let block = if tool { r#"{"type":"tool_use","name":"Bash"}"# } else { r#"{"type":"text","text":"hi"}"# };
        format!(
            r#"{{"type":"assistant","timestamp":"{ts}","cwd":"{cwd}","sessionId":"s1","message":{{"id":"{id}","usage":{{"input_tokens":2,"cache_creation_input_tokens":10,"cache_read_input_tokens":100,"output_tokens":{out}}},"content":[{block}]}}}}"#
        )
    }

    #[test]
    fn counts_each_message_once_and_every_tool_block() {
        let cwd = r"C:\\Users\\me\\my-project";
        let lines = vec![
            r#"{"type":"user","message":{"content":"hello"}}"#.to_string(),
            line("m1", "2026-12-03T10:00:00Z", cwd, 5, false),
            line("m1", "2026-12-03T10:00:01Z", cwd, 40, true), // same message, final usage
            line("m2", "2026-12-03T10:01:00Z", cwd, 7, true),
        ];
        let c = scan(lines.into_iter(), None);
        assert_eq!(c.usage.len(), 1);
        let (key, v) = c.usage.iter().next().unwrap();
        assert_eq!(key.1, "my-project");
        assert_eq!(v.messages, 2);
        assert_eq!(v.output, 47);
        assert_eq!(v.input, 24);
        assert_eq!(v.cache_read, 200);
        assert_eq!(v.tool_calls, 2);
        assert_eq!(c.sessions.len(), 1);
        assert_eq!(c.last_id.as_deref(), Some("m2"));

        // Next pass continues m2: no new message, but its tool call counts.
        let c2 = scan(vec![line("m2", "2026-12-03T10:01:02Z", cwd, 9, true)].into_iter(), Some("m2".into()));
        let v2 = c2.usage.values().next().unwrap();
        assert_eq!((v2.messages, v2.tool_calls, v2.output), (0, 1, 0));
    }

    #[test]
    fn a_rewritten_shorter_log_is_followed_from_its_new_end() {
        let dir = std::env::temp_dir().join(format!("aru-claude-stats-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let log = dir.join("a.jsonl");
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        let db = std::sync::Mutex::new(c);
        let total = || db.lock().unwrap().query_row("SELECT COALESCE(SUM(messages),0) FROM claude_usage", [], |r| r.get::<_, i64>(0)).unwrap();
        let row = |id: &str| line(id, "2026-12-03T10:00:00Z", "/p", 5, false) + "\n";

        // The last line is still being written: it waits for the next pass.
        fs::write(&log, row("m1") + &row("m2") + &row("m3") + "{\"type\"").unwrap();
        index_dir(&db, &dir);
        assert_eq!(total(), 3);
        fs::write(&log, row("m3")).unwrap();
        index_dir(&db, &dir);
        assert_eq!(total(), 3, "nothing counted twice");
        fs::write(&log, row("m3") + &row("m4")).unwrap();
        index_dir(&db, &dir);
        assert_eq!(total(), 4, "new messages count straight away");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Commits in a write-ahead log: its frames that end a transaction.
    fn commits(wal: &Path) -> usize {
        fs::read(wal).unwrap()[32..].chunks(24 + 4096).filter(|f| f[4..8] != [0; 4]).count()
    }

    #[test]
    fn many_logs_share_a_commit() {
        let dir = std::env::temp_dir().join(format!("aru-claude-batch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let log = |i: usize| dir.join(format!("{i:02}.jsonl"));
        for i in 0..40 {
            fs::write(log(i), line(&format!("m{i}"), "2026-12-03T10:00:00Z", "/p", 5, false) + "\n").unwrap();
        }
        let c = crate::db::open(&dir.join("aru.db")).unwrap();
        // The database refuses one of the logs.
        c.execute_batch(
            "CREATE TRIGGER no BEFORE INSERT ON claude_files WHEN NEW.path LIKE '%07.jsonl' BEGIN SELECT RAISE(ABORT, 'no'); END;
             PRAGMA wal_checkpoint(TRUNCATE);",
        )
        .unwrap();
        let db = std::sync::Mutex::new(c);
        let total = || db.lock().unwrap().query_row("SELECT COALESCE(SUM(messages),0) FROM claude_usage", [], |r| r.get::<_, i64>(0)).unwrap();
        index_dir(&db, &dir);
        assert_eq!(total(), 39, "a refused log leaves the others alone and is not half counted");
        db.lock().unwrap().execute_batch("DROP TRIGGER no; DELETE FROM claude_usage; DELETE FROM claude_files; PRAGMA wal_checkpoint(TRUNCATE);").unwrap();

        index_dir(&db, &dir);
        assert_eq!(total(), 40);
        let n = commits(&dir.join("aru.db-wal"));
        assert!(n < 10, "{n} commits for 40 logs");
        index_dir(&db, &dir);
        assert_eq!(total(), 40, "nothing counted twice");
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_locked_database_loses_and_doubles_nothing() {
        let dir = std::env::temp_dir().join(format!("aru-claude-locked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut c = crate::db::open(&dir.join("aru.db")).unwrap();
        c.busy_timeout(Duration::from_millis(1)).unwrap();
        let other = Connection::open(dir.join("aru.db")).unwrap();
        let chunk = scan([line("m1", "2026-12-03T10:00:00Z", "/p", 5, false)].into_iter(), None);
        let mut batch = vec![Read { path: "a".into(), offset: 9, chunk }];
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        save_all(&mut c, &mut batch);
        assert_eq!(batch.len(), 1, "kept for the next try");
        other.execute_batch("COMMIT").unwrap();
        save_all(&mut c, &mut batch);
        assert!(batch.is_empty());
        let messages: i64 = c.query_row("SELECT SUM(messages) FROM claude_usage", [], |r| r.get(0)).unwrap();
        assert_eq!((messages, offsets(&c).unwrap()["a"].0), (1, 9));
        drop((c, other));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stats_streak_and_projects() {
        let mut c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let mut chunk = Chunk::default();
        for (d, p, m) in [("2026-12-01", "aru", 3), ("2026-12-02", "amy", 5), ("2026-12-03", "aru", 2), ("2026-11-20", "amy", 9)] {
            chunk.usage.insert((d.into(), p.into()), Counts { messages: m, ..Default::default() });
        }
        chunk.sessions.push(("2026-12-03".into(), "s1".into()));
        save(&mut c, "a.jsonl", 10, &chunk).unwrap();
        let s = stats(&c, today).unwrap();
        assert_eq!(s.today.messages, 2);
        assert_eq!(s.sessions_today, 1);
        assert_eq!(s.streak, 3);
        assert_eq!(s.active_days, 4);
        assert_eq!(s.busiest.as_ref().unwrap().day, "2026-11-20");
        assert_eq!(s.days.len(), DAYS as usize);
        assert_eq!(s.days.last().unwrap().messages, 2);
        assert_eq!(s.projects_week[0].project, "aru");
        assert_eq!(s.projects_week[0].messages, 5);
        assert_eq!(s.projects_today.len(), 1);
    }
}
