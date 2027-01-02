//! Google APIs: sign-in, Gmail, Calendar. Requests are retried once after a
//! 401 by dropping the cached access token.

pub mod calendar;
pub mod gmail;
pub mod oauth;

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

use crate::AppState;

/// Where a Google address is really asked for: itself, except in tests,
/// which put a stand-in server on this computer in its place.
#[cfg(not(any(test, debug_assertions)))]
fn at(url: &str) -> &str {
    url
}
/// Builds for trying Aru out (never a release) take a stand-in from the
/// environment, so scripts/verify/google.py can sign in for real.
#[cfg(all(debug_assertions, not(test)))]
fn at(url: &str) -> String {
    match (std::env::var("ARU_GOOGLE_STAND_IN"), url.split_once("googleapis.com")) {
        (Ok(base), Some((_, path))) if base.starts_with("http://127.0.0.1:") => format!("{base}{path}"),
        _ => url.to_string(),
    }
}
#[cfg(test)]
fn at(url: &str) -> String {
    stand_in::at(url)
}

/// When Google last said "too much at once", or couldn't be reached.
static TROUBLE: Mutex<Option<Instant>> = Mutex::new(None);

fn trouble() {
    *TROUBLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

fn offline(e: reqwest::Error) -> String {
    trouble();
    format!("offline: {e}")
}

/// Whether there is room for a request nobody is waiting for: none was refused
/// or lost in the last minute, which is how long Google counts.
pub fn calm() -> bool {
    TROUBLE.lock().unwrap_or_else(|e| e.into_inner()).is_none_or(|t| t.elapsed() > Duration::from_secs(60))
}

/// Accounts Google asked to leave alone for a while, and until when.
static HOLD: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

pub fn on_hold(email: &str, now: Instant) -> bool {
    HOLD.lock().is_ok_and(|h| h.get(email).is_some_and(|until| *until > now))
}

/// Sign in to Gmail while the windows are still being built, so the first
/// mail list doesn't have to wait for that too. It answers later or never:
/// whoever needs the mail asks again and says what went wrong.
pub fn warm_up(app: &tauri::AppHandle) {
    use tauri::Manager;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let st = app.state::<AppState>();
        let accounts = crate::commands::list_accounts(&st).unwrap_or_default();
        let google = accounts.iter().filter(|a| a.kind == "google" && !a.needs_auth);
        futures_util::future::join_all(google.map(|a| gmail::unread(&st, &a.email))).await;
    });
}

pub async fn get_json<T: DeserializeOwned>(state: &AppState, email: &str, url: &str) -> Result<T, String> {
    for attempt in 0..2 {
        let token = oauth::access_token(state, email).await?;
        let resp = state
            .http
            .get(at(url))
            .bearer_auth(&token)
            .send()
            .await
            .map_err(offline)?;
        let status = resp.status();
        if status.as_u16() == 401 && attempt == 0 {
            oauth::forget_token(state, email, &token);
            continue;
        }
        if !status.is_success() {
            // "Retry-After: 120": work in the background keeps to it
            // (up to an hour, in case the number is nonsense).
            let secs = resp.headers().get("retry-after").and_then(|v| v.to_str().ok()?.trim().parse::<u32>().ok());
            if let (Some(secs), Ok(mut h)) = (secs, HOLD.lock()) {
                h.insert(email.to_string(), Instant::now() + Duration::from_secs(secs.min(3600).into()));
            }
            let body = resp.text().await.unwrap_or_default();
            return Err(api_error(status.as_u16(), &body));
        }
        return resp.json::<T>().await.map_err(|e| format!("Unexpected reply from Google: {e}"));
    }
    Err(oauth::SIGN_IN_AGAIN.into())
}

pub async fn post_json(state: &AppState, email: &str, url: &str, body: &serde_json::Value) -> Result<(), String> {
    for attempt in 0..2 {
        let token = oauth::access_token(state, email).await?;
        let resp = state
            .http
            .post(at(url))
            .bearer_auth(&token)
            .json(body)
            .send()
            .await
            .map_err(offline)?;
        let status = resp.status();
        // A refused token means nothing was changed, so sending again is safe.
        if status.as_u16() == 401 && attempt == 0 {
            oauth::forget_token(state, email, &token);
            continue;
        }
        if status.is_success() {
            return Ok(());
        }
        return Err(api_error(status.as_u16(), &resp.text().await.unwrap_or_default()));
    }
    Err(oauth::SIGN_IN_AGAIN.into())
}

const RATE_LIMITED: &str = "Google is rate-limiting requests; try again in a minute.";

/// Google says "too much at once" with a 429, or with a 403 whose message
/// is "Rate Limit Exceeded", "User Rate Limit Exceeded" and the like.
fn rate_limited(e: &str) -> bool {
    e == RATE_LIMITED || (e.starts_with("Google error 403") && e.contains("imit") && e.contains("xceeded"))
}

/// Gmail or Calendar isn't turned on in the Google project the key is in.
const API_OFF: &str = "Gmail or Google Calendar isn't turned on for Aru's key yet. Press Turn on Gmail to open Google's page for it, then Enable.";

/// Does Google say Gmail or Calendar is off for this account's key? Anything
/// else that goes wrong (offline, busy) is left to the normal sync to report.
pub async fn apis_off(state: &AppState, email: &str) -> bool {
    let (mail, calendar) = tokio::join!(
        get_json::<serde_json::Value>(state, email, "https://gmail.googleapis.com/gmail/v1/users/me/profile"),
        get_json::<serde_json::Value>(state, email, "https://www.googleapis.com/calendar/v3/users/me/calendarList?maxResults=1"),
    );
    [mail, calendar].iter().any(|r| r.as_ref().is_err_and(|e| e == API_OFF))
}

fn api_error(status: u16, body: &str) -> String {
    if body.contains("accessNotConfigured") || body.contains("SERVICE_DISABLED") {
        return API_OFF.into();
    }
    if status == 403 && body.contains("insufficient") {
        return oauth::MISSING_PERMISSION.into();
    }
    // Reasons rateLimitExceeded and userRateLimitExceeded come with a 403.
    if status == 429 || (status == 403 && (body.contains("ateLimitExceeded") || body.contains("RATE_LIMIT_EXCEEDED"))) {
        trouble();
        return RATE_LIMITED.into();
    }
    let msg = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.pointer("/error/message").and_then(|m| m.as_str()).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());
    format!("Google error {status}: {msg}")
}

/// Google as a small server on this computer, with a pause before each answer.
#[cfg(test)]
mod stand_in {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::future::Future;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    // A test and everything it asks run on one thread, so each test can have
    // a server of its own.
    thread_local!(static ADDRESS: RefCell<Option<String>> = const { RefCell::new(None) });

    pub fn at(url: &str) -> String {
        let Some(base) = ADDRESS.with_borrow(Clone::clone) else { return url.to_string() };
        let path = url.split("googleapis.com").nth(1).unwrap_or(url);
        format!("{base}{path}")
    }

    #[derive(Default)]
    struct Seen {
        tokens: AtomicUsize,
        busy: AtomicUsize,
        refused: Mutex<HashMap<String, usize>>,
    }

    /// `answer` gets the request as text.
    async fn serve<F: Future<Output = (&'static str, String)> + Send>(answer: impl Fn(String) -> F + Clone + Send + 'static) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        ADDRESS.set(Some(format!("http://{}", l.local_addr().unwrap())));
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let answer = answer.clone();
                tokio::spawn(async move {
                    // About what a secure connection to Google takes to open.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    let mut buf = vec![0u8; 16 * 1024];
                    while let Ok(n @ 1..) = c.read(&mut buf).await {
                        let (status, body) = answer(String::from_utf8_lossy(&buf[..n]).into_owned()).await;
                        let out = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                        if c.write_all(out.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
    }

    fn path(request: &str) -> &str {
        request.split(' ').nth(1).unwrap_or("")
    }

    fn app_state() -> crate::AppState {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        crate::AppState {
            db: Mutex::new(conn),
            data_dir: std::env::temp_dir(),
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
            tokens: Mutex::default(),
            timers: Mutex::default(),
            media: Mutex::new(None),
            cache: Mutex::default(),
        }
    }

    async fn answer(seen: &Seen, path: &str) -> (&'static str, String) {
        if path == "/token" {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let n = seen.tokens.fetch_add(1, Ordering::SeqCst);
            return ("200 OK", format!(r#"{{"access_token":"t{n}","expires_in":3600}}"#));
        }
        let busy = seen.busy.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(Duration::from_millis(100)).await;
        seen.busy.fetch_sub(1, Ordering::SeqCst);
        if path.contains("/messages?") {
            let ids: Vec<String> = (0..25).map(|i| format!(r#"{{"id":"m{i}"}}"#)).collect();
            return ("200 OK", format!(r#"{{"messages":[{}]}}"#, ids.join(",")));
        }
        if let Some(id) = path.split("/messages/").nth(1).and_then(|p| p.split('?').next()) {
            // Too much at once: every fifth message is refused the first time.
            let n: usize = id[1..].parse().unwrap();
            let again = std::mem::replace(seen.refused.lock().unwrap().entry(id.into()).or_insert(0), 1) == 1;
            if (n.is_multiple_of(5) && !again) || busy > 60 {
                return ("429 Too Many Requests", "{}".into());
            }
            return ("200 OK", format!(r#"{{"id":"{id}","threadId":"{id}","internalDate":"{n}"}}"#));
        }
        ("200 OK", r#"{"messagesUnread":3}"#.into())
    }

    /// Everything the start of Aru asks at the same moment: one sign-in
    /// between them, and no message left out because Google was busy.
    #[tokio::test]
    async fn the_first_mail_list_signs_in_once_and_misses_nothing() {
        let seen = Arc::new(Seen::default());
        let google = seen.clone();
        serve(move |request| {
            let google = google.clone();
            async move { answer(&google, path(&request)).await }
        })
        .await;
        let state = app_state();
        let began = std::time::Instant::now();
        let (page, unread, _) = tokio::join!(
            super::gmail::list(&state, "a@example.com", "in:inbox", None, 25),
            super::gmail::unread(&state, "a@example.com"),
            super::gmail::unread(&state, "a@example.com"),
        );
        println!("first list: {} ms", began.elapsed().as_millis());
        assert_eq!(unread.primary, 3);
        assert_eq!(seen.tokens.load(Ordering::SeqCst), 1, "asked Google for more than one access token");
        assert_eq!(page.unwrap().messages.len(), 25, "messages Google was too busy for are missing");
        assert!(!super::calm(), "would read ahead although Google has just refused some");
        // Late news that an old token was refused must not throw away the new one.
        super::oauth::forget_token(&state, "a@example.com", "older");
        assert!(state.tokens.lock().unwrap().contains_key("a@example.com"));
        super::oauth::forget_token(&state, "a@example.com", "t0");
        assert!(state.tokens.lock().unwrap().is_empty());
    }

    /// Google Calendar with six calendars per account; account "a@..." signs
    /// in as "a". Each calendar has two events, at hours that interleave.
    #[derive(Default)]
    struct Calendars {
        /// "a c3" for a calendar's events, "a list" for the list of them.
        asked: Mutex<Vec<String>>,
        busy: AtomicUsize,
        most: AtomicUsize,
        /// More than this at once is refused (0: never).
        limit: usize,
        /// Calendars that don't work, as in `asked`, and what Google says.
        broken: Vec<(&'static str, &'static str, &'static str)>,
    }

    impl Calendars {
        async fn start(self) -> (Arc<Self>, crate::AppState) {
            let google = Arc::new(self);
            let g = google.clone();
            serve(move |request| {
                let g = g.clone();
                async move { g.answer(&request).await }
            })
            .await;
            (google, app_state())
        }

        async fn answer(&self, request: &str) -> (&'static str, String) {
            let who = request.to_lowercase().split("authorization: bearer ").nth(1).and_then(|t| t.split_whitespace().next()).unwrap_or("").to_string();
            let cal = path(request).split("/calendars/").nth(1).and_then(|p| p.split('/').next()).unwrap_or("list");
            let what = format!("{who} {cal}");
            self.asked.lock().unwrap().push(what.clone());
            let busy = self.busy.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(busy, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(20)).await;
            self.busy.fetch_sub(1, Ordering::SeqCst);
            if self.limit > 0 && busy > self.limit {
                return ("403 Forbidden", r#"{"error":{"message":"Rate Limit Exceeded"}}"#.into());
            }
            if let Some((_, status, message)) = self.broken.iter().find(|b| b.0 == what) {
                return (status, format!(r#"{{"error":{{"message":"{message}"}}}}"#));
            }
            if cal == "list" {
                let all: Vec<String> = (0..6).map(|i| format!(r#"{{"id":"c{i}","summary":"{who}{i}","selected":true,"primary":{}}}"#, i == 2)).collect();
                return ("200 OK", format!(r#"{{"items":[{}]}}"#, all.join(",")));
            }
            let event = |h: usize| format!(r#"{{"id":"{who}-{cal}-{h}","start":{{"dateTime":"2026-12-03T{h:02}:00:00Z"}}}}"#);
            ("200 OK", format!(r#"{{"items":[{},{}]}}"#, event(9), event(10)))
        }

        fn asked_for(&self, what: &str) -> usize {
            self.asked.lock().unwrap().iter().filter(|a| *a == what).count()
        }
    }

    /// One week for these accounts, as "a-c0-9" (account, calendar, hour).
    async fn week(state: &crate::AppState, who: &[&str]) -> (Vec<String>, HashMap<String, String>) {
        let accounts: Vec<String> = who.iter().map(|w| format!("{w}@example.com")).collect();
        for (w, a) in who.iter().zip(&accounts) {
            state.tokens.lock().unwrap().insert(a.clone(), (w.to_string(), i64::MAX));
        }
        let page = crate::commands::events_for(state, &accounts, 1_796_256_000, 1_796_860_800).await;
        (page.events.into_iter().map(|e| e.id).collect(), page.errors)
    }

    /// Everything the accounts hold, in the order one-after-another gives.
    fn whole_week(who: &[&str]) -> Vec<String> {
        [9, 10].iter().flat_map(|h| who.iter().flat_map(move |w| (0..6).map(move |c| format!("{w}-c{c}-{h}")))).collect()
    }

    #[tokio::test]
    async fn calendars_are_read_together_and_stay_in_order() {
        let (google, state) = Calendars::default().start().await;
        let who = ["order1", "order2", "order3"];
        let (events, errors) = week(&state, &who).await;
        assert_eq!(events, whole_week(&who));
        assert!(errors.is_empty());
        assert_eq!(google.asked.lock().unwrap().len(), 3 + 18);
        let most = google.most.load(Ordering::SeqCst);
        assert!((2..=super::calendar::AT_ONCE).contains(&most), "{most} requests waiting at the same moment");
    }

    /// Too many at once costs time, not calendars.
    #[tokio::test]
    async fn what_google_was_too_busy_for_is_asked_again_in_turn() {
        let (google, state) = Calendars { limit: 3, ..Default::default() }.start().await;
        let (events, errors) = week(&state, &["busy"]).await;
        assert_eq!((events, errors.len()), (whole_week(&["busy"]), 0));
        assert!(google.asked.lock().unwrap().len() <= 1 + 6 + 6);
    }

    #[tokio::test]
    async fn a_broken_shared_calendar_is_left_out_and_a_broken_main_one_said() {
        let broken = vec![
            ("shared c4", "404 Not Found", "Not Found"),
            ("main c2", "500 Internal Server Error", "Backend Error"),
            ("spent c2", "429 Too Many Requests", "Quota"),
        ];
        let (google, state) = Calendars { broken, ..Default::default() }.start().await;
        let (events, errors) = week(&state, &["shared", "main", "fine", "spent"]).await;
        let left: Vec<String> = whole_week(&["shared", "fine"]).into_iter().filter(|e| !e.starts_with("shared-c4")).collect();
        assert_eq!(events, left);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors["main@example.com"], "Google error 500: Backend Error");
        assert_eq!(errors["spent@example.com"], super::RATE_LIMITED);
        assert_eq!(google.asked_for("spent c2"), 2);
    }

    #[test]
    fn knows_when_google_says_too_much() {
        for (status, message) in [(429, ""), (403, "Rate Limit Exceeded"), (403, "User Rate Limit Exceeded"), (403, "Calendar usage limits exceeded.")] {
            assert!(super::rate_limited(&super::api_error(status, &format!(r#"{{"error":{{"message":"{message}"}}}}"#))), "{status} {message}");
        }
        for (status, message) in [(403, "Forbidden"), (404, "Not Found"), (500, "Limit exceeded")] {
            assert!(!super::rate_limited(&super::api_error(status, &format!(r#"{{"error":{{"message":"{message}"}}}}"#))), "{status} {message}");
        }
    }
}
