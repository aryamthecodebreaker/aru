//! AI plan limits, read from what the tools themselves write on disk.
//!
//! - Codex logs `rate_limits` (primary = 5-hour, secondary = weekly) in its
//!   session files under `~/.codex/sessions`.
//! - Claude Code hands `rate_limits` to its status-line command. Aru can wrap
//!   the user's existing status line with a tiny script that saves a copy
//!   (installed only when the user clicks "Connect Claude"). Only terminals
//!   have a status line; claude_limits.rs hears from the other sessions.
//!
//! When a source has nothing, the UI says "no data yet". Nothing is guessed.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Window {
    pub used_percent: f64,
    /// Unix seconds when this window resets.
    pub resets_at: Option<i64>,
    pub window_minutes: Option<i64>,
    /// The reset time passed after the last reading, so `used_percent` is
    /// Aru's inference (0), not something the tool reported.
    pub reset_passed: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Limits {
    pub five_hour: Option<Window>,
    pub weekly: Option<Window>,
    /// Unix seconds of the reading.
    pub read_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageSnapshot {
    pub claude: Option<Limits>,
    pub codex: Option<Limits>,
    pub claude_connected: bool,
    pub claude_plan: Option<String>,
    /// Google Antigravity activity from its own conversation files.
    pub antigravity: Option<crate::antigravity::AntigravityUsage>,
    /// Plan limits of the other agents T3 Code runs, as it last read them.
    pub t3code: Vec<crate::t3::Plan>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// Where a coding agent keeps its files: the folder its own setting names,
/// else the usual one in the home folder.
fn agent_dir(moved: Option<std::ffi::OsString>, usual: &str) -> Option<PathBuf> {
    moved.filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| Some(home()?.join(usual)))
}

pub fn claude_dir() -> Option<PathBuf> {
    agent_dir(std::env::var_os("CLAUDE_CONFIG_DIR"), ".claude")
}

pub fn codex_dir() -> Option<PathBuf> {
    agent_dir(std::env::var_os("CODEX_HOME"), ".codex")
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// A window whose reset time has passed has, by definition, nothing used in
/// it yet (any new use would have produced a newer reading). Marked as
/// inferred, so the UI can say so instead of showing a confident 0%.
pub(crate) fn settle(w: Window, at: i64) -> Window {
    match w.resets_at {
        Some(r) if r <= at => Window { used_percent: 0.0, resets_at: None, reset_passed: true, ..w },
        _ => w,
    }
}

pub(crate) fn epoch_of(v: &Value) -> Option<i64> {
    if let Some(n) = v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)) {
        // Some versions write milliseconds.
        return Some(if n > 10_000_000_000 { n / 1000 } else { n });
    }
    let s = v.as_str()?;
    chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp())
}

// ------------------------------------------------------------------ Codex

fn codex_window(v: &Value) -> Option<Window> {
    if v.is_null() {
        return None;
    }
    Some(Window {
        used_percent: v.get("used_percent")?.as_f64()?,
        resets_at: v.get("resets_at").and_then(epoch_of),
        window_minutes: v.get("window_minutes").and_then(Value::as_i64),
        reset_passed: false,
    })
}

/// Parse one Codex session line. Only `limit_id == "codex"` lines with a real
/// primary window count (other ids such as "premium" carry nulls).
pub fn parse_codex_line(line: &str) -> Option<Limits> {
    if !line.contains("\"rate_limits\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let rl = v.get("payload")?.get("rate_limits")?;
    if rl.get("limit_id").and_then(Value::as_str) != Some("codex") {
        return None;
    }
    let five = codex_window(rl.get("primary")?)?;
    let weekly = rl.get("secondary").and_then(codex_window);
    let read_at = v
        .get("timestamp")
        .and_then(epoch_of)
        .unwrap_or_else(now);
    Some(Limits { five_hour: Some(five), weekly, read_at })
}

fn newest_files(dir: &Path, ext: &str, limit: usize) -> Vec<PathBuf> {
    let mut files: Vec<(SystemTime, PathBuf)> = walkdir::WalkDir::new(dir)
        .max_depth(4)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == ext))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.into_path())))
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.into_iter().take(limit).map(|(_, p)| p).collect()
}

/// Read only the last `max` bytes of a file (session logs get large).
pub(crate) fn tail(path: &Path, max: u64) -> String {
    let Ok(mut f) = fs::File::open(path) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > max {
        let _ = f.seek(SeekFrom::Start(len - max));
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

pub fn codex_limits() -> Option<Limits> {
    static READ: Mutex<Option<LimitLogs>> = Mutex::new(None);
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    codex_limits_in(&codex_dir()?.join("sessions"), read.get_or_insert_default())
}

/// How far back a log is searched for a limit reading.
const LIMITS_TAIL: u64 = 4 * 1024 * 1024;
/// How much of a log is compared to tell that it only grew.
const MARK: usize = 1024;

/// A session log as last searched for a limit reading.
struct LimitLog {
    size: u64,
    saved: Option<SystemTime>,
    /// Where its last whole line ends, and the bytes just before that.
    whole: u64,
    mark: Vec<u8>,
    /// The newest reading, and where its line starts.
    reading: Option<(u64, Limits)>,
}

/// The logs the last search went through (at most 40). The notch asks every
/// minute, so only what was added to a log since then is read.
#[derive(Default)]
struct LimitLogs {
    logs: HashMap<PathBuf, LimitLog>,
    #[cfg(test)]
    bytes: usize,
}

impl LimitLogs {
    /// `known` brought up to date with the file. A log that didn't just grow
    /// is read again like a new one.
    fn read(&mut self, path: &Path, m: &fs::Metadata, known: Option<LimitLog>) -> Option<LimitLog> {
        let (size, saved) = (m.len(), m.modified().ok());
        let first = size.saturating_sub(LIMITS_TAIL);
        let known = match known {
            Some(k) if k.size == size && k.saved == saved => return Some(k),
            k => k.filter(|k| size > k.size && k.whole >= first),
        };
        let mut f = fs::File::open(path).ok()?;
        let mut load = |from: u64| {
            let mut buf = Vec::with_capacity((size - from) as usize);
            f.seek(SeekFrom::Start(from)).ok()?;
            f.by_ref().take(size - from).read_to_end(&mut buf).ok()?;
            #[cfg(test)]
            {
                self.bytes += buf.len();
            }
            Some(buf)
        };
        let grown = known.and_then(|k| {
            let from = k.whole - k.mark.len() as u64;
            let buf = load(from)?;
            buf.starts_with(&k.mark).then_some((from, buf, k.mark.len(), k.reading))
        });
        let (from, buf, seen, old) = match grown {
            Some(g) => g,
            None => (first, load(first)?, 0, None),
        };
        let mut end = buf.len();
        let mut found = None;
        for line in buf[seen..].rsplit(|b| *b == b'\n') {
            let start = end - line.len();
            if let Some(l) = parse_codex_line(&String::from_utf8_lossy(line)) {
                found = Some((from + start as u64, l));
                break;
            }
            end = start.saturating_sub(1);
        }
        // The last line may still be half written: it's read again next time.
        let whole = buf[seen..].iter().rposition(|b| *b == b'\n').map_or(seen, |i| seen + i + 1);
        Some(LimitLog {
            size: from + buf.len() as u64,
            saved,
            whole: from + whole as u64,
            mark: buf[whole.saturating_sub(MARK)..whole].to_vec(),
            reading: found.or(old.filter(|o| o.0 >= first)),
        })
    }
}

/// The newest Codex limit reading in a sessions folder. Codex also writes
/// small helper sessions (the "guardian" reviewer, one per turn) that carry
/// no limits, so a fixed "newest 6 files" can miss the one session that does.
/// Instead walk files newest first and stop once a file is older than the
/// best reading found: nothing in it can be newer.
fn codex_limits_in(dir: &Path, read: &mut LimitLogs) -> Option<Limits> {
    let mut before = std::mem::take(&mut read.logs);
    let mut best: Option<Limits> = None;
    for file in newest_files(dir, "jsonl", 40) {
        let Ok(m) = fs::metadata(&file) else { continue };
        if let Some(b) = &best {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            if mtime.is_some_and(|m| m < b.read_at) {
                break;
            }
        }
        let asked = now();
        let known = before.remove(&file);
        let Some(log) = read.read(&file, &m, known) else { continue };
        let found = log.reading.as_ref().map(|r| r.1.clone());
        // A reading without a time of its own counts as made when it's read,
        // so that log isn't remembered.
        if found.as_ref().is_none_or(|l| l.read_at < asked) {
            read.logs.insert(file, log);
        }
        if let Some(l) = found {
            if best.as_ref().is_none_or(|b| l.read_at > b.read_at) {
                best = Some(l);
            }
        }
    }
    let at = now();
    best.map(|l| Limits {
        five_hour: l.five_hour.map(|w| settle(w, at)),
        weekly: l.weekly.map(|w| settle(w, at)),
        read_at: l.read_at,
    })
}

/// Seconds a finished Codex turn must stay finished before it counts. Goal
/// mode ends a turn and starts the next one in the same second, so a
/// `task_complete` alone doesn't mean the work is done.
pub const CODEX_SETTLE: i64 = 8;

/// How a Codex turn stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Turn {
    Running,
    Finished,
    /// The user interrupted it.
    Stopped,
}

/// The last turn event in one Codex session log, and when (unix secs).
pub fn last_codex_turn(text: &str) -> Option<(Turn, i64)> {
    let mut last = None;
    for line in text.lines() {
        if !["\"task_started\"", "\"task_complete\"", "\"turn_aborted\""].iter().any(|k| line.contains(k)) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let turn = match v.pointer("/payload/type").and_then(Value::as_str) {
            Some("task_complete") => Turn::Finished,
            Some("task_started") => Turn::Running,
            Some("turn_aborted") => Turn::Stopped,
            _ => continue,
        };
        if let Some(t) = v.get("timestamp").and_then(epoch_of) {
            last = Some((turn, t));
        }
    }
    last
}

/// How often every session folder is looked through. In between, only the
/// newest logs and today's folder are: new sessions always start there.
const WALK_EVERY: Duration = Duration::from_secs(30);
const LOGS_KEPT: usize = 8;
/// How many are looked at to find those. A log's saved time can be hours old
/// while Codex still writes to it: Windows sets it when the file is closed.
const LOGS_SEEN: usize = 64;

/// One Codex session log, as last read.
#[derive(Clone)]
struct Log {
    path: PathBuf,
    size: u64,
    /// When its last event happened, in Unix seconds.
    wrote: i64,
    turn: Option<(Turn, i64)>,
    id: Option<String>,
    cwd: String,
}

/// The newest Codex session logs. Two loops ask every few seconds, so a log
/// is read again only once it has changed.
#[derive(Default)]
struct Logs {
    walked: Option<Instant>,
    /// Size and last event of every log looked at.
    seen: HashMap<PathBuf, (u64, i64)>,
    /// Newest first.
    logs: Vec<Log>,
    #[cfg(test)]
    reads: usize,
}

impl Logs {
    fn refresh(&mut self, dir: &Path, today: chrono::NaiveDate) -> &[Log] {
        let mut paths: Vec<PathBuf> = self.seen.keys().cloned().collect();
        if self.walked.is_none_or(|t| t.elapsed() >= WALK_EVERY) {
            self.walked = Some(Instant::now());
            paths = newest_files(dir, "jsonl", LOGS_SEEN);
            paths.extend(self.logs.iter().map(|l| l.path.clone()));
        } else {
            paths.extend(newest_files(&dir.join(today.format("%Y/%m/%d").to_string()), "jsonl", LOGS_KEPT));
        }
        paths.sort_unstable();
        paths.dedup();
        let before = std::mem::take(&mut self.seen);
        for p in paths {
            // Asked of the file itself: Windows' folder listings lag behind
            // for a log that is still open.
            let Ok(m) = fs::metadata(&p) else { continue };
            let wrote = match before.get(&p) {
                Some(&(size, wrote)) if size == m.len() => wrote,
                _ => last_event(&tail(&p, 32 * 1024)).or_else(|| Some(m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64)).unwrap_or(0),
            };
            self.seen.insert(p, (m.len(), wrote));
        }
        let mut found: Vec<(i64, u64, PathBuf)> = self.seen.iter().map(|(p, &(size, wrote))| (wrote, size, p.clone())).collect();
        found.sort_unstable_by(|a, b| b.cmp(a));
        found.truncate(LOGS_KEPT);
        let mut old = std::mem::take(&mut self.logs);
        for (wrote, size, path) in found {
            let known = old.iter().position(|l| l.path == path).map(|i| old.swap_remove(i));
            let log = match known {
                Some(l) if l.size == size => l,
                known => {
                    #[cfg(test)]
                    {
                        self.reads += 1;
                    }
                    // A long turn's start can be further back than this reads;
                    // then what was known still holds.
                    let turn = last_codex_turn(&tail(&path, 512 * 1024)).or(known.as_ref().and_then(|l| l.turn));
                    // The first line never changes once it's there.
                    let (id, cwd) = match known {
                        Some(l) if l.id.is_some() => (l.id, l.cwd),
                        _ => {
                            let meta = head_line(&path);
                            let text = |k: &str| meta.as_ref().and_then(|v| v.pointer(k)).and_then(Value::as_str).map(str::to_string);
                            (text("/payload/id"), text("/payload/cwd").unwrap_or_default())
                        }
                    };
                    Log { path, size, wrote, turn, id, cwd }
                }
            };
            self.logs.push(log);
        }
        &self.logs
    }
}

/// When the last event in a log happened, in Unix seconds.
fn last_event(log: &str) -> Option<i64> {
    log.lines().rev().find_map(|l| epoch_of(serde_json::from_str::<Value>(l).ok()?.get("timestamp")?))
}

/// The newest `n` Codex session logs.
fn codex_logs(n: usize) -> Vec<Log> {
    static LOGS: Mutex<Option<Logs>> = Mutex::new(None);
    let Some(dir) = codex_dir() else { return vec![] };
    let mut logs = LOGS.lock().unwrap_or_else(|e| e.into_inner());
    let all = logs.get_or_insert_default().refresh(&dir.join("sessions"), chrono::Local::now().date_naive());
    all.iter().take(n).cloned().collect()
}

/// Codex sessions whose last turn finished after `since` and has stayed
/// finished for `CODEX_SETTLE` seconds, newest first.
pub fn codex_completions_since(since: i64, now: i64) -> Vec<i64> {
    let mut out: Vec<i64> = codex_logs(3)
        .into_iter()
        .filter_map(|l| l.turn)
        .filter(|&(turn, t)| turn == Turn::Finished && t > since && now - t >= CODEX_SETTLE)
        .map(|(_, t)| t)
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

// ----------------------------------------------------------------- Claude

fn claude_window(v: Option<&Value>, minutes: i64) -> Option<Window> {
    let v = v?;
    let used = v
        .get("used_percentage")
        .or_else(|| v.get("used_percent"))
        .or_else(|| v.get("utilization"))?
        .as_f64()?;
    Some(Window {
        used_percent: used,
        resets_at: v.get("resets_at").and_then(epoch_of),
        window_minutes: Some(minutes),
        reset_passed: false,
    })
}

/// Parse the JSON Claude Code passes to its status line.
pub fn parse_claude_status(json: &str, read_at: i64) -> Option<Limits> {
    let v: Value = serde_json::from_str(json).ok()?;
    let rl = v.get("rate_limits")?;
    let five = claude_window(rl.get("five_hour"), 300);
    let weekly = claude_window(rl.get("seven_day"), 10_080);
    if five.is_none() && weekly.is_none() {
        return None;
    }
    Some(Limits { five_hour: five, weekly, read_at })
}

pub fn claude_status_file(data_dir: &Path) -> PathBuf {
    data_dir.join("claude-status.json")
}

fn claude_reading(path: &Path) -> Option<Limits> {
    let read_at = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)?;
    parse_claude_status(&fs::read_to_string(path).ok()?, read_at)
}

pub fn claude_limits(data_dir: &Path) -> Option<Limits> {
    claude_limits_in(data_dir, claude_dir().as_deref())
}

/// The newest of what a terminal and any other session last said.
fn claude_limits_in(data_dir: &Path, claude: Option<&Path>) -> Option<Limits> {
    let files = [Some(claude_status_file(data_dir)), claude.map(crate::claude_limits::reading)];
    let l = files.into_iter().flatten().filter_map(|f| claude_reading(&f)).max_by_key(|l| l.read_at)?;
    let at = now();
    Some(Limits {
        five_hour: l.five_hour.map(|w| settle(w, at)),
        weekly: l.weekly.map(|w| settle(w, at)),
        read_at: l.read_at,
    })
}

/// Plan name from Claude Code's login file (only the `subscriptionType`
/// field is read; tokens are never touched).
pub fn claude_plan() -> Option<String> {
    let text = fs::read_to_string(claude_dir()?.join(".credentials.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v.pointer("/claudeAiOauth/subscriptionType")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
}


// -------------------------------------------------- Claude Code connection

fn claude_settings_path() -> Option<PathBuf> {
    Some(claude_dir()?.join("settings.json"))
}

fn fwd(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

pub fn status_script(data_dir: &Path) -> PathBuf {
    data_dir.join("claude-statusline.sh")
}

/// Text for inside double quotes in a shell command.
fn in_quotes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '"' | '$' | '`' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn script_body(data_dir: &Path, exe: &str) -> String {
    format!(
        r#"#!/usr/bin/env bash
# Written by Aru. Saves Claude Code's status-line JSON (it carries your plan
# limits) for Aru, then hands the same input to your previous status line.
input=$(cat)
printf '%s' "$input" > "{status}.tmp" && mv -f "{status}.tmp" "{status}"
prev=$(cat "{prev}" 2>/dev/null)
if [ -n "$prev" ]; then
  printf '%s' "$input" | eval "$prev"
elif [ -x "{exe}" ]; then
  echo "Aru"
fi
"#,
        exe = in_quotes(&fwd(Path::new(exe))),
        status = in_quotes(&fwd(&claude_status_file(data_dir))),
        prev = in_quotes(&fwd(&data_dir.join("statusline-prev.cmd"))),
    )
}

pub fn claude_connected(data_dir: &Path) -> bool {
    let Some(p) = claude_settings_path() else { return false };
    let Ok(text) = fs::read_to_string(p) else { return false };
    text.contains(&fwd(&status_script(data_dir)))
        || text.contains(STATUS_FLAG)
        || serde_json::from_str(&text).is_ok_and(|v| status_cmd_of(&v).is_some_and(|c| is_our_status(c, data_dir)))
}

/// `aru --aru-statusline`: Aru's own status-line command on Windows.
pub const STATUS_FLAG: &str = "--aru-statusline";

/// The status-line command Aru puts in Claude Code's settings.
///
/// On Windows Claude Code runs it through a shell where plain `bash` can be
/// WSL's launcher (System32\bash.exe) rather than Git Bash. With no Linux
/// distro that has bash, the script never ran and Aru never got a reading
/// (seen on a real laptop, 18 Dec). So on Windows Aru runs itself instead.
fn status_command(data_dir: &Path, exe: &str, windows: bool) -> String {
    if windows {
        format!("\"{}\" {STATUS_FLAG}", in_quotes(&fwd(Path::new(exe))))
    } else {
        format!("bash \"{}\"", in_quotes(&fwd(&status_script(data_dir))))
    }
}

/// Is this status-line command one of Aru's (either kind, any version)?
fn is_our_status(cmd: &str, data_dir: &Path) -> bool {
    let script = fwd(&status_script(data_dir));
    cmd.contains(&script) || cmd.contains(&in_quotes(&script)) || cmd.contains(STATUS_FLAG)
}

fn status_cmd_of(v: &Value) -> Option<&str> {
    v.get("statusLine").and_then(|sl| sl.get("command")).and_then(Value::as_str)
}

/// The user's own status line from before Aru wrapped it, exactly as it was.
fn prev_status_file(data_dir: &Path) -> PathBuf {
    data_dir.join("statusline-prev.json")
}

/// Wrap the user's status line and add Aru's hooks (agents.rs). Backs up settings.json
/// first and keeps every other setting untouched.
pub fn connect_claude(data_dir: &Path, exe: &str, approve: Option<u64>) -> Result<(), String> {
    connect_claude_at(&claude_settings_path().ok_or("home folder not found")?, data_dir, exe, approve)
}

fn connect_claude_at(path: &Path, data_dir: &Path, exe: &str, approve: Option<u64>) -> Result<(), String> {
    connect_claude_with(path, data_dir, exe, approve, cfg!(windows))
}

fn connect_claude_with(path: &Path, data_dir: &Path, exe: &str, approve: Option<u64>, windows: bool) -> Result<(), String> {
    // No ~/.claude at all: Claude Code was never run here. Say so plainly
    // instead of failing on the backup.
    if !path.parent().is_some_and(Path::is_dir) {
        return Err("Claude Code isn't set up on this computer yet. Install it, run `claude` once, then connect.".into());
    }
    // Only a file that isn't there counts as empty. One that can't be read is
    // still the user's, and saving over it would lose it.
    let existing = match read_settings(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("could not read Claude settings.json; not touching it: {e}")),
    };
    let text = existing.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "{}".into());
    let mut v: Value = serde_json::from_str(&text).map_err(|_| "Claude settings.json is not valid JSON; not touching it")?;
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    if existing.is_some() {
        backup_settings(path, &text).map_err(|e| format!("could not back up Claude settings: {e}"))?;
    }

    let script = status_script(data_dir);
    fs::write(&script, script_body(data_dir, exe)).map_err(|e| e.to_string())?;
    let ours = status_command(data_dir, exe, windows);
    let obj = v.as_object_mut().ok_or("Claude settings.json is not an object")?;
    // Keep the user's status line whole (padding and any other fields), not
    // just its command, so disconnecting puts back exactly what was there.
    // Aru's own line (an older kind included) is never saved as "theirs".
    let prev = obj
        .get("statusLine")
        .filter(|sl| !sl.get("command").and_then(Value::as_str).is_some_and(|c| is_our_status(c, data_dir)))
        .cloned();
    if let Some(prev) = prev {
        let cmd = prev.get("command").and_then(Value::as_str).unwrap_or("");
        fs::write(data_dir.join("statusline-prev.cmd"), cmd).map_err(|e| e.to_string())?;
        fs::write(prev_status_file(data_dir), prev.to_string()).map_err(|e| e.to_string())?;
    }
    obj.insert("statusLine".into(), serde_json::json!({ "type": "command", "command": ours }));

    crate::agents::install_hooks(obj, exe, approve)?;
    save_settings(path, &v)?;
    if let Some(claude) = path.parent() {
        crate::claude_limits::on(claude);
    }
    Ok(())
}

/// An agent's settings as text. Windows' own editors and PowerShell put a
/// mark in front of the text that agents read past.
fn read_settings(path: &Path) -> std::io::Result<String> {
    let text = fs::read_to_string(path)?;
    Ok(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
}

/// Write a file that only those can read who can read `like`: settings can
/// hold keys.
fn write_like(like: &Path, file: &Path, text: &[u8]) -> std::io::Result<()> {
    let _ = fs::remove_file(file);
    let mut open = fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    let as_before = fs::metadata(like).ok().map(|m| m.permissions());
    #[cfg(unix)]
    if as_before.is_some() {
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    }
    #[cfg(not(unix))]
    let _ = like;
    let mut f = open.open(file)?;
    std::io::Write::write_all(&mut f, text)?;
    #[cfg(unix)]
    if let Some(p) = as_before {
        f.set_permissions(p)?;
    }
    // On the disk before it takes the old one's place.
    f.sync_all()
}

/// Write one of the user's own files whole or not at all: a temp file next to
/// it, then a rename over it, so nobody reads a half-written one and a full
/// disk leaves the old one as it was. Where it's a link (dotfiles kept in one
/// folder), the file it leads to is written and the link stays.
pub(crate) fn write_whole(path: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::io::ErrorKind::{CrossesDevices, NotFound, PermissionDenied, ResourceBusy};
    let real = match fs::canonicalize(path) {
        Ok(real) if path.is_symlink() => real,
        // A link to a file that isn't there yet: nothing to lose.
        Err(e) if e.kind() == NotFound && path.is_symlink() => return fs::write(path, text),
        _ => path.into(),
    };
    let path = real.as_path();
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".aru-tmp");
    let tmp = path.with_file_name(name);
    let done = write_like(path, &tmp, text).and_then(|_| fs::rename(&tmp, path));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    match done {
        // Only the file itself may be changed, not its folder (or it's a disk
        // of its own, as in a container).
        Err(e) if matches!(e.kind(), PermissionDenied | ResourceBusy | CrossesDevices) => fs::write(path, text),
        done => done,
    }
}

fn save_settings(path: &Path, v: &Value) -> Result<(), String> {
    let out = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    write_whole(path, out.as_bytes()).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// Copy Claude's settings.json aside before changing it, keeping only the
/// newest few of Aru's copies (every Aru update rewrites the hooks, and the
/// copies would otherwise pile up in ~/.claude).
fn backup_settings(path: &Path, text: &str) -> std::io::Result<()> {
    // To the millisecond: two changes in a row must not share one copy.
    write_like(path, &path.with_extension(format!("json.aru-backup-{}", chrono::Utc::now().timestamp_millis())), text.as_bytes())?;
    prune_backups(path, 5);
    Ok(())
}

fn prune_backups(path: &Path, keep: usize) {
    let (Some(dir), Some(stem)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return };
    let prefix = format!("{stem}.aru-backup-");
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut found: Vec<(i64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let ts: i64 = name.strip_prefix(&prefix)?.parse().ok()?;
            Some((ts, e.path()))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, p) in found.into_iter().skip(keep) {
        let _ = fs::remove_file(p);
    }
}

/// Undo `connect_claude`: put back the previous status line and take out
/// Aru's hooks. Only what Aru still owns is touched: a status line the user
/// changed since connecting stays as they set it.
pub fn disconnect_claude(data_dir: &Path) -> Result<(), String> {
    disconnect_claude_at(&claude_settings_path().ok_or("home folder not found")?, data_dir)
}

fn disconnect_claude_at(path: &Path, data_dir: &Path) -> Result<(), String> {
    let text = read_settings(path).map_err(|e| e.to_string())?;
    let mut v: Value = serde_json::from_str(&text).map_err(|_| "Claude settings.json is not valid JSON; not touching it")?;
    backup_settings(path, &text).map_err(|e| format!("could not back up Claude settings: {e}"))?;
    let obj = v.as_object_mut().ok_or("not an object")?;
    let still_ours = obj.get("statusLine").and_then(|sl| sl.get("command")).and_then(Value::as_str).is_some_and(|c| is_our_status(c, data_dir));
    if still_ours {
        let saved = fs::read_to_string(prev_status_file(data_dir)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(Value::is_object);
        let older = fs::read_to_string(data_dir.join("statusline-prev.cmd")).ok().filter(|c| !c.trim().is_empty());
        match (saved, older) {
            (Some(sl), _) => {
                obj.insert("statusLine".into(), sl);
            }
            // Connected by an Aru that only kept the command.
            (None, Some(cmd)) => {
                obj.insert("statusLine".into(), serde_json::json!({ "type": "command", "command": cmd }));
            }
            (None, None) => {
                obj.shift_remove("statusLine");
            }
        }
    }
    crate::agents::remove_hooks(obj);
    save_settings(path, &v)?;
    let _ = fs::remove_file(prev_status_file(data_dir));
    let _ = fs::remove_file(data_dir.join("statusline-prev.cmd"));
    path.parent().map_or(Ok(()), crate::claude_limits::off)
}

/// If Claude Code is connected but its hooks are from an older Aru (or the
/// exe moved, or the approval setting changed), rewrite them. Backs up first.
pub fn refresh_hooks(data_dir: &Path, exe: &str, approve: Option<u64>) -> Result<bool, String> {
    if !claude_connected(data_dir) {
        return Ok(false);
    }
    let path = claude_settings_path().ok_or("home folder not found")?;
    if let Some(claude) = path.parent() {
        crate::claude_limits::on(claude);
    }
    refresh_at(&path, data_dir, exe, approve, cfg!(windows))
}

/// Also moves Aru's status line to the current kind (the old Windows
/// `bash "...sh"` line never ran on PCs where `bash` is WSL's). A status line
/// that isn't Aru's is left alone.
fn refresh_at(path: &Path, data_dir: &Path, exe: &str, approve: Option<u64>, windows: bool) -> Result<bool, String> {
    let text = read_settings(path).map_err(|e| e.to_string())?;
    let mut v: Value = serde_json::from_str(&text).map_err(|_| "Claude settings.json is not valid JSON; not touching it")?;
    let want = status_command(data_dir, exe, windows);
    let status_stale = status_cmd_of(&v).is_some_and(|c| is_our_status(c, data_dir) && c != want);
    if crate::agents::hooks_current(&v, exe, approve) && !status_stale {
        return Ok(false);
    }
    backup_settings(path, &text).map_err(|e| e.to_string())?;
    if !windows {
        fs::write(status_script(data_dir), script_body(data_dir, exe)).map_err(|e| e.to_string())?;
    }
    let obj = v.as_object_mut().ok_or("not an object")?;
    if status_stale {
        if let Some(sl) = obj.get_mut("statusLine").and_then(Value::as_object_mut) {
            sl.insert("command".into(), Value::String(want));
        }
    }
    crate::agents::install_hooks(obj, exe, approve)?;
    save_settings(path, &v)?;
    Ok(true)
}

fn codex_hooks_path() -> Option<PathBuf> {
    Some(codex_dir()?.join("hooks.json"))
}

/// An agent's hooks.json as an object; an empty one when there is no file.
fn read_hooks(path: &Path, app: &str) -> Result<(Option<String>, Value), String> {
    let text = match read_settings(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((None, serde_json::json!({}))),
        Err(e) => return Err(format!("could not read {app}'s hooks.json: {e}")),
    };
    if text.trim().is_empty() {
        return Ok((Some(text), serde_json::json!({})));
    }
    let v: Value = serde_json::from_str(&text).ok().filter(Value::is_object).ok_or_else(|| format!("{app}'s hooks.json is not valid JSON; not touching it"))?;
    Ok((Some(text), v))
}

/// Add Aru's hooks to Codex's hooks.json (agents.rs), after a backup. False
/// when they were already there, so Codex doesn't ask to trust them again.
pub fn connect_codex(exe: &str) -> Result<bool, String> {
    connect_codex_at(&codex_hooks_path().ok_or("home folder not found")?, exe, cfg!(windows))
}

fn connect_codex_at(path: &Path, exe: &str, windows: bool) -> Result<bool, String> {
    if !path.parent().is_some_and(Path::is_dir) {
        return Err("Codex isn't set up on this computer yet. Install it, run it once, then try again.".into());
    }
    let (text, mut v) = read_hooks(path, "Codex")?;
    if crate::agents::codex_hooks_current(&v, exe, windows) {
        return Ok(false);
    }
    if let Some(text) = text {
        backup_settings(path, &text).map_err(|e| format!("could not back up Codex's hooks: {e}"))?;
    }
    crate::agents::install_codex_hooks(v.as_object_mut().ok_or("not an object")?, exe, windows)?;
    save_settings(path, &v)?;
    Ok(true)
}

/// Take Aru's hooks out of Codex's hooks.json; the file goes too when
/// nothing else is in it.
pub fn disconnect_codex() -> Result<(), String> {
    disconnect_codex_at(&codex_hooks_path().ok_or("home folder not found")?)
}

fn disconnect_codex_at(path: &Path) -> Result<(), String> {
    let (Some(text), mut v) = read_hooks(path, "Codex")? else { return Ok(()) };
    let before = v.clone();
    let obj = v.as_object_mut().ok_or("not an object")?;
    crate::agents::remove_hooks(obj);
    if *obj == *before.as_object().ok_or("not an object")? {
        return Ok(());
    }
    if obj.len() == 1 && obj.get("hooks").and_then(Value::as_object).is_some_and(|h| h.is_empty()) {
        return fs::remove_file(path).map_err(|e| e.to_string());
    }
    backup_settings(path, &text).map_err(|e| format!("could not back up Codex's hooks: {e}"))?;
    save_settings(path, &v)
}

/// Change an agent's hooks.json, after a backup. Nothing is written when it
/// stays the same, and the file goes when nothing is left in it.
pub(crate) fn change_hooks(path: &Path, app: &str, change: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Result<(), String> {
    let (text, before) = read_hooks(path, app)?;
    let mut v = before.clone();
    let hooks = v.as_object_mut().ok_or("not an object")?;
    change(hooks);
    let empty = hooks.is_empty();
    if v == before {
        return Ok(());
    }
    if empty && !path.is_symlink() {
        return fs::remove_file(path).map_err(|e| e.to_string());
    }
    match text {
        Some(text) => backup_settings(path, &text).map_err(|e| format!("could not back up {app}'s hooks: {e}"))?,
        None => path.parent().map_or(Ok(()), fs::create_dir_all).map_err(|e| e.to_string())?,
    }
    save_settings(path, &v)
}

/// `aru --aru-statusline`: what Claude Code runs for its status line on
/// Windows. Saves the JSON it hands over (it carries the plan limits) for
/// Aru, then shows the user's previous status line, or "Aru".
pub fn run_statusline() {
    use std::io::Write;
    let mut input = Vec::new();
    let _ = std::io::stdin().take(1024 * 1024).read_to_end(&mut input);
    let Some(dir) = crate::agents::data_dir_guess() else {
        println!("Aru");
        return;
    };
    let file = claude_status_file(&dir);
    // Each session runs this, sometimes at the same moment.
    let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    if fs::write(&tmp, &input).is_ok() && fs::rename(&tmp, &file).is_err() {
        let _ = fs::remove_file(&tmp);
    }
    let prev = fs::read_to_string(dir.join("statusline-prev.cmd")).ok().filter(|c| !c.trim().is_empty());
    let shown = prev.and_then(|cmd| run_prev_status(&cmd, &input));
    match shown {
        Some(out) => {
            let _ = std::io::stdout().write_all(&out);
        }
        None => println!("Aru"),
    }
}

/// Run the user's own status line with the same input. On Windows that goes
/// through Git Bash when it is installed (it is what such lines are written
/// for, and plain `bash` may be WSL's), else cmd.
fn run_prev_status(cmd: &str, input: &[u8]) -> Option<Vec<u8>> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        match git_bash() {
            Some(bash) => {
                let mut c = Command::new(bash);
                c.args(["-c", cmd]);
                c
            }
            None => {
                let mut c = Command::new("cmd");
                c.args(["/C", cmd]);
                c
            }
        }
    } else {
        #[cfg(target_os = "linux")]
        let mut c = crate::system::linux::command("sh");
        #[cfg(not(target_os = "linux"))]
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    // On its own thread: a command that prints before it has read everything
    // would otherwise wait for us while we wait for it.
    let stdin = child.stdin.take();
    let out = std::thread::scope(|s| {
        s.spawn(|| stdin.map(|mut si| si.write_all(input)));
        child.wait_with_output()
    })
    .ok()?;
    (!out.stdout.is_empty()).then_some(out.stdout)
}

/// Git for Windows' bash, where Claude Code itself looks for it.
fn git_bash() -> Option<PathBuf> {
    let mut tries: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH") {
        tries.push(p.into());
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(p) = std::env::var_os(var) {
            tries.push(PathBuf::from(p).join("Git").join("bin").join("bash.exe"));
        }
    }
    if let Some(p) = std::env::var_os("LOCALAPPDATA") {
        tries.push(PathBuf::from(p).join("Programs").join("Git").join("bin").join("bash.exe"));
    }
    tries.into_iter().find(|p| p.is_file())
}

/// Codex sessions that work now or just finished, as agents for the notch.
pub fn codex_live(at: i64) -> Vec<crate::agents::Agent> {
    codex_logs(LOGS_KEPT)
        .into_iter()
        .filter_map(|Log { path, wrote, turn, id, cwd, .. }| {
            let (turn, t) = turn?;
            let state = match turn {
                Turn::Finished if at - t >= CODEX_SETTLE => "done",
                Turn::Stopped => "ready",
                _ => "working",
            };
            // A long command writes nothing while it runs.
            if !crate::agent_apps::shows(state, wrote.max(t), at) {
                return None;
            }
            let mut project = crate::agents::project_of(&cwd);
            if cwd.is_empty() {
                project = "Codex".into();
            }
            Some(crate::agents::Agent {
                id: id.unwrap_or_else(|| path.to_string_lossy().into_owned()),
                tool: "codex".into(),
                project,
                cwd,
                state: state.into(),
                started: t,
                since: t,
                updated: t,
                ..Default::default()
            })
        })
        .collect()
}

/// The first line of a session log (Codex puts `session_meta` there).
fn head_line(path: &Path) -> Option<Value> {
    serde_json::from_str(&first_line_of(path)).ok()
}

/// The first line of a file; empty when it can't be read.
pub(crate) fn first_line_of(path: &Path) -> String {
    use std::io::BufRead;
    let mut line = String::new();
    if let Ok(f) = fs::File::open(path) {
        let _ = std::io::BufReader::new(f).take(64 * 1024).read_line(&mut line);
    }
    line
}

/// `t3code`: whether T3 Code's files may be read.
pub fn snapshot(data_dir: &Path, t3code: bool) -> UsageSnapshot {
    let (mut claude, mut codex) = (claude_limits(data_dir), codex_limits());
    let plans = crate::t3::home().filter(|_| t3code).map(|d| crate::t3::plans(&d, now())).unwrap_or_default();
    let t3code = crate::t3::share_out(plans, &mut claude, &mut codex);
    UsageSnapshot {
        claude,
        codex,
        claude_connected: claude_connected(data_dir),
        claude_plan: claude_plan(),
        antigravity: crate::antigravity::usage(),
        t3code,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn agents_kept_elsewhere() {
        assert_eq!(agent_dir(Some("/data/claude".into()), ".claude"), Some("/data/claude".into()));
        assert_eq!(agent_dir(Some("".into()), ".codex"), Some(home().unwrap().join(".codex")));
    }

    #[test]
    fn codex_logs_are_read_again_only_after_a_change() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("aru-codex-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let day = |d: u32| chrono::NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let log = |d: u32, name: &str| dir.join(format!("2026/12/{d}/{name}.jsonl"));
        let line = |kind: &str, s: u32| format!("{{\"timestamp\":\"2026-12-23T10:00:{s:02}Z\",\"payload\":{{\"type\":\"{kind}\"}}}}\n");
        let head = |id: &str| format!("{{\"payload\":{{\"id\":\"{id}\",\"cwd\":\"/work/{id}\"}}}}\n");
        for d in [22, 23] {
            std::fs::create_dir_all(dir.join(format!("2026/12/{d}"))).unwrap();
        }
        let old = head("one") + &line("task_started", 1);
        std::fs::write(log(22, "one"), &old).unwrap();

        let mut logs = Logs::default();
        let l = logs.refresh(&dir, day(23));
        assert_eq!((l.len(), l[0].id.as_deref(), l[0].cwd.as_str(), l[0].turn.map(|t| t.0)), (1, Some("one"), "/work/one", Some(Turn::Running)));
        logs.refresh(&dir, day(23));
        assert_eq!(logs.reads, 1, "nothing changed");

        // An older session goes on, and a new one starts in today's folder:
        // both show without another walk.
        std::fs::write(log(22, "one"), old + &line("task_complete", 2)).unwrap();
        std::fs::write(log(23, "two"), head("two") + &line("task_started", 3)).unwrap();
        let l = logs.refresh(&dir, day(23));
        let turn = |id: &str| l.iter().find(|x| x.id.as_deref() == Some(id)).and_then(|x| x.turn).map(|t| t.0);
        assert_eq!((turn("one"), turn("two")), (Some(Turn::Finished), Some(Turn::Running)));
        assert_eq!(logs.reads, 3);

        // A long turn: its start is further back than is read each time.
        let long = head("two") + &line("task_started", 3) + &line("other", 4).repeat(10_000);
        std::fs::write(log(23, "two"), long).unwrap();
        let two = logs.refresh(&dir, day(23)).iter().find(|x| x.id.as_deref() == Some("two")).and_then(|x| x.turn);
        assert_eq!(two.map(|t| t.0), Some(Turn::Running), "still working");

        // Its saved time says yesterday, but Codex wrote to it last.
        let f = std::fs::File::options().append(true).open(log(22, "one")).unwrap();
        std::io::Write::write_all(&mut &f, line("task_started", 9).as_bytes()).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(86_400)).unwrap();
        let mut fresh = Logs::default();
        for l in [&mut logs, &mut fresh] {
            assert_eq!(l.refresh(&dir, day(23))[0].id.as_deref(), Some("one"));
        }

        std::fs::remove_file(log(22, "one")).unwrap();
        assert_eq!(logs.refresh(&dir, day(23)).len(), 1, "a deleted log is forgotten");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_settings_backups_are_pruned() {
        let dir = std::env::temp_dir().join(format!("aru-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("settings.json");
        for ts in [100, 300, 200, 400] {
            std::fs::write(dir.join(format!("settings.json.aru-backup-{ts}")), "{}").unwrap();
        }
        std::fs::write(dir.join("settings.json.bak"), "{}").unwrap();
        super::prune_backups(&settings, 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["settings.json.aru-backup-300", "settings.json.aru-backup-400", "settings.json.bak"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;

    const CODEX_LINE: &str = r#"{"timestamp":"2026-12-03T12:34:45.437Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"limit_id":"codex","limit_name":null,"primary":{"used_percent":100.0,"window_minutes":300,"resets_at":1796313541},"secondary":{"used_percent":16.0,"window_minutes":10080,"resets_at":1796900341},"credits":{"has_credits":false,"unlimited":false,"balance":"0"}}}}"#;

    #[test]
    fn codex_goal_mode_turns_are_not_done() {
        let ev = |t: &str, kind: &str| format!(r#"{{"timestamp":"2026-12-05T{t}Z","type":"event_msg","payload":{{"type":"{kind}"}}}}"#);
        // Goal mode: a turn ends and the next starts in the same second.
        let running = [ev("14:24:40.100", "task_started"), ev("14:55:50.881", "task_complete"), ev("14:55:51.002", "task_started")].join("
");
        assert_eq!(last_codex_turn(&running).map(|x| x.0), Some(Turn::Running));
        let done = [ev("14:55:51.002", "task_started"), ev("15:25:45.073", "task_complete"), r#"{"type":"event_msg","payload":{"type":"token_count"}}"#.to_string()].join("
");
        let (turn, t) = last_codex_turn(&done).unwrap();
        assert_eq!(turn, Turn::Finished);
        // Interrupted with Esc: over, but not finished.
        let stopped = [done.as_str(), &ev("15:26:00.000", "task_started"), &ev("15:26:05.000", "turn_aborted")].join("\n");
        assert_eq!(last_codex_turn(&stopped).map(|x| x.0), Some(Turn::Stopped));
        assert_eq!(t, chrono::DateTime::parse_from_rfc3339("2026-12-05T15:25:45Z").unwrap().timestamp());
        assert!(last_codex_turn("no turns here").is_none());
    }

    #[test]
    fn codex_line_parses_both_windows() {
        let l = parse_codex_line(CODEX_LINE).unwrap();
        let five = l.five_hour.unwrap();
        assert_eq!(five.used_percent, 100.0);
        assert_eq!(five.window_minutes, Some(300));
        assert_eq!(five.resets_at, Some(1_796_313_541));
        assert_eq!(l.weekly.unwrap().used_percent, 16.0);
        assert_eq!(l.read_at, 1_796_301_285);
    }

    #[test]
    fn codex_premium_null_line_skipped() {
        let line = r#"{"timestamp":"2026-12-03T12:34:45.437Z","payload":{"type":"token_count","rate_limits":{"limit_id":"premium","primary":null,"secondary":null}}}"#;
        assert!(parse_codex_line(line).is_none());
        assert!(parse_codex_line("not json").is_none());
    }

    #[test]
    fn expired_window_reads_zero() {
        let w = Window { used_percent: 80.0, resets_at: Some(100), window_minutes: Some(300), reset_passed: false };
        let s = settle(w.clone(), 200);
        assert_eq!(s.used_percent, 0.0);
        assert!(s.reset_passed, "an inferred zero says so");
        let s = settle(w, 50);
        assert_eq!(s.used_percent, 80.0);
        assert!(!s.reset_passed);
    }

    #[test]
    fn claude_status_with_and_without_limits() {
        let j = r#"{"model":{"id":"x"},"rate_limits":{"five_hour":{"used_percentage":34,"resets_at":1796313541},"seven_day":{"used_percentage":12,"resets_at":"2026-12-08T10:00:00Z"}}}"#;
        let l = parse_claude_status(j, 5).unwrap();
        assert_eq!(l.five_hour.as_ref().unwrap().used_percent, 34.0);
        assert_eq!(l.weekly.as_ref().unwrap().resets_at, Some(1_796_724_000));
        assert!(parse_claude_status(r#"{"model":{}}"#, 5).is_none());
        assert!(parse_claude_status(r#"{"rate_limits":{}}"#, 5).is_none());
    }

    #[test]
    fn connect_then_disconnect_gives_back_what_was_there() {
        let root = std::env::temp_dir().join(format!("aru-connect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let claude = root.join(".claude");
        let data = root.join("data");
        fs::create_dir_all(&claude).unwrap();
        let path = claude.join("settings.json");
        let before = serde_json::json!({
            "model": "opus",
            "statusLine": { "type": "command", "command": "my-status.sh", "padding": 2 },
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "mine.sh" }] }] }
        });
        fs::write(&path, before.to_string()).unwrap();
        connect_claude_at(&path, &data, "C:/Aru/aru.exe", Some(45)).unwrap();
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(is_our_status(v["statusLine"]["command"].as_str().unwrap(), &data));
        // Connecting twice keeps the user's original, not Aru's own line.
        connect_claude_at(&path, &data, "C:/Aru/aru.exe", Some(45)).unwrap();
        assert!(claude.join("skills/aru-limits/hooks/limits.js").is_file());
        fs::write(crate::claude_limits::reading(&claude), "{}").unwrap();
        fs::write(claude.join("skills/aru-limits/limits.cut-off.tmp"), "").unwrap();
        // The user adds a hook of their own inside one of Aru's groups.
        v = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        v["hooks"]["Stop"][1]["hooks"].as_array_mut().unwrap().push(serde_json::json!({ "type": "command", "command": "later.sh" }));
        v["theme"] = "dark".into();
        fs::write(&path, v.to_string()).unwrap();
        disconnect_claude_at(&path, &data).unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["statusLine"], before["statusLine"], "status line back exactly, padding included");
        assert_eq!(after["model"], "opus");
        assert_eq!(after.as_object().unwrap().keys().collect::<Vec<_>>(), ["model", "statusLine", "hooks", "theme"], "in the user's order");
        assert_eq!(after["theme"], "dark", "edits made while connected are kept");
        let stop = after["hooks"]["Stop"].to_string();
        assert!(stop.contains("mine.sh") && stop.contains("later.sh"), "user hooks kept: {stop}");
        assert!(!after.to_string().contains("--aru-hook"));
        assert!(after["hooks"].get("PermissionRequest").is_none());
        assert!(!claude.join("skills/aru-limits").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn claude_limits_come_from_whoever_spoke_last() {
        let root = std::env::temp_dir().join(format!("aru-limits-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (claude, data) = (root.join(".claude"), root.join("data"));
        let (terminal, other) = (claude_status_file(&data), crate::claude_limits::reading(&claude));
        let say = |file: &Path, used: u32, ago: u64| {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, format!(r#"{{"rate_limits":{{"five_hour":{{"used_percentage":{used},"resets_at":"2099-01-01T09:49:30.000Z"}}}}}}"#)).unwrap();
            fs::File::options().write(true).open(file).unwrap().set_modified(SystemTime::now() - Duration::from_secs(ago)).unwrap();
        };
        let used = || claude_limits_in(&data, Some(&claude)).map(|l| l.five_hour.unwrap().used_percent);
        assert_eq!(used(), None);
        say(&terminal, 1, 900);
        assert_eq!(used(), Some(1.0));
        say(&other, 37, 60);
        assert_eq!(used(), Some(37.0));
        say(&terminal, 40, 5);
        assert_eq!(used(), Some(40.0));
        // A session that just opened has no limits yet; that isn't news.
        fs::write(&terminal, "{}").unwrap();
        assert_eq!(used(), Some(37.0));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn settings_that_cannot_be_read_are_never_replaced() {
        let root = std::env::temp_dir().join(format!("aru-unread-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (claude, data) = (root.join(".claude"), root.join("data"));
        fs::create_dir_all(&claude).unwrap();
        let path = claude.join("settings.json");
        // As PowerShell's ">" writes it: UTF-16.
        let utf16: Vec<u8> = std::iter::once(0xfeff).chain(r#"{"model":"opus"}"#.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        fs::write(&path, &utf16).unwrap();
        assert!(connect_claude_at(&path, &data, "aru", None).is_err());
        assert_eq!(fs::read(&path).unwrap(), utf16);
        // With the mark Notepad puts in front, and with nothing in it.
        for text in ["\u{feff}{\"model\":\"opus\"}", ""] {
            fs::write(&path, text).unwrap();
            connect_claude_at(&path, &data, "aru", None).unwrap();
            assert!(fs::read_to_string(&path).unwrap().contains("--aru-hook"));
            assert_eq!(fs::read_to_string(&path).unwrap().contains("opus"), !text.is_empty());
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// What can't be written whole leaves the old file as it was.
    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let dir = std::env::temp_dir().join(format!("aru-whole-{}", rand::random::<u64>()));
        // Something in the way of the new file, as a full disk would be.
        fs::create_dir_all(dir.join(".zshrc.aru-tmp")).unwrap();
        let file = dir.join(".zshrc");
        fs::write(&file, "mine").unwrap();
        let done = write_whole(&file, b"new");
        assert_eq!(fs::read_to_string(&file).unwrap(), if done.is_ok() { "new" } else { "mine" });
        fs::remove_dir(dir.join(".zshrc.aru-tmp")).unwrap();
        write_whole(&file, b"new").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn linked_and_private_settings_stay_so() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("aru-linked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (claude, data, dotfiles) = (root.join(".claude"), root.join("data"), root.join("dotfiles"));
        fs::create_dir_all(&claude).unwrap();
        fs::create_dir_all(&dotfiles).unwrap();
        let (path, real) = (claude.join("settings.json"), dotfiles.join("claude.json"));
        fs::write(&real, r#"{"env":{"ANTHROPIC_API_KEY":"made-up"}}"#).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        connect_claude_at(&path, &data, "aru", None).unwrap();
        assert!(path.is_symlink() && fs::read_to_string(&real).unwrap().contains("--aru-hook"));
        // The settings and their backup, which can hold a key; `skills` beside them can't.
        for f in fs::read_dir(&claude).unwrap().chain(fs::read_dir(&dotfiles).unwrap()).flatten().filter(|f| f.path().is_file()) {
            assert_eq!(fs::metadata(f.path()).unwrap().permissions().mode() & 0o777, 0o600, "{:?}", f.path());
        }
        disconnect_claude_at(&path, &data).unwrap();
        assert!(path.is_symlink() && !fs::read_to_string(&real).unwrap().contains("--aru-hook"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn disconnect_leaves_a_status_line_the_user_changed() {
        let root = std::env::temp_dir().join(format!("aru-disc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let claude = root.join(".claude");
        let data = root.join("data");
        fs::create_dir_all(&claude).unwrap();
        let path = claude.join("settings.json");
        fs::write(&path, "{}").unwrap();
        connect_claude_at(&path, &data, "aru", None).unwrap();
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        v["statusLine"] = serde_json::json!({ "type": "command", "command": "new-one.sh" });
        fs::write(&path, v.to_string()).unwrap();
        disconnect_claude_at(&path, &data).unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["statusLine"]["command"], "new-one.sh");
        // Nothing before connecting: nothing after.
        fs::write(&path, "{}").unwrap();
        connect_claude_at(&path, &data, "aru", None).unwrap();
        disconnect_claude_at(&path, &data).unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after.get("statusLine").is_none());
        assert!(serde_json::from_str::<Value>("{bad").is_err());
        fs::write(&path, "{bad").unwrap();
        assert!(disconnect_claude_at(&path, &data).is_err(), "malformed settings are left alone");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{bad");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn status_script_chains_previous_command() {
        let s = script_body(Path::new("C:\\data\\aru"), "aru");
        assert!(s.contains("C:/data/aru/claude-status.json"));
        assert!(s.contains("eval \"$prev\""));
    }

    #[cfg(unix)]
    #[test]
    fn status_script_in_a_folder_with_shell_characters() {
        let root = std::env::temp_dir().join(format!("aru-sl-{}", std::process::id()));
        let data = root.join("a $(touch oops) `x` \"q\"");
        fs::create_dir_all(&data).unwrap();
        fs::write(status_script(&data), script_body(&data, "/bin/sh")).unwrap();
        let ours = status_command(&data, "aru", false);
        assert!(is_our_status(&ours, &data));
        let out = std::process::Command::new("sh").current_dir(&root).args(["-c", &format!("echo '{{}}' | {ours}")]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "Aru\n");
        assert_eq!(fs::read_to_string(claude_status_file(&data)).unwrap(), "{}");
        assert!(!root.join("oops").exists());
        let _ = fs::remove_dir_all(&root);
    }

    /// The Windows kind, which Git Bash runs there.
    #[cfg(unix)]
    #[test]
    fn aru_in_a_folder_with_shell_characters() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("aru-slw-{}", std::process::id()));
        let exe = root.join("a $(touch oops) `touch oops` $HOME").join("aru.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "#!/bin/sh\necho \"$1\"\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let ours = status_command(&root, exe.to_str().unwrap(), true);
        assert!(is_our_status(&ours, &root));
        let out = std::process::Command::new("sh").current_dir(&root).args(["-c", &ours]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), STATUS_FLAG);
        assert!(!root.join("oops").exists());
        let _ = fs::remove_dir_all(&root);
        assert_eq!(status_command(&root, "C:\\Users\\Jo O'Neil\\aru.exe", true), "\"C:/Users/Jo O'Neil/aru.exe\" --aru-statusline");
    }

    #[cfg(unix)]
    #[test]
    fn a_status_line_that_prints_before_reading_cannot_hang() {
        let input = vec![b'x'; 1024 * 1024];
        let out = run_prev_status("head -c 300000 /dev/zero; cat", &input).unwrap();
        assert_eq!(out.len(), 300_000 + input.len());
    }

    #[test]
    fn reset_times_in_milliseconds() {
        use serde_json::json;
        for v in [json!(1_796_301_285), json!(1_796_301_285_437_i64), json!(1_796_301_285_437.0)] {
            assert_eq!(epoch_of(&v), Some(1_796_301_285));
        }
    }

    #[test]
    fn windows_status_line_moves_off_bash_and_keeps_the_users_own() {
        let root = std::env::temp_dir().join(format!("aru-winsl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let claude = root.join(".claude");
        let data = root.join("data");
        fs::create_dir_all(&claude).unwrap();
        let path = claude.join("settings.json");
        let theirs = serde_json::json!({ "type": "command", "command": "bash -c 'hud'" });
        fs::write(&path, serde_json::json!({ "statusLine": theirs }).to_string()).unwrap();
        // An older Aru connected with `bash "...sh"` (never ran where bash = WSL).
        connect_claude_with(&path, &data, "C:/Aru/aru.exe", None, false).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(status_cmd_of(&v).unwrap().starts_with("bash "));
        // Start-up refresh on Windows swaps in Aru's own command.
        assert!(refresh_at(&path, &data, "C:/Aru/aru.exe", None, true).unwrap());
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(status_cmd_of(&v), Some("\"C:/Aru/aru.exe\" --aru-statusline"));
        assert!(!refresh_at(&path, &data, "C:/Aru/aru.exe", None, true).unwrap(), "nothing left to change");
        // Reconnecting doesn't save Aru's old line as the user's.
        connect_claude_with(&path, &data, "C:/Aru/aru.exe", None, true).unwrap();
        assert_eq!(fs::read_to_string(data.join("statusline-prev.cmd")).unwrap(), "bash -c 'hud'");
        disconnect_claude_at(&path, &data).unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["statusLine"], theirs);
        // A status line that isn't Aru's is never rewritten by the refresh.
        fs::write(&path, serde_json::json!({ "statusLine": theirs }).to_string()).unwrap();
        assert!(!status_cmd_of(&serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap()).is_some_and(|c| is_our_status(c, &data)));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn codex_reading_found_past_newer_helper_sessions() {
        let root = std::env::temp_dir().join(format!("aru-codex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let day = root.join("2026").join("12").join("18");
        fs::create_dir_all(&day).unwrap();
        // The real session (with limits) is written first...
        fs::write(day.join("rollout-main.jsonl"), format!("{CODEX_LINE}\n")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        // ...then 8 newer "guardian" helper sessions with none.
        for i in 0..8 {
            fs::write(day.join(format!("rollout-guardian-{i}.jsonl")), "{\"type\":\"session_meta\"}\n").unwrap();
        }
        let l = codex_limits_in(&root, &mut LimitLogs::default()).expect("reading found");
        assert_eq!(l.read_at, 1_796_301_285);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn codex_limits_read_only_what_was_added() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("aru-codex-added-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let log = root.join("a.jsonl");
        let reading = |used: u32| CODEX_LINE.replace("2026", "2020").replace("100.0", &format!("{used}.0"));
        let other = |n: usize| format!("{{\"timestamp\":\"2020-12-03T12:00:00Z\",\"payload\":\"{n:0200}\"}}\n");
        let filler: String = (0..5000).map(other).collect();
        let add = |text: &str| fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(text.as_bytes()).unwrap();
        let mut read = LimitLogs::default();
        // What was found, checked against a search that remembers nothing,
        // and how many bytes were read for it.
        let mut look = || {
            let before = read.bytes;
            let used = |l: Option<Limits>| l.map(|l| l.five_hour.unwrap().used_percent);
            let of = |r: &mut LimitLogs| used(r.read(&log, &fs::metadata(&log).unwrap(), None).unwrap().reading.map(|r| r.1));
            let fresh = of(&mut LimitLogs::default());
            codex_limits_in(&root, &mut read);
            let kept = used(read.logs[&log].reading.clone().map(|r| r.1));
            assert_eq!(kept, fresh);
            (kept, read.bytes - before)
        };

        // An API key's log carries no limits at all.
        fs::write(&log, &filler).unwrap();
        assert_eq!(look(), (None, filler.len()));
        assert_eq!(look(), (None, 0), "nothing changed");
        add(&other(1));
        let (none, bytes) = look();
        assert!(none.is_none() && bytes < 2 * MARK, "{bytes}");
        // A line still being written counts once it's whole.
        let line = reading(7);
        add(&line[..90]);
        assert_eq!(look().0, None);
        add(&line[90..]);
        assert_eq!(look().0, Some(7.0));
        add(&format!("\n{}", other(2)));
        let (used, bytes) = look();
        assert!(used == Some(7.0) && bytes < 3 * MARK, "{bytes}");
        // Replaced by a longer one, cut short, and replaced at the same size.
        fs::write(&log, format!("{}\n{filler}{filler}", reading(8))).unwrap();
        assert_eq!(look().0, Some(8.0));
        fs::write(&log, reading(3)).unwrap();
        assert_eq!(look().0, Some(3.0));
        fs::write(&log, reading(4)).unwrap();
        fs::File::options().write(true).open(&log).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
        assert_eq!(look().0, Some(4.0));
        // A reading now too far back to be found.
        for _ in 0..5 {
            add(&format!("\n{filler}"));
            look();
        }
        assert_eq!(look(), (None, 0));
        // A log that is gone is forgotten.
        fs::remove_file(&log).unwrap();
        assert!(codex_limits_in(&root, &mut read).is_none() && read.logs.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn codex_hooks_connect_and_disconnect() {
        let dir = std::env::temp_dir().join(format!("aru-codex-hooks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("hooks.json");
        assert!(connect_codex_at(&path, "/usr/bin/aru", false).is_err(), "Codex was never run here");
        fs::create_dir_all(&dir).unwrap();
        // No file before: it comes and goes with Aru.
        assert!(connect_codex_at(&path, "/usr/bin/aru", false).unwrap());
        assert!(!connect_codex_at(&path, "/usr/bin/aru", false).unwrap(), "nothing to change the second time");
        disconnect_codex_at(&path).unwrap();
        assert!(!path.exists());
        disconnect_codex_at(&path).unwrap();
        // The user's own hooks stay, and the old file is kept beside it.
        let mine = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine.sh"}]}]}}"#;
        fs::write(&path, mine).unwrap();
        connect_codex_at(&path, "/usr/bin/aru", false).unwrap();
        disconnect_codex_at(&path).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v, serde_json::from_str::<Value>(mine).unwrap());
        assert!(fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("aru-backup")));
        // Never touch a file that can't be read back.
        fs::write(&path, "{ not json").unwrap();
        assert!(connect_codex_at(&path, "/usr/bin/aru", false).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
        let _ = fs::remove_dir_all(&dir);
    }
}
