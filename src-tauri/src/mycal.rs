//! "My events": the user's own calendar, kept only on this computer.
//! Events are added and edited in Aru and show up next to the linked
//! calendars everywhere (week view, notch, meeting alerts).

use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, Offset, TimeZone, Utc, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::google::calendar::{notes_and_link, rrule, Event};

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
/// the first occurrence; `repeat` is "", "daily", "weekdays", "weekly",
/// "monthly" or "yearly".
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

const REPEATS: [&str; 6] = ["", "daily", "weekdays", "weekly", "monthly", "yearly"];

/// Tidy and check an event before it's saved.
pub fn clean(mut e: MyEvent) -> Result<MyEvent, String> {
    e.title = e.title.trim().to_string();
    e.link = e.link.trim().to_string();
    e.location = e.location.trim().to_string();
    e.color = e.color.trim().to_string();
    if e.title.is_empty() {
        return Err("Give the event a name.".into());
    }
    if e.title.chars().count() > 300 || e.location.len() > 1000 || e.notes.len() > 20_000 || e.link.len() > 2000 {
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
        let ok = url::Url::parse(&e.link).map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some()).unwrap_or(false);
        if !ok {
            return Err("The link should be a web address, like https://meet.google.com/abc-defg-hij.".into());
        }
    }
    if !e.color.is_empty() && !(e.color.len() == 7 && e.color.starts_with('#') && e.color[1..].chars().all(|c| c.is_ascii_hexdigit())) {
        e.color = String::new();
    }
    if !REPEATS.contains(&e.repeat.as_str()) {
        e.repeat = String::new();
    }
    Ok(e)
}

/// The first day and the day after the last of an all-day event ("" for any
/// other). A day is a date, not a moment: it stays the same day wherever the
/// computer goes.
fn dates<Z: TimeZone>(zone: &Z, e: &MyEvent) -> (String, String) {
    if !e.all_day {
        return Default::default();
    }
    let first = wall(zone, e.start).date();
    (first.to_string(), (first + Duration::days(whole_days(zone, e))).to_string())
}

/// An all-day event from its saved dates, in the zone the computer is in now.
fn on_dates<Z: TimeZone>(zone: &Z, mut e: MyEvent, first: &str, after: &str) -> MyEvent {
    if let (true, Ok(a), Ok(b)) = (e.all_day, first.parse::<NaiveDate>(), after.parse::<NaiveDate>()) {
        (e.start, e.end) = (moment(zone, a.into()), moment(zone, b.into()));
    }
    e
}

/// All-day events saved before 0.3.46 have no dates: they get the ones they show now.
pub fn migrate(db: &Connection) -> rusqlite::Result<()> {
    let old: Vec<MyEvent> = db.prepare(&format!("SELECT {COLS} FROM my_events WHERE all_day = 1 AND first_day = ''"))?.query_map([], row)?.collect::<Result<_, _>>()?;
    for e in old {
        let (first, after) = dates(&Local, &e);
        db.execute("UPDATE my_events SET first_day = ?2, after_day = ?3 WHERE id = ?1", params![e.id, first, after])?;
    }
    Ok(())
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<MyEvent> {
    row_in(&Local, r)
}

fn row_in<Z: TimeZone>(zone: &Z, r: &rusqlite::Row) -> rusqlite::Result<MyEvent> {
    let e = MyEvent {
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
    };
    Ok(on_dates(zone, e, &r.get::<_, String>(10)?, &r.get::<_, String>(11)?))
}

const COLS: &str = "id, title, start, end, all_day, link, location, notes, color, repeat, first_day, after_day";

/// Insert (id 0) or update; returns the id.
pub fn save(db: &Connection, e: MyEvent) -> Result<i64, String> {
    let e = clean(e)?;
    let (first, after) = dates(&Local, &e);
    let now = chrono::Utc::now().timestamp();
    if e.id > 0 {
        let n = db
            .execute(
                "UPDATE my_events SET title=?2, start=?3, end=?4, all_day=?5, link=?6, location=?7, notes=?8, color=?9, repeat=?10, updated=?11, first_day=?12, after_day=?13 WHERE id=?1",
                params![e.id, e.title, e.start, e.end, e.all_day as i64, e.link, e.location, e.notes, e.color, e.repeat, now, first, after],
            )
            .map_err(|x| x.to_string())?;
        if n == 0 {
            return Err("That event was deleted.".into());
        }
        Ok(e.id)
    } else {
        db.execute(
            "INSERT INTO my_events (title, start, end, all_day, link, location, notes, color, repeat, updated, first_day, after_day) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![e.title, e.start, e.end, e.all_day as i64, e.link, e.location, e.notes, e.color, e.repeat, now, first, after],
        )
        .map_err(|x| x.to_string())?;
        Ok(db.last_insert_rowid())
    }
}

pub fn get(db: &Connection, id: i64) -> rusqlite::Result<Option<MyEvent>> {
    db.query_row(&format!("SELECT {COLS} FROM my_events WHERE id = ?1"), [id], row).optional()
}

/// Every saved event, the earliest first.
pub fn all(db: &Connection) -> rusqlite::Result<Vec<MyEvent>> {
    db.prepare(&format!("SELECT {COLS} FROM my_events ORDER BY start, id"))?.query_map([], row)?.collect()
}

pub fn delete(db: &Connection, id: i64) -> rusqlite::Result<()> {
    db.execute("DELETE FROM my_events WHERE id = ?1", [id])?;
    Ok(())
}

/// What a clock in this zone shows at a moment.
pub fn wall<Z: TimeZone>(zone: &Z, ts: i64) -> NaiveDateTime {
    zone.timestamp_opt(ts, 0).single().map(|d| d.naive_local()).unwrap_or_default()
}

/// The moment a clock in this zone shows a time. A time that comes twice is
/// the first one. A time the clock skips in spring is read with the offset
/// from before the change, so 02:30 becomes 03:30 (RFC 5545, 3.3.5).
pub fn moment<Z: TimeZone>(zone: &Z, n: NaiveDateTime) -> i64 {
    if let Some(d) = zone.from_local_datetime(&n).earliest() {
        return d.timestamp();
    }
    // Samoa once skipped a whole day.
    let before = (1..=25).find_map(|h| zone.from_local_datetime(&n.checked_sub_signed(Duration::hours(h))?).latest());
    n.and_utc().timestamp() - before.map_or(0, |d| d.offset().fix().local_minus_utc() as i64)
}

/// How many days an all-day event lasts, also when a day has 23 or 25 hours.
fn whole_days<Z: TimeZone>(zone: &Z, e: &MyEvent) -> i64 {
    ((wall(zone, e.end) - wall(zone, e.start)).num_hours() + 12).div_euclid(24).max(1)
}

/// Start and end (unix secs) of an event's occurrences overlapping [from, to).
fn occurrences<Z: TimeZone>(zone: &Z, e: &MyEvent, from: i64, to: i64) -> Vec<(i64, i64)> {
    if e.repeat.is_empty() {
        return if e.start < to && e.end > from { vec![(e.start, e.end)] } else { vec![] };
    }
    let first = wall(zone, e.start);
    let len = e.end - e.start;
    let days = whole_days(zone, e);
    // Begin just before the asked range, however long ago the event started.
    let reach = wall(zone, from.saturating_sub(len).max(e.start));
    let gone = (reach.date() - first.date()).num_days();
    let skip = match e.repeat.as_str() {
        "daily" | "weekdays" => gone - 2,
        "weekly" => gone / 7 - 1,
        "monthly" => (reach.year() - first.year()) as i64 * 12 + reach.month() as i64 - first.month() as i64 - 1,
        "yearly" => (reach.year() - first.year()) as i64 - 1,
        _ => return vec![],
    }
    .max(0);
    let mut out = vec![];
    // More than ten years of days in one go: far past what any view asks for.
    for i in skip..skip + 5000 {
        let n = match e.repeat.as_str() {
            "weekly" => first.checked_add_signed(Duration::weeks(i)),
            "monthly" => first.checked_add_months(chrono::Months::new(i as u32)),
            // A birthday on 29 Feb is on the 28th in other years, not skipped.
            "yearly" => first.checked_add_months(chrono::Months::new(i as u32 * 12)),
            _ => first.checked_add_signed(Duration::days(i)),
        };
        let Some(n) = n else { break };
        // The first one is the saved moment itself: a time that comes twice
        // in autumn may mean the second.
        let s = if i == 0 { e.start } else { moment(zone, n) };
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
        let end = if i == 0 {
            e.end
        } else if e.all_day {
            n.checked_add_signed(Duration::days(days)).map_or(s + len, |x| moment(zone, x))
        } else {
            s + len
        };
        if end > from {
            out.push((s, end));
        }
    }
    out
}

fn to_event(e: &MyEvent, start: i64, end: i64) -> Event {
    Event {
        account: ACCOUNT.into(),
        calendar: CALENDAR.into(),
        color: if e.color.is_empty() { DEFAULT_COLOR.into() } else { e.color.clone() },
        id: format!("local:{}@{}", e.id, start),
        title: e.title.clone(),
        location: e.location.clone(),
        description: e.notes.clone(),
        start,
        end,
        all_day: e.all_day,
        meet: crate::mail::meet_link(&format!("{} {}", e.link, e.location), &e.notes),
        link: e.link.clone(),
        holiday: false,
        shared: false,
    }
}

/// Every occurrence of the saved events within [from, to).
pub fn events(db: &Connection, from: i64, to: i64) -> rusqlite::Result<Vec<Event>> {
    let mut s = db.prepare(&format!("SELECT {COLS} FROM my_events WHERE start < ?1 AND (repeat != '' OR end > ?2)"))?;
    // The saved moments of an all-day event are from where it was added, up to
    // 26 hours off: look a little wider, `occurrences` is exact.
    const OFF: i64 = 26 * 3600;
    let all: Vec<MyEvent> = s.query_map(params![to.saturating_add(OFF), from.saturating_sub(OFF)], row)?.collect::<Result<_, _>>()?;
    let mut out = vec![];
    for e in &all {
        for (start, end) in occurrences(&Local, e, from, to) {
            out.push(to_event(e, start, end));
        }
    }
    out.sort_by_key(|e| e.start);
    Ok(out)
}

/// Text as an iCalendar value (RFC 5545, 3.3.11).
fn ics_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | ';' | ',' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// Adds a line, folded so that none is over 75 bytes (RFC 5545, 3.1).
fn ics_line(out: &mut String, line: &str) {
    let mut room = 75;
    // A stray control character isn't allowed, and a line break would start a new property.
    for c in line.chars().filter(|c| *c == '\t' || !c.is_control()) {
        if c.len_utf8() > room {
            out.push_str("\r\n ");
            room = 74;
        }
        out.push(c);
        room -= c.len_utf8();
    }
    out.push_str("\r\n");
}

/// The saved events as an iCalendar file, written at `now`. An event that
/// repeats has clock times without a zone, as here: it stays at 9:00 when the
/// clocks change.
pub fn to_ics<Z: TimeZone>(zone: &Z, events: &[MyEvent], now: i64) -> String {
    let clock = |n: NaiveDateTime| n.format("%Y%m%dT%H%M%S").to_string();
    let utc = |ts: i64| format!("{}Z", clock(wall(&Utc, ts)));
    let mut lines: Vec<String> = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Aru//My events//EN"].map(String::from).into();
    for e in events {
        let mut first = wall(zone, e.start);
        // The first time has to be one the rule gives (RFC 5545, 3.8.5.3).
        while e.repeat == "weekdays" && matches!(first.weekday(), Weekday::Sat | Weekday::Sun) {
            first += Duration::days(1);
        }
        let rule = rrule(&e.repeat, first.date());
        // The number alone is also another event's on another computer.
        lines.extend(["BEGIN:VEVENT".into(), format!("UID:{}-{}@aru", e.id, e.start), format!("DTSTAMP:{}", utc(now))]);
        if e.all_day {
            let day = |n: NaiveDateTime| n.format("%Y%m%d").to_string();
            lines.push(format!("DTSTART;VALUE=DATE:{}", day(first)));
            lines.push(format!("DTEND;VALUE=DATE:{}", day(first + Duration::days(whole_days(zone, e)))));
        } else if rule.is_some() {
            lines.push(format!("DTSTART:{}", clock(first)));
            lines.push(format!("DURATION:PT{}S", e.end - e.start));
        } else {
            lines.push(format!("DTSTART:{}", utc(e.start)));
            lines.push(format!("DTEND:{}", utc(e.end)));
        }
        lines.extend(rule.map(String::from));
        lines.push(format!("SUMMARY:{}", ics_text(&e.title)));
        // The link twice: many calendars don't show URL.
        for (name, text) in [("LOCATION", ics_text(&e.location)), ("DESCRIPTION", ics_text(&notes_and_link(&e.notes, &e.link))), ("URL", e.link.clone())] {
            if !text.is_empty() {
                lines.push(format!("{name}:{text}"));
            }
        }
        lines.push("END:VEVENT".into());
    }
    lines.push("END:VCALENDAR".into());
    let mut out = String::new();
    for l in &lines {
        ics_line(&mut out, l);
    }
    out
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
        MyEvent { id: 0, title: title.into(), start, end, all_day: false, link: String::new(), location: String::new(), notes: String::new(), color: String::new(), repeat: String::new() }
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
        let mon = moment(&Local, chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().and_hms_opt(16, 0, 0).unwrap());
        let mut e = ev("Gym", mon, mon + 3600);
        let week = (mon, mon + 7 * 86_400);
        e.repeat = "daily".into();
        assert_eq!(occurrences(&Local, &e, week.0, week.1).len(), 7);
        e.repeat = "weekdays".into();
        assert_eq!(occurrences(&Local, &e, week.0, week.1).len(), 5);
        e.repeat = "weekly".into();
        assert_eq!(occurrences(&Local, &e, week.0, week.1 + 14 * 86_400).len(), 3);
        // Nothing before the first one.
        assert!(occurrences(&Local, &e, mon - 30 * 86_400, mon).is_empty());
        e.repeat = "monthly".into();
        assert_eq!(occurrences(&Local, &e, mon, mon + 95 * 86_400).len(), 4);
        // Monthly on the 31st only lands on months that have one.
        let d31 = moment(&Local, chrono::NaiveDate::from_ymd_opt(2027, 1, 31).unwrap().and_hms_opt(9, 0, 0).unwrap());
        let mut m = ev("Rent", d31, d31 + 600);
        m.repeat = "monthly".into();
        let n = occurrences(&Local, &m, d31, d31 + 100 * 86_400);
        assert_eq!(n.len(), 2); // Jan 31, Mar 31 (Feb and Apr have no 31st)
    }

    #[test]
    fn yearly_birthdays() {
        use chrono_tz::Asia::Kolkata as Z;
        let day = |y, m, d| moment(&Z, chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(0, 0, 0).unwrap());
        let born = |start, end| clean(MyEvent { all_day: true, repeat: "yearly".into(), ..ev("Birthday", start, end) }).unwrap();
        // Saved with the year of birth, before 1970: once a year, on the day.
        let e = born(day(1962, 12, 27), day(1962, 12, 28));
        assert_eq!(occurrences(&Z, &e, day(2026, 1, 1), day(2028, 1, 1)), vec![(day(2026, 12, 27), day(2026, 12, 28)), (day(2027, 12, 27), day(2027, 12, 28))]);
        assert!(occurrences(&Z, &e, day(2026, 12, 28), day(2027, 12, 27)).is_empty());
        assert!(occurrences(&Z, &e, day(1950, 1, 1), day(1962, 12, 27)).is_empty());
        // 29 Feb: the 28th in years without one, and back on the 29th after.
        let e = born(day(2024, 2, 29), day(2024, 3, 1));
        let got = occurrences(&Z, &e, day(2024, 1, 1), day(2029, 1, 1));
        let want = [(2024, 29), (2025, 28), (2026, 28), (2027, 28), (2028, 29)];
        assert_eq!(got.iter().map(|o| o.0).collect::<Vec<_>>(), want.map(|(y, d)| day(y, 2, d)));
        // Each is one whole day.
        assert!(got.iter().all(|o| o.1 - o.0 == 86_400));
        // Several days over New Year still show on the last one.
        let e = born(day(2020, 12, 30), day(2021, 1, 3));
        assert_eq!(occurrences(&Z, &e, day(2027, 1, 2), day(2027, 1, 3)), vec![(day(2026, 12, 30), day(2027, 1, 3))]);
    }

    #[test]
    fn repeats_across_clock_changes_and_long_ago() {
        use chrono_tz::America::New_York as Z;
        let at = |y, m, d, h, mi| moment(&Z, chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, mi, 0).unwrap());
        let daily = |start, end| MyEvent { repeat: "daily".into(), ..ev("x", start, end) };
        let day = 86_400;
        // Still there 26 years later, in every kind of repeat.
        let old = at(2000, 1, 1, 9, 0);
        for (repeat, from) in [("daily", at(2026, 1, 1, 0, 0)), ("weekdays", at(2026, 1, 1, 0, 0)), ("weekly", at(2026, 1, 3, 0, 0)), ("monthly", at(2026, 1, 1, 0, 0))] {
            let e = MyEvent { repeat: repeat.into(), ..ev("x", old, old + 3600) };
            assert_eq!(occurrences(&Z, &e, from, from + day), vec![(from + 9 * 3600, from + 10 * 3600)], "{repeat}");
        }
        // 02:30 doesn't exist on March 8: it's 03:30 that day, never the evening before.
        let s = at(2026, 3, 7, 2, 30);
        let got: Vec<i64> = occurrences(&Z, &daily(s, s + 1800), s, s + 2 * day + 1).iter().map(|o| o.0).collect();
        assert_eq!(got, vec![s, at(2026, 3, 8, 3, 30), at(2026, 3, 9, 2, 30)]);
        // The second 01:30 of November 1 stays the second one.
        let s = at(2026, 11, 1, 1, 30) + 3600;
        assert_eq!(occurrences(&Z, &daily(s, s + 1800), s - day, s + 1)[0].0, s);
        // An all-day event ends at midnight on a 23-hour day too.
        let mut e = daily(at(2026, 3, 7, 0, 0), at(2026, 3, 8, 0, 0));
        e.all_day = true;
        let got = occurrences(&Z, &e, at(2026, 3, 8, 0, 0), at(2026, 3, 10, 0, 0));
        assert_eq!(got, vec![(at(2026, 3, 8, 0, 0), at(2026, 3, 9, 0, 0)), (at(2026, 3, 9, 0, 0), at(2026, 3, 10, 0, 0))]);
    }

    #[test]
    fn an_all_day_event_keeps_its_date_in_another_zone() {
        use chrono_tz::{America::Los_Angeles, Pacific::Auckland, UTC};
        let day = |d| NaiveDate::from_ymd_opt(2027, 1, d).unwrap();
        for home in [UTC, Los_Angeles, Auckland] {
            let at = |d| moment(&home, day(d).into());
            let e = MyEvent { all_day: true, ..ev("Trip", at(15), at(18)) };
            let (first, after) = dates(&home, &e);
            assert_eq!((first.as_str(), after.as_str()), ("2027-01-15", "2027-01-18"));
            for away in [UTC, Los_Angeles, Auckland] {
                let there = on_dates(&away, e.clone(), &first, &after);
                assert_eq!((there.start, there.end), (moment(&away, day(15).into()), moment(&away, day(18).into())));
                assert!(to_ics(&away, &[there], 0).contains("DTSTART;VALUE=DATE:20270115\r\nDTEND;VALUE=DATE:20270118\r\n"));
            }
        }
        // Any other event is a moment, and stays one.
        let e = ev("Call", 1_800_000_000, 1_800_003_600);
        assert_eq!(dates(&UTC, &e), (String::new(), String::new()));
        assert_eq!(on_dates(&Auckland, e.clone(), "", ""), e);
    }

    #[test]
    fn all_day_events_from_before_get_the_dates_they_show() {
        let c = db();
        let at = |d| moment(&Local, NaiveDate::from_ymd_opt(2027, 1, d).unwrap().into());
        save(&c, MyEvent { all_day: true, ..ev("Old", at(15), at(16)) }).unwrap();
        save(&c, ev("Call", at(15), at(16))).unwrap();
        c.execute("UPDATE my_events SET first_day = '', after_day = ''", []).unwrap();
        crate::db::migrate(&c).unwrap();
        let got: Vec<(String, String)> = c.prepare("SELECT first_day, after_day FROM my_events ORDER BY id").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(got, [("2027-01-15".into(), "2027-01-16".into()), (String::new(), String::new())]);
        // Added a whole zone away: the saved moments are off, the day isn't.
        c.execute("UPDATE my_events SET start = start - 86400, end = end - 86400 WHERE id = 1", []).unwrap();
        assert_eq!(events(&c, at(15), at(16)).unwrap().len(), 2);
        assert!(events(&c, at(14), at(15)).unwrap().is_empty());
    }

    #[test]
    fn exported_events_read_back_the_same() {
        let c = db();
        let at = |y, m, d, h, mi| moment(&Local, chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(h, mi, 0).unwrap());
        let timed = |title: &str, repeat: &str, start: i64| MyEvent { repeat: repeat.into(), ..ev(title, start, start + 5400) };
        let days = |title: &str, repeat: &str, from: i64, to: i64| MyEvent { all_day: true, repeat: repeat.into(), ..ev(title, from, to) };
        for e in [
            timed("Dentist", "", at(2026, 12, 3, 16, 0)),
            timed("Water the plants", "daily", at(2026, 2, 1, 7, 30)),
            timed("Standup, from a Saturday", "weekdays", at(2026, 12, 5, 9, 0)),
            timed("Gym", "weekly", at(2026, 3, 2, 18, 0)),
            timed("Rent", "monthly", at(2026, 1, 31, 9, 0)),
            days("Trip", "", at(2026, 10, 24, 0, 0), at(2026, 10, 27, 0, 0)),
            days("Birthday", "yearly", at(1962, 12, 27, 0, 0), at(1962, 12, 28, 0, 0)),
            days("Leap day", "yearly", at(2024, 2, 29, 0, 0), at(2024, 3, 1, 0, 0)),
        ] {
            save(&c, e).unwrap();
        }
        let (from, to) = (at(2026, 1, 1, 0, 0), at(2029, 1, 1, 0, 0));
        let mut want: Vec<_> = events(&c, from, to).unwrap().into_iter().map(|e| (e.start, e.end, e.all_day, e.title)).collect();
        let ics = to_ics(&Local, &all(&c).unwrap(), 0);
        let mut got: Vec<_> = crate::mail::ical::occurrences(&ics, from, to).into_iter().map(|o| (o.start, o.end, o.all_day, o.title)).collect();
        want.sort();
        got.sort();
        assert!(want.len() > 1000);
        assert_eq!(got, want);
    }

    #[test]
    fn exported_text_is_kept_whole() {
        let mut e = ev("Tea; cake, \\ and \u{1f382}", 0, 60);
        e.id = 7;
        e.location = "12, Example Street".into();
        e.notes = format!("First line\r\nEND:VEVENT\n{}\u{7}", "\u{e9}".repeat(200));
        e.link = "https://example.com/a,b;c".into();
        let ics = to_ics(&Utc, &[e], 1_796_272_200);
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Aru//My events//EN\r\nBEGIN:VEVENT\r\nUID:7-0@aru\r\nDTSTAMP:20261203T043000Z\r\nDTSTART:19700101T000000Z\r\nDTEND:19700101T000100Z\r\n"));
        assert!(ics.split("\r\n").all(|l| l.len() <= 75 && !l.contains(char::is_control)));
        let got = crate::mail::ical::occurrences(&ics, 0, 60);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].title.as_str(), got[0].location.as_str(), got[0].link.as_str()), ("Tea; cake, \\ and \u{1f382}", "12, Example Street", "https://example.com/a,b;c"));
        assert_eq!(got[0].description, format!("First line\nEND:VEVENT\n{}\n\nhttps://example.com/a,b;c", "\u{e9}".repeat(200)));
    }

    #[test]
    fn exported_repeats_keep_their_clock_time() {
        use chrono_tz::America::New_York as Z;
        let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 7).unwrap();
        let s = moment(&Z, day.and_hms_opt(9, 0, 0).unwrap());
        let e = MyEvent { repeat: "weekdays".into(), ..ev("Standup", s, s + 900) };
        // From a Saturday: Monday is the first. The clocks change on the Sunday between.
        let ics = to_ics(&Z, &[e], s);
        assert!(ics.contains("\r\nDTSTART:20260309T090000\r\nDURATION:PT900S\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR\r\n"), "{ics}");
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
