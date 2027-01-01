//! Google sign-in for any number of accounts (desktop OAuth with PKCE and a
//! one-shot loopback listener on 127.0.0.1). Refresh tokens live in Windows
//! Credential Manager under `google.rt.<email>`; access tokens only in memory.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{secrets, AppState};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
pub const SCOPES: &str = "openid email https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/calendar.events";
/// The key any account may use (the seven-step guide's, or an older Aru's).
const CLIENT_SECRET_NAME: &str = "google.client";
/// A key just made on Google's one-page setup, waiting for its first sign-in.
/// Only the Google account that made it can use it, so that sign-in moves it
/// to `google.client.<email>`.
const NEW_CLIENT: &str = "google.client.new";

fn own_client_name(email: &str) -> String {
    format!("google.client.{}", email.trim().to_lowercase())
}

fn saved_client(name: &str) -> Option<Client> {
    serde_json::from_str(&secrets::read(name)?).ok()
}
const NO_KEY: &str = "This account isn't set up with Google yet. Add it again in Settings, Email accounts.";
/// The screens know this one by its words: src/lib/signin.ts.
pub const CANCELLED: &str = "Sign-in cancelled.";
pub const SIGN_IN_AGAIN: &str = "SIGN_IN_AGAIN";
/// Google signed in but left out a permission Aru needs (a box left unticked
/// on Google's consent page). The UI turns it into "tick every box".
pub const MISSING_PERMISSION: &str = "MISSING_PERMISSION";
/// What mail and calendar can't work without. `calendar.events` (adding
/// events) is left out: reading still works without it and saving an event
/// asks again.
const REQUIRED_SCOPES: &[&str] = &["https://www.googleapis.com/auth/gmail.modify", "https://www.googleapis.com/auth/calendar.readonly"];

/// The required scopes Google did not grant, from the token reply's `scope`.
/// No `scope` field at all counts as everything granted (older behaviour).
pub fn missing_scopes(granted: Option<&str>) -> Vec<&'static str> {
    let Some(g) = granted else { return vec![] };
    let have: Vec<&str> = g.split_whitespace().collect();
    REQUIRED_SCOPES.iter().copied().filter(|s| !have.contains(s)).collect()
}

const ACCOUNT_COLORS: &[&str] = &["#7c9cff", "#ff8a65", "#4dd0a1", "#f5c451", "#c58cff", "#5ec8f2"];

#[derive(Serialize, Deserialize, Clone)]
pub struct Client {
    pub id: String,
    pub secret: String,
}

/// Where a sign-in's key came from, which says where it belongs afterwards.
#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    New,
    Own,
    Shared,
}

/// Which key signs `email` in. A key made a moment ago (`fresh`) goes first.
/// Otherwise an account keeps the one it already uses, and a waiting key is
/// only for an account Aru doesn't have yet.
fn pick_client(fresh: bool, has_account: bool, new: Option<Client>, own: Option<Client>, shared: Option<Client>) -> Option<(Client, From)> {
    let new = new.map(|c| (c, From::New));
    let own = own.map(|c| (c, From::Own));
    let shared = shared.map(|c| (c, From::Shared));
    if fresh {
        new.or(own).or(shared)
    } else if has_account {
        own.or(shared).or(new)
    } else {
        own.or(new).or(shared)
    }
}

fn client_for(state: &AppState, email: Option<&str>, fresh: bool) -> Option<(Client, From)> {
    let email = email.map(str::trim).filter(|e| !e.is_empty());
    let has_account = email.is_some_and(|e| accounts(state).iter().any(|a| a.eq_ignore_ascii_case(e)));
    let own = email.and_then(|e| saved_client(&own_client_name(e)));
    pick_client(fresh, has_account, saved_client(NEW_CLIENT), own, load_client())
}

/// Can this account (or, with no address, a new one) go straight to Google's
/// sign-in page?
pub fn client_ready(state: &AppState, email: Option<&str>) -> bool {
    client_for(state, email, false).is_some()
}

fn accounts(state: &AppState) -> Vec<String> {
    let Ok(db) = state.db.lock() else { return vec![] };
    let Ok(mut q) = db.prepare("SELECT email FROM accounts") else { return vec![] };
    let rows = q.query_map([], |r| r.get(0)).map(|rows| rows.filter_map(Result::ok).collect());
    rows.unwrap_or_default()
}

/// The ids of every key Aru already has. A second account's setup must not
/// pick up the first one's file, which is still in Downloads.
pub fn known_clients(state: &AppState) -> Vec<String> {
    let own = accounts(state).into_iter().map(|a| own_client_name(&a));
    own.chain([CLIENT_SECRET_NAME.into(), NEW_CLIENT.into()]).filter_map(|n| saved_client(&n)).map(|c| c.id).collect()
}

pub fn load_client() -> Option<Client> {
    if let Some(c) = saved_client(CLIENT_SECRET_NAME) {
        return Some(c);
    }
    let id = std::env::var("ARU_GOOGLE_CLIENT_ID").ok()?;
    let secret = std::env::var("ARU_GOOGLE_CLIENT_SECRET").ok()?;
    Some(Client { id, secret })
}

/// Accepts the pasted client id + secret, or the whole JSON file Google gives
/// you to download ({"installed":{"client_id":...,"client_secret":...}}).
pub fn parse_client_input(id_or_json: &str, secret: &str) -> Result<Client, String> {
    let t = id_or_json.trim();
    if t.starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(t).map_err(|_| "That JSON could not be read.")?;
        let inner = v.get("installed").or_else(|| v.get("web")).unwrap_or(&v);
        let id = inner.get("client_id").and_then(|x| x.as_str()).unwrap_or_default();
        let sec = inner.get("client_secret").and_then(|x| x.as_str()).unwrap_or_default();
        return parse_client_input(id, sec);
    }
    if !t.ends_with(".apps.googleusercontent.com") {
        return Err("The client ID should end with .apps.googleusercontent.com".into());
    }
    let s = secret.trim();
    if s.len() < 10 {
        return Err("The client secret looks too short.".into());
    }
    Ok(Client { id: t.to_string(), secret: s.to_string() })
}

/// The newest Google OAuth key file ("client_secret_<id>.json") downloaded
/// in the last two hours, from the Downloads folder, leaving out `known` ids.
/// It may be anyone's: ask before using it.
pub fn find_downloaded_client(known: &[String]) -> Option<(Client, String)> {
    newest_client_in(&crate::system::controls::downloads_dir()?, Duration::from_secs(2 * 3600), known)
}

fn newest_client_in(dir: &std::path::Path, max_age: Duration, known: &[String]) -> Option<(Client, String)> {
    let now = std::time::SystemTime::now();
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.starts_with("client_secret") && n.ends_with(".json")
        })
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let t = m.modified().ok()?;
            (m.len() < 64 * 1024 && now.duration_since(t).ok().is_none_or(|a| a <= max_age)).then(|| (t, e.path()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files
        .into_iter()
        .filter_map(|(_, p)| Some((parse_client_input(&std::fs::read_to_string(&p).ok()?, "").ok()?, p.file_name()?.to_string_lossy().into_owned())))
        .find(|(c, _)| !known.contains(&c.id))
}

fn save_as(name: &str, c: &Client) -> Result<(), String> {
    secrets::write(name, &serde_json::to_string(c).map_err(|e| e.to_string())?)
}

/// `shared`: any account may use it. Otherwise it waits for the account that
/// made it to sign in.
pub fn save_client(c: &Client, shared: bool) -> Result<(), String> {
    save_as(if shared { CLIENT_SECRET_NAME } else { NEW_CLIENT }, c)
}

/// Google's page that turns Gmail and Calendar on, for the project this
/// account's key is in: a client id starts with its project's number.
pub fn enable_apis_url(state: &AppState, email: &str) -> Option<String> {
    let (c, _) = client_for(state, Some(email), false)?;
    Some(enable_url(&c.id, email))
}

fn enable_url(client_id: &str, email: &str) -> String {
    let project = client_id.split('-').next().filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    let project = project.map(|p| format!("&project={p}")).unwrap_or_default();
    format!("https://console.cloud.google.com/flows/enableapi?apiid=gmail.googleapis.com,calendar-json.googleapis.com{project}&authuser={}", enc(email))
}

fn rand_b64url(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub fn auth_url(client_id: &str, redirect: &str, state: &str, challenge: &str, hint: Option<&str>) -> String {
    let mut u = format!(
        "{AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent%20select_account&state={}&code_challenge={}&code_challenge_method=S256",
        enc(client_id),
        enc(redirect),
        enc(SCOPES),
        enc(state),
        enc(challenge)
    );
    if let Some(h) = hint {
        u.push_str("&login_hint=");
        u.push_str(&enc(h));
    }
    u
}

/// Pull `code` and `state` out of "GET /?state=..&code=.. HTTP/1.1".
pub fn parse_redirect(request_line: &str) -> Result<(String, String), String> {
    let path = request_line.split_whitespace().nth(1).ok_or("bad request")?;
    let full = url::Url::parse(&format!("http://127.0.0.1{path}")).map_err(|_| "bad redirect")?;
    let mut code = None;
    let mut state = None;
    for (k, v) in full.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => return Err(format!("Google said: {v}")),
            _ => {}
        }
    }
    Ok((code.ok_or("no code in redirect")?, state.ok_or("no state in redirect")?))
}

fn reply(stream: &mut std::net::TcpStream, ok: bool) {
    let msg = if ok {
        "Aru is connected. You can close this tab."
    } else {
        "Sign-in did not finish. Go back to Aru and try again."
    };
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Aru</title><body style=\"font:16px system-ui;background:#0b0b0f;color:#eee;display:grid;place-items:center;height:100vh;margin:0\"><p>{msg}</p>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
}

/// Goes up with every Cancel, which ends the sign-ins still waiting.
static CANCELS: AtomicU64 = AtomicU64::new(0);

/// Stop waiting for Google's page: the person pressed Cancel.
pub fn cancel_sign_ins() {
    CANCELS.fetch_add(1, Ordering::Relaxed);
}

/// `before`: how many cancels there were when this sign-in began.
fn not_cancelled(before: u64) -> Result<(), String> {
    if CANCELS.load(Ordering::Relaxed) == before {
        Ok(())
    } else {
        Err(CANCELLED.into())
    }
}

/// Blocks (call from a blocking task) until Google redirects back or 5 min pass.
fn wait_for_code(listener: TcpListener, expected_state: &str, before: u64) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        if Instant::now() > deadline {
            return Err("Sign-in timed out after 5 minutes.".into());
        }
        not_cancelled(before)?;
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut line = String::new();
                let _ = BufReader::new((&stream).take(16_384)).read_line(&mut line);
                if !line.starts_with("GET ") || line.starts_with("GET /favicon") {
                    continue;
                }
                let result = parse_redirect(&line).and_then(|(code, state)| {
                    if state == expected_state {
                        Ok(code)
                    } else {
                        Err("Sign-in state did not match; try again.".into())
                    }
                });
                reply(&mut stream, result.is_ok());
                return result;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i64,
    refresh_token: Option<String>,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Deserialize)]
struct UserInfo {
    email: String,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Full sign-in: open the browser, wait for Google, store the account.
/// `open` is how to open the URL (the Tauri opener in the app). `mine` asks
/// whether an address Aru doesn't have yet is theirs; on no, nothing is kept.
pub async fn add_account(
    state: &AppState,
    open: impl Fn(&str) -> Result<(), String>,
    mine: impl FnOnce(&str) -> bool + Send + 'static,
    hint: Option<String>,
    fresh: bool,
) -> Result<String, String> {
    let cancels = CANCELS.load(Ordering::Relaxed);
    let (client, from) = client_for(state, hint.as_deref(), fresh).ok_or(NO_KEY)?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/");
    let verifier = rand_b64url(48);
    let csrf = rand_b64url(16);
    open(&auth_url(&client.id, &redirect, &csrf, &pkce_challenge(&verifier), hint.as_deref()))?;

    let code = tokio::task::spawn_blocking(move || wait_for_code(listener, &csrf, cancels))
        .await
        .map_err(|e| e.to_string())??;

    let resp = state
        .http
        .post(super::at(TOKEN_URL))
        .form(&[
            ("client_id", client.id.as_str()),
            ("client_secret", client.secret.as_str()),
            ("code", code.as_str()),
            ("code_verifier", verifier.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| format!("Could not reach Google: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Google refused the sign-in ({}): {}", resp.status(), resp.text().await.unwrap_or_default()));
    }
    let tok: TokenResponse = resp.json().await.map_err(|e| e.to_string())?;
    // Google's consent page lets people untick boxes. Without Gmail access
    // the account would look signed in but never sync, so stop here and say
    // why instead of saving a sign-in that can't work.
    let missing = missing_scopes(tok.scope.as_deref());
    if !missing.is_empty() {
        crate::life::log(&format!("Google sign-in left out {} permission(s); asked to sign in again", missing.len()));
        return Err(MISSING_PERMISSION.into());
    }
    let refresh = tok
        .refresh_token
        .ok_or("Google did not return a refresh token. Remove Aru at myaccount.google.com/permissions and try again.")?;
    let info: UserInfo = state
        .http
        .get(super::at(USERINFO_URL))
        .bearer_auth(&tok.access_token)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let email = info.email.to_lowercase();
    // Cancel also counts while Google was answering: nothing is saved yet.
    not_cancelled(cancels)?;
    if !accounts(state).iter().any(|a| a.eq_ignore_ascii_case(&email)) {
        let who = email.clone();
        if !tokio::task::spawn_blocking(move || mine(&who)).await.map_err(|e| e.to_string())? {
            // Google forgets the sign-in too.
            let _ = state.http.post(super::at(REVOKE_URL)).form(&[("token", refresh.as_str())]).send().await;
            return Err(CANCELLED.into());
        }
        not_cancelled(cancels)?;
    }
    // The sign-in only renews with the key it was made with, so the key goes first.
    match from {
        From::New => {
            save_as(&own_client_name(&email), &client)?;
            let _ = secrets::delete(NEW_CLIENT);
        }
        From::Own if hint.as_deref().is_some_and(|h| h.trim().eq_ignore_ascii_case(&email)) => {}
        // Another account was picked on Google's page than the one asked for.
        From::Own => save_as(&own_client_name(&email), &client)?,
        From::Shared => {
            if saved_client(&own_client_name(&email)).is_some() {
                secrets::delete(&own_client_name(&email))?;
            }
        }
    }
    secrets::write(&format!("google.rt.{email}"), &refresh)?;
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        let n: i64 = db.query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0)).unwrap_or(0);
        let color = ACCOUNT_COLORS[(n as usize) % ACCOUNT_COLORS.len()];
        db.execute(
            // kind = 'google' also on conflict: a Gmail account first added with
            // an app password switches to Google sign-in instead of staying on IMAP.
            "INSERT INTO accounts(email, added_at, color, needs_auth, kind) VALUES (?1, ?2, ?3, 0, 'google')
             ON CONFLICT(email) DO UPDATE SET needs_auth = 0, kind = 'google'",
            rusqlite::params![email, now(), color],
        )
        .map_err(|e| e.to_string())?;
        // Removing the last account leaves the setting as "", so empty
        // counts as unset too.
        if crate::db::get_setting(&db, "calendar.default").is_none_or(|s| s.is_empty()) {
            let _ = crate::db::set_setting(&db, "calendar.default", &email);
        }
    }
    // An app password and calendar link from before have no use now.
    crate::mail::forget(&email);
    state
        .tokens
        .lock()
        .map_err(|_| "token cache busy")?
        .insert(email.clone(), (tok.access_token, now() + tok.expires_in - 60));
    Ok(email)
}

pub fn remove_account(state: &AppState, email: &str) -> Result<(), String> {
    secrets::delete(&format!("google.rt.{email}"))?;
    // Its key goes back to waiting, so adding the account again is one click.
    if let Some(c) = saved_client(&own_client_name(email)) {
        let _ = save_as(NEW_CLIENT, &c);
        let _ = secrets::delete(&own_client_name(email));
    }
    if let Ok(mut t) = state.tokens.lock() {
        t.remove(email);
    }
    let db = state.db.lock().map_err(|_| "database busy")?;
    db.execute("DELETE FROM accounts WHERE email = ?1", [email]).map_err(|e| e.to_string())?;
    if crate::db::get_setting(&db, "calendar.default").as_deref() == Some(email) {
        let next: Option<String> = db.query_row("SELECT email FROM accounts ORDER BY added_at LIMIT 1", [], |r| r.get(0)).ok();
        let _ = crate::db::set_setting(&db, "calendar.default", next.as_deref().unwrap_or(""));
    }
    // Money would otherwise keep syncing (and failing on) the removed account.
    if crate::db::get_setting(&db, "money.account").as_deref() == Some(email) {
        let _ = crate::db::set_setting(&db, "money.account", "");
    }
    crate::money::forget_removed(&db).map_err(|e| e.to_string())?;
    drop(db);
    // The daily copy may hold the account too.
    crate::db_copy::refresh(&state.data_dir);
    Ok(())
}

fn mark_needs_auth(state: &AppState, email: &str) {
    if let Ok(db) = state.db.lock() {
        let _ = db.execute("UPDATE accounts SET needs_auth = 1 WHERE email = ?1", [email]);
    }
    if let Ok(mut c) = state.cache.lock() {
        c.mail.forget(email);
    }
}

/// Drop an access token Google refused, unless it was replaced meanwhile.
pub fn forget_token(state: &AppState, email: &str, refused: &str) {
    if let Ok(mut t) = state.tokens.lock() {
        if t.get(email).is_some_and(|(tok, _)| tok == refused) {
            t.remove(email);
        }
    }
}

fn cached_token(state: &AppState, email: &str) -> Result<Option<String>, String> {
    let t = state.tokens.lock().map_err(|_| "token cache busy")?;
    Ok(t.get(email).filter(|(_, exp)| *exp > now()).map(|(tok, _)| tok.clone()))
}

/// One refresh at a time per account: at the start, mail, unread counts and
/// the calendar all want a token at the same moment.
fn turnstile(email: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static EACH: std::sync::Mutex<Option<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>> = std::sync::Mutex::new(None);
    let mut each = EACH.lock().unwrap_or_else(|e| e.into_inner());
    each.get_or_insert_with(Default::default).entry(email.to_string()).or_default().clone()
}

/// The saved sign-in for `email` and the key it was made with.
#[cfg(not(test))]
fn saved_sign_in(email: &str) -> Result<(Option<String>, Client), String> {
    // Read first: a locked keyring must not look like a missing sign-in.
    let saved = secrets::try_read(&format!("google.rt.{email}")).map_err(|_| secrets::unreadable())?;
    let own = secrets::try_read(&own_client_name(email)).map_err(|_| secrets::unreadable())?;
    let own = own.and_then(|raw| serde_json::from_str(&raw).ok());
    Ok((saved, own.or_else(load_client).ok_or(NO_KEY)?))
}
#[cfg(test)]
fn saved_sign_in(_email: &str) -> Result<(Option<String>, Client), String> {
    Ok((Some("saved".into()), Client { id: "id".into(), secret: "secret".into() }))
}

/// A valid access token for `email`, refreshing when needed.
/// Returns `SIGN_IN_AGAIN` when Google has revoked or expired the grant.
pub async fn access_token(state: &AppState, email: &str) -> Result<String, String> {
    if let Some(tok) = cached_token(state, email)? {
        return Ok(tok);
    }
    let turn = turnstile(email);
    let _turn = turn.lock().await;
    // Whoever went first may have fetched it.
    if let Some(tok) = cached_token(state, email)? {
        return Ok(tok);
    }
    let (saved, client) = saved_sign_in(email)?;
    let refresh = saved.ok_or_else(|| {
        mark_needs_auth(state, email);
        SIGN_IN_AGAIN.to_string()
    })?;
    let resp = state
        .http
        .post(super::at(TOKEN_URL))
        .form(&[
            ("client_id", client.id.as_str()),
            ("client_secret", client.secret.as_str()),
            ("refresh_token", refresh.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(|e| format!("offline: {e}"))?;
    let status = resp.status();
    if status.as_u16() == 400 || status.as_u16() == 401 {
        let body = resp.text().await.unwrap_or_default();
        if body.contains("invalid_grant") || body.contains("unauthorized_client") {
            mark_needs_auth(state, email);
            return Err(SIGN_IN_AGAIN.into());
        }
        return Err(format!("Google token error: {body}"));
    }
    if !status.is_success() {
        return Err(format!("Google token error ({status})"));
    }
    let tok: TokenResponse = resp.json().await.map_err(|e| e.to_string())?;
    if let Some(rt) = tok.refresh_token.as_deref() {
        let _ = secrets::write(&format!("google.rt.{email}"), rt);
    }
    state
        .tokens
        .lock()
        .map_err(|_| "token cache busy")?
        .insert(email.to_string(), (tok.access_token.clone(), now() + tok.expires_in - 60));
    Ok(tok.access_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn cancel_ends_the_wait_for_google() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let before = CANCELS.load(Ordering::Relaxed);
        let waiting = std::thread::spawn(move || wait_for_code(listener, "st", before));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!waiting.is_finished());
        cancel_sign_ins();
        assert_eq!(waiting.join().unwrap(), Err("Sign-in cancelled.".into()));
    }

    #[test]
    fn auth_url_has_everything() {
        let u = auth_url("abc.apps.googleusercontent.com", "http://127.0.0.1:5000/", "st", "ch", Some("a@b.com"));
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000%2F"));
        assert!(u.contains("gmail.modify"));
        assert!(u.contains("calendar.readonly"));
        assert!(u.contains("access_type=offline"));
        assert!(u.contains("code_challenge=ch"));
        assert!(u.contains("login_hint=a%40b.com"));
    }

    #[test]
    fn spots_unticked_boxes() {
        let all = "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/calendar.readonly";
        assert!(missing_scopes(Some(all)).is_empty());
        assert!(missing_scopes(None).is_empty());
        let no_mail = "openid https://www.googleapis.com/auth/userinfo.email https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/calendar.events";
        assert_eq!(missing_scopes(Some(no_mail)), vec!["https://www.googleapis.com/auth/gmail.modify"]);
        assert_eq!(missing_scopes(Some("openid email")).len(), 2);
    }

    #[test]
    fn redirect_parsing() {
        let (code, state) = parse_redirect("GET /?state=xyz&code=4%2F0Ab HTTP/1.1").unwrap();
        assert_eq!(code, "4/0Ab");
        assert_eq!(state, "xyz");
        assert!(parse_redirect("GET /?error=access_denied&state=x HTTP/1.1").unwrap_err().contains("access_denied"));
    }

    #[test]
    fn finds_downloaded_key() {
        let dir = std::env::temp_dir().join(format!("aru-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.json"), "{}").unwrap();
        assert!(newest_client_in(&dir, Duration::from_secs(60), &[]).is_none());
        let j = r#"{"installed":{"client_id":"9-z.apps.googleusercontent.com","client_secret":"GOCSPX-zyxwvutsrq"}}"#;
        std::fs::write(dir.join("client_secret_9-z.apps.googleusercontent.com.json"), j).unwrap();
        let (c, name) = newest_client_in(&dir, Duration::from_secs(60), &[]).expect("found");
        assert_eq!(name, "client_secret_9-z.apps.googleusercontent.com.json");
        assert_eq!(c.id, "9-z.apps.googleusercontent.com");
        assert_eq!(c.secret, "GOCSPX-zyxwvutsrq");
        // A second account's setup waits for its own file.
        assert!(newest_client_in(&dir, Duration::from_secs(60), &[c.id]).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn each_account_signs_in_with_its_own_key() {
        let key = |id: &str| Some(Client { id: id.into(), secret: "s".into() });
        let pick = |fresh, has, new, own, shared| pick_client(fresh, has, new, own, shared).map(|(c, _)| c.id);
        // Signing in again never takes a key another account left waiting.
        assert_eq!(pick(false, true, key("new"), None, key("shared")).unwrap(), "shared");
        assert_eq!(pick(false, true, key("new"), key("own"), key("shared")).unwrap(), "own");
        // A new account uses the key waiting for it, and setting one up again beats the old one.
        assert_eq!(pick(false, false, key("new"), None, key("shared")).unwrap(), "new");
        assert_eq!(pick(true, true, key("new"), key("own"), key("shared")).unwrap(), "new");
        // Keys from older versions keep working, and with none it's the setup.
        assert_eq!(pick(false, false, None, None, key("shared")).unwrap(), "shared");
        assert!(pick(false, false, None, None, None).is_none());
    }

    #[test]
    fn turns_apis_on_in_the_right_project() {
        let u = enable_url("123456-abc.apps.googleusercontent.com", "sam+a@example.com");
        assert!(u.contains("&project=123456&"), "{u}");
        assert!(u.ends_with("authuser=sam%2Ba%40example.com"), "{u}");
        assert!(!enable_url("odd.apps.googleusercontent.com", "a@b.c").contains("project="));
    }

    #[test]
    fn client_input_accepts_json_or_fields() {
        let j = r#"{"installed":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"GOCSPX-abcdefghij"}}"#;
        assert_eq!(parse_client_input(j, "").unwrap().id, "1-a.apps.googleusercontent.com");
        assert!(parse_client_input("nope", "GOCSPX-abcdefghij").is_err());
        assert!(parse_client_input("1-a.apps.googleusercontent.com", "x").is_err());
    }
}
