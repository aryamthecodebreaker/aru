//! Google Calendar: calendars and events for every account, and new events
//! saved to an account's main calendar.

use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Datelike, Local};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use super::{get_json, post_json, rate_limited};
use crate::mycal::wall;
use crate::AppState;

const BASE: &str = "https://www.googleapis.com/calendar/v3";

#[derive(Deserialize)]
struct CalList {
    items: Option<Vec<CalItem>>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct CalItem {
    id: String,
    summary: Option<String>,
    #[serde(rename = "backgroundColor")]
    background_color: Option<String>,
    primary: Option<bool>,
    selected: Option<bool>,
    #[serde(rename = "accessRole")]
    access_role: Option<String>,
    /// Whose calendar it is. Google leaves it out for an account's main one.
    #[serde(rename = "dataOwner")]
    data_owner: Option<String>,
}

impl CalItem {
    /// Does it belong to someone other than `email`? A family group's calendar
    /// counts whoever made it, because everyone in the group adds to it. The
    /// "owner" role alone proves little: it can be given to anybody. Calendars
    /// that are nobody's own (holidays, birthdays, an imported link) don't count.
    fn someone_elses(&self, email: &str) -> bool {
        if self.primary.unwrap_or(false) || self.id.ends_with("@group.v.calendar.google.com") || self.id.ends_with("@import.calendar.google.com") {
            return false;
        }
        if self.id.starts_with("family") && self.id.ends_with("@group.calendar.google.com") {
            return true;
        }
        match &self.data_owner {
            Some(owner) => !owner.eq_ignore_ascii_case(email),
            None => self.access_role.as_deref().is_some_and(|r| r != "owner"),
        }
    }
}

/// What an account's calendars bring besides its own events.
#[derive(Clone, Copy, Default)]
pub struct Extras {
    pub holidays: bool,
    /// Calendars other people share with the account.
    pub shared: bool,
}

#[derive(Deserialize)]
struct EventList {
    items: Option<Vec<RawEvent>>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct When {
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
    date: Option<String>,
}

#[derive(Deserialize)]
struct RawEvent {
    id: String,
    status: Option<String>,
    summary: Option<String>,
    location: Option<String>,
    description: Option<String>,
    #[serde(rename = "htmlLink")]
    html_link: Option<String>,
    #[serde(rename = "hangoutLink")]
    hangout_link: Option<String>,
    start: Option<When>,
    end: Option<When>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Event {
    pub account: String,
    pub calendar: String,
    pub color: String,
    pub id: String,
    pub title: String,
    pub location: String,
    pub description: String,
    /// Unix seconds. All-day events start at local midnight.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub link: String,
    pub meet: String,
    /// From one of Google's public holiday calendars.
    #[serde(skip)]
    pub holiday: bool,
    /// From a calendar that belongs to someone else.
    pub shared: bool,
}

/// Google adds a public holiday calendar to every account by itself
/// ("en.indian#holiday@group.v.calendar.google.com"). A calendar someone made
/// and happens to call "Holidays" has an ordinary id and isn't one.
fn is_holiday_calendar(id: &str) -> bool {
    id.ends_with("#holiday@group.v.calendar.google.com")
}

/// Every account brings its own copy of the same holidays: keep the first.
pub fn one_of_each_holiday(events: &mut Vec<Event>) {
    let mut seen = std::collections::HashSet::new();
    events.retain(|e| !e.holiday || seen.insert((e.start, e.title.clone())));
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

fn to_epoch(w: &When) -> Option<(i64, bool)> {
    if let Some(dt) = &w.date_time {
        return chrono::DateTime::parse_from_rfc3339(dt).ok().map(|d| (d.timestamp(), false));
    }
    let d = chrono::NaiveDate::parse_from_str(w.date.as_deref()?, "%Y-%m-%d").ok()?;
    let local = d.and_hms_opt(0, 0, 0)?.and_local_timezone(chrono::Local).earliest()?;
    Some((local.timestamp(), true))
}

fn rfc3339(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Google sends long lists in pages. Far more than anyone's calendar needs,
/// but a reply that always names a next page must end somewhere.
const MAX_PAGES: usize = 20;

fn page_url(url: &str, token: Option<&str>) -> String {
    token.map_or_else(|| url.to_string(), |t| format!("{url}&pageToken={}", enc(t)))
}

/// Calendars that may be waiting for an answer at the same moment, over all
/// the accounts of one refresh.
pub const AT_ONCE: usize = 8;

async fn calendars(state: &AppState, email: &str) -> Result<Vec<CalItem>, String> {
    let url = format!("{BASE}/users/me/calendarList?minAccessRole=reader");
    let (mut out, mut token) = (vec![], None::<String>);
    for _ in 0..MAX_PAGES {
        let l: CalList = get_json(state, email, &page_url(&url, token.as_deref())).await?;
        out.extend(l.items.unwrap_or_default().into_iter().filter(|c| c.primary.unwrap_or(false) || c.selected.unwrap_or(false)));
        token = l.next;
        if token.is_none() {
            break;
        }
    }
    Ok(out)
}

/// Every event a calendar's list URL returns, across its pages.
async fn all_events(state: &AppState, email: &str, url: &str) -> Result<Vec<RawEvent>, String> {
    let (mut out, mut token) = (vec![], None::<String>);
    for _ in 0..MAX_PAGES {
        let l: EventList = get_json(state, email, &page_url(url, token.as_deref())).await?;
        out.extend(l.items.unwrap_or_default());
        token = l.next;
        if token.is_none() {
            break;
        }
    }
    Ok(out)
}

/// Events in [from, to) for one account across its visible calendars, with
/// public holidays and other people's calendars only when asked for; and the
/// names of other people's calendars, shown or not. The calendars are asked together, as
/// far as `turns` (shared by the accounts of one refresh) allows.
pub async fn events(state: &AppState, email: &str, account_color: &str, show: Extras, from: i64, to: i64, turns: &Semaphore) -> Result<(Vec<Event>, Vec<String>), String> {
    let mut cals = {
        let _turn = turns.acquire().await;
        calendars(state, email).await?
    };
    let others = cals.iter().filter(|c| c.someone_elses(email)).map(|c| c.summary.clone().unwrap_or_default()).collect();
    cals.retain(|c| (show.holidays || !is_holiday_calendar(&c.id)) && (show.shared || !c.someone_elses(email)));
    let ask = |cal: &CalItem| {
        let url = format!(
            "{BASE}/calendars/{}/events?singleEvents=true&orderBy=startTime&maxResults=250&timeMin={}&timeMax={}",
            enc(&cal.id),
            enc(&rfc3339(from)),
            enc(&rfc3339(to))
        );
        async move { all_events(state, email, &url).await }
    };
    // Once Google says this is too much at once, no more are asked together:
    // None is asked again below, one after another.
    let too_much = AtomicBool::new(false);
    let answers = futures_util::future::try_join_all(cals.iter().map(|cal| {
        let (answer, too_much) = (ask(cal), &too_much);
        async move {
            let _turn = turns.acquire().await;
            if too_much.load(Ordering::Relaxed) {
                return Ok(None);
            }
            match answer.await {
                Err(e) if rate_limited(&e) => {
                    too_much.store(true, Ordering::Relaxed);
                    Ok(None)
                }
                Err(e) if cal.primary.unwrap_or(false) => Err(e),
                r => Ok(Some(r)),
            }
        }
    }))
    .await?;
    let mut out = vec![];
    for (cal, answer) in cals.iter().zip(answers) {
        let holiday = is_holiday_calendar(&cal.id);
        let shared = cal.someone_elses(email);
        let answer = match answer {
            Some(r) => r,
            None => {
                let _turn = turns.acquire().await;
                ask(cal).await
            }
        };
        let list = match answer {
            Ok(l) => l,
            Err(e) if cal.primary.unwrap_or(false) => return Err(e),
            Err(_) => continue, // a broken shared calendar shouldn't hide the rest
        };
        for e in list {
            if e.status.as_deref() == Some("cancelled") {
                continue;
            }
            let Some((start, all_day)) = e.start.as_ref().and_then(to_epoch) else { continue };
            let end = e.end.as_ref().and_then(to_epoch).map(|x| x.0).unwrap_or(start + 3600);
            out.push(Event {
                account: email.to_string(),
                calendar: cal.summary.clone().unwrap_or_default(),
                color: if cal.primary.unwrap_or(false) {
                    account_color.to_string()
                } else {
                    cal.background_color.clone().unwrap_or_else(|| account_color.to_string())
                },
                id: e.id,
                title: e.summary.unwrap_or_else(|| "(no title)".into()),
                location: e.location.unwrap_or_default(),
                description: e.description.unwrap_or_default(),
                start,
                end,
                all_day,
                link: e.html_link.unwrap_or_default(),
                meet: e.hangout_link.unwrap_or_default(),
                holiday,
                shared,
            });
        }
    }
    out.sort_by_key(|e| e.start);
    Ok((out, others))
}

/// A new event from Aru's editor, saved to the account's main calendar.
#[derive(Deserialize)]
pub struct NewEvent {
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    #[serde(default)]
    pub link: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub notes: String,
    /// "", "daily", "weekdays", "weekly", "monthly" or "yearly", as for My events.
    #[serde(default)]
    pub repeat: String,
}

#[derive(Deserialize)]
struct CalendarInfo {
    #[serde(rename = "timeZone")]
    time_zone: Option<String>,
}

/// The rule for one of the editor's repeats, for a first time on `first`.
pub fn rrule(repeat: &str, first: chrono::NaiveDate) -> Option<&'static str> {
    Some(match repeat {
        "daily" => "RRULE:FREQ=DAILY",
        "weekdays" => "RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
        "weekly" => "RRULE:FREQ=WEEKLY",
        "monthly" => "RRULE:FREQ=MONTHLY",
        // Plain yearly would skip three years in four; as in My events, a
        // birthday on 29 Feb is on the last day of February.
        "yearly" if (first.month(), first.day()) == (2, 29) => "RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=-1",
        "yearly" => "RRULE:FREQ=YEARLY",
        _ => return None,
    })
}

fn local_date(ts: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(ts, 0).earliest().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// An event's description: its notes, then its link.
pub fn notes_and_link(notes: &str, link: &str) -> String {
    [notes.trim(), link.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// The Google Calendar API body for a new event. `tz` is the calendar's
/// time zone, which Google needs for repeating timed events.
pub fn event_body(ev: &NewEvent, tz: Option<&str>) -> serde_json::Value {
    let when = |ts: i64| {
        if ev.all_day {
            serde_json::json!({ "date": local_date(ts) })
        } else {
            match tz {
                Some(z) => serde_json::json!({ "dateTime": rfc3339(ts), "timeZone": z }),
                None => serde_json::json!({ "dateTime": rfc3339(ts) }),
            }
        }
    };
    let description = notes_and_link(&ev.notes, &ev.link);
    let mut body = serde_json::json!({
        "summary": ev.title.trim(),
        "start": when(ev.start),
        "end": when(ev.end),
    });
    if !ev.location.trim().is_empty() {
        body["location"] = ev.location.trim().into();
    }
    if !description.is_empty() {
        body["description"] = description.into();
    }
    if let Some(r) = rrule(&ev.repeat, wall(&Local, ev.start).date()) {
        body["recurrence"] = serde_json::json!([r]);
    }
    body
}

/// Save a new event to `email`'s main Google calendar.
pub async fn create(state: &AppState, email: &str, ev: &NewEvent) -> Result<(), String> {
    if ev.title.trim().is_empty() {
        return Err("Give the event a title.".into());
    }
    if ev.end <= ev.start {
        return Err("The event has to end after it starts.".into());
    }
    let tz = if !ev.repeat.is_empty() && !ev.all_day {
        get_json::<CalendarInfo>(state, email, &format!("{BASE}/calendars/primary")).await.ok().and_then(|c| c.time_zone)
    } else {
        None
    };
    post_json(state, email, &format!("{BASE}/calendars/primary/events"), &event_body(ev, tz.as_deref())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timed_and_all_day() {
        let t = When { date_time: Some("2026-12-03T10:00:00+05:30".into()), date: None };
        assert_eq!(to_epoch(&t), Some((1_796_272_200, false)));
        let d = When { date_time: None, date: Some("2026-12-03".into()) };
        assert!(to_epoch(&d).unwrap().1);
        assert_eq!(to_epoch(&When { date_time: None, date: None }), None);
    }

    #[test]
    fn only_googles_own_holiday_calendars_count() {
        assert!(is_holiday_calendar("en.indian#holiday@group.v.calendar.google.com"));
        assert!(is_holiday_calendar("en.indian.official#holiday@group.v.calendar.google.com"));
        for id in ["me@gmail.com", "abc123@group.calendar.google.com", "addressbook#contacts@group.v.calendar.google.com", "holiday@example.com"] {
            assert!(!is_holiday_calendar(id), "{id}");
        }
    }

    #[test]
    fn knows_whose_calendar_it_is() {
        let of = |json: &str| serde_json::from_str::<CalItem>(json).unwrap().someone_elses("Sam@example.com");
        // Shared by someone, even with every right, and a family group's.
        assert!(of(r#"{"id":"kim@example.com","accessRole":"reader"}"#));
        assert!(of(r#"{"id":"a@group.calendar.google.com","accessRole":"owner","dataOwner":"kim@example.com"}"#));
        assert!(of(r#"{"id":"family0123@group.calendar.google.com","accessRole":"owner","dataOwner":"sam@example.com"}"#));
        // Sam's own, and those that are nobody's.
        assert!(!of(r#"{"id":"sam@example.com","primary":true,"accessRole":"owner"}"#));
        assert!(!of(r#"{"id":"a@group.calendar.google.com","accessRole":"owner","dataOwner":"sam@example.com"}"#));
        assert!(!of(r#"{"id":"a@group.calendar.google.com","accessRole":"owner"}"#));
        for id in ["addressbook#contacts@group.v.calendar.google.com", "en.uk#holiday@group.v.calendar.google.com", "x@import.calendar.google.com"] {
            assert!(!of(&format!(r#"{{"id":"{id}","accessRole":"reader"}}"#)), "{id}");
        }
    }

    #[test]
    fn the_same_holiday_from_two_accounts_shows_once() {
        let ev = |account: &str, title: &str, start: i64, holiday: bool| Event {
            account: account.into(),
            calendar: String::new(),
            color: String::new(),
            id: "x".into(),
            title: title.into(),
            location: String::new(),
            description: String::new(),
            start,
            end: start + 86_400,
            all_day: true,
            link: String::new(),
            meet: String::new(),
            holiday,
            shared: false,
        };
        let mut v = vec![
            ev("a", "Christmas", 0, true),
            ev("b", "Christmas", 0, true),
            ev("b", "Boxing Day", 86_400, true),
            // Real events are never merged, even when they look alike.
            ev("a", "Trip", 0, false),
            ev("b", "Trip", 0, false),
        ];
        one_of_each_holiday(&mut v);
        let left: Vec<_> = v.iter().map(|e| (e.account.as_str(), e.title.as_str())).collect();
        assert_eq!(left, [("a", "Christmas"), ("b", "Boxing Day"), ("a", "Trip"), ("b", "Trip")]);
    }

    #[test]
    fn new_event_body() {
        let ev = NewEvent {
            title: " Standup ".into(),
            start: 1_796_272_200,
            end: 1_796_274_000,
            all_day: false,
            link: "https://meet.google.com/abc-defg-hij".into(),
            location: "".into(),
            notes: "Bring notes".into(),
            repeat: "weekdays".into(),
        };
        let b = event_body(&ev, Some("Asia/Kolkata"));
        assert_eq!(b["summary"], "Standup");
        assert_eq!(b["start"]["dateTime"], "2026-12-03T04:30:00Z");
        assert_eq!(b["start"]["timeZone"], "Asia/Kolkata");
        assert_eq!(b["recurrence"][0], "RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR");
        assert_eq!(b["description"], "Bring notes\n\nhttps://meet.google.com/abc-defg-hij");
        assert!(b.get("location").is_none());
        let on = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(rrule("yearly", on(2026, 12, 27)), Some("RRULE:FREQ=YEARLY"));
        assert_eq!(rrule("yearly", on(2028, 2, 28)), Some("RRULE:FREQ=YEARLY"));
        assert_eq!(rrule("yearly", on(2028, 2, 29)), Some("RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=-1"));
        let day = NewEvent { all_day: true, repeat: "".into(), ..ev };
        let b = event_body(&day, None);
        assert!(b["start"]["date"].is_string());
        assert!(b.get("recurrence").is_none());
    }
}
