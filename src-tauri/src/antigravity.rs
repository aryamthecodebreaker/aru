//! Google Antigravity activity, read only from the files Antigravity keeps on
//! this PC. No API, no keys, no network.
//!
//! Antigravity saves each conversation as a small SQLite file under
//! `~/.gemini/antigravity/conversations/<id>.db` (the CLI uses
//! `~/.gemini/antigravity-cli/conversations`). Every model call is a row in
//! its `steps` table whose `metadata` blob (protobuf) holds:
//!
//! - field 1: when the step was created (`{1: unix secs, 2: nanos}`)
//! - field 9: the call's token use (`{1: model, 2: input, 3: output,
//!   4: cache write, 5: cache read, 9: thinking, 10: answer}`)
//!
//! Output = thinking + answer on every call we checked, which is how the
//! field numbers were confirmed. Antigravity does not store its plan quota on
//! disk (it asks Google each time), so Aru shows activity, never a guessed
//! "% left".

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use chrono::{Local, TimeZone};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Call {
    pub at: i64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Totals {
    pub calls: u64,
    /// Fresh input plus cache reads: everything the model read.
    pub input: u64,
    pub output: u64,
    pub conversations: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AntigravityUsage {
    pub today: Totals,
    pub week: Totals,
    /// Unix secs of the newest model call.
    pub last_used: Option<i64>,
}

// ------------------------------------------------------------ protobuf

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut r = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*i)?;
        *i += 1;
        r |= u64::from(x & 0x7f) << shift;
        if x < 0x80 {
            return Some(r);
        }
    }
    None
}

enum Val<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

/// Top-level fields of one protobuf message. Stops quietly at anything it
/// can't read (a newer Antigravity may add fields; we only want a few).
fn fields(b: &[u8]) -> Vec<(u64, Val<'_>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(key) = varint(b, &mut i) else { break };
        let (num, wire) = (key >> 3, key & 7);
        let v = match wire {
            0 => match varint(b, &mut i) {
                Some(v) => Val::Int(v),
                None => break,
            },
            1 => {
                i += 8;
                continue;
            }
            5 => {
                i += 4;
                continue;
            }
            2 => {
                let Some(len) = varint(b, &mut i) else { break };
                let Some(end) = i.checked_add(len as usize).filter(|&e| e <= b.len()) else {
                    break;
                };
                let s = &b[i..end];
                i = end;
                Val::Bytes(s)
            }
            _ => break,
        };
        out.push((num, v));
    }
    out
}

fn int(fs: &[(u64, Val<'_>)], n: u64) -> u64 {
    fs.iter()
        .find_map(|(k, v)| match v {
            Val::Int(x) if *k == n => Some(*x),
            _ => None,
        })
        .unwrap_or(0)
}

fn sub<'a>(fs: &[(u64, Val<'a>)], n: u64) -> Option<&'a [u8]> {
    fs.iter().find_map(|(k, v)| match v {
        Val::Bytes(b) if *k == n => Some(*b),
        _ => None,
    })
}

/// One step's metadata blob, if that step was a model call.
pub fn parse_step(meta: &[u8]) -> Option<Call> {
    let top = fields(meta);
    let usage = fields(sub(&top, 9)?);
    let at = int(&fields(sub(&top, 1)?), 1) as i64;
    let (input, output, cache_read) = (int(&usage, 2), int(&usage, 3), int(&usage, 5));
    if at <= 0 || input + output + cache_read == 0 {
        return None;
    }
    Some(Call {
        at,
        input,
        output,
        cache_read,
    })
}

// ---------------------------------------------------------------- files

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn conversation_dirs(home: &Path) -> Vec<PathBuf> {
    let g = home.join(".gemini");
    vec![
        g.join("antigravity").join("conversations"),
        g.join("antigravity-cli").join("conversations"),
    ]
}

fn calls_in(path: &Path) -> Vec<Call> {
    use rusqlite::{Connection, OpenFlags};
    // Read-only, and never create anything next to Antigravity's files.
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(path, flags) else {
        return vec![];
    };
    let _ = conn.busy_timeout(Duration::from_millis(300));
    let Ok(mut st) = conn.prepare("SELECT metadata FROM steps WHERE metadata IS NOT NULL") else {
        return vec![];
    };
    let Ok(rows) = st.query_map([], |r| r.get::<_, Vec<u8>>(0)) else {
        return vec![];
    };
    rows.flatten().filter_map(|m| parse_step(&m)).collect()
}

/// A conversation file's stamp (newest change, size) and the calls in it.
type Cached = (SystemTime, u64, Vec<Call>);

/// Parsed calls per conversation file, kept until the file changes.
static CACHE: Mutex<Option<HashMap<PathBuf, Cached>>> = Mutex::new(None);

/// Every model call in conversations touched since `since`.
fn recent_calls(home: &Path, since: SystemTime) -> Vec<(PathBuf, Call)> {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for dir in conversation_dirs(home) {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "db") {
                continue;
            }
            // The write-ahead log changes first; take the newer of the two.
            let stamp = |q: &Path| {
                fs::metadata(q)
                    .ok()
                    .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
            };
            let Some((mut mt, mut len)) = stamp(&p) else {
                continue;
            };
            if let Some((wm, wl)) = stamp(&p.with_extension("db-wal")) {
                mt = mt.max(wm);
                len += wl;
            }
            if mt < since {
                continue;
            }
            seen.push(p.clone());
            let calls = match cache.get(&p) {
                Some((m, l, c)) if *m == mt && *l == len => c.clone(),
                _ => {
                    let c = calls_in(&p);
                    cache.insert(p.clone(), (mt, len, c.clone()));
                    c
                }
            };
            out.extend(calls.into_iter().map(|c| (p.clone(), c)));
        }
    }
    cache.retain(|k, _| seen.contains(k));
    out
}

/// Sum calls into today / last 7 days (local days, today included).
pub fn summarize(calls: &[(PathBuf, Call)], now: i64) -> Option<AntigravityUsage> {
    if calls.is_empty() {
        return None;
    }
    let local = |t: i64| Local.timestamp_opt(t, 0).single().map(|d| d.date_naive());
    let today = local(now)?;
    let week_start = today - chrono::Days::new(6);
    let mut t = Totals::default();
    let mut w = Totals::default();
    let (mut convs_t, mut convs_w) = (Vec::new(), Vec::new());
    let mut last = None::<i64>;
    for (p, c) in calls {
        last = Some(last.map_or(c.at, |l| l.max(c.at)));
        let Some(day) = local(c.at) else { continue };
        if day < week_start || day > today {
            continue;
        }
        let add = |x: &mut Totals| {
            x.calls += 1;
            x.input += c.input + c.cache_read;
            x.output += c.output;
        };
        add(&mut w);
        if !convs_w.contains(&p) {
            convs_w.push(p);
        }
        if day == today {
            add(&mut t);
            if !convs_t.contains(&p) {
                convs_t.push(p);
            }
        }
    }
    t.conversations = convs_t.len() as u64;
    w.conversations = convs_w.len() as u64;
    Some(AntigravityUsage {
        today: t,
        week: w,
        last_used: last,
    })
}

pub fn usage() -> Option<AntigravityUsage> {
    let h = home()?;
    let since = SystemTime::now() - Duration::from_secs(8 * 24 * 3600);
    summarize(&recent_calls(&h, since), chrono::Utc::now().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        let mut n = n;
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

    /// Shaped like a real step from the laptop (18 Dec): created at, a
    /// string field, then usage {model 1530, in 2216, out 31, cache 10361,
    /// thinking 4, answer 27}.
    fn real_like_step(at: u64) -> Vec<u8> {
        let ts = [int_f(1, at), int_f(2, 718_360_300)].concat();
        let usage = [
            int_f(1, 1530),
            int_f(2, 2216),
            int_f(3, 31),
            int_f(5, 10361),
            int_f(6, 24),
            msg_f(7, b"msg-0001"),
            int_f(9, 4),
            int_f(10, 27),
        ]
        .concat();
        [
            msg_f(1, &ts),
            int_f(3, 2),
            msg_f(9, &usage),
            msg_f(12, b"step-0001"),
        ]
        .concat()
    }

    #[test]
    fn model_call_step_parses() {
        let c = parse_step(&real_like_step(1_797_355_537)).unwrap();
        assert_eq!(
            c,
            Call {
                at: 1_797_355_537,
                input: 2216,
                output: 31,
                cache_read: 10361
            }
        );
    }

    #[test]
    fn tool_steps_and_junk_are_skipped() {
        // A tool-call step: timestamp but no usage.
        let ts = [int_f(1, 1_797_355_537)].concat();
        let tool = [
            msg_f(1, &ts),
            int_f(3, 2),
            msg_f(4, b"call_1"),
            int_f(11, 1530),
        ]
        .concat();
        assert!(parse_step(&tool).is_none());
        assert!(parse_step(b"").is_none());
        assert!(parse_step(&[0xff, 0xff, 0xff]).is_none());
        // Truncated length must not panic.
        assert!(parse_step(&[0x4a, 0x50, 0x01]).is_none());
    }

    #[test]
    fn totals_split_today_and_week() {
        let now = Local::now().timestamp();
        let a = PathBuf::from("a.db");
        let b = PathBuf::from("b.db");
        let call = |at: i64| Call {
            at,
            input: 100,
            output: 10,
            cache_read: 900,
        };
        let calls = vec![
            (a.clone(), call(now - 60)),
            (a.clone(), call(now - 30)),
            (b.clone(), call(now - 3 * 86_400)),
            (b.clone(), call(now - 30 * 86_400)),
        ];
        let u = summarize(&calls, now).unwrap();
        assert_eq!(
            u.today,
            Totals {
                calls: 2,
                input: 2000,
                output: 20,
                conversations: 1
            }
        );
        assert_eq!(
            u.week,
            Totals {
                calls: 3,
                input: 3000,
                output: 30,
                conversations: 2
            }
        );
        assert_eq!(u.last_used, Some(now - 30));
        assert!(summarize(&[], now).is_none());
    }

    #[test]
    fn reads_a_conversation_file() {
        let dir = std::env::temp_dir().join(format!("aru-agy-{}", std::process::id()));
        let conv = dir
            .join(".gemini")
            .join("antigravity")
            .join("conversations");
        fs::create_dir_all(&conv).unwrap();
        let db = conv.join("x.db");
        let _ = fs::remove_file(&db);
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE steps (idx integer PRIMARY KEY, step_type integer, metadata blob);",
        )
        .unwrap();
        let now = chrono::Utc::now().timestamp() as u64;
        c.execute(
            "INSERT INTO steps VALUES (1, 15, ?1)",
            [real_like_step(now)],
        )
        .unwrap();
        c.execute("INSERT INTO steps VALUES (2, 2, ?1)", [vec![1u8, 2, 3]])
            .unwrap();
        drop(c);
        let calls = recent_calls(&dir, SystemTime::now() - Duration::from_secs(3600));
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1.output, 31);
        let _ = fs::remove_dir_all(&dir);
    }
}
