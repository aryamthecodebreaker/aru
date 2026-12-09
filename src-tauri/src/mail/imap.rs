//! Mail over IMAP with an app password: Gmail, Zoho, iCloud, Yahoo,
//! Fastmail and any other IMAP server. No Google Cloud project, no API keys.
//!
//! Every call opens a short TLS session, does its work and logs out, so a
//! dropped connection never leaves Aru stuck. Gmail gets two extras: its
//! own search syntax (X-GM-RAW), so Primary, Starred and the money search
//! behave exactly like the Gmail website, and "All Mail" as the folder, so
//! archiving keeps message ids stable.

use std::sync::Arc;
use std::time::Duration;

use async_imap::types::{Fetch, NameAttribute};
use mail_parser::MimeHeaders;
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

use crate::google::gmail::{sanitize, split_from, FullMessage, ListPage, MessageSummary, Unread};

type Session = async_imap::Session<TlsStream<TcpStream>>;

const PAGE: usize = 25;
const TIMEOUT: Duration = Duration::from_secs(40);
/// Money sync downloads whole messages, so it gets longer than TIMEOUT and
/// a smaller batch than the Gmail API path: a run that times out saves
/// nothing, so each run must fit comfortably.
const MONEY_TIMEOUT: Duration = Duration::from_secs(300);
const MONEY_BATCH: usize = 400;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

impl Config {
    pub fn is_gmail(&self) -> bool {
        self.host.eq_ignore_ascii_case("imap.gmail.com")
    }
}

/// IMAP server for well-known mail domains; anything else guesses
/// `imap.<domain>`, which the user can change under Advanced.
pub fn server_for(email: &str) -> (String, u16) {
    let domain = email.rsplit_once('@').map(|(_, d)| d.trim().to_ascii_lowercase()).unwrap_or_default();
    let host = match domain.as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "zoho.com" | "zohomail.com" => "imap.zoho.com",
        "zoho.in" | "zohomail.in" => "imap.zoho.in",
        "zoho.eu" | "zohomail.eu" => "imap.zoho.eu",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "yahoo.com" | "yahoo.co.in" | "yahoo.co.uk" | "ymail.com" | "rocketmail.com" => "imap.mail.yahoo.com",
        "aol.com" => "imap.aol.com",
        "fastmail.com" | "fastmail.fm" => "imap.fastmail.com",
        "gmx.com" | "gmx.net" | "gmx.de" => "imap.gmx.com",
        "mail.com" => "imap.mail.com",
        "proton.me" | "protonmail.com" => "127.0.0.1",
        "yandex.com" | "yandex.ru" => "imap.yandex.com",
        _ => return (format!("imap.{domain}"), 993),
    };
    // Proton only speaks IMAP through its Bridge app on this PC.
    let port = if host == "127.0.0.1" { 1143 } else { 993 };
    (host.to_string(), port)
}

/// Where to make an app password, for the setup screen.
pub fn app_password_url(email: &str) -> Option<&'static str> {
    let host = server_for(email).0;
    Some(match host.as_str() {
        "imap.gmail.com" => "https://myaccount.google.com/apppasswords",
        "imap.zoho.com" | "imap.zoho.in" | "imap.zoho.eu" => "https://accounts.zoho.com/home#security/app_password",
        "imap.mail.me.com" => "https://account.apple.com/account/manage",
        "imap.mail.yahoo.com" => "https://login.yahoo.com/myaccount/security/app-password",
        "imap.fastmail.com" => "https://app.fastmail.com/settings/security/apps",
        "imap.aol.com" => "https://login.aol.com/account/security/app-passwords",
        _ => return None,
    })
}

/// Google shows app passwords as four groups ("abcd efgh ijkl mnop"); IMAP
/// wants them without spaces. Other providers' passwords are kept as typed.
pub fn clean_password(host: &str, pw: &str) -> String {
    let t = pw.trim();
    let squashed: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if host.eq_ignore_ascii_case("imap.gmail.com") || (squashed.len() == 16 && squashed.chars().all(|c| c.is_ascii_alphabetic())) {
        squashed
    } else {
        t.to_string()
    }
}

/// True when clipboard text looks like a freshly made app password, so the
/// setup screen can fill it in by itself.
pub fn looks_like_app_password(text: &str) -> bool {
    let t = text.trim();
    let squashed: String = t.chars().filter(|c| *c != ' ').collect();
    let google_style = squashed.len() == 16 && squashed.chars().all(|c| c.is_ascii_lowercase());
    // Yahoo, Apple and Zoho use 16 letters with dashes or none.
    let dashed = t.len() == 19 && t.split('-').count() == 4 && t.split('-').all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_alphanumeric()));
    let groups_ok = t.split(' ').all(|g| g.len() == 4) || !t.contains(' ');
    (google_style && groups_ok) || dashed
}

fn tls() -> TlsConnector {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

/// A mail bridge on this PC (Proton Bridge): the traffic never leaves the
/// machine, and the bridge signs its own certificate.
fn is_local(host: &str) -> bool {
    matches!(host.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

/// TLS for a local bridge: its self-signed certificate is accepted, but
/// only ever for a loopback address (see `is_local`).
fn tls_local() -> TlsConnector {
    use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use tokio_rustls::rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
    use tokio_rustls::rustls::pki_types::{CertificateDer, UnixTime};
    use tokio_rustls::rustls::{DigitallySignedStruct, Error, SignatureScheme};

    #[derive(Debug)]
    struct LocalBridge(Arc<CryptoProvider>);
    impl ServerCertVerifier for LocalBridge {
        fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, Error> {
            Ok(ServerCertVerified::assertion())
        }
        fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
            verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, Error> {
            verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(LocalBridge(provider)))
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

/// One CRLF-terminated line, read a byte at a time so nothing meant for
/// the TLS handshake is swallowed.
async fn read_line(tcp: &mut TcpStream) -> Result<String, String> {
    use tokio::io::AsyncReadExt;
    let mut line = Vec::new();
    loop {
        let b = tcp.read_u8().await.map_err(|e| e.to_string())?;
        line.push(b);
        if b == b'\n' || line.len() > 8192 {
            return Ok(String::from_utf8_lossy(&line).into_owned());
        }
    }
}

/// Plain IMAP until STARTTLS (what Proton Bridge speaks on port 1143).
async fn starttls(tcp: &mut TcpStream, host: &str) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    let greeting = read_line(tcp).await.map_err(|e| format!("No greeting from {host}: {e}"))?;
    if !greeting.starts_with("* OK") && !greeting.starts_with("* PREAUTH") {
        return Err(format!("{host} did not greet: {}", greeting.trim()));
    }
    tcp.write_all(b"a0 STARTTLS\r\n").await.map_err(|e| e.to_string())?;
    loop {
        let l = read_line(tcp).await.map_err(|e| format!("{host} closed the connection: {e}"))?;
        if let Some(rest) = l.strip_prefix("a0 ") {
            return if rest.to_ascii_uppercase().starts_with("OK") { Ok(()) } else { Err(format!("{host} refused a secure connection: {}", rest.trim())) };
        }
    }
}

fn friendly_login_error(cfg: &Config, raw: &str) -> String {
    let l = raw.to_ascii_lowercase();
    if l.contains("application-specific password") || l.contains("app password") || (cfg.is_gmail() && l.contains("invalid credentials")) {
        return "Gmail needs an app password here, not your normal password. Make one at myaccount.google.com/apppasswords (2-Step Verification must be on).".into();
    }
    if l.contains("authenticationfailed") || l.contains("invalid credentials") || l.contains("login failed") || l.contains("authentication failed") {
        return "The email or app password was not accepted. Check both and try again.".into();
    }
    if l.contains("imap") && (l.contains("disabled") || l.contains("not enabled")) {
        return "IMAP is turned off for this account. Turn it on in your mail settings and try again.".into();
    }
    format!("The mail server said no: {}", raw.chars().take(200).collect::<String>())
}

async fn open(cfg: &Config) -> Result<Session, String> {
    let connect = async {
        let local = is_local(&cfg.host);
        let mut tcp = TcpStream::connect((cfg.host.trim_matches(['[', ']']), cfg.port)).await.map_err(|e| {
            if local {
                format!("Could not reach the mail bridge on this PC ({e}). Is Proton Mail Bridge running?")
            } else {
                format!("Could not reach {} ({e}). Check your connection, or the server under Advanced.", cfg.host)
            }
        })?;
        // Port 993 is TLS from the first byte; anything else on a local
        // bridge starts plain and upgrades with STARTTLS.
        let upgrade = local && cfg.port != 993;
        if upgrade {
            starttls(&mut tcp, &cfg.host).await?;
        }
        let name = ServerName::try_from(cfg.host.trim_matches(['[', ']']).to_string()).map_err(|_| "That mail server name is not valid.".to_string())?;
        let connector = if local { tls_local() } else { tls() };
        let stream = connector.connect(name, tcp).await.map_err(|e| format!("Secure connection to {} failed: {e}", cfg.host))?;
        let mut client = async_imap::Client::new(stream);
        // After STARTTLS the server doesn't greet again.
        if !upgrade {
            client
                .read_response()
                .await
                .map_err(|e| format!("No greeting from {}: {e}", cfg.host))?
                .ok_or_else(|| format!("{} closed the connection.", cfg.host))?;
        }
        client.login(&cfg.user, &cfg.password).await.map_err(|(e, _)| friendly_login_error(cfg, &e.to_string()))
    };
    tokio::time::timeout(TIMEOUT, connect).await.map_err(|_| format!("{} took too long to answer.", cfg.host))?
}

async fn close(mut s: Session) {
    let _ = tokio::time::timeout(Duration::from_secs(5), s.logout()).await;
}

/// Run `f` inside one logged-in session, with an overall time limit.
async fn with_session<T, F>(cfg: &Config, f: F) -> Result<T, String>
where
    F: for<'a> FnOnce(&'a mut Session) -> futures_util::future::BoxFuture<'a, Result<T, String>>,
{
    with_session_for(cfg, TIMEOUT, f).await
}

async fn with_session_for<T, F>(cfg: &Config, limit: Duration, f: F) -> Result<T, String>
where
    F: for<'a> FnOnce(&'a mut Session) -> futures_util::future::BoxFuture<'a, Result<T, String>>,
{
    let mut s = open(cfg).await?;
    let r = tokio::time::timeout(limit, f(&mut s)).await.unwrap_or_else(|_| Err("The mail server took too long to answer.".into()));
    close(s).await;
    r
}

/// Log in and open the inbox: used to check an account before saving it.
pub async fn verify(cfg: &Config) -> Result<(), String> {
    with_session(cfg, |s| {
        Box::pin(async move {
            s.select("INBOX").await.map_err(|e| format!("Signed in, but the inbox could not be opened: {e}"))?;
            Ok(())
        })
    })
    .await
}

#[derive(Default, Debug, Clone, PartialEq)]
struct Folders {
    all: Option<String>,
    archive: Option<String>,
    trash: Option<String>,
}

async fn folders(s: &mut Session) -> Folders {
    let mut f = Folders::default();
    let Ok(stream) = s.list(Some(""), Some("*")).await else { return f };
    let names: Vec<_> = stream.try_collect().await.unwrap_or_default();
    for n in &names {
        for a in n.attributes() {
            let slot = match a {
                NameAttribute::All => &mut f.all,
                NameAttribute::Archive => &mut f.archive,
                NameAttribute::Trash => &mut f.trash,
                _ => continue,
            };
            if slot.is_none() {
                *slot = Some(n.name().to_string());
            }
        }
    }
    let find = |want: &[&str]| names.iter().map(|n| n.name()).find(|n| want.iter().any(|w| n.eq_ignore_ascii_case(w))).map(str::to_string);
    f.archive = f.archive.or_else(|| find(&["Archive", "Archives", "INBOX.Archive"]));
    f.trash = f.trash.or_else(|| find(&["Trash", "Deleted Items", "Deleted Messages", "Bin", "INBOX.Trash"]));
    f
}

/// The folder message ids live in: Gmail's All Mail (ids survive archiving)
/// or the inbox everywhere else.
async fn home_folder(cfg: &Config, s: &mut Session) -> Result<(String, Folders), String> {
    let f = folders(s).await;
    let home = if cfg.is_gmail() { f.all.clone().unwrap_or_else(|| "[Gmail]/All Mail".into()) } else { "INBOX".into() };
    s.select(&home).await.map_err(|e| format!("Could not open {home}: {e}"))?;
    Ok((home, f))
}

/// An IMAP quoted string. Non-ASCII is dropped: servers only promise ASCII
/// in quoted strings.
fn quote(s: &str) -> String {
    let clean: String = s.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).collect();
    format!("\"{}\"", clean.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Turn the Inbox's Gmail-style query ("in:inbox is:unread from:amazon
/// invoice") into IMAP SEARCH keys for servers that don't speak Gmail.
pub fn translate_query(q: &str) -> String {
    let mut keys: Vec<String> = vec![];
    for tok in q.split_whitespace() {
        let lower = tok.to_ascii_lowercase();
        match lower.as_str() {
            "in:inbox" | "category:primary" | "in:anywhere" => continue,
            "is:unread" => keys.push("UNSEEN".into()),
            "is:read" => keys.push("SEEN".into()),
            "is:starred" => keys.push("FLAGGED".into()),
            _ => {
                if let Some(v) = tok.strip_prefix("from:") {
                    keys.push(format!("FROM {}", quote(v)));
                } else if let Some(v) = tok.strip_prefix("subject:") {
                    keys.push(format!("SUBJECT {}", quote(v)));
                } else if let Some(v) = tok.strip_prefix("to:") {
                    keys.push(format!("TO {}", quote(v)));
                } else if tok.contains(':') {
                    continue; // other Gmail operators have no IMAP twin
                } else {
                    keys.push(format!("TEXT {}", quote(tok)));
                }
            }
        }
    }
    if keys.is_empty() {
        "ALL".into()
    } else {
        keys.join(" ")
    }
}

fn search_keys(cfg: &Config, q: &str) -> String {
    if cfg.is_gmail() {
        format!("X-GM-RAW {}", quote(q))
    } else {
        translate_query(q)
    }
}

/// Newest first, and the page after `below` (a uid) when given.
fn page_of(mut uids: Vec<u32>, below: Option<u32>) -> (Vec<u32>, Option<String>) {
    uids.retain(|u| below.is_none_or(|b| *u < b));
    uids.sort_unstable_by(|a, b| b.cmp(a));
    let more = uids.len() > PAGE;
    uids.truncate(PAGE);
    let next = if more { uids.last().map(|u| u.to_string()) } else { None };
    (uids, next)
}

fn uid_set(uids: &[u32]) -> String {
    uids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

fn flags_of(f: &Fetch) -> (bool, bool) {
    use async_imap::types::Flag;
    let mut seen = false;
    let mut flagged = false;
    for fl in f.flags() {
        match fl {
            Flag::Seen => seen = true,
            Flag::Flagged => flagged = true,
            _ => {}
        }
    }
    (!seen, flagged)
}

fn date_ms(f: &Fetch, parsed: Option<&mail_parser::Message>) -> i64 {
    f.internal_date()
        .map(|d| d.timestamp_millis())
        .or_else(|| parsed.and_then(|m| m.date()).map(|d| d.to_timestamp() * 1000))
        .unwrap_or(0)
}

fn from_line(m: &mail_parser::Message) -> String {
    let Some(a) = m.from().and_then(|f| f.first()) else { return String::new() };
    match (a.name(), a.address()) {
        (Some(n), Some(e)) => format!("{n} <{e}>"),
        (None, Some(e)) => e.to_string(),
        (Some(n), None) => n.to_string(),
        (None, None) => String::new(),
    }
}

fn snippet(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(180).collect()
}

/// Plain text of a parsed message: the text part, else the HTML as text.
pub fn plain_text(m: &mail_parser::Message) -> String {
    if let Some(t) = m.body_text(0).filter(|t| !t.trim().is_empty()) {
        return t.into_owned();
    }
    match m.body_html(0) {
        Some(h) => html2text::from_read(h.as_bytes(), 120).unwrap_or_default(),
        None => String::new(),
    }
}

fn summary(account: &str, f: &Fetch) -> Option<MessageSummary> {
    let uid = f.uid?;
    let raw = f.body().or_else(|| f.header())?;
    let parsed = mail_parser::MessageParser::default().parse(raw);
    let (unread, starred) = flags_of(f);
    let m = parsed.as_ref();
    let from = m.map(from_line).unwrap_or_default();
    let (from_name, _) = split_from(&from);
    Some(MessageSummary {
        account: account.to_string(),
        id: uid.to_string(),
        thread_id: uid.to_string(),
        from_name,
        from,
        subject: m.and_then(|m| m.subject()).unwrap_or("").to_string(),
        snippet: m.map(|m| snippet(&plain_text(m))).unwrap_or_default(),
        date: date_ms(f, m),
        unread,
        starred,
        has_attachment: m.is_some_and(|m| m.attachment_count() > 0),
    })
}

/// One page of the folder view. `q` uses the Inbox's Gmail-style syntax.
pub async fn list(cfg: &Config, account: &str, q: &str, page: Option<&str>) -> Result<ListPage, String> {
    let below = page.and_then(|p| p.parse::<u32>().ok());
    let keys = search_keys(cfg, q);
    let cfg2 = cfg.clone();
    let account = account.to_string();
    with_session(cfg, move |s| {
        Box::pin(async move {
            home_folder(&cfg2, s).await?;
            let found = s.uid_search(&keys).await.map_err(|e| format!("Search failed: {e}"))?;
            let (uids, next) = page_of(found.into_iter().collect(), below);
            if uids.is_empty() {
                return Ok(ListPage { messages: vec![], next_page_token: None });
            }
            // The first 16 KB is enough for headers and a snippet.
            let stream = s
                .uid_fetch(uid_set(&uids), "(UID FLAGS INTERNALDATE BODY.PEEK[]<0.16384>)")
                .await
                .map_err(|e| format!("Could not load messages: {e}"))?;
            let fetched: Vec<Fetch> = stream.try_collect().await.map_err(|e| format!("Could not load messages: {e}"))?;
            let mut messages: Vec<MessageSummary> = fetched.iter().filter_map(|f| summary(&account, f)).collect();
            messages.sort_by_key(|m| std::cmp::Reverse(m.date));
            Ok(ListPage { messages, next_page_token: next })
        })
    })
    .await
}

fn text_to_html(t: &str) -> String {
    let esc = t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!("<pre style=\"white-space:pre-wrap;font:14px/1.5 system-ui\">{esc}</pre>")
}

fn addresses(a: Option<&mail_parser::Address>) -> String {
    let Some(a) = a else { return String::new() };
    a.iter()
        .map(|x| match (x.name(), x.address()) {
            (Some(n), Some(e)) => format!("{n} <{e}>"),
            (_, Some(e)) => e.to_string(),
            (Some(n), None) => n.to_string(),
            _ => String::new(),
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// A whole message, made safe to show. Marks it read.
pub async fn get(cfg: &Config, account: &str, id: &str) -> Result<FullMessage, String> {
    let uid: u32 = id.parse().map_err(|_| "bad message id")?;
    let cfg2 = cfg.clone();
    let account = account.to_string();
    with_session(cfg, move |s| {
        Box::pin(async move {
            home_folder(&cfg2, s).await?;
            let stream = s
                .uid_fetch(uid.to_string(), "(UID FLAGS INTERNALDATE BODY.PEEK[])")
                .await
                .map_err(|e| format!("Could not open the message: {e}"))?;
            let fetched: Vec<Fetch> = stream.try_collect().await.map_err(|e| format!("Could not open the message: {e}"))?;
            let f = fetched.iter().find(|f| f.uid == Some(uid)).ok_or("That message is gone. It may have been moved or deleted.")?;
            let summary = summary(&account, f).ok_or("That message could not be read.")?;
            let raw = f.body().unwrap_or_default();
            let m = mail_parser::MessageParser::default().parse(raw).ok_or("That message could not be read.")?;
            let text = m.body_text(0).map(|t| t.into_owned()).unwrap_or_default();
            let html = match m.body_html(0) {
                Some(h) if m.html_body_count() > 0 && !m.html_body.iter().all(|i| m.text_body.contains(i)) => sanitize(&h),
                _ => text_to_html(&text),
            };
            let attachments = m.attachments().map(|a| a.attachment_name().unwrap_or("attachment").to_string()).collect();
            if summary.unread {
                let _ = store(s, uid, "+FLAGS.SILENT (\\Seen)").await;
            }
            Ok(FullMessage { to: addresses(m.to()), cc: addresses(m.cc()), summary, html, text, attachments, web_url: String::new() })
        })
    })
    .await
}

async fn store(s: &mut Session, uid: u32, what: &str) -> Result<(), String> {
    let stream = s.uid_store(uid.to_string(), what).await.map_err(|e| e.to_string())?;
    let _: Vec<Fetch> = stream.try_collect().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// The Inbox's label changes (Gmail names) done with IMAP flags and moves.
pub async fn modify(cfg: &Config, id: &str, add: &[String], remove: &[String]) -> Result<(), String> {
    let uid: u32 = id.parse().map_err(|_| "bad message id")?;
    let (add, remove) = (add.to_vec(), remove.to_vec());
    let cfg2 = cfg.clone();
    with_session(cfg, move |s| {
        Box::pin(async move {
            let (_, folders) = home_folder(&cfg2, s).await?;
            let has = |v: &[String], l: &str| v.iter().any(|x| x == l);
            if has(&add, "UNREAD") {
                store(s, uid, "-FLAGS.SILENT (\\Seen)").await?;
            }
            if has(&remove, "UNREAD") {
                store(s, uid, "+FLAGS.SILENT (\\Seen)").await?;
            }
            if has(&add, "STARRED") {
                store(s, uid, "+FLAGS.SILENT (\\Flagged)").await?;
            }
            if has(&remove, "STARRED") {
                store(s, uid, "-FLAGS.SILENT (\\Flagged)").await?;
            }
            if has(&add, "TRASH") {
                let trash = folders.trash.clone().ok_or("This account has no Trash folder.")?;
                s.uid_mv(uid.to_string(), &trash).await.map_err(|e| format!("Could not move to {trash}: {e}"))?;
                return Ok(());
            }
            if has(&remove, "INBOX") {
                if cfg2.is_gmail() {
                    store(s, uid, "-X-GM-LABELS (\\Inbox)").await?;
                } else {
                    let archive = folders.archive.clone().ok_or("This account has no Archive folder. Make one called Archive in your mail and try again.")?;
                    s.uid_mv(uid.to_string(), &archive).await.map_err(|e| format!("Could not archive: {e}"))?;
                }
            }
            if has(&add, "INBOX") && cfg2.is_gmail() {
                store(s, uid, "+X-GM-LABELS (\\Inbox)").await?;
            }
            Ok(())
        })
    })
    .await
}

/// Unread counts for the notch: Gmail's Primary tab and the whole inbox.
pub async fn unread(cfg: &Config, account: &str) -> Unread {
    let cfg2 = cfg.clone();
    let r = with_session(cfg, move |s| {
        Box::pin(async move {
            if cfg2.is_gmail() {
                home_folder(&cfg2, s).await?;
                let primary = s.uid_search("X-GM-RAW \"in:inbox category:primary is:unread\"").await.map_err(|e| e.to_string())?.len();
                let inbox = s.uid_search("X-GM-RAW \"in:inbox is:unread\"").await.map_err(|e| e.to_string())?.len();
                Ok((primary as i64, inbox as i64))
            } else {
                s.examine("INBOX").await.map_err(|e| e.to_string())?;
                let n = s.uid_search("UNSEEN").await.map_err(|e| e.to_string())?.len() as i64;
                Ok((n, n))
            }
        })
    })
    .await;
    match r {
        Ok((primary, inbox)) => Unread { account: account.to_string(), primary, inbox, error: None },
        Err(e) => Unread { account: account.to_string(), primary: 0, inbox: 0, error: Some(e) },
    }
}

/// IMAP search for money mail since `since` (Unix seconds), built from the
/// same senders and subject words the Gmail search uses.
pub fn money_keys(cfg: &Config, since: i64) -> String {
    use crate::money::parsers::{MONEY_SENDERS, MONEY_SUBJECTS};
    let date = chrono::DateTime::from_timestamp(since, 0).unwrap_or_default().format("%d-%b-%Y").to_string();
    if cfg.is_gmail() {
        return format!("X-GM-RAW {}", quote(&format!("({}) after:{since}", crate::money::parsers::money_query())));
    }
    let terms: Vec<String> = MONEY_SENDERS
        .iter()
        .map(|s| format!("FROM {}", quote(s)))
        .chain(MONEY_SUBJECTS.iter().map(|s| format!("SUBJECT {}", quote(s))))
        .collect();
    // IMAP's OR takes two keys: fold the list into nested ORs.
    let mut it = terms.into_iter().rev();
    let mut expr = it.next().unwrap_or_else(|| "ALL".into());
    for t in it {
        expr = format!("OR {t} ({expr})");
    }
    format!("SINCE {date} ({expr})")
}

/// A message's sender, subject, body text and date, for the money parsers.
pub struct MoneyMail {
    pub id: String,
    pub from: String,
    pub subject: String,
    pub body: String,
    pub date: i64,
}

/// Money mail since `since`, skipping ids `seen` already has. At most
/// MONEY_BATCH new messages per run, newest first; the rest wait for the
/// next run (`complete` is false then). Gmail ids are Gmail's own message
/// ids (the same ones its web API uses), so switching an account between
/// Google sign-in and an app password never counts a payment twice.
pub async fn money_mail(
    cfg: &Config,
    account: &str,
    since: i64,
    seen: impl Fn(&str) -> bool + Send + 'static,
) -> Result<crate::money::Fetched, String> {
    let keys = money_keys(cfg, since);
    let cfg2 = cfg.clone();
    let account = account.to_string();
    with_session_for(cfg, MONEY_TIMEOUT, move |s| {
        Box::pin(async move {
            home_folder(&cfg2, s).await?;
            let mut uids: Vec<u32> = s.uid_search(&keys).await.map_err(|e| format!("Search failed: {e}"))?.into_iter().collect();
            uids.sort_unstable_by(|a, b| b.cmp(a));
            let mut ids: std::collections::HashMap<u32, String> = uids.iter().map(|u| (*u, format!("imap:{account}:{u}"))).collect();
            if cfg2.is_gmail() {
                for chunk in uids.chunks(500) {
                    let stream = s.uid_fetch(uid_set(chunk), "(UID X-GM-MSGID)").await.map_err(|e| format!("Could not load messages: {e}"))?;
                    let fetched: Vec<Fetch> = stream.try_collect().await.map_err(|e| format!("Could not load messages: {e}"))?;
                    for f in &fetched {
                        if let (Some(uid), Some(gid)) = (f.uid, f.gmail_msg_id()) {
                            ids.insert(uid, format!("{gid:x}"));
                        }
                    }
                }
            }
            // Drop seen mail before capping, so a backlog bigger than one
            // batch keeps moving forward.
            let mut fresh: Vec<u32> = uids.into_iter().filter(|u| !seen(&ids[u])).collect();
            let capped = fresh.len() > MONEY_BATCH;
            fresh.truncate(MONEY_BATCH);
            let scanned = fresh.len();
            let mut out = vec![];
            for chunk in fresh.chunks(50) {
                let stream = s
                    .uid_fetch(uid_set(chunk), "(UID INTERNALDATE BODY.PEEK[]<0.200000>)")
                    .await
                    .map_err(|e| format!("Could not load messages: {e}"))?;
                let fetched: Vec<Fetch> = stream.try_collect().await.map_err(|e| format!("Could not load messages: {e}"))?;
                for f in &fetched {
                    let (Some(uid), Some(raw)) = (f.uid, f.body()) else { continue };
                    let Some(id) = ids.get(&uid).cloned() else { continue };
                    let Some(m) = mail_parser::MessageParser::default().parse(raw) else { continue };
                    out.push(MoneyMail {
                        id,
                        from: from_line(&m),
                        subject: m.subject().unwrap_or("").to_string(),
                        body: plain_text(&m),
                        date: date_ms(f, Some(&m)) / 1000,
                    });
                }
            }
            Ok(crate::money::Fetched { scanned, mails: out, complete: !capped })
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    /// Against a real local bridge-like server (self-signed cert, STARTTLS):
    /// ARU_LOCAL_IMAP_PORT=1143 ARU_LOCAL_IMAP_PASS=... cargo test local_bridge -- --ignored
    #[tokio::test]
    #[ignore]
    async fn local_bridge_starttls() {
        let port: u16 = std::env::var("ARU_LOCAL_IMAP_PORT").unwrap().parse().unwrap();
        let password = std::env::var("ARU_LOCAL_IMAP_PASS").unwrap();
        let cfg = Config { host: "127.0.0.1".into(), port, user: "me@proton.me".into(), password };
        verify(&cfg).await.unwrap();
        let bad = Config { password: "wrong".into(), ..cfg };
        assert!(verify(&bad).await.is_err());
    }

    #[test]
    fn local_hosts() {
        assert!(is_local("127.0.0.1") && is_local("LOCALHOST") && is_local("::1"));
        assert!(!is_local("imap.gmail.com") && !is_local("127.0.0.2.evil.com"));
    }

    use super::*;

    #[test]
    fn servers() {
        assert_eq!(server_for("A@Gmail.com"), ("imap.gmail.com".into(), 993));
        assert_eq!(server_for("x@zohomail.in"), ("imap.zoho.in".into(), 993));
        assert_eq!(server_for("x@me.com").0, "imap.mail.me.com");
        assert_eq!(server_for("x@company.io"), ("imap.company.io".into(), 993));
        assert_eq!(server_for("x@proton.me"), ("127.0.0.1".into(), 1143));
        assert_eq!(app_password_url("a@gmail.com"), Some("https://myaccount.google.com/apppasswords"));
        assert_eq!(app_password_url("a@company.io"), None);
    }

    #[test]
    fn app_passwords() {
        assert_eq!(clean_password("imap.gmail.com", " abcd efgh ijkl mnop "), "abcdefghijklmnop");
        assert_eq!(clean_password("imap.company.io", "my secret pw"), "my secret pw");
        assert!(looks_like_app_password("abcd efgh ijkl mnop"));
        assert!(looks_like_app_password("abcdefghijklmnop"));
        assert!(looks_like_app_password("abcd-efgh-ijkl-mnop"));
        assert!(!looks_like_app_password("hello world"));
        assert!(!looks_like_app_password("https://example.com/abcdefghijklmn"));
        assert!(!looks_like_app_password("abcdefgh ijklmnop"));
    }

    #[test]
    fn query_translation() {
        assert_eq!(translate_query("in:inbox category:primary"), "ALL");
        assert_eq!(translate_query("in:inbox is:unread"), "UNSEEN");
        assert_eq!(translate_query("is:starred"), "FLAGGED");
        assert_eq!(translate_query("in:inbox from:amazon invoice"), "FROM \"amazon\" TEXT \"invoice\"");
        assert_eq!(translate_query("say \"hi\" newer_than:2d"), "TEXT \"say\" TEXT \"\\\"hi\\\"\"");
        assert_eq!(quote("₹ back\\slash"), "\" back\\\\slash\"");
    }

    #[test]
    fn gmail_uses_its_own_search() {
        let g = Config { host: "imap.gmail.com".into(), port: 993, user: "a@gmail.com".into(), password: "x".into() };
        assert_eq!(search_keys(&g, "in:inbox category:primary"), "X-GM-RAW \"in:inbox category:primary\"");
        let k = money_keys(&g, 1_700_000_000);
        assert!(k.starts_with("X-GM-RAW \"(from:("), "{k}");
        assert!(k.ends_with("after:1700000000\""));
    }

    #[test]
    fn money_search_for_other_servers() {
        let z = Config { host: "imap.zoho.in".into(), port: 993, user: "a@zohomail.in".into(), password: "x".into() };
        let k = money_keys(&z, 1_700_000_000);
        assert!(k.starts_with("SINCE 14-Nov-2023 (OR FROM \"famapp.in\" (OR FROM"), "{k}");
        assert!(k.contains("SUBJECT \"order confirmation\""));
        assert_eq!(k.matches('(').count(), k.matches(')').count());
    }

    #[test]
    fn paging_newest_first() {
        let uids: Vec<u32> = (1..=60).collect();
        let (p1, next) = page_of(uids.clone(), None);
        assert_eq!(p1.first(), Some(&60));
        assert_eq!(p1.len(), 25);
        assert_eq!(next.as_deref(), Some("36"));
        let (p3, next3) = page_of(uids, Some(11));
        assert_eq!(p3, (1..=10).rev().collect::<Vec<_>>());
        assert_eq!(next3, None);
    }

    #[test]
    fn parses_a_message_summary_fields() {
        let raw = b"From: \"Shop\" <orders@shop.example>\r\nTo: me@example.com\r\nSubject: Your receipt\r\nDate: Thu, 03 Dec 2026 10:00:00 +0000\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nTotal: \xe2\x82\xb9470.82\r\nThanks!\r\n";
        let m = mail_parser::MessageParser::default().parse(&raw[..]).unwrap();
        assert_eq!(from_line(&m), "Shop <orders@shop.example>");
        assert_eq!(m.subject(), Some("Your receipt"));
        assert!(plain_text(&m).contains("₹470.82"));
        assert_eq!(snippet(&plain_text(&m)), "Total: ₹470.82 Thanks!");
    }

    #[test]
    fn html_only_mail_becomes_text() {
        let raw = b"From: a@b.c\r\nSubject: x\r\nContent-Type: text/html\r\n\r\n<p>Paid <b>Rs. 50</b></p>";
        let m = mail_parser::MessageParser::default().parse(&raw[..]).unwrap();
        assert!(plain_text(&m).contains("Rs. 50"));
    }
}
