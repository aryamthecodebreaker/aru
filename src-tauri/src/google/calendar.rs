//! Google Calendar (read-only): calendars and events for every account.

use serde::{Deserialize, Serialize};

use super::get_json;
use crate::AppState;

const BASE: &str = "https://www.googleapis.com/calendar/v3";

#[derive(Deserialize)]
struct CalList {
    items: Option<Vec<CalItem>>,
}

#[derive(Deserialize)]
struct CalItem {
    id: String,
    summary: Option<String>,
    #[serde(rename = "backgroundColor")]
    background_color: Option<String>,
    primary: Option<bool>,
    selected: Option<bool>,
}

#[derive(Deserialize)]
struct EventList {
    items: Option<Vec<RawEvent>>,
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

async fn calendars(state: &AppState, email: &str) -> Result<Vec<CalItem>, String> {
    let l: CalList = get_json(state, email, &format!("{BASE}/users/me/calendarList?minAccessRole=reader")).await?;
    Ok(l.items
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c.primary.unwrap_or(false) || c.selected.unwrap_or(false))
        .collect())
}

/// Events in [from, to) for one account across its visible calendars.
pub async fn events(state: &AppState, email: &str, account_color: &str, from: i64, to: i64) -> Result<Vec<Event>, String> {
    let mut out = vec![];
    for cal in calendars(state, email).await? {
        let url = format!(
            "{BASE}/calendars/{}/events?singleEvents=true&orderBy=startTime&maxResults=250&timeMin={}&timeMax={}",
            enc(&cal.id),
            enc(&rfc3339(from)),
            enc(&rfc3339(to))
        );
        let list: EventList = match get_json(state, email, &url).await {
            Ok(l) => l,
            Err(e) if cal.primary.unwrap_or(false) => return Err(e),
            Err(_) => continue, // a broken shared calendar shouldn't hide the rest
        };
        for e in list.items.unwrap_or_default() {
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
            });
        }
    }
    out.sort_by_key(|e| e.start);
    Ok(out)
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
}
