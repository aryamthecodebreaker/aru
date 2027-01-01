//! Calendar from a private iCal link (Google Calendar's "Secret address in
//! iCal format", iCloud's public link, Fastmail, Zoho...). No sign-in and no
//! API keys: the link itself is the secret, so it is kept in Credential
//! Manager. Recurring events are expanded with the `rrule` crate.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::str::FromStr;

use chrono::{Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};

use crate::mycal::{moment, wall};

/// One occurrence of an event, in Unix seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub uid: String,
    pub title: String,
    pub location: String,
    pub description: String,
    pub link: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

/// A content line: `NAME;PARAM=V;PARAM2=V2:value`.
#[derive(Debug, Clone)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Prop {
    fn param(&self, k: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
}

/// Undo line folding (RFC 5545 3.1): a CRLF followed by one space or tab.
fn unfold(ics: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in ics.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')) {
            if let Some(last) = out.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        if !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn parse_prop(line: &str) -> Option<Prop> {
    // The value starts at the first ':' outside double quotes.
    let mut in_q = false;
    let mut split = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_q = !in_q,
            ':' if !in_q => {
                split = Some(i);
                break;
            }
            _ => {}
        }
    }
    let i = split?;
    let (head, value) = (&line[..i], &line[i + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        .collect();
    Some(Prop { name, params, value: value.to_string() })
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Resolve IANA names and common Outlook time zones.
fn zone(tzid: Option<&str>) -> Option<chrono_tz::Tz> {
    let t = tzid?.trim().trim_start_matches('/');
    let name = match t {
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "India Standard Time" => "Asia/Kolkata",
        "Eastern Standard Time" => "America/New_York",
        "Pacific Standard Time" => "America/Los_Angeles",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "GMT Standard Time" => "Europe/London",
        "W. Europe Standard Time" => "Europe/Berlin",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "China Standard Time" => "Asia/Shanghai",
        "E. South America Standard Time" => "America/Sao_Paulo",
        _ => t,
    };
    chrono_tz::Tz::from_str(name).ok()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct When {
    ts: i64,
    all_day: bool,
}

fn local_ts(n: NaiveDateTime) -> i64 {
    moment(&Local, n)
}

/// The zone an event keeps its hours in.
#[derive(Clone, Copy)]
enum Place {
    Named(chrono_tz::Tz),
    Here,
}

impl Place {
    fn of(p: &Prop, w: When) -> Place {
        match zone(p.param("TZID")) {
            _ if w.all_day => Place::Here,
            _ if p.value.trim().ends_with('Z') => Place::Named(chrono_tz::UTC),
            Some(z) => Place::Named(z),
            None => Place::Here,
        }
    }
    fn wall(self, ts: i64) -> NaiveDateTime {
        match self {
            Place::Named(z) => wall(&z, ts),
            Place::Here => wall(&Local, ts),
        }
    }
    fn ts(self, n: NaiveDateTime) -> i64 {
        match self {
            Place::Named(z) => moment(&z, n),
            Place::Here => moment(&Local, n),
        }
    }
    /// The same number of clock hours later, whatever the clock does between.
    fn shift(self, ts: i64, secs: i64) -> i64 {
        Duration::try_seconds(secs).and_then(|d| self.wall(ts).checked_add_signed(d)).map_or(ts, |n| self.ts(n))
    }
}

fn parse_when(p: &Prop) -> Option<When> {
    let v = p.value.trim();
    if p.param("VALUE").is_some_and(|x| x.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
        // get(): a stray non-ASCII byte must not panic the slice.
        let d = NaiveDate::parse_from_str(v.get(..8).unwrap_or(v), "%Y%m%d").ok()?;
        return Some(When { ts: local_ts(d.and_hms_opt(0, 0, 0)?), all_day: true });
    }
    if let Some(u) = v.strip_suffix('Z') {
        let n = NaiveDateTime::parse_from_str(u, "%Y%m%dT%H%M%S").ok()?;
        return Some(When { ts: Utc.from_utc_datetime(&n).timestamp(), all_day: false });
    }
    let n = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    let ts = match zone(p.param("TZID")) {
        Some(tz) => moment(&tz, n),
        None => local_ts(n),
    };
    Some(When { ts, all_day: false })
}

/// ISO 8601 duration as used by iCal: P1D, PT1H30M, P2W, -PT15M. None for one
/// of more than a hundred years: a feed can say anything.
fn parse_duration(s: &str) -> Option<i64> {
    let s = s.trim();
    let (sign, s) = match s.strip_prefix('-') {
        Some(r) => (-1, r),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let s = s.strip_prefix('P')?;
    let mut total = 0i64;
    let mut num = String::new();
    let mut in_time = false;
    for c in s.chars() {
        match c {
            'T' => in_time = true,
            '0'..='9' => num.push(c),
            _ => {
                let n: i64 = num.parse().ok()?;
                num.clear();
                let unit = match (c, in_time) {
                    ('W', _) => 7 * 86_400,
                    ('D', _) => 86_400,
                    ('H', true) => 3_600,
                    ('M', true) => 60,
                    ('S', true) => 1,
                    _ => return None,
                };
                total = n.checked_mul(unit).and_then(|n| total.checked_add(n)).filter(|t| *t <= 100 * 366 * 86_400)?;
            }
        }
    }
    Some(sign * total)
}

#[derive(Default, Debug)]
struct VEvent {
    props: Vec<Prop>,
}

impl VEvent {
    fn get(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }
    fn all(&self, name: &str) -> impl Iterator<Item = &Prop> {
        let n = name.to_string();
        self.props.iter().filter(move |p| p.name == n)
    }
    fn text(&self, name: &str) -> String {
        self.get(name).map(|p| unescape(&p.value)).unwrap_or_default()
    }
}

fn events(ics: &str) -> Vec<VEvent> {
    let mut out = vec![];
    let mut cur: Option<VEvent> = None;
    // Depth guards against VALARM blocks nested inside an event.
    let mut nested = 0;
    for line in unfold(ics) {
        let Some(p) = parse_prop(&line) else { continue };
        match (p.name.as_str(), p.value.trim().to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") => {
                cur = Some(VEvent::default());
                nested = 0;
            }
            ("END", "VEVENT") => {
                if let Some(e) = cur.take() {
                    out.push(e);
                }
            }
            ("BEGIN", _) if cur.is_some() => nested += 1,
            ("END", _) if cur.is_some() => nested = (nested - 1).max(0),
            _ => {
                if let Some(e) = cur.as_mut() {
                    if nested == 0 {
                        e.props.push(p);
                    }
                }
            }
        }
    }
    out
}

/// The rule with its UNTIL written as the event's own clock time.
fn rrule_line(rule: &str, place: Place) -> String {
    let parts: Vec<String> = rule
        .split(';')
        .map(|kv| {
            let Some(until) = kv.strip_prefix("UNTIL=") else { return kv.to_string() };
            let wall = if until.len() == 8 {
                // A date: the whole day counts.
                NaiveDate::parse_from_str(until, "%Y%m%d").ok().and_then(|d| Some(place.wall(local_ts(d.and_hms_opt(23, 59, 59)?))))
            } else if let Some(u) = until.strip_suffix('Z') {
                NaiveDateTime::parse_from_str(u, "%Y%m%dT%H%M%S").ok().map(|n| place.wall(n.and_utc().timestamp()))
            } else {
                NaiveDateTime::parse_from_str(until, "%Y%m%dT%H%M%S").ok().map(|n| place.wall(local_ts(n)))
            };
            wall.map_or(kv.to_string(), |n| format!("UNTIL={}", n.format("%Y%m%dT%H%M%SZ")))
        })
        .collect();
    format!("RRULE:{}", parts.join(";"))
}

/// The most times one event is listed for one question: a whole week of an
/// event every minute fits, and a feed can't fill the memory.
const MOST: u16 = 12_000;

/// The starts a series has between two moments. The rules run on the event's
/// own clock, and only the answers are turned into moments: a start the clock
/// skips or shows twice would otherwise lose the whole series.
fn expand(start: NaiveDateTime, place: Place, rules: &[String], from: i64, to: i64) -> Vec<i64> {
    let mut spec = format!("DTSTART:{}", start.format("%Y%m%dT%H%M%SZ"));
    for r in rules {
        spec.push('\n');
        spec.push_str(&rrule_line(r, place));
    }
    let Ok(set) = rrule::RRuleSet::from_str(&spec) else { return vec![] };
    let edge = |ts: i64, h: i64| place.wall(ts).checked_add_signed(Duration::hours(h)).map(|n| rrule::Tz::UTC.from_utc_datetime(&n));
    // Two hours of room for clock changes; the caller looks at each one again.
    let (Some(a), Some(b)) = (edge(from, -2), edge(to, 2)) else { return vec![] };
    set.after(a).before(b).all(MOST).dates.into_iter().map(|d| place.ts(d.naive_utc())).collect()
}

/// How long an event lasts.
#[derive(Clone, Copy)]
enum Length {
    Seconds(i64),
    /// Until the same clock time so much later: whole days can have 23 hours.
    Clock(i64),
}

impl Length {
    fn end(self, start: i64) -> i64 {
        match self {
            Length::Seconds(n) => start + n,
            Length::Clock(n) => Place::Here.shift(start, n),
        }
    }
    fn about(self) -> i64 {
        match self {
            Length::Seconds(n) | Length::Clock(n) => n,
        }
    }
}

fn length(e: &VEvent, start: When) -> Length {
    let end = e.get("DTEND").and_then(parse_when).map(|w| w.ts);
    let given = e.get("DURATION").and_then(|d| parse_duration(&d.value)).filter(|d| *d > 0);
    if start.all_day {
        let days = end.filter(|x| *x > start.ts).map(|x| (wall(&Local, x) - wall(&Local, start.ts)).num_seconds());
        return Length::Clock(days.or(given).unwrap_or(86_400));
    }
    // Without an end it's a moment, like a reminder, not an hour.
    Length::Seconds(end.filter(|x| *x > start.ts).map(|x| x - start.ts).or(given).unwrap_or(0))
}

/// A list of times (RDATE, EXDATE). A period also says how long it lasts.
fn times<'a>(e: &'a VEvent, name: &str) -> impl Iterator<Item = (i64, Option<i64>)> + 'a {
    e.all(name).flat_map(|p| {
        let at = move |v: &str| parse_when(&Prop { value: v.to_string(), ..p.clone() }).map(|w| w.ts);
        p.value.split(',').filter_map(move |v| {
            let Some((start, end)) = v.split_once('/') else { return Some((at(v)?, None)) };
            let start = at(start)?;
            let lasts = parse_duration(end).or_else(|| Some(at(end)? - start));
            Some((start, lasts.filter(|d| *d > 0)))
        })
    })
}

/// A "this and future" change: its lines, its start and how far that moves the rest.
type Change<'a> = (&'a VEvent, Option<(When, i64)>);

/// Every occurrence that overlaps [from, to).
pub fn occurrences(ics: &str, from: i64, to: i64) -> Vec<Occurrence> {
    let evs = events(ics);
    // Instances that were moved or edited are listed separately with a
    // RECURRENCE-ID; skip them in the series. One marked "this and future"
    // also changes everything after it.
    let mut overridden: HashMap<String, HashSet<i64>> = HashMap::new();
    let mut onwards: HashMap<String, BTreeMap<i64, &VEvent>> = HashMap::new();
    for e in &evs {
        let Some(p) = e.get("RECURRENCE-ID") else { continue };
        let Some(w) = parse_when(p) else { continue };
        overridden.entry(e.text("UID")).or_default().insert(w.ts);
        if p.param("RANGE").is_some_and(|r| r.eq_ignore_ascii_case("THISANDFUTURE")) {
            onwards.entry(e.text("UID")).or_default().insert(w.ts, e);
        }
    }
    let cancelled = |e: &VEvent| e.get("STATUS").is_some_and(|s| s.value.trim().eq_ignore_ascii_case("CANCELLED"));
    let mut out = vec![];
    for e in &evs {
        if cancelled(e) {
            continue;
        }
        let Some(sp) = e.get("DTSTART") else { continue };
        let Some(start) = parse_when(sp) else { continue };
        let uid = e.text("UID");
        let mut add = |e: &VEvent, s: i64, all_day: bool, len: Length| {
            let end = len.end(s);
            if s < to && (end > from || (end == s && s >= from)) {
                out.push(Occurrence {
                    uid: uid.clone(),
                    title: Some(e.text("SUMMARY")).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "(no title)".into()),
                    location: e.text("LOCATION"),
                    description: e.text("DESCRIPTION"),
                    link: e.text("URL"),
                    start: s,
                    end,
                    all_day,
                });
            }
        };
        let len = length(e, start);
        if e.get("RECURRENCE-ID").is_some() {
            add(e, start.ts, start.all_day, len);
            continue;
        }
        let place = Place::of(sp, start);
        // From each "this and future" change: how far it moves the start.
        let later: BTreeMap<i64, Change> = onwards
            .get(&uid)
            .into_iter()
            .flatten()
            .map(|(at, c)| {
                let new = c.get("DTSTART").and_then(parse_when);
                (*at, (*c, new.map(|w| (w, (place.wall(w.ts) - place.wall(*at)).num_seconds()))))
            })
            .collect();
        // Look far enough around the range for what a change moves into it.
        let moved = later.values().filter_map(|(_, m)| m.map(|(_, by)| by.abs())).max().unwrap_or(0);
        let longest = later.values().filter_map(|(c, m)| Some(length(c, (*m)?.0).about())).max().unwrap_or(0).max(len.about());
        let rules: Vec<String> = e.all("RRULE").map(|p| p.value.trim().to_string()).collect();
        let mut starts: BTreeMap<i64, Option<i64>> = if rules.is_empty() {
            BTreeMap::from([(start.ts, None)])
        } else {
            let found = expand(place.wall(start.ts), place, &rules, from.saturating_sub(longest + moved), to.saturating_add(moved));
            found.into_iter().map(|t| (t, None)).collect()
        };
        starts.extend(times(e, "RDATE"));
        for (t, _) in times(e, "EXDATE") {
            starts.remove(&t);
        }
        let skip = overridden.get(&uid);
        for (t, lasts) in starts {
            if skip.is_some_and(|s| s.contains(&t)) {
                continue;
            }
            match later.range(..=t).next_back() {
                Some((_, (c, _))) if cancelled(c) => {}
                Some((_, (c, Some((w, by))))) => add(c, place.shift(t, *by), w.all_day, length(c, *w)),
                _ => add(e, t, start.all_day, lasts.map_or(len, Length::Seconds)),
            }
        }
    }
    out.sort_by_key(|o| o.start);
    out
}

/// Accept HTTP, HTTPS, webcal and webcals calendar links.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let t = input.trim();
    let t = match t.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal") || scheme.eq_ignore_ascii_case("webcals") => format!("https://{rest}"),
        _ => t.to_string(),
    };
    let u = url::Url::parse(&t).map_err(|_| "That doesn't look like a calendar link.".to_string())?;
    if u.scheme() != "https" && u.scheme() != "http" {
        return Err("Calendar links start with https://, http://, webcal:// or webcals://".into());
    }
    if u.host_str().is_none() {
        return Err("That doesn't look like a calendar link.".into());
    }
    Ok(u.to_string())
}

/// Whose calendar a Google link opens: its address is part of the link.
pub fn owner(link: &str) -> Option<String> {
    let u = url::Url::parse(&normalize_url(link).ok()?).ok()?;
    if u.host_str() != Some("calendar.google.com") {
        return None;
    }
    let id = u.path().strip_prefix("/calendar/ical/")?.split('/').next()?;
    let id = url::form_urlencoded::parse(format!("x={}", id.replace('+', "%2B")).as_bytes()).next()?.1.into_owned();
    id.contains('@').then_some(id)
}

/// True when clipboard text is a private calendar feed link (Google's "Secret
/// address in iCal format", an iCloud public calendar, Outlook's ICS link or
/// any .ics URL), so the setup screen can fill it in by itself. Ordinary web
/// pages are left alone.
pub fn looks_like_calendar_link(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.len() > 2048 || t.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("webcal://") || lower.starts_with("webcals://") {
        return true;
    }
    if !lower.starts_with("https://") {
        return false;
    }
    let path = lower.split(['?', '#']).next().unwrap_or("");
    path.ends_with(".ics") || path.contains("/calendar/ical/")
}

/// Quick check that a download really is a calendar.
pub fn looks_like_ics(body: &str) -> bool {
    body.trim_start_matches('\u{feff}').trim_start().to_ascii_uppercase().starts_with("BEGIN:VCALENDAR")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_google_link_says_whose_it_is() {
        for link in ["https://calendar.google.com/calendar/ical/sam%40example.com/private-0/basic.ics", "webcal://calendar.google.com/calendar/ical/sam@example.com/public/basic.ics"] {
            assert_eq!(owner(link).as_deref(), Some("sam@example.com"));
        }
        assert_eq!(owner("https://calendar.google.com/calendar/ical/sam+a%40example.com/private-0/basic.ics").as_deref(), Some("sam+a@example.com"));
        for link in ["https://p01-caldav.icloud.com/published/2/abc", "https://example.com/calendar/ical/sam%40example.com/x.ics", "nope"] {
            assert_eq!(owner(link), None);
        }
    }
    use chrono::DateTime;

    #[test]
    fn repeating_days_and_local_times_stay_put() {
        // No zone means "this time wherever you are". A mix-up with UTC only
        // shows on a machine in another zone: TZ=America/New_York cargo test ical.
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:d@x\nDTSTART;VALUE=DATE:20261205\nDTEND;VALUE=DATE:20261206\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;VALUE=DATE:20261206\nEND:VEVENT\nBEGIN:VEVENT\nUID:f@x\nDTSTART:20261205T213000\nDURATION:PT30M\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:f@x\nRECURRENCE-ID:20261206T213000\nDTSTART:20261206T220000\nDURATION:PT30M\nEND:VEVENT\nEND:VCALENDAR\n";
        let at = |d: u32, h: u32, m: u32| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp();
        let got: Vec<(String, i64)> = occurrences(ics, at(1, 0, 0), at(20, 0, 0)).into_iter().map(|o| (o.uid, o.start)).collect();
        let want = [("d@x", at(5, 0, 0)), ("f@x", at(5, 21, 30)), ("f@x", at(6, 22, 0)), ("d@x", at(7, 0, 0)), ("f@x", at(7, 21, 30))];
        assert_eq!(got, want.map(|(u, t)| (u.to_string(), t)));
    }

    /// Lengths nobody means must not take the rest of the feed with them.
    #[test]
    fn endless_events_leave_the_others_be() {
        for long in ["P200000000000D", "P99999999999999999W", "PT9223372036854775807S", "P9223372036854775807D"] {
            let ics = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nDTSTART;VALUE=DATE:20270101\nDURATION:{long}\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nDTSTART:20270101T100000Z\nDURATION:{long}\nEND:VEVENT\nBEGIN:VEVENT\nUID:c\nDTSTART:20270101T120000Z\nDURATION:P1DT2H\nEND:VEVENT\nEND:VCALENDAR\n");
            let got = occurrences(&ics, utc(2026, 12, 30, 0, 0), utc(2027, 1, 3, 0, 0));
            assert_eq!(got.len(), 3, "{long}");
            assert!(got.iter().any(|o| o.uid == "c" && o.end - o.start == 26 * 3600));
        }
    }

    #[test]
    fn spots_calendar_links_on_the_clipboard() {
        for yes in [
            "https://calendar.google.com/calendar/ical/me%40gmail.com/private-abc123/basic.ics",
            "  webcal://p52-caldav.icloud.com/published/2/MTIzNDU2  ",
            "https://outlook.office365.com/owa/calendar/abc@x.com/def/calendar.ics",
            "https://example.com/feeds/team.ics?token=1",
            "https://calendar.google.com/calendar/ical/x/private-y/basic",
        ] {
            assert!(looks_like_calendar_link(yes), "{yes}");
        }
        for no in [
            "",
            "https://calendar.google.com/calendar/r/settings",
            "https://example.com/",
            "abcd efgh ijkl mnop",
            "http://example.com/x.ics",
            "see https://example.com/x.ics",
            "https://example.com/x.ics.html",
        ] {
            assert!(!looks_like_calendar_link(no), "{no}");
        }
    }

    fn utc(y: i32, m: u32, d: u32, h: u32, mi: u32) -> i64 {
        Utc.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap().timestamp()
    }

    const SAMPLE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:one@x\r\nDTSTART:20261203T100000Z\r\nDTEND:20261203T110000Z\r\nSUMMARY:Stand\\, up\r\nDESCRIPTION:line one\\nline two that is folded\r\n  across lines\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nSUMMARY:alarm text\r\nEND:VALARM\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:weekly@x\r\nDTSTART;TZID=Asia/Kolkata:20261201T093000\r\nDTEND;TZID=Asia/Kolkata:20261201T100000\r\nRRULE:FREQ=WEEKLY;BYDAY=TU;UNTIL=20261231T000000Z\r\nEXDATE;TZID=Asia/Kolkata:20261215T093000\r\nSUMMARY:Weekly\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:weekly@x\r\nRECURRENCE-ID;TZID=Asia/Kolkata:20261208T093000\r\nDTSTART;TZID=Asia/Kolkata:20261208T120000\r\nDTEND;TZID=Asia/Kolkata:20261208T123000\r\nSUMMARY:Weekly (moved)\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:gone@x\r\nSTATUS:CANCELLED\r\nDTSTART:20261204T100000Z\r\nSUMMARY:Cancelled\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:day@x\r\nDTSTART;VALUE=DATE:20261205\r\nDTEND;VALUE=DATE:20261206\r\nSUMMARY:Holiday\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn odd_dates_do_not_panic() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART;VALUE=DATE:2026120\u{e9}9\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        assert!(occurrences(ics, 0, i64::MAX / 2).is_empty());
    }

    #[test]
    fn single_event_text_and_folding() {
        let o = occurrences(SAMPLE, utc(2026, 12, 3, 0, 0), utc(2026, 12, 4, 0, 0));
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].title, "Stand, up");
        assert_eq!(o[0].description, "line one\nline two that is folded across lines");
        assert_eq!(o[0].start, utc(2026, 12, 3, 10, 0));
        assert_eq!(o[0].end, utc(2026, 12, 3, 11, 0));
    }

    #[test]
    fn weekly_series_with_exdate_and_moved_instance() {
        let o: Vec<_> = occurrences(SAMPLE, utc(2026, 12, 1, 0, 0), utc(2027, 1, 31, 0, 0))
            .into_iter()
            .filter(|e| e.uid == "weekly@x")
            .collect();
        let starts: Vec<i64> = o.iter().map(|e| e.start).collect();
        // 09:30 IST = 04:00 UTC. Tuesdays: 1, 8 (moved to 12:00 IST), 15 (deleted), 22, 29. UNTIL stops January.
        assert_eq!(
            starts,
            vec![utc(2026, 12, 1, 4, 0), utc(2026, 12, 8, 6, 30), utc(2026, 12, 22, 4, 0), utc(2026, 12, 29, 4, 0)]
        );
        assert_eq!(o[1].title, "Weekly (moved)");
        assert_eq!(o[0].end - o[0].start, 1800);
    }

    #[test]
    fn cancelled_skipped_and_all_day_kept() {
        let o = occurrences(SAMPLE, utc(2026, 12, 4, 0, 0), utc(2026, 12, 7, 0, 0));
        assert!(o.iter().all(|e| e.title != "Cancelled"));
        let day = o.iter().find(|e| e.title == "Holiday").expect("all-day event");
        assert!(day.all_day);
        assert_eq!(day.end - day.start, 86_400);
    }

    #[test]
    fn all_day_yearly_with_date_until() {
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:b@x\nDTSTART;VALUE=DATE:20200310\nDTEND;VALUE=DATE:20200311\nRRULE:FREQ=YEARLY;UNTIL=20280310\nSUMMARY:Birthday\nEND:VEVENT\nEND:VCALENDAR\n";
        let o = occurrences(ics, utc(2026, 1, 1, 0, 0), utc(2030, 1, 1, 0, 0));
        assert_eq!(o.len(), 3, "{o:?}"); // 2026, 2027, 2028
        assert!(o.iter().all(|e| e.all_day));
    }

    #[test]
    fn outlook_recurrence_uses_windows_zone() {
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:w@x\nDTSTART;TZID=India Standard Time:20261210T090000\nDURATION:PT45M\nRRULE:FREQ=DAILY;COUNT=3\nSUMMARY:Daily\nEND:VEVENT\nEND:VCALENDAR\n";
        let o = occurrences(ics, utc(2026, 12, 1, 0, 0), utc(2026, 12, 31, 0, 0));
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].start, utc(2026, 12, 10, 3, 30));
        assert_eq!(o[0].end - o[0].start, 45 * 60);
        assert_eq!(o[1].start - o[0].start, 86_400);
    }

    #[test]
    fn eastern_recurrence_keeps_wall_time_across_dst() {
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:dst@x\nDTSTART;TZID=Eastern Standard Time:20260307T090000\nDURATION:PT30M\nRRULE:FREQ=DAILY;COUNT=2\nEND:VEVENT\nEND:VCALENDAR\n";
        let o = occurrences(ics, utc(2026, 3, 6, 0, 0), utc(2026, 3, 10, 0, 0));
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].start, utc(2026, 3, 7, 14, 0));
        assert_eq!(o[1].start, utc(2026, 3, 8, 13, 0));
    }

    /// One event with the given lines: the hours (UTC) it starts and how long it lasts.
    fn found(lines: &str) -> Vec<(String, i64)> {
        let ics = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:t\n{lines}\nEND:VEVENT\nEND:VCALENDAR\n");
        occurrences(&ics, utc(2026, 1, 1, 0, 0), utc(2027, 1, 1, 0, 0))
            .into_iter()
            .map(|o| (DateTime::from_timestamp(o.start, 0).unwrap().format("%m-%d %H:%M").to_string(), (o.end - o.start) / 60))
            .collect()
    }

    fn want(v: &[(&str, i64)]) -> Vec<(String, i64)> {
        v.iter().map(|(s, m)| (s.to_string(), *m)).collect()
    }

    #[test]
    fn extra_and_excluded_dates_without_a_rule() {
        let hour = "DTSTART:20260101T090000Z\nDURATION:PT1H";
        assert_eq!(
            found(&format!("{hour}\nRDATE:20260103T090000Z,20260104T090000Z\nRDATE;VALUE=PERIOD:20260105T090000Z/PT3H,20260106T090000Z/20260106T093000Z")),
            want(&[("01-01 09:00", 60), ("01-03 09:00", 60), ("01-04 09:00", 60), ("01-05 09:00", 180), ("01-06 09:00", 30)])
        );
        assert_eq!(found(&format!("{hour}\nEXDATE:20260101T090000Z")), vec![]);
        assert_eq!(found(&format!("{hour}\nRRULE:FREQ=DAILY;COUNT=2\nRDATE:20260102T090000Z,20260109T090000Z")).len(), 3);
    }

    #[test]
    fn a_moment_without_an_end_takes_no_time() {
        assert_eq!(found("DTSTART:20260101T000000Z"), want(&[("01-01 00:00", 0)]));
        let ics = "BEGIN:VEVENT\nUID:t\nDTSTART:20260101T090000Z\nEND:VEVENT\n";
        assert!(occurrences(ics, utc(2026, 1, 1, 9, 1), utc(2026, 1, 2, 0, 0)).is_empty());
    }

    #[test]
    fn every_minute_for_a_day_is_all_there() {
        let all = found("DTSTART:20260101T090000Z\nRRULE:FREQ=MINUTELY;COUNT=1002");
        assert_eq!((all.len(), all[1001].0.as_str()), (1002, "01-02 01:41"));
    }

    #[test]
    fn this_and_future_changes_the_rest() {
        let series = "DTSTART:20260101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=4\nEND:VEVENT\nBEGIN:VEVENT\nUID:t\nRECURRENCE-ID;RANGE=THISANDFUTURE:20260102T090000Z\nDTSTART:20260102T120000Z";
        assert_eq!(
            found(&format!("{series}\nDURATION:PT2H")),
            want(&[("01-01 09:00", 60), ("01-02 12:00", 120), ("01-03 12:00", 120), ("01-04 12:00", 120)])
        );
        assert_eq!(found(&format!("{series}\nSTATUS:CANCELLED")), want(&[("01-01 09:00", 60)]));
    }

    #[test]
    fn times_the_clock_skips_or_shows_twice() {
        let ny = "DURATION:PT5M\nDTSTART;TZID=America/New_York";
        assert_eq!(found(&format!("{ny}:20260308T023000")), want(&[("03-08 07:30", 5)]));
        assert_eq!(
            found(&format!("{ny}:20260307T023000\nRRULE:FREQ=DAILY;COUNT=3")),
            want(&[("03-07 07:30", 5), ("03-08 07:30", 5), ("03-09 06:30", 5)])
        );
        // A series that starts in the hour that comes twice used to vanish.
        assert_eq!(found(&format!("{ny}:20261101T013000\nRRULE:FREQ=DAILY;COUNT=2")), want(&[("11-01 05:30", 5), ("11-02 06:30", 5)]));
    }

    #[test]
    fn unknown_zone_stays_floating_and_iana_still_resolves() {
        let start = |line: &str| parse_when(&parse_prop(line).unwrap()).unwrap().ts;
        assert_eq!(
            start("DTSTART;TZID=Unknown Test Zone:20261210T090000"),
            start("DTSTART:20261210T090000"),
        );
        assert_eq!(
            start("DTSTART;TZID=/Asia/Kolkata:20261210T090000"),
            utc(2026, 12, 10, 3, 30),
        );
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("PT1H30M"), Some(5400));
        assert_eq!(parse_duration("P1D"), Some(86_400));
        assert_eq!(parse_duration("P2W"), Some(14 * 86_400));
        assert_eq!(parse_duration("-PT15M"), Some(-900));
        assert_eq!(parse_duration("nope"), None);
    }

    #[test]
    fn urls() {
        assert_eq!(normalize_url(" webcal://p01-caldav.icloud.com/x.ics ").unwrap(), "https://p01-caldav.icloud.com/x.ics");
        for scheme in ["webcals", "WEBCAL", "WebCalS"] {
            let link = format!(" {scheme}://example.org/Work.ics?view=MyTeam ");
            assert!(looks_like_calendar_link(&link));
            assert_eq!(normalize_url(&link).unwrap(), "https://example.org/Work.ics?view=MyTeam");
        }
        assert_eq!(normalize_url("http://example.org/Work.ics").unwrap(), "http://example.org/Work.ics");
        assert!(normalize_url("webcalendar://example.org/Work.ics").is_err());
        assert!(normalize_url("file:///etc/passwd").is_err());
        assert!(normalize_url("hello").is_err());
        assert!(looks_like_ics("\u{feff}BEGIN:VCALENDAR\r\n"));
        assert!(!looks_like_ics("<html>"));
    }

    #[test]
    fn garbage_never_panics() {
        for s in ["", "BEGIN:VEVENT", "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:zzz\nRRULE:FREQ=NOPE\nEND:VEVENT", "END:VEVENT\nEND:VEVENT"] {
            let _ = occurrences(s, 0, i32::MAX as i64);
        }
    }
}
