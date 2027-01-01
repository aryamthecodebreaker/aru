//! Accounts that need no Google Cloud project: mail over IMAP with an app
//! password, and a calendar from a private iCal link. Passwords and links
//! live in Windows Credential Manager, never in the database.

pub mod ical;
pub mod imap;
pub mod kept;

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
pub fn imap_config_for(state: &AppState, email: &str) -> Result<Option<imap::Config>, String> {
    if kind_of(state, email) != "imap" {
        return Ok(None);
    }
    let saved = secrets::try_read(&imap_key(email)).map_err(|_| secrets::unreadable())?;
    match saved.and_then(|s| serde_json::from_str(&s).ok()) {
        Some(cfg) => Ok(Some(cfg)),
        None => Err("This account's app password is no longer saved on this computer. Add the account again in Settings.".into()),
    }
}

pub fn ical_url(email: &str) -> Result<Option<String>, String> {
    secrets::try_read(&ical_key(email)).map_err(|_| "CALENDAR_LINK_UNAVAILABLE".to_string())
}

fn is_loopback(h: &str) -> bool {
    matches!(h.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

fn valid_email(e: &str) -> bool {
    let Some((user, domain)) = e.split_once('@') else { return false };
    !user.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !e.chars().any(|c| c.is_whitespace() || c == ',')
}

/// What the setup screen shows once an email is typed: the server Aru will
/// use, who runs it, where to make an app password, and whether that
/// provider can work at all.
#[derive(serde::Serialize)]
pub struct Guess {
    pub host: String,
    pub port: u16,
    pub app_password_url: Option<String>,
    pub gmail: bool,
    pub provider: Option<String>,
    pub unsupported: Option<String>,
}

fn guess_for(email: &str, host: String, port: u16) -> Guess {
    Guess {
        gmail: host == "imap.gmail.com",
        app_password_url: imap::app_password_url(&host, email),
        provider: imap::provider_name(&host).map(str::to_string),
        unsupported: imap::is_microsoft_host(&host).then(|| imap::MICROSOFT_NO.to_string()),
        host,
        port,
    }
}

#[cfg(test)]
fn guess(email: &str) -> Guess {
    let (host, port) = imap::server_for(email);
    guess_for(email.trim(), host, port)
}

/// Like `guess`, but finds the real server for custom domains (a company
/// on Google Workspace or Zoho, a domain at a web host) from Thunderbird's
/// public provider list and the domain's mail (MX) records.
pub async fn guess_online(state: &AppState, email: &str) -> Guess {
    let (host, port) = discover(&state.http, email).await;
    guess_for(email.trim(), host, port)
}

fn discovered() -> &'static Mutex<HashMap<String, (String, u16)>> {
    static C: OnceLock<Mutex<HashMap<String, (String, u16)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The IMAP server for an address. Known providers answer at once; for
/// other domains Aru asks Thunderbird's provider database (ISPDB), then
/// looks at who receives the domain's mail. Falls back to imap.<domain>.
pub async fn discover(http: &reqwest::Client, email: &str) -> (String, u16) {
    let domain = imap::domain_of(email);
    if let Some(k) = imap::known_server(&domain) {
        return k;
    }
    if domain.is_empty() || !domain.contains('.') {
        return (format!("imap.{domain}"), 993);
    }
    if let Some(hit) = discovered().lock().ok().and_then(|c| c.get(&domain).cloned()) {
        return hit;
    }
    let look = async {
        if let Some(f) = ispdb(http, &domain).await {
            return Some(f);
        }
        let mx = mx_hosts(http, &domain).await;
        if let Some(f) = mx.iter().find_map(|m| server_for_mx(m)) {
            return Some(f);
        }
        // A web host's own domain is often in the database even when its
        // customers' domains aren't.
        let base = mx.first().map(|m| base_domain(m)).filter(|b| *b != domain)?;
        ispdb(http, &base).await
    };
    match tokio::time::timeout(std::time::Duration::from_secs(8), look).await {
        Ok(Some(found)) => {
            if let Ok(mut c) = discovered().lock() {
                c.insert(domain, found.clone());
            }
            found
        }
        _ => (format!("imap.{domain}"), 993),
    }
}

/// "mx1.mail.hostinger.com." -> "hostinger.com".
fn base_domain(host: &str) -> String {
    let labels: Vec<&str> = host.trim_end_matches('.').split('.').collect();
    let n = labels.len();
    let keep = if n >= 3 && ["co", "com", "net", "org", "ac"].contains(&labels[n - 2]) && labels[n - 1].len() == 2 { 3 } else { 2 };
    labels[n.saturating_sub(keep)..].join(".").to_ascii_lowercase()
}

/// IMAP server for a domain whose mail goes to a provider Aru knows.
fn server_for_mx(mx: &str) -> Option<(String, u16)> {
    let m = mx.trim_end_matches('.').to_ascii_lowercase();
    let end = |s: &str| m == s || m.ends_with(&format!(".{s}"));
    let host = if end("google.com") || end("googlemail.com") {
        "imap.gmail.com"
    } else if end("zoho.in") {
        "imap.zoho.in"
    } else if end("zoho.eu") {
        "imap.zoho.eu"
    } else if end("zoho.com.au") {
        "imap.zoho.com.au"
    } else if end("zoho.com") || end("zohomail.com") {
        "imap.zoho.com"
    } else if end("icloud.com") {
        "imap.mail.me.com"
    } else if end("messagingengine.com") {
        "imap.fastmail.com"
    } else if end("yahoodns.net") {
        "imap.mail.yahoo.com"
    } else if end("outlook.com") || end("office365.us") || end("outlook.cn") {
        "outlook.office365.com"
    } else if end("protonmail.ch") {
        return Some(("127.0.0.1".into(), 1143));
    } else if end("yandex.net") || end("yandex.ru") {
        "imap.yandex.com"
    } else if end("secureserver.net") {
        "imap.secureserver.net"
    } else if end("hostinger.com") || end("hostinger.in") {
        "imap.hostinger.com"
    } else if end("privateemail.com") {
        "mail.privateemail.com"
    } else if end("mailbox.org") {
        "imap.mailbox.org"
    } else {
        return None;
    };
    Some((host.into(), 993))
}

/// Mail servers for a domain, most preferred first, over DNS-over-HTTPS
/// (Rust has no system MX lookup without another dependency).
async fn mx_hosts(http: &reqwest::Client, domain: &str) -> Vec<String> {
    let url = format!("https://cloudflare-dns.com/dns-query?name={domain}&type=MX");
    let Ok(resp) = http.get(&url).header("Accept", "application/dns-json").timeout(std::time::Duration::from_secs(4)).send().await else { return vec![] };
    let Ok(v) = resp.json::<serde_json::Value>().await else { return vec![] };
    parse_mx(&v)
}

fn parse_mx(v: &serde_json::Value) -> Vec<String> {
    let mut mx: Vec<(u32, String)> = v["Answer"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| r["type"].as_u64() == Some(15))
                .filter_map(|r| {
                    let (pref, host) = r["data"].as_str()?.trim().split_once(' ')?;
                    Some((pref.parse().unwrap_or(100), host.trim().trim_end_matches('.').to_ascii_lowercase()))
                })
                .collect()
        })
        .unwrap_or_default();
    mx.sort();
    mx.into_iter().map(|(_, h)| h).filter(|h| !h.is_empty()).collect()
}

/// Thunderbird's public provider database: the IMAP server for a domain.
async fn ispdb(http: &reqwest::Client, domain: &str) -> Option<(String, u16)> {
    let url = format!("https://autoconfig.thunderbird.net/v1.1/{domain}");
    let resp = http.get(&url).timeout(std::time::Duration::from_secs(4)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    parse_ispdb(&resp.text().await.ok()?, domain)
}

/// The first IMAP server in an ISPDB file, preferring direct TLS (port
/// 993), which is all Aru speaks to remote servers.
fn parse_ispdb(xml: &str, domain: &str) -> Option<(String, u16)> {
    let tag = |block: &str, name: &str| -> Option<String> {
        let open = format!("<{name}>");
        let start = block.find(&open)? + open.len();
        let end = block[start..].find(&format!("</{name}>"))?;
        Some(block[start..start + end].trim().to_string())
    };
    let mut fallback = None;
    for block in xml.split("<incomingServer").skip(1) {
        let head = &block[..block.find('>')?];
        if !head.contains("\"imap\"") {
            continue;
        }
        let body = &block[..block.find("</incomingServer>").unwrap_or(block.len())];
        let host = tag(body, "hostname")?.replace("%EMAILDOMAIN%", domain);
        if host.contains('%') || host.is_empty() {
            continue;
        }
        let port: u16 = tag(body, "port").and_then(|p| p.parse().ok()).unwrap_or(993);
        if tag(body, "socketType").as_deref() == Some("SSL") {
            return Some((host, port));
        }
        fallback.get_or_insert((host, 993));
    }
    fallback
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

/// Check the password (and calendar link), then save the account. `mine` asks
/// whether an address Aru doesn't have yet is theirs; on no, nothing is kept.
pub async fn add_account(
    state: &AppState,
    email: &str,
    password: &str,
    host: Option<String>,
    port: Option<u16>,
    calendar: Option<String>,
    mine: impl FnOnce(&str) -> bool + Send + 'static,
) -> Result<String, String> {
    let email = email.trim().to_lowercase();
    if !valid_email(&email) {
        return Err("That email address doesn't look right.".into());
    }
    let host = host.map(|h| h.trim().to_string()).filter(|h| !h.is_empty());
    let (host, port) = match host {
        Some(h) => {
            let p = port.filter(|p| *p > 0).unwrap_or(if is_loopback(&h) { 1143 } else { 993 });
            (h, p)
        }
        None => {
            let (h, p) = discover(&state.http, &email).await;
            (h, port.filter(|p| *p > 0).unwrap_or(p))
        }
    };
    if imap::is_microsoft_host(&host) {
        return Err(imap::MICROSOFT_NO.into());
    }
    let password = imap::clean_password(&host, password);
    if password.is_empty() {
        return Err("Paste the app password first.".into());
    }
    // No certificate yet: adding a bridge again is how a new one is accepted.
    let mut cfg = imap::Config { host, port, user: email.clone(), password, cert: None };
    cfg.cert = imap::verify(&cfg).await?;
    let ical = match calendar.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => Some(check_ical(state, c).await?),
        None => None,
    };

    let had = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        db.query_row("SELECT 1 FROM accounts WHERE email = ?1", [&email], |_| Ok(())).is_ok()
    };
    if !had {
        let who = email.clone();
        if !tokio::task::spawn_blocking(move || mine(&who)).await.map_err(|e| e.to_string())? {
            return Err(crate::google::oauth::CANCELLED.into());
        }
    }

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

/// Remember a bridge's certificate for an account that was added before Aru
/// kept it, unless the account has changed meanwhile.
fn keep_cert(cfg: &imap::Config, cert: String) {
    let key = imap_key(&cfg.user);
    let saved = secrets::try_read(&key).ok().flatten().and_then(|s| serde_json::from_str::<imap::Config>(&s).ok());
    if saved.as_ref() == Some(cfg) {
        let done = serde_json::to_string(&imap::Config { cert: Some(cert), ..cfg.clone() }).map_err(|e| e.to_string()).and_then(|s| secrets::write(&key, &s));
        if let Err(e) = done {
            crate::life::log(&format!("Bridge certificate not saved: {e}"));
        }
    }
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
    let mut resp = state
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
    // Counted while downloading, because not every server says the size first.
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Could not download the calendar: {e}"))? {
        if bytes.len() + chunk.len() > 30_000_000 {
            return Err("That calendar is too big to download.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    let body = String::from_utf8_lossy(&bytes).into_owned();
    if let Ok(mut c) = cache().lock() {
        c.insert(url.to_string(), (now(), body.clone()));
    }
    Ok(body)
}

/// Events in [from, to) from an account's calendar link (none if no link).
pub async fn events(state: &AppState, email: &str, color: &str, from: i64, to: i64) -> Result<Vec<Event>, String> {
    let Some(url) = ical_url(email)? else { return Ok(vec![]) };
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
            holiday: false,
            shared: false,
        })
        .collect())
}

/// A video-call link from the event text (iCal has no dedicated field).
pub(crate) fn meet_link(location: &str, description: &str) -> String {
    for text in [location, description] {
        for w in text.split(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '"') {
            let w = w.trim_end_matches([')', '.', ',']);
            let Ok(url) = url::Url::parse(w) else { continue };
            if url.scheme() != "https" {
                continue;
            }
            let host = url.host_str().unwrap_or_default();
            let zoom_room = url.path().starts_with("/j/")
                && host.strip_suffix(".zoom.us").is_some_and(|prefix| {
                    prefix.split('.').all(|label| {
                        !label.is_empty()
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
                });
            if matches!(host, "meet.google.com" | "teams.microsoft.com" | "zoom.us") || zoom_room {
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
        for link in ["https://Teams.Microsoft.com/meet/123", "https://zoom.us/j/123", "https://a.b.zoom.us/j/123?x=Y"] {
            assert_eq!(meet_link(link, ""), link);
        }
        for link in [
            "http://a.zoom.us/j/123",
            "https://example.org/a.zoom.us/j/123",
            "https://a.zoom.us/other",
            "https://.zoom.us/j/123",
            "https://meet.google.com.example.org/abc",
            "https://teams.microsoft.com.example.org/meet",
        ] {
            assert_eq!(meet_link("", link), "");
        }
        assert_eq!(meet_link("Room 4", "no link"), "");
    }

    #[test]
    fn guesses() {
        let g = guess(" a@gmail.com ");
        assert!(g.gmail);
        assert_eq!(g.app_password_url.as_deref(), Some("https://myaccount.google.com/apppasswords?authuser=a%40gmail.com"));
        assert!(g.unsupported.is_none());
        let o = guess("me@hotmail.co.uk");
        assert!(o.unsupported.is_some());
        assert_eq!(guess("me@yahoo.fr").host, "imap.mail.yahoo.com");
    }

    /// Finding the server for custom domains over the network.
    /// cargo test real_discovery -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_discovery() {
        let http = reqwest::Client::new();
        for (email, want) in [
            ("someone@web.de", "imap.web.de"),
            ("someone@stripe.com", "imap.gmail.com"),
            ("someone@zoho.com", "imap.zoho.com"),
            ("someone@microsoft.com", "outlook.office365.com"),
            ("someone@t-online.de", "secureimap.t-online.de"),
        ] {
            let got = discover(&http, email).await;
            println!("{email}: {got:?}");
            assert_eq!(got.0, want, "{email}");
        }
    }

    #[test]
    fn mx_records() {
        let v: serde_json::Value = serde_json::from_str(r#"{"Status":0,"Answer":[
            {"name":"acme.io","type":15,"TTL":300,"data":"10 alt1.aspmx.l.google.com."},
            {"name":"acme.io","type":15,"TTL":300,"data":"1 aspmx.l.google.com."}]}"#).unwrap();
        let mx = parse_mx(&v);
        assert_eq!(mx[0], "aspmx.l.google.com");
        assert_eq!(server_for_mx(&mx[0]), Some(("imap.gmail.com".into(), 993)));
        assert_eq!(server_for_mx("mx.zoho.in"), Some(("imap.zoho.in".into(), 993)));
        assert_eq!(server_for_mx("acme-io.mail.protection.outlook.com").unwrap().0, "outlook.office365.com");
        assert_eq!(server_for_mx("mx1.hostinger.com").unwrap().0, "imap.hostinger.com");
        assert_eq!(server_for_mx("mail.acme.io"), None);
        assert!(parse_mx(&serde_json::json!({"Status": 3})).is_empty());
        assert_eq!(base_domain("mx1.mail.hostinger.com."), "hostinger.com");
        assert_eq!(base_domain("mx.example.co.uk"), "example.co.uk");
    }

    #[test]
    fn ispdb_files() {
        let xml = r#"<clientConfig version="1.1"><emailProvider id="web.de">
          <incomingServer type="pop3"><hostname>pop3.web.de</hostname><port>995</port><socketType>SSL</socketType></incomingServer>
          <incomingServer type="imap"><hostname>imap.web.de</hostname><port>143</port><socketType>STARTTLS</socketType></incomingServer>
          <incomingServer type="imap"><hostname>imap.web.de</hostname><port>993</port><socketType>SSL</socketType></incomingServer>
        </emailProvider></clientConfig>"#;
        assert_eq!(parse_ispdb(xml, "web.de"), Some(("imap.web.de".into(), 993)));
        let starttls_only = r#"<incomingServer type="imap"><hostname>mail.%EMAILDOMAIN%</hostname><port>143</port><socketType>STARTTLS</socketType></incomingServer>"#;
        assert_eq!(parse_ispdb(starttls_only, "acme.io"), Some(("mail.acme.io".into(), 993)));
        assert_eq!(parse_ispdb("<html>not found</html>", "x.io"), None);
    }
}
