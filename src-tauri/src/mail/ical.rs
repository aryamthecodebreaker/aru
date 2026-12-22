//! Calendar from a private iCal link (Google Calendar's "Secret address in
//! iCal format", iCloud's public link, Fastmail, Zoho...). No sign-in and no
//! API keys: the link itself is the secret, so it is kept in Credential
//! Manager. Recurring events are expanded with the `rrule` crate.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};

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

fn local_ts(n: NaiveDateTime) -> Option<i64> {
    Local.from_local_datetime(&n).earliest().map(|d| d.timestamp())
}

fn parse_when(p: &Prop) -> Option<When> {
    let v = p.value.trim();
    if p.param("VALUE").is_some_and(|x| x.eq_ignore_ascii_case("DATE")) || v.len() == 8 {
        // get(): a stray non-ASCII byte must not panic the slice.
        let d = NaiveDate::parse_from_str(v.get(..8).unwrap_or(v), "%Y%m%d").ok()?;
        return Some(When { ts: local_ts(d.and_hms_opt(0, 0, 0)?)?, all_day: true });
    }
    if let Some(u) = v.strip_suffix('Z') {
        let n = NaiveDateTime::parse_from_str(u, "%Y%m%dT%H%M%S").ok()?;
        return Some(When { ts: Utc.from_utc_datetime(&n).timestamp(), all_day: false });
    }
    let n = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    let ts = match zone(p.param("TZID")) {
        Some(tz) => tz.from_local_datetime(&n).earliest()?.timestamp(),
        None => local_ts(n)?,
    };
    Some(When { ts, all_day: false })
}

/// ISO 8601 duration as used by iCal: P1D, PT1H30M, P2W, -PT15M.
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
                total += n * match (c, in_time) {
                    ('W', _) => 7 * 86_400,
                    ('D', _) => 86_400,
                    ('H', true) => 3_600,
                    ('M', true) => 60,
                    ('S', true) => 1,
                    _ => return None,
                };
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

/// The DTSTART line rewritten so `rrule` understands it: IANA zones and UTC
/// stay as they are; dates and unknown zones become floating local times.
fn rrule_dtstart(p: &Prop, w: When) -> String {
    let v = p.value.trim();
    if !w.all_day {
        if v.ends_with('Z') {
            return format!("DTSTART:{v}");
        }
        if let Some(tz) = zone(p.param("TZID")) {
            return format!("DTSTART;TZID={}:{v}", tz.name());
        }
    }
    let local = DateTime::from_timestamp(w.ts, 0).unwrap_or_default().with_timezone(&Local);
    format!("DTSTART:{}", local.format("%Y%m%dT%H%M%S"))
}

/// RRULE with an UNTIL that matches the DTSTART form `rrule` expects:
/// UTC (Z) when DTSTART has a zone, floating otherwise.
fn rrule_line(rule: &str, dtstart_line: &str) -> String {
    let zoned = dtstart_line.contains("TZID=") || dtstart_line.ends_with('Z');
    let parts: Vec<String> = rule
        .split(';')
        .map(|kv| {
            let Some(until) = kv.strip_prefix("UNTIL=") else { return kv.to_string() };
            let ts = if until.len() == 8 {
                // A date: the whole day counts.
                NaiveDate::parse_from_str(until, "%Y%m%d").ok().and_then(|d| local_ts(d.and_hms_opt(23, 59, 59)?))
            } else if let Some(u) = until.strip_suffix('Z') {
                NaiveDateTime::parse_from_str(u, "%Y%m%dT%H%M%S").ok().map(|n| Utc.from_utc_datetime(&n).timestamp())
            } else {
                NaiveDateTime::parse_from_str(until, "%Y%m%dT%H%M%S").ok().and_then(local_ts)
            };
            let Some(ts) = ts else { return kv.to_string() };
            let dt = DateTime::from_timestamp(ts, 0).unwrap_or_default();
            if zoned {
                format!("UNTIL={}", dt.format("%Y%m%dT%H%M%SZ"))
            } else {
                format!("UNTIL={}", dt.with_timezone(&Local).format("%Y%m%dT%H%M%S"))
            }
        })
        .collect();
    format!("RRULE:{}", parts.join(";"))
}

fn expand(dtstart_line: &str, rules: &[String], from: i64, to: i64, dur: i64) -> Vec<i64> {
    let mut spec = dtstart_line.to_string();
    for r in rules {
        spec.push('\n');
        spec.push_str(&rrule_line(r, dtstart_line));
    }
    let Ok(set) = rrule::RRuleSet::from_str(&spec) else { return vec![] };
    let tz = rrule::Tz::UTC;
    let (Some(a), Some(b)) = (
        tz.timestamp_opt(from - dur.max(0) - 1, 0).single(),
        tz.timestamp_opt(to, 0).single(),
    ) else {
        return vec![];
    };
    set.after(a).before(b).all(1000).dates.into_iter().map(|d| d.timestamp()).collect()
}

/// Every occurrence that overlaps [from, to).
pub fn occurrences(ics: &str, from: i64, to: i64) -> Vec<Occurrence> {
    let evs = events(ics);
    // Instances that were moved or edited one-off are listed separately
    // with a RECURRENCE-ID; skip them in the series.
    let mut overridden: HashMap<String, HashSet<i64>> = HashMap::new();
    for e in &evs {
        if let Some(w) = e.get("RECURRENCE-ID").and_then(parse_when) {
            overridden.entry(e.text("UID")).or_default().insert(w.ts);
        }
    }
    let mut out = vec![];
    for e in &evs {
        if e.get("STATUS").is_some_and(|s| s.value.trim().eq_ignore_ascii_case("CANCELLED")) {
            continue;
        }
        let Some(sp) = e.get("DTSTART") else { continue };
        let Some(start) = parse_when(sp) else { continue };
        let dur = match (e.get("DTEND").and_then(parse_when), e.get("DURATION").and_then(|d| parse_duration(&d.value))) {
            (Some(end), _) if end.ts > start.ts => end.ts - start.ts,
            (_, Some(d)) if d > 0 => d,
            _ if start.all_day => 86_400,
            _ => 3_600,
        };
        let uid = e.text("UID");
        let rules: Vec<String> = e.all("RRULE").map(|p| p.value.trim().to_string()).collect();
        let starts: Vec<i64> = if rules.is_empty() || e.get("RECURRENCE-ID").is_some() {
            vec![start.ts]
        } else {
            let exdates: HashSet<i64> = e
                .all("EXDATE")
                .flat_map(|p| {
                    p.value
                        .split(',')
                        .filter_map(|v| parse_when(&Prop { value: v.to_string(), ..p.clone() }))
                        .map(|w| w.ts)
                        .collect::<Vec<_>>()
                })
                .collect();
            let skip = overridden.get(&uid);
            expand(&rrule_dtstart(sp, start), &rules, from, to, dur)
                .into_iter()
                .filter(|t| !exdates.contains(t) && !skip.is_some_and(|s| s.contains(t)))
                .collect()
        };
        for s in starts {
            if s < to && s + dur > from {
                out.push(Occurrence {
                    uid: uid.clone(),
                    title: Some(e.text("SUMMARY")).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "(no title)".into()),
                    location: e.text("LOCATION"),
                    description: e.text("DESCRIPTION"),
                    link: e.text("URL"),
                    start: s,
                    end: s + dur,
                    all_day: start.all_day,
                });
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
    fn repeating_days_and_local_times_stay_put() {
        // No zone means "this time wherever you are". A mix-up with UTC only
        // shows on a machine in another zone: TZ=America/New_York cargo test ical.
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:d@x\nDTSTART;VALUE=DATE:20261205\nDTEND;VALUE=DATE:20261206\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;VALUE=DATE:20261206\nEND:VEVENT\nBEGIN:VEVENT\nUID:f@x\nDTSTART:20261205T213000\nDURATION:PT30M\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:f@x\nRECURRENCE-ID:20261206T213000\nDTSTART:20261206T220000\nDURATION:PT30M\nEND:VEVENT\nEND:VCALENDAR\n";
        let at = |d: u32, h: u32, m: u32| Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp();
        let got: Vec<(String, i64)> = occurrences(ics, at(1, 0, 0), at(20, 0, 0)).into_iter().map(|o| (o.uid, o.start)).collect();
        let want = [("d@x", at(5, 0, 0)), ("f@x", at(5, 21, 30)), ("f@x", at(6, 22, 0)), ("d@x", at(7, 0, 0)), ("f@x", at(7, 21, 30))];
        assert_eq!(got, want.map(|(u, t)| (u.to_string(), t)));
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
