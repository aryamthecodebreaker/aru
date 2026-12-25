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
#[cfg(not(test))]
fn at(url: &str) -> &str {
    url
}
#[cfg(test)]
fn at(url: &str) -> String {
    stand_in::at(url)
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
            .map_err(|e| format!("offline: {e}"))?;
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
            .map_err(|e| format!("offline: {e}"))?;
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

fn api_error(status: u16, body: &str) -> String {
    if body.contains("accessNotConfigured") || body.contains("SERVICE_DISABLED") {
        return "This Google API is not enabled in your Cloud project. Enable the Gmail API and Google Calendar API, then try again.".into();
    }
    if status == 403 && body.contains("insufficient") {
        return oauth::MISSING_PERMISSION.into();
    }
    // Reasons rateLimitExceeded and userRateLimitExceeded come with a 403.
    if status == 429 || (status == 403 && (body.contains("ateLimitExceeded") || body.contains("RATE_LIMIT_EXCEEDED"))) {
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
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    static ADDRESS: OnceLock<String> = OnceLock::new();

    pub fn at(url: &str) -> String {
        let Some(base) = ADDRESS.get() else { return url.to_string() };
        let path = url.split("googleapis.com").nth(1).unwrap_or(url);
        format!("{base}{path}")
    }

    #[derive(Default)]
    struct Seen {
        tokens: AtomicUsize,
        busy: AtomicUsize,
        refused: Mutex<HashMap<String, usize>>,
    }

    async fn serve(seen: Arc<Seen>) {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        ADDRESS.set(format!("http://{}", l.local_addr().unwrap())).unwrap();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let seen = seen.clone();
                tokio::spawn(async move {
                    // About what a secure connection to Google takes to open.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    let mut buf = vec![0u8; 16 * 1024];
                    while let Ok(n @ 1..) = c.read(&mut buf).await {
                        let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                        let path = head.split(' ').nth(1).unwrap_or("").to_string();
                        let (status, body) = answer(&seen, &path).await;
                        let out = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len());
                        if c.write_all(out.as_bytes()).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });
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
        serve(seen.clone()).await;
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        let state = crate::AppState {
            db: Mutex::new(conn),
            data_dir: std::env::temp_dir(),
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
            tokens: Mutex::default(),
            timers: Mutex::default(),
            media: Mutex::new(None),
            cache: Mutex::default(),
        };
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
        // Late news that an old token was refused must not throw away the new one.
        super::oauth::forget_token(&state, "a@example.com", "older");
        assert!(state.tokens.lock().unwrap().contains_key("a@example.com"));
        super::oauth::forget_token(&state, "a@example.com", "t0");
        assert!(state.tokens.lock().unwrap().is_empty());
    }
}
