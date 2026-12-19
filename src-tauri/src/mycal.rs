//! "My events": the user's own calendar, kept only on this computer.
//! Events are added and edited in Aru and show up next to the linked
//! calendars everywhere (week view, notch, meeting alerts).

use chrono::{Datelike, Duration, Local, NaiveDateTime, TimeZone, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::google::calendar::Event;

/// The pseudo-account name for these events (never a valid email).
pub const ACCOUNT: &str = "local";
pub const CALENDAR: &str = "My events";
pub const DEFAULT_COLOR: &str = "#f2a93b";

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS my_events (
  id       INTEGER PRIMARY KEY AUTOINCREMENT,
  title    TEXT NOT NULL,
  start    INTEGER NOT NULL,
  end      INTEGER NOT NULL,
  all_day  INTEGER NOT NULL DEFAULT 0,
  link     TEXT NOT NULL DEFAULT '',
  location TEXT NOT NULL DEFAULT '',
  notes    TEXT NOT NULL DEFAULT '',
  color    TEXT NOT NULL DEFAULT '',
  repeat   TEXT NOT NULL DEFAULT '',
  updated  INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_my_events_start ON my_events(start);
"#;

/// One saved event as the editor sees it. `start`/`end` are unix seconds of
/// the first occurrence; `repeat` is "", "daily", "weekdays", "weekly" or
/// "monthly".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MyEvent {
    #[serde(default)]
    pub id: i64,
    pub title: String,
    pub start: i64,
    pub end: i64,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub repeat: String,
}

const REPEATS: [&str; 5] = ["", "daily", "weekdays", "weekly", "monthly"];

/// Tidy and check an event before it's saved.
pub fn clean(mut e: MyEvent) -> Result<MyEvent, String> {
    e.title = e.title.trim().to_string();
    e.link = e.link.trim().to_string();
    e.location = e.location.trim().to_string();
    e.color = e.color.trim().to_string();
    if e.title.is_empty() {
        return Err("Give the event a name.".into());
    }
    if e.title.chars().count() > 300
        || e.location.len() > 1000
        || e.notes.len() > 20_000
        || e.link.len() > 2000
    {
        return Err("That's too long to save.".into());
    }
    if e.end <= e.start {
        return Err("The event has to end after it starts.".into());
    }
    if e.end - e.start > 366 * 86_400 {
        return Err("An event can't be longer than a year.".into());
    }
    if !e.link.is_empty() {
        if !e.link.contains("://") {
            e.link = format!("https://{}", e.link);
        }
        let ok = url::Url::parse(&e.link)
            .map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
            .unwrap_or(false);
        if !ok {
            return Err(
                "The link should be a web address, like https://meet.google.com/abc-defg-hij."
                    .into(),
            );
        }
    }
    if !e.color.is_empty()
        && !(e.color.len() == 7
            && e.color.starts_with('#')
            && e.color[1..].chars().all(|c| c.is_ascii_hexdigit()))
    {
        e.color = String::new();
    }
    if !REPEATS.contains(&e.repeat.as_str()) {
        e.repeat = String::new();
    }
    Ok(e)
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<MyEvent> {
    Ok(MyEvent {
        id: r.get(0)?,
        title: r.get(1)?,
        start: r.get(2)?,
        end: r.get(3)?,
        all_day: r.get::<_, i64>(4)? != 0,
        link: r.get(5)?,
        location: r.get(6)?,
        notes: r.get(7)?,
        color: r.get(8)?,
        repeat: r.get(9)?,
    })
}

const COLS: &str = "id, title, start, end, all_day, link, location, notes, color, repeat";

/// Insert (id 0) or update; returns the id.
pub fn save(db: &Connection, e: MyEvent) -> Result<i64, String> {
    let e = clean(e)?;
    let now = chrono::Utc::now().timestamp();
    if e.id > 0 {
        let n = db
            .execute(
                "UPDATE my_events SET title=?2, start=?3, end=?4, all_day=?5, link=?6, location=?7, notes=?8, color=?9, repeat=?10, updated=?11 WHERE id=?1",
                params![e.id, e.title, e.start, e.end, e.all_day as i64, e.link, e.location, e.notes, e.color, e.repeat, now],
            )
            .map_err(|x| x.to_string())?;
        if n == 0 {
            return Err("That event was deleted.".into());
        }
        Ok(e.id)
    } else {
        db.execute(
            "INSERT INTO my_events (title, start, end, all_day, link, location, notes, color, repeat, updated) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![e.title, e.start, e.end, e.all_day as i64, e.link, e.location, e.notes, e.color, e.repeat, now],
        )
        .map_err(|x| x.to_string())?;
        Ok(db.last_insert_rowid())
    }
}

pub fn get(db: &Connection, id: i64) -> rusqlite::Result<Option<MyEvent>> {
    db.query_row(
        &format!("SELECT {COLS} FROM my_events WHERE id = ?1"),
        [id],
        row,
    )
    .optional()
}

pub fn delete(db: &Connection, id: i64) -> rusqlite::Result<()> {
    db.execute("DELETE FROM my_events WHERE id = ?1", [id])?;
    Ok(())
}

fn local_naive(ts: i64) -> NaiveDateTime {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| d.naive_local())
        .unwrap_or_default()
}

fn to_ts(n: NaiveDateTime) -> i64 {
    // A wall time skipped by a DST change: use the earliest valid reading.
    Local
        .from_local_datetime(&n)
        .earliest()
        .map(|d| d.timestamp())
        .unwrap_or_else(|| n.and_utc().timestamp())
}

fn add_months(n: NaiveDateTime, months: u32) -> Option<NaiveDateTime> {
    n.checked_add_months(chrono::Months::new(months))
}

/// Start times (unix secs) of an event's occurrences overlapping [from, to).
pub fn occurrence_starts(e: &MyEvent, from: i64, to: i64) -> Vec<i64> {
    let len = e.end - e.start;
    if e.repeat.is_empty() {
        return if e.start < to && e.end > from {
            vec![e.start]
        } else {
            vec![]
        };
    }
    let first = local_naive(e.start);
    let mut out = vec![];
    // Hard cap: a few years of daily events is far more than any view asks for.
    for i in 0..5000u32 {
        let n = match e.repeat.as_str() {
            "daily" | "weekdays" => first.checked_add_signed(Duration::days(i as i64)),
            "weekly" => first.checked_add_signed(Duration::weeks(i as i64)),
            "monthly" => add_months(first, i),
            _ => None,
        };
        let Some(n) = n else { break };
        let s = to_ts(n);
        if s >= to {
            break;
        }
        if e.repeat == "weekdays" && matches!(n.weekday(), Weekday::Sat | Weekday::Sun) {
            continue;
        }
        // Monthly on the 31st skips short months rather than drifting.
        if e.repeat == "monthly" && n.day() != first.day() {
            continue;
        }
        if s + len > from {
            out.push(s);
        }
    }
    out
}

fn to_event(e: &MyEvent, start: i64) -> Event {
    Event {
        account: ACCOUNT.into(),
        calendar: CALENDAR.into(),
        color: if e.color.is_empty() {
            DEFAULT_COLOR.into()
        } else {
            e.color.clone()
        },
        id: format!("local:{}@{}", e.id, start),
        title: e.title.clone(),
        location: e.location.clone(),
        description: e.notes.clone(),
        start,
        end: start + (e.end - e.start),
        all_day: e.all_day,
        meet: crate::mail::meet_link(&format!("{} {}", e.link, e.location), &e.notes),
        link: e.link.clone(),
    }
}

/// Every occurrence of the saved events within [from, to).
pub fn events(db: &Connection, from: i64, to: i64) -> rusqlite::Result<Vec<Event>> {
    let mut s = db.prepare(&format!(
        "SELECT {COLS} FROM my_events WHERE start < ?1 AND (repeat != '' OR end > ?2)"
    ))?;
    let all: Vec<MyEvent> = s
        .query_map(params![to, from], row)?
        .collect::<Result<_, _>>()?;
    let mut out = vec![];
    for e in &all {
        for st in occurrence_starts(e, from, to) {
            out.push(to_event(e, st));
        }
    }
    out.sort_by_key(|e| e.start);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        c
    }

    fn ev(title: &str, start: i64, end: i64) -> MyEvent {
        MyEvent {
            id: 0,
            title: title.into(),
            start,
            end,
            all_day: false,
            link: String::new(),
            location: String::new(),
            notes: String::new(),
            color: String::new(),
            repeat: String::new(),
        }
    }

    #[test]
    fn save_edit_list_delete() {
        let c = db();
        let mut e = ev("Standup", 10_000, 13_600);
        e.link = "meet.google.com/abc-defg-hij".into();
        let id = save(&c, e).unwrap();
        let got = get(&c, id).unwrap().unwrap();
        assert_eq!(got.link, "https://meet.google.com/abc-defg-hij");
        let list = events(&c, 0, 20_000).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].account, ACCOUNT);
        assert_eq!(list[0].meet, "https://meet.google.com/abc-defg-hij");
        assert_eq!(list[0].color, DEFAULT_COLOR);
        // Outside the window: nothing.
        assert!(events(&c, 13_600, 20_000).unwrap().is_empty());
        let mut g = got.clone();
        g.title = "Team sync".into();
        save(&c, g).unwrap();
        assert_eq!(get(&c, id).unwrap().unwrap().title, "Team sync");
        delete(&c, id).unwrap();
        assert!(get(&c, id).unwrap().is_none());
        // Editing a deleted event says so instead of silently re-adding it.
        assert!(save(&c, got).is_err());
    }

    #[test]
    fn rejects_bad_input() {
        assert!(clean(ev("  ", 0, 10)).is_err());
        assert!(clean(ev("x", 10, 10)).is_err());
        let mut e = ev("x", 0, 10);
        e.link = "javascript:alert(1)".into();
        assert!(clean(e).is_err());
        let mut e = ev("x", 0, 10);
        e.color = "red;".into();
        e.repeat = "hourly".into();
        let c = clean(e).unwrap();
        assert_eq!((c.color.as_str(), c.repeat.as_str()), ("", ""));
    }

    #[test]
    fn repeats() {
        // A Monday 16:00 local, one hour.
        let mon = to_ts(
            chrono::NaiveDate::from_ymd_opt(2026, 12, 7)
                .unwrap()
                .and_hms_opt(16, 0, 0)
                .unwrap(),
        );
        let mut e = ev("Gym", mon, mon + 3600);
        let week = (mon, mon + 7 * 86_400);
        e.repeat = "daily".into();
        assert_eq!(occurrence_starts(&e, week.0, week.1).len(), 7);
        e.repeat = "weekdays".into();
        assert_eq!(occurrence_starts(&e, week.0, week.1).len(), 5);
        e.repeat = "weekly".into();
        assert_eq!(occurrence_starts(&e, week.0, week.1 + 14 * 86_400).len(), 3);
        // Nothing before the first one.
        assert!(occurrence_starts(&e, mon - 30 * 86_400, mon).is_empty());
        e.repeat = "monthly".into();
        assert_eq!(occurrence_starts(&e, mon, mon + 95 * 86_400).len(), 4);
        // Monthly on the 31st only lands on months that have one.
        let d31 = to_ts(
            chrono::NaiveDate::from_ymd_opt(2027, 1, 31)
                .unwrap()
                .and_hms_opt(9, 0, 0)
                .unwrap(),
        );
        let mut m = ev("Rent", d31, d31 + 600);
        m.repeat = "monthly".into();
        let n = occurrence_starts(&m, d31, d31 + 100 * 86_400);
        assert_eq!(n.len(), 2); // Jan 31, Mar 31 (Feb and Apr have no 31st)
    }

    #[test]
    fn repeating_event_shows_in_later_windows() {
        let c = db();
        let mut e = ev("Daily", 1_000_000, 1_001_800);
        e.repeat = "daily".into();
        save(&c, e).unwrap();
        let later = 1_000_000 + 30 * 86_400;
        let list = events(&c, later - 10, later + 86_400 - 10).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].id.starts_with("local:"));
    }
}
