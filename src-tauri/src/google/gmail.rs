//! Gmail: list, read, modify, unread counts.

use std::future::Future;
use std::time::Duration;

use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};

use super::{get_json, post_json};
use crate::AppState;

const BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

#[derive(Deserialize)]
struct ListResp {
    messages: Option<Vec<IdOnly>>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct IdOnly {
    id: String,
}

#[derive(Deserialize, Clone)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Deserialize, Clone)]
pub struct Body {
    pub data: Option<String>,
}

#[derive(Deserialize, Clone)]
pub struct Part {
    #[serde(rename = "mimeType")]
    pub mime_type: Option<String>,
    pub filename: Option<String>,
    pub headers: Option<Vec<Header>>,
    pub body: Option<Body>,
    pub parts: Option<Vec<Part>>,
}

#[derive(Deserialize)]
pub struct RawMessage {
    pub id: String,
    #[serde(rename = "threadId")]
    pub thread_id: String,
    #[serde(rename = "labelIds")]
    pub label_ids: Option<Vec<String>>,
    pub snippet: Option<String>,
    #[serde(rename = "internalDate")]
    pub internal_date: Option<String>,
    pub payload: Option<Part>,
}

#[derive(Serialize, Clone)]
pub struct MessageSummary {
    pub account: String,
    pub id: String,
    pub thread_id: String,
    pub from: String,
    pub from_name: String,
    pub subject: String,
    pub snippet: String,
    /// Unix milliseconds.
    pub date: i64,
    pub unread: bool,
    pub starred: bool,
    pub has_attachment: bool,
}

#[derive(Serialize)]
pub struct ListPage {
    pub messages: Vec<MessageSummary>,
    pub next_page_token: Option<String>,
}

#[derive(Serialize)]
pub struct FullMessage {
    pub summary: MessageSummary,
    pub to: String,
    pub cc: String,
    pub html: String,
    pub text: String,
    pub attachments: Vec<String>,
    pub web_url: String,
}

pub fn header<'a>(part: &'a Part, name: &str) -> &'a str {
    part.headers
        .as_ref()
        .and_then(|hs| hs.iter().find(|h| h.name.eq_ignore_ascii_case(name)))
        .map(|h| h.value.as_str())
        .unwrap_or("")
}

/// "Name <a@b.com>" -> ("Name", "a@b.com"); bare address -> (address, address).
pub fn split_from(from: &str) -> (String, String) {
    match from.rsplit_once('<') {
        Some((name, addr)) => {
            let addr = addr.trim_end_matches('>').trim().to_string();
            let name = name.trim().trim_matches('"').trim().to_string();
            (if name.is_empty() { addr.clone() } else { name }, addr)
        }
        None => (from.trim().to_string(), from.trim().to_string()),
    }
}

fn has_attachment(p: &Part) -> bool {
    p.filename.as_deref().is_some_and(|f| !f.is_empty())
        || p.parts.as_ref().is_some_and(|ps| ps.iter().any(has_attachment))
}

fn summarize(account: &str, m: &RawMessage) -> MessageSummary {
    let empty = Part { mime_type: None, filename: None, headers: None, body: None, parts: None };
    let p = m.payload.as_ref().unwrap_or(&empty);
    let from = header(p, "From").to_string();
    let (from_name, _) = split_from(&from);
    let labels = m.label_ids.clone().unwrap_or_default();
    MessageSummary {
        account: account.to_string(),
        id: m.id.clone(),
        thread_id: m.thread_id.clone(),
        from_name,
        from,
        subject: header(p, "Subject").to_string(),
        snippet: html_unescape(m.snippet.as_deref().unwrap_or("")),
        date: m.internal_date.as_deref().and_then(|d| d.parse().ok()).unwrap_or(0),
        unread: labels.iter().any(|l| l == "UNREAD"),
        starred: labels.iter().any(|l| l == "STARRED"),
        has_attachment: has_attachment(p),
    }
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub async fn list_ids(state: &AppState, email: &str, q: &str, page: Option<&str>, max: u32) -> Result<(Vec<String>, Option<String>), String> {
    let mut url = format!("{BASE}/messages?maxResults={max}&q={}", enc(q));
    if let Some(p) = page {
        url.push_str("&pageToken=");
        url.push_str(&enc(p));
    }
    let r: ListResp = get_json(state, email, &url).await?;
    Ok((r.messages.unwrap_or_default().into_iter().map(|m| m.id).collect(), r.next_page_token))
}

pub async fn get_raw(state: &AppState, email: &str, id: &str, format: &str) -> Result<RawMessage, String> {
    let mut url = format!("{BASE}/messages/{}?format={format}", enc(id));
    if format == "metadata" {
        url.push_str("&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=Date");
    }
    get_json(state, email, &url).await
}

/// One page of up to `max` messages matching a Gmail search (e.g. "in:inbox category:primary").
pub async fn list(state: &AppState, email: &str, q: &str, page: Option<&str>, max: usize) -> Result<ListPage, String> {
    let (ids, next) = list_ids(state, email, q, page, max as u32).await?;
    let mut out = read_page(ids, |id| async move { get_raw(state, email, &id, "metadata").await.map(|m| summarize(email, &m)) }).await?;
    out.sort_by_key(|m| std::cmp::Reverse(m.date));
    Ok(ListPage { messages: out, next_page_token: next })
}

/// Google wants fewer requests, or there is no network: asking for more mail
/// right now gets nothing.
pub fn no_more_now(e: &str) -> bool {
    e == super::RATE_LIMITED || e.starts_with("offline:")
}

/// A page of 25 in two rounds. Gmail refuses some when too many come at
/// once, so what's missing is asked for once more after a moment, a few at a
/// time. A page still cut short by that is an error, not fewer messages.
async fn read_page<T, F: Future<Output = Result<T, String>>>(ids: Vec<String>, get: impl Fn(String) -> F) -> Result<Vec<T>, String> {
    let get = &get;
    let (mut out, mut left, mut why) = (vec![], ids, None);
    for at_once in [13, 4] {
        if why.is_some() {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        why = None;
        let got: Vec<(String, Result<T, String>)> = stream::iter(std::mem::take(&mut left))
            .map(|id| async move { (id.clone(), get(id).await) })
            .buffer_unordered(at_once)
            .collect()
            .await;
        for (id, r) in got {
            match r {
                Ok(m) => out.push(m),
                Err(e) => {
                    left.push(id);
                    if no_more_now(&e) {
                        why.get_or_insert(e);
                    }
                }
            }
        }
    }
    why.map_or(Ok(out), Err)
}

fn decode(data: &str) -> Vec<u8> {
    URL_SAFE_NO_PAD
        .decode(data.trim_end_matches('='))
        .or_else(|_| URL_SAFE.decode(data))
        .unwrap_or_default()
}

/// Depth-first: first text/html and first text/plain bodies, plus attachment names.
pub fn extract(p: &Part, html: &mut Option<String>, text: &mut Option<String>, files: &mut Vec<String>) {
    let mime = p.mime_type.as_deref().unwrap_or("");
    if let Some(f) = p.filename.as_deref().filter(|f| !f.is_empty()) {
        files.push(f.to_string());
    } else if let Some(data) = p.body.as_ref().and_then(|b| b.data.as_deref()) {
        let s = String::from_utf8_lossy(&decode(data)).into_owned();
        if mime.eq_ignore_ascii_case("text/html") && html.is_none() {
            *html = Some(s);
        } else if mime.eq_ignore_ascii_case("text/plain") && text.is_none() {
            *text = Some(s);
        }
    }
    for c in p.parts.iter().flatten() {
        extract(c, html, text, files);
    }
}

/// Plain text of a message body (for money parsing).
pub fn plain_text(p: &Part) -> String {
    let (mut html, mut text, mut files) = (None, None, vec![]);
    extract(p, &mut html, &mut text, &mut files);
    match (text, html) {
        (Some(t), _) if !t.trim().is_empty() => t,
        (_, Some(h)) => html2text::from_read(h.as_bytes(), 120).unwrap_or_default(),
        _ => String::new(),
    }
}

/// Email HTML made safe to show: no scripts, forms, iframes or event
/// handlers; inline styles kept so newsletters still look right; every link
/// opens outside the app.
pub fn sanitize(html: &str) -> String {
    let mut b = ammonia::Builder::default();
    b.add_generic_attributes(["style", "align", "valign", "width", "height", "bgcolor", "border", "cellpadding", "cellspacing", "color", "dir"])
        .add_tags(["center", "font", "style"])
        .rm_clean_content_tags(["style"])
        .link_rel(Some("noopener noreferrer"))
        .url_schemes(["http", "https", "mailto", "cid"].into_iter().collect())
        .set_tag_attribute_value("a", "target", "_blank");
    b.clean(html).to_string()
}

fn text_to_html(t: &str) -> String {
    let esc = t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!("<pre style=\"white-space:pre-wrap;font:14px/1.5 system-ui\">{esc}</pre>")
}

pub async fn get(state: &AppState, email: &str, id: &str) -> Result<FullMessage, String> {
    let m = get_raw(state, email, id, "full").await?;
    let summary = summarize(email, &m);
    let p = m.payload.as_ref().ok_or("empty message")?;
    let (mut html, mut text, mut files) = (None, None, vec![]);
    extract(p, &mut html, &mut text, &mut files);
    let text = text.unwrap_or_default();
    let html = match html {
        Some(h) => sanitize(&h),
        None => text_to_html(&text),
    };
    Ok(FullMessage {
        to: header(p, "To").to_string(),
        cc: header(p, "Cc").to_string(),
        web_url: format!("https://mail.google.com/mail/?authuser={}#all/{}", enc(email), summary.thread_id),
        summary,
        html,
        text,
        attachments: files,
    })
}

pub async fn modify(state: &AppState, email: &str, id: &str, add: &[String], remove: &[String]) -> Result<(), String> {
    post_json(
        state,
        email,
        &format!("{BASE}/messages/{}/modify", enc(id)),
        &serde_json::json!({ "addLabelIds": add, "removeLabelIds": remove }),
    )
    .await
}

#[derive(Deserialize)]
struct Label {
    #[serde(rename = "messagesUnread")]
    messages_unread: Option<i64>,
}

#[derive(Serialize)]
pub struct Unread {
    pub account: String,
    pub primary: i64,
    pub inbox: i64,
    pub error: Option<String>,
}

pub async fn unread(state: &AppState, email: &str) -> Unread {
    // One after the other: the first may refresh the access token both use.
    let primary = get_json::<Label>(state, email, &format!("{BASE}/labels/CATEGORY_PERSONAL")).await;
    let inbox = get_json::<Label>(state, email, &format!("{BASE}/labels/INBOX")).await;
    let error = primary.as_ref().err().or(inbox.as_ref().err()).cloned();
    Unread {
        account: email.to_string(),
        primary: primary.ok().and_then(|l| l.messages_unread).unwrap_or(0),
        inbox: inbox.ok().and_then(|l| l.messages_unread).unwrap_or(0),
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64(s: &str) -> String {
        URL_SAFE_NO_PAD.encode(s)
    }

    fn part(mime: &str, data: Option<&str>, parts: Option<Vec<Part>>) -> Part {
        Part {
            mime_type: Some(mime.into()),
            filename: Some(String::new()),
            headers: None,
            body: data.map(|d| Body { data: Some(b64(d)) }),
            parts,
        }
    }

    #[tokio::test]
    async fn a_page_google_cuts_short_is_an_error() {
        // The first money sync has used up this minute: two of 25 get through.
        let asked = std::cell::Cell::new(0);
        let ids = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>();
        let get = |id: String| {
            asked.set(asked.get() + 1);
            let left = asked.get() <= 2;
            async move { if left { Ok(id) } else { Err(super::super::RATE_LIMITED.to_string()) } }
        };
        assert_eq!(read_page(ids(25), get).await.unwrap_err(), super::super::RATE_LIMITED);
        assert!(asked.get() > 25, "asked again before giving up");
        for body in [r#"{"error":{"code":403,"message":"User Rate Limit Exceeded","errors":[{"reason":"userRateLimitExceeded"}]}}"#, r#"{"error":{"errors":[{"reason":"rateLimitExceeded"}]}}"#] {
            assert_eq!(super::super::api_error(403, body), super::super::RATE_LIMITED);
        }
        // One that was deleted meanwhile is no reason to complain.
        let got = read_page(ids(25), |id| async move { if id == "7" { Err("Google error 404: Not Found".to_string()) } else { Ok(id) } }).await;
        assert_eq!(got.unwrap().len(), 24);
    }

    #[test]
    fn extracts_nested_multipart() {
        let mut att = part("application/pdf", None, None);
        att.filename = Some("Receipt.pdf".into());
        let tree = part(
            "multipart/mixed",
            None,
            Some(vec![
                part("multipart/alternative", None, Some(vec![part("text/plain", Some("hi ₹10"), None), part("text/html", Some("<b>hi</b>"), None)])),
                att,
            ]),
        );
        let (mut h, mut t, mut f) = (None, None, vec![]);
        extract(&tree, &mut h, &mut t, &mut f);
        assert_eq!(t.as_deref(), Some("hi ₹10"));
        assert_eq!(h.as_deref(), Some("<b>hi</b>"));
        assert_eq!(f, vec!["Receipt.pdf"]);
        assert_eq!(plain_text(&tree), "hi ₹10");
    }

    #[test]
    fn html_only_body_becomes_text() {
        let tree = part("text/html", Some("<p>Total <b>₹470.82</b></p>"), None);
        assert!(plain_text(&tree).contains("₹470.82"));
    }

    #[test]
    fn sanitizer_strips_danger_keeps_style() {
        let out = sanitize(r#"<div style="color:red" onclick="x()">Hi<script>alert(1)</script><a href="javascript:x">a</a><a href="https://x.com">b</a><iframe src="https://e"></iframe></div>"#);
        assert!(out.contains("style=\"color:red\""));
        assert!(!out.contains("onclick"));
        assert!(!out.contains("<script"));
        assert!(!out.contains("javascript:"));
        assert!(!out.contains("<iframe"));
        assert!(out.contains("target=\"_blank\""));
    }

    #[test]
    fn from_header_split() {
        assert_eq!(split_from("\"FamApp\" <no-reply@famapp.in>"), ("FamApp".into(), "no-reply@famapp.in".into()));
        assert_eq!(split_from("a@b.com"), ("a@b.com".into(), "a@b.com".into()));
    }
}
