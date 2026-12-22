//! Google APIs: sign-in, Gmail, Calendar. Requests are retried once after a
//! 401 by dropping the cached access token.

pub mod calendar;
pub mod gmail;
pub mod oauth;

use serde::de::DeserializeOwned;

use crate::AppState;

pub async fn get_json<T: DeserializeOwned>(state: &AppState, email: &str, url: &str) -> Result<T, String> {
    for attempt in 0..2 {
        let token = oauth::access_token(state, email).await?;
        let resp = state
            .http
            .get(url)
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| format!("offline: {e}"))?;
        let status = resp.status();
        if status.as_u16() == 401 && attempt == 0 {
            if let Ok(mut t) = state.tokens.lock() {
                t.remove(email);
            }
            continue;
        }
        if !status.is_success() {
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
            .post(url)
            .bearer_auth(&token)
            .json(body)
            .send()
            .await
            .map_err(|e| format!("offline: {e}"))?;
        let status = resp.status();
        // A refused token means nothing was changed, so sending again is safe.
        if status.as_u16() == 401 && attempt == 0 {
            if let Ok(mut t) = state.tokens.lock() {
                t.remove(email);
            }
            continue;
        }
        if status.is_success() {
            return Ok(());
        }
        return Err(api_error(status.as_u16(), &resp.text().await.unwrap_or_default()));
    }
    Err(oauth::SIGN_IN_AGAIN.into())
}

fn api_error(status: u16, body: &str) -> String {
    if body.contains("accessNotConfigured") || body.contains("SERVICE_DISABLED") {
        return "This Google API is not enabled in your Cloud project. Enable the Gmail API and Google Calendar API, then try again.".into();
    }
    if status == 403 && body.contains("insufficient") {
        return oauth::MISSING_PERMISSION.into();
    }
    if status == 429 {
        return "Google is rate-limiting requests; try again in a minute.".into();
    }
    let msg = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.pointer("/error/message").and_then(|m| m.as_str()).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());
    format!("Google error {status}: {msg}")
}
