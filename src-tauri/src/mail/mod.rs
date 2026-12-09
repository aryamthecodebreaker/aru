//! Accounts that need no Google Cloud project: mail over IMAP with an app
//! password, and a calendar from a private iCal link. Passwords and links
//! live in Windows Credential Manager, never in the database.

pub mod ical;
pub mod imap;

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::OnceLock;

use crate::google::calendar::Event;
use crate::{secrets, AppState};

const ACCOUNT_COLORS: &[&str] = &["#7c9cff", "#ff8a65", "#4dd0a1", "#f5c451", "#c58cff", "#5ec8f2"];

fn imap_key(email: &str) -> String {
    format!("imap.{email}")
}

fn ical_key(email: &str) -> String {
    format!("ical.{email}")
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// "imap" for app-password accounts, "google" for Google sign-in.
pub fn kind_of(state: &AppState, email: &str) -> String {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| db.query_row("SELECT kind FROM accounts WHERE email = ?1", [email], |r| r.get::<_, String>(0)).ok())
        .unwrap_or_else(|| "google".into())
}

/// The IMAP settings for an app-password account, or None for Google ones.
pub fn imap_config_for(state: &AppState, email: &str) -> Option<imap::Config> {
    if kind_of(state, email) != "imap" {
        return None;
    }
    serde_json::from_str(&secrets::read(&imap_key(email))?).ok()
}

pub fn ical_url(email: &str) -> Option<String> {
    secrets::read(&ical_key(email)).filter(|s| !s.is_empty())
}

fn valid_email(e: &str) -> bool {
    let Some((user, domain)) = e.split_once('@') else { return false };
    !user.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !e.chars().any(|c| c.is_whitespace() || c == ',')
}

/// What the setup screen shows once an email is typed: the server Aru will
/// use and where to make an app password.
#[derive(serde::Serialize)]
pub struct Guess {
    pub host: String,
    pub port: u16,
    pub app_password_url: Option<String>,
    pub gmail: bool,
}

pub fn guess(email: &str) -> Guess {
    let (host, port) = imap::server_for(email.trim());
    Guess {
        gmail: host == "imap.gmail.com",
        app_password_url: imap::app_password_url(email.trim()).map(str::to_string),
        host,
        port,
    }
}

/// Download and check a calendar link. Returns the normalized link.
pub async fn check_ical(state: &AppState, url: &str) -> Result<String, String> {
    let url = ical::normalize_url(url)?;
    let body = fetch_ical(state, &url, true).await?;
    if !ical::looks_like_ics(&body) {
        return Err("That link didn't return a calendar. Copy the \"Secret address in iCal format\" from your calendar's settings.".into());
    }
    Ok(url)
}

/// Check the password (and calendar link), then save the account.
pub async fn add_account(
    state: &AppState,
    email: &str,
    password: &str,
    host: Option<String>,
    port: Option<u16>,
    calendar: Option<String>,
) -> Result<String, String> {
    let email = email.trim().to_lowercase();
    if !valid_email(&email) {
        return Err("That email address doesn't look right.".into());
    }
    let (g_host, g_port) = imap::server_for(&email);
    let host = host.map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).unwrap_or(g_host);
    let port = port.filter(|p| *p > 0).unwrap_or(g_port);
    let password = imap::clean_password(&host, password);
    if password.is_empty() {
        return Err("Paste the app password first.".into());
    }
    let cfg = imap::Config { host, port, user: email.clone(), password };
    imap::verify(&cfg).await?;
    let ical = match calendar.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => Some(check_ical(state, c).await?),
        None => None,
    };

    secrets::write(&imap_key(&email), &serde_json::to_string(&cfg).map_err(|e| e.to_string())?)?;
    if let Some(u) = &ical {
        secrets::write(&ical_key(&email), u)?;
    }
    let db = state.db.lock().map_err(|_| "database busy")?;
    let n: i64 = db.query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0)).unwrap_or(0);
    let color = ACCOUNT_COLORS[(n as usize) % ACCOUNT_COLORS.len()];
    db.execute(
        "INSERT INTO accounts(email, added_at, color, needs_auth, kind) VALUES (?1, ?2, ?3, 0, 'imap')
         ON CONFLICT(email) DO UPDATE SET needs_auth = 0, kind = 'imap'",
        rusqlite::params![email, now(), color],
    )
    .map_err(|e| e.to_string())?;
    if crate::db::get_setting(&db, "calendar.default").is_none_or(|s| s.is_empty()) {
        let _ = crate::db::set_setting(&db, "calendar.default", &email);
    }
    Ok(email)
}

/// Set or clear (empty string) an account's calendar link.
pub async fn set_calendar(state: &AppState, email: &str, url: &str) -> Result<(), String> {
    if url.trim().is_empty() {
        return secrets::delete(&ical_key(email));
    }
    let u = check_ical(state, url).await?;
    secrets::write(&ical_key(email), &u)
}

/// Forget the password and calendar link. The account row is removed by
/// the caller.
pub fn forget(email: &str) {
    let _ = secrets::delete(&imap_key(email));
    let _ = secrets::delete(&ical_key(email));
}

// --------------------------------------------------------------- calendar

/// Downloaded calendars, kept for five minutes so the notch and the main
/// window don't download the same file over and over.
fn cache() -> &'static Mutex<HashMap<String, (i64, String)>> {
    static C: OnceLock<Mutex<HashMap<String, (i64, String)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

async fn fetch_ical(state: &AppState, url: &str, fresh: bool) -> Result<String, String> {
    if !fresh {
        if let Some((at, body)) = cache().lock().ok().and_then(|c| c.get(url).cloned()) {
            if now() - at < 300 {
                return Ok(body);
            }
        }
    }
    let resp = state
        .http
        .get(url)
        .header("Accept", "text/calendar, */*")
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Could not download the calendar: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 404 || status.as_u16() == 403 || status.as_u16() == 401 {
        return Err("The calendar link stopped working. It may have been reset; paste the new one in Settings.".into());
    }
    if !status.is_success() {
        return Err(format!("The calendar server answered {status}."));
    }
    // Calendars with years of history can be large, but not this large.
    if resp.content_length().is_some_and(|n| n > 30_000_000) {
        return Err("That calendar is too big to download.".into());
    }
    let body = resp.text().await.map_err(|e| format!("Could not download the calendar: {e}"))?;
    if let Ok(mut c) = cache().lock() {
        c.insert(url.to_string(), (now(), body.clone()));
    }
    Ok(body)
}

/// Events in [from, to) from an account's calendar link (none if no link).
pub async fn events(state: &AppState, email: &str, color: &str, from: i64, to: i64) -> Result<Vec<Event>, String> {
    let Some(url) = ical_url(email) else { return Ok(vec![]) };
    let body = fetch_ical(state, &url, false).await?;
    if !ical::looks_like_ics(&body) {
        return Err("The calendar link no longer returns a calendar.".into());
    }
    Ok(ical::occurrences(&body, from, to)
        .into_iter()
        .map(|o| Event {
            account: email.to_string(),
            calendar: String::new(),
            color: color.to_string(),
            id: format!("{}@{}", o.uid, o.start),
            meet: meet_link(&o.location, &o.description),
            title: o.title,
            location: o.location,
            description: o.description,
            start: o.start,
            end: o.end,
            all_day: o.all_day,
            link: o.link,
        })
        .collect())
}

/// A video-call link from the event text (iCal has no dedicated field).
fn meet_link(location: &str, description: &str) -> String {
    for text in [location, description] {
        for w in text.split(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"') {
            let w = w.trim_end_matches([')', '.', ',']);
            if w.starts_with("https://meet.google.com/") || w.starts_with("https://zoom.us/") || w.contains(".zoom.us/j/") || w.starts_with("https://teams.microsoft.com/") {
                return w.to_string();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails() {
        assert!(valid_email("a@b.co"));
        assert!(!valid_email("a@b"));
        assert!(!valid_email("a b@c.com"));
        assert!(!valid_email("@c.com"));
    }

    #[test]
    fn meet_links() {
        assert_eq!(meet_link("", "Join: https://meet.google.com/abc-defg-hij."), "https://meet.google.com/abc-defg-hij");
        assert_eq!(meet_link("https://us02web.zoom.us/j/123", ""), "https://us02web.zoom.us/j/123");
        assert_eq!(meet_link("Room 4", "no link"), "");
    }

    #[test]
    fn guesses() {
        let g = guess(" a@gmail.com ");
        assert!(g.gmail);
        assert_eq!(g.app_password_url.as_deref(), Some("https://myaccount.google.com/apppasswords"));
    }
}
