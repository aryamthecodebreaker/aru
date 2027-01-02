//! Mail over IMAP with an app password: Gmail, Zoho, iCloud, Yahoo,
//! Fastmail and any other IMAP server. No Google Cloud project, no API keys.
//!
//! Every call opens a short TLS session, does its work and logs out, so a
//! dropped connection never leaves Aru stuck. Gmail gets two extras: its
//! own search syntax (X-GM-RAW), so Primary, Starred and the money search
//! behave exactly like the Gmail website, and "All Mail" as the folder, so
//! archiving keeps message ids stable.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use async_imap::imap_proto::{BodyStructure, MessageSection, SectionPath};
use async_imap::types::{Fetch, NameAttribute};
use mail_parser::MimeHeaders;
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use async_imap::types::Mailbox;
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

use crate::google::gmail::{sanitize, split_from, FullMessage, ListPage, MessageSummary, Unread};

type Session = async_imap::Session<TlsStream<TcpStream>>;

/// What a session runs over: TLS in the app, memory in the tests.
trait Stream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + std::fmt::Debug {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + std::fmt::Debug> Stream for T {}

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
    /// The certificate of a mail bridge on this PC (SHA-256), kept from the
    /// first sign-in. Accounts added before Aru kept it get it at the next one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cert: Option<String>,
}

impl Config {
    pub fn is_gmail(&self) -> bool {
        self.host.eq_ignore_ascii_case("imap.gmail.com")
    }
}

/// IMAP server for well-known mail domains; anything else guesses
/// `imap.<domain>` (`mail::discover` looks further, over the network).
#[cfg(test)]
pub fn server_for(email: &str) -> (String, u16) {
    let domain = domain_of(email);
    known_server(&domain).unwrap_or_else(|| (format!("imap.{domain}"), 993))
}

pub fn domain_of(email: &str) -> String {
    email.trim().rsplit_once('@').map(|(_, d)| d.trim().trim_end_matches('.').to_ascii_lowercase()).unwrap_or_default()
}

/// The IMAP server for a mail domain Aru knows by name.
pub fn known_server(domain: &str) -> Option<(String, u16)> {
    let first = domain.split('.').next().unwrap_or("");
    let host = match domain {
        "gmail.com" | "googlemail.com" => "imap.gmail.com",
        "zoho.com" | "zohomail.com" => "imap.zoho.com",
        "zoho.in" | "zohomail.in" => "imap.zoho.in",
        "zoho.eu" | "zohomail.eu" => "imap.zoho.eu",
        "zoho.com.au" | "zohomail.com.au" => "imap.zoho.com.au",
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com",
        "ymail.com" | "rocketmail.com" => "imap.mail.yahoo.com",
        "aol.com" | "aim.com" => "imap.aol.com",
        "fastmail.com" | "fastmail.fm" => "imap.fastmail.com",
        "gmx.com" | "gmx.net" | "gmx.de" | "gmx.at" | "gmx.ch" => "imap.gmx.com",
        "mail.com" => "imap.mail.com",
        "proton.me" | "protonmail.com" | "pm.me" => "127.0.0.1",
        "yandex.com" | "yandex.ru" | "ya.ru" => "imap.yandex.com",
        "outlook.com" | "msn.com" | "passport.com" => "outlook.office365.com",
        _ if first == "yahoo" => "imap.mail.yahoo.com",
        _ if first == "hotmail" || first == "live" || first == "outlook" => "outlook.office365.com",
        _ => return None,
    };
    // Proton only speaks IMAP through its Bridge app on this computer.
    let port = if host == "127.0.0.1" { 1143 } else { 993 };
    Some((host.to_string(), port))
}

/// Where to make an app password for an account on `host`. Google gets
/// the address as a hint, so the right account opens when several are
/// signed in to the browser.
pub fn app_password_url(host: &str, email: &str) -> Option<String> {
    Some(match host {
        "imap.gmail.com" => format!("https://myaccount.google.com/apppasswords?authuser={}", email.trim().replace('@', "%40").replace('+', "%2B")),
        "imap.zoho.com" | "imap.zoho.in" | "imap.zoho.eu" | "imap.zoho.com.au" => "https://accounts.zoho.com/home#security/app_password".into(),
        "imap.mail.me.com" => "https://account.apple.com/account/manage".into(),
        "imap.mail.yahoo.com" => "https://login.yahoo.com/myaccount/security/app-password".into(),
        "imap.fastmail.com" => "https://app.fastmail.com/settings/security/apps".into(),
        "imap.aol.com" => "https://login.aol.com/account/security/app-passwords".into(),
        "imap.yandex.com" => "https://id.yandex.com/security/app-passwords".into(),
        _ => return None,
    })
}

/// Characters that ride along when a password is copied from a web page
/// but are never part of it: zero-width spaces, joiners, soft hyphens and
/// the byte-order mark.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}' | '\u{00AD}')
}

/// Strip what copying adds: invisible characters, surrounding quotes and
/// spaces. Google, Yahoo and AOL show app passwords as four groups of four
/// letters ("abcd efgh ijkl mnop") but want them without the spaces, so
/// those spaces go too. Any other password is kept exactly as typed.
pub fn clean_password(host: &str, pw: &str) -> String {
    let visible: String = pw.chars().filter(|c| !invisible(*c)).collect();
    let mut t = visible.trim();
    // "abcd efgh ijkl mnop" copied with the quotes around it.
    let inner = t.trim_matches(['"', '\'', '“', '”', '‘', '’']);
    if inner.len() < t.len() && looks_like_app_password(inner) {
        t = inner;
    }
    let squashed: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let grouped = squashed.len() == 16 && squashed.chars().all(|c| c.is_ascii_alphabetic());
    if host.eq_ignore_ascii_case("imap.gmail.com") || grouped {
        squashed
    } else {
        t.to_string()
    }
}

/// True when clipboard text looks like a freshly made app password, so the
/// setup screen can fill it in by itself.
pub fn looks_like_app_password(text: &str) -> bool {
    let visible: String = text.chars().filter(|c| !invisible(*c)).collect();
    let t = visible.trim();
    // Browsers copy the gaps between groups as spaces, non-breaking spaces
    // or tabs depending on the page.
    let groups: Vec<&str> = t.split(|c: char| c.is_whitespace()).filter(|g| !g.is_empty()).collect();
    let squashed: String = groups.concat();
    let google_style = squashed.len() == 16 && squashed.chars().all(|c| c.is_ascii_lowercase()) && (groups.len() == 1 || groups.iter().all(|g| g.len() == 4));
    // Apple: four groups of four letters joined by dashes.
    let dashed = t.len() == 19 && t.split('-').count() == 4 && t.split('-').all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_alphanumeric()));
    google_style || dashed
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

/// What the bridge check says when another certificate answers. `open` looks for it.
const OTHER_CERT: &str = "not the certificate this account was added with";

fn fingerprint(cert: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(cert).iter().map(|b| format!("{b:02x}")).collect()
}

/// TLS for a local bridge, which signs its own certificate, so nobody vouches
/// for it: Aru remembers the one from the first sign-in and takes no other.
/// Only ever for a loopback address (see `is_local`).
fn tls_local(known: Option<String>) -> TlsConnector {
    use tokio_rustls::rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use tokio_rustls::rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
    use tokio_rustls::rustls::pki_types::{CertificateDer, UnixTime};
    use tokio_rustls::rustls::{DigitallySignedStruct, Error, SignatureScheme};

    #[derive(Debug)]
    struct LocalBridge(Arc<CryptoProvider>, Option<String>);
    impl ServerCertVerifier for LocalBridge {
        fn verify_server_cert(&self, cert: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, Error> {
            match &self.1 {
                Some(known) if *known != fingerprint(cert) => Err(Error::General(OTHER_CERT.into())),
                _ => Ok(ServerCertVerified::assertion()),
            }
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
        .with_custom_certificate_verifier(Arc::new(LocalBridge(provider, known)))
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

/// The words the server sent with its refusal. async-imap reports it as
/// `no response: code: Some(AuthenticationFailed), info: Some("…")`, which
/// is no use to anyone, so pull out the server's own sentence.
fn server_words(raw: &str) -> String {
    let words = raw
        .split_once("info: Some(\"")
        .and_then(|(_, rest)| rest.rsplit_once("\")"))
        .map(|(w, _)| w.replace("\\\"", "\"").replace("\\\\", "\\"))
        .unwrap_or_else(|| raw.to_string());
    let words = words.trim().trim_end_matches(" (Failure)").trim();
    let words: String = words.chars().take(200).collect();
    if words.is_empty() { raw.chars().take(200).collect() } else { words }
}

/// The provider's name, for messages.
pub fn provider_name(host: &str) -> Option<&'static str> {
    let h = host.to_ascii_lowercase();
    Some(match () {
        _ if h == "imap.gmail.com" => "Google",
        _ if h.starts_with("imap.zoho.") => "Zoho",
        _ if h == "imap.mail.me.com" => "iCloud",
        _ if h == "imap.mail.yahoo.com" => "Yahoo",
        _ if h == "imap.aol.com" => "AOL",
        _ if h == "imap.fastmail.com" => "Fastmail",
        _ if h.starts_with("imap.gmx.") => "GMX",
        _ if h == "imap.mail.com" => "mail.com",
        _ if h.starts_with("imap.yandex.") => "Yandex",
        _ if is_microsoft_host(&h) => "Microsoft",
        _ if is_local(&h) => "Proton Mail Bridge",
        _ => return None,
    })
}

pub fn is_microsoft_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    ["outlook.com", "office365.com", "hotmail.com", "live.com", "outlook.office.com"].iter().any(|d| h == *d || h.ends_with(&format!(".{d}")))
}

/// Shown before anyone wastes time making a password Microsoft won't take.
pub const MICROSOFT_NO: &str = "Microsoft no longer lets apps sign in to Outlook, Hotmail or Microsoft 365 mail with a password, so Aru can't read this inbox yet. Gmail, iCloud, Yahoo, Zoho and Fastmail all work.";

fn friendly_login_error(cfg: &Config, raw: &str) -> String {
    let said = server_words(raw);
    let l = raw.to_ascii_lowercase();
    let host = cfg.host.to_ascii_lowercase();
    let who = provider_name(&host).unwrap_or("Your mail server");

    if l.contains("basic authentication is disabled") || l.contains("logindisabled") || is_microsoft_host(&host) {
        return MICROSOFT_NO.into();
    }
    if l.contains("web login required") || l.contains("log in via your web browser") || l.contains("please log in via") {
        return "Google paused this sign-in to check it was you. Open Gmail in your browser, confirm it was you if Google asks, then press Connect again.".into();
    }
    if l.contains("too many") || l.contains("[unavailable]") || l.contains("try again later") || l.contains("temporarily") || l.contains("[inuse]") {
        return format!("{who} is busy or limiting sign-ins right now. Wait a minute and press Connect again.");
    }
    let imap_off = l.contains("imap is disabled")
        || l.contains("imap access is disabled")
        || l.contains("not enabled for imap")
        || l.contains("enable imap")
        || l.contains("imap is not enabled")
        || l.contains("imap access")
        || (l.contains("imap") && (l.contains("disabled") || l.contains("not enabled")));
    let refused = l.contains("authenticationfailed")
        || l.contains("invalid credentials")
        || l.contains("authentication failed")
        || l.contains("login failed")
        || l.contains("incorrect username")
        || l.contains("incorrect password")
        || l.contains("invalid login")
        || l.contains("application-specific password")
        || l.contains("app password");
    if imap_off && !host.starts_with("imap.yandex.") {
        return match who {
            "Zoho" => "IMAP is turned off for this Zoho account. In Zoho Mail open Settings, Mail Accounts, IMAP Access, turn it on, then press Connect again.".into(),
            _ => format!("IMAP is turned off for this account. Turn on IMAP access in your {who} mail settings, then press Connect again."),
        };
    }
    if refused || imap_off {
        return match who {
            "Google" if !cfg.password.is_empty() && !is_google_app_password(&cfg.password) => format!(
                "Google didn't accept that because it isn't an app password. Gmail never takes your normal password in apps. Press Get an app password (turn on 2-Step Verification first if Google says the setting isn't available), make one while signed in as {}, and copy the 16 letters.",
                cfg.user
            ),
            "Google" => format!(
                "Google didn't accept that app password. It must be made while signed in as {}: press Get an app password, check that account is the one shown at the top right, then make a new one and copy the 16 letters. Changing your Google password cancels old app passwords.",
                cfg.user
            ),
            "iCloud" => "Apple didn't accept that password. Aru needs an app-specific password, not your Apple Account password: account.apple.com, Sign-In and Security, App-Specific Passwords.".into(),
            "Yahoo" | "AOL" => format!("{who} didn't accept that password. Aru needs an app password, not your normal one: Account security, then Generate app password."),
            "Zoho" => "Zoho didn't accept that password. If your account has two-factor sign-in, Aru needs an app password from Zoho Accounts, Security, App Passwords. Also check IMAP Access is on in Zoho Mail settings.".into(),
            "Fastmail" => "Fastmail didn't accept that password. Aru needs an app password with IMAP access: Settings, Privacy & Security, Manage app passwords.".into(),
            "Yandex" => "Yandex didn't accept that password. Aru needs an app password for Mail (id.yandex.com, Security, App passwords), and IMAP turned on in Yandex Mail settings.".into(),
            "Proton Mail Bridge" => "Proton Mail Bridge didn't accept that password. Use the password Bridge shows for this account, not your Proton password.".into(),
            _ => "Your mail server didn't accept that email and password. Many providers need an app password from the account's security settings rather than your normal password.".into(),
        };
    }
    format!("{who} didn't let Aru sign in. It said: \"{said}\"")
}

/// Google app passwords are exactly 16 letters once the spaces are gone.
fn is_google_app_password(pw: &str) -> bool {
    pw.len() == 16 && pw.chars().all(|c| c.is_ascii_alphabetic())
}

/// SASL PLAIN (RFC 4616): "\0user\0password".
struct Plain<'a> {
    user: &'a str,
    password: &'a str,
}

impl async_imap::Authenticator for Plain<'_> {
    type Response = Vec<u8>;
    fn process(&mut self, _: &[u8]) -> Vec<u8> {
        format!("\0{}\0{}", self.user, self.password).into_bytes()
    }
}

/// Signs in. Also answers with a local bridge's certificate.
async fn open(cfg: &Config) -> Result<(Session, Option<String>), String> {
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
        let connector = if local { tls_local(cfg.cert.clone()) } else { tls() };
        let stream = connector.connect(name, tcp).await.map_err(|e| {
            let e = e.to_string();
            if e.contains(OTHER_CERT) {
                return "Something other than the Proton Mail Bridge you added answered, so Aru didn't send your password. If you reinstalled or reset Bridge, add this account again in Settings.".to_string();
            }
            format!("Secure connection to {} failed: {e}", cfg.host)
        })?;
        let cert = if local { stream.get_ref().1.peer_certificates().and_then(|c| c.first()).map(|c| fingerprint(c)) } else { None };
        let mut client = async_imap::Client::new(stream);
        // After STARTTLS the server doesn't greet again.
        if !upgrade {
            client
                .read_response()
                .await
                .map_err(|e| format!("No greeting from {}: {e}", cfg.host))?
                .ok_or_else(|| format!("{} closed the connection.", cfg.host))?;
        }
        let raw = match client.login(&cfg.user, &cfg.password).await {
            Ok(session) => return Ok((session, cert)),
            // LOGIN can't carry non-ASCII passwords on every server, and a
            // few servers reject LOGIN outright: try SASL PLAIN once.
            Err((e, client)) if !cfg.password.is_ascii() || matches!(e, async_imap::error::Error::Bad(_)) => {
                match client.authenticate("PLAIN", Plain { user: &cfg.user, password: &cfg.password }).await {
                    Ok(session) => return Ok((session, cert)),
                    Err((e2, _)) => format!("{e} / {e2}"),
                }
            }
            Err((e, _)) => e.to_string(),
        };
        // The server's own words go to aru.log (never the password), so a
        // report of a failed sign-in can be traced.
        crate::life::log(&format!("Mail sign-in to {}:{} refused: {}", cfg.host, cfg.port, server_words(&raw)));
        Err(friendly_login_error(cfg, &raw))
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
    let (mut s, cert) = open(cfg).await?;
    if let Some(cert) = cert.filter(|_| cfg.cert.is_none()) {
        super::keep_cert(cfg, cert);
    }
    let r = tokio::time::timeout(limit, f(&mut s)).await.unwrap_or_else(|_| Err("The mail server took too long to answer.".into()));
    close(s).await;
    r
}

/// Log in and open the inbox: used to check an account before saving it.
/// Answers with the certificate to save for a local bridge.
pub async fn verify(cfg: &Config) -> Result<Option<String>, String> {
    let (mut s, cert) = open(cfg).await?;
    let inbox = tokio::time::timeout(TIMEOUT, s.select("INBOX")).await;
    close(s).await;
    inbox.map_err(|_| "The mail server took too long to answer.".to_string())?.map_err(|e| format!("Signed in, but the inbox could not be opened: {e}"))?;
    Ok(cert)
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
/// or the inbox everywhere else. Returned as the server described it.
async fn home_folder(cfg: &Config, s: &mut Session) -> Result<(Mailbox, Folders), String> {
    let f = folders(s).await;
    let home = if cfg.is_gmail() { f.all.clone().unwrap_or_else(|| "[Gmail]/All Mail".into()) } else { "INBOX".into() };
    let mailbox = s.select(&home).await.map_err(|e| format!("Could not open {home}: {e}"))?;
    Ok((mailbox, f))
}

/// Text for a search: an IMAP quoted string, or a literal (its length, then
/// the bytes on a new line) when it isn't all English letters, which servers
/// needn't take in quotes. `search` sends either.
fn quote(s: &str) -> String {
    let clean: String = s.chars().filter(|c| !c.is_control()).collect();
    if !clean.is_ascii() {
        return format!("{{{}}}\r\n{clean}", clean.len());
    }
    format!("\"{}\"", clean.replace('\\', "\\\\").replace('"', "\\\""))
}

/// UID SEARCH. After each literal's length the server says to go on, or that
/// it can't search in these letters.
async fn search<T: Wire>(s: &mut async_imap::Session<T>, keys: &str) -> Result<HashSet<u32>, String> {
    use async_imap::imap_proto::{MailboxDatum, Response, Status};
    let failed = |e: &dyn std::fmt::Display| format!("Search failed: {e}");
    if keys.is_ascii() {
        return s.uid_search(keys).await.map_err(|e| failed(&e));
    }
    let mut lines = keys.split("\r\n");
    let first = format!("UID SEARCH CHARSET UTF-8 {}", lines.next().unwrap_or_default());
    let id = s.run_command(first).await.map_err(|e| failed(&e))?;
    let mut found = HashSet::new();
    while let Some(answer) = s.read_response().await.map_err(|e| failed(&e))? {
        match answer.parsed() {
            Response::Continue { .. } => {
                let line = lines.next().ok_or("Search failed: the server asked for more than there is")?;
                s.run_command_untagged(line).await.map_err(|e| failed(&e))?;
            }
            Response::MailboxData(MailboxDatum::Search(ids)) => found.extend(ids),
            Response::Done { tag, status, .. } if *tag == id => {
                return match status {
                    Status::Ok => Ok(found),
                    _ => Err("This mail server can only search in English letters.".into()),
                };
            }
            _ => {}
        }
    }
    Err("Search failed: the connection was lost".into())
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
                // `lower` only changes ASCII letters, so it splits where `tok` does.
                match lower.split_once(':').map(|(op, _)| (op, &tok[op.len() + 1..])) {
                    Some(("from", v)) => keys.push(format!("FROM {}", quote(v))),
                    Some(("subject", v)) => keys.push(format!("SUBJECT {}", quote(v))),
                    Some(("to", v)) => keys.push(format!("TO {}", quote(v))),
                    Some(_) => continue, // other Gmail operators have no IMAP twin
                    None => keys.push(format!("TEXT {}", quote(tok))),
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
fn page_of(mut uids: Vec<u32>, below: Option<u32>, max: usize) -> (Vec<u32>, Option<String>) {
    uids.retain(|u| below.is_none_or(|b| *u < b));
    uids.sort_unstable_by(|a, b| b.cmp(a));
    let more = uids.len() > max;
    uids.truncate(max);
    let next = if more { uids.last().map(|u| u.to_string()) } else { None };
    (uids, next)
}

/// What a session runs over: TLS in the app, a plain socket in the tests.
trait Wire: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + std::fmt::Debug {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + std::fmt::Debug> Wire for T {}

/// A folder with no more mail than this is searched whole.
const BIG_FOLDER: u32 = 10_000;
/// About how many of the newest mails a search of a bigger one covers first.
const NEWEST: u32 = 2_000;

/// Search for one page. The server answers with the id of every match, over a
/// megabyte in a big folder, so there the newest mail is searched first, and
/// the rest only if that doesn't fill the page. The page is the same as from
/// searching the whole folder.
async fn search_page<T: Wire>(s: &mut async_imap::Session<T>, mailbox: &Mailbox, keys: &str, below: Option<u32>, max: usize) -> Result<(Vec<u32>, Option<String>), String> {
    let newest = mailbox.uid_next.map_or(0, |n| n.saturating_sub(1));
    // Ids only grow, so a folder can't hold more mail than its newest id. A
    // server that says otherwise, or doesn't say, is searched whole.
    if mailbox.exists > BIG_FOLDER && newest >= mailbox.exists {
        let top = below.map_or(newest, |b| newest.min(b.saturating_sub(1)));
        // Deleted mail leaves gaps, so the range is wider where ids are sparse.
        let low = top.saturating_sub(newest / mailbox.exists * NEWEST) + 1;
        if low > 1 {
            // No upper end on the first page, so mail that just came in counts.
            let end = if top == newest { "*".to_string() } else { top.to_string() };
            let found = search(s, &format!("UID {low}:{end} {keys}")).await?;
            // "low:*" always includes the newest mail, even when its id is
            // below `low`: only ids inside the range count towards a full page.
            if found.iter().filter(|u| **u >= low && below.is_none_or(|b| **u < b)).count() > max {
                return Ok(page_of(found.into_iter().collect(), below, max));
            }
            // Too few, or nothing because the server won't search by id.
        }
    }
    let found = search(s, keys).await?;
    Ok(page_of(found.into_iter().collect(), below, max))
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

/// How much of each message a list reads: enough for headers and a snippet.
const LIST_BYTES: usize = 16_384;

/// Whether to show the paper clip, going by the first `read` bytes. Files come
/// after the text, so in a longer message they can start past what was read:
/// there, "multipart/mixed" is how mail apps send text with files.
fn has_attachment(m: &mail_parser::Message, read: usize) -> bool {
    use mail_parser::MimeHeaders;
    m.attachment_count() > 0 || (read >= LIST_BYTES && m.is_content_type("multipart", "mixed"))
}

fn summary(account: &str, f: &Fetch) -> Option<MessageSummary> {
    let raw = f.body().or_else(|| f.header())?;
    summary_of(account, f, raw, raw.len())
}

/// `read` is how many bytes of the message `raw` stands for.
fn summary_of(account: &str, f: &Fetch, raw: &[u8], read: usize) -> Option<MessageSummary> {
    let uid = f.uid?;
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
        has_attachment: m.is_some_and(|m| has_attachment(m, read)),
    })
}

/// One page of up to `max` messages of the folder view. `q` uses the Inbox's Gmail-style syntax.
pub async fn list(cfg: &Config, account: &str, q: &str, page: Option<&str>, max: usize) -> Result<ListPage, String> {
    let below = page.and_then(|p| p.parse::<u32>().ok());
    let keys = search_keys(cfg, q);
    let cfg2 = cfg.clone();
    let account = account.to_string();
    with_session(cfg, move |s| {
        Box::pin(async move {
            let (mut mailbox, _) = home_folder(&cfg2, s).await?;
            if cfg2.is_gmail() {
                // Gmail's own search is always asked about the whole folder.
                mailbox = Mailbox::default();
            }
            let (uids, next) = search_page(s, &mailbox, &keys, below, max).await?;
            if uids.is_empty() {
                return Ok(ListPage { messages: vec![], next_page_token: None });
            }
            let stream = s
                .uid_fetch(uid_set(&uids), format!("(UID FLAGS INTERNALDATE BODY.PEEK[]<0.{LIST_BYTES}>)"))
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

/// Opening a message reads this much first. Most mail fits, so it opens in
/// one request; only a longer one is worth asking the server about its parts.
const OPEN_BYTES: usize = 150_000;
/// Files smaller than this together are not worth leaving behind.
const SKIP_BYTES: u64 = 100_000;
/// How long a server may take to describe a message before Aru stops asking.
const STRUCTURE_TIMEOUT: Duration = Duration::from_secs(10);
/// A message in more parts than this is downloaded whole.
const MAX_PARTS: usize = 60;

#[derive(PartialEq, Clone, Copy, Debug)]
enum Kind {
    Multipart,
    /// Text that may be the message itself: downloaded.
    Text,
    /// Everything else: only its headers (so its name) are downloaded.
    File,
}

/// One part of a message, numbered as IMAP does: "2.1" is `[2, 1]`.
type Part = (Vec<u32>, Kind);

/// The parts of a message in the order they come, and how many bytes the files add up to. None for
/// anything out of the ordinary: that message is downloaded whole.
fn parts_of(b: &BodyStructure) -> Option<(Vec<Part>, u64)> {
    fn walk(b: &BodyStructure, path: Vec<u32>, out: &mut Vec<Part>, skipped: &mut u64) -> Option<()> {
        let is = |s: &str, any: &[&str]| any.iter().any(|a| s.eq_ignore_ascii_case(a));
        if out.len() >= MAX_PARTS {
            return None;
        }
        match b {
            BodyStructure::Multipart { common, bodies, .. } => {
                if !is(&common.ty.subtype, &["mixed", "alternative", "related"]) {
                    return None; // signed, encrypted, a bounce...
                }
                out.push((path.clone(), Kind::Multipart));
                for (i, b) in bodies.iter().enumerate() {
                    walk(b, [&path[..], &[i as u32 + 1]].concat(), out, skipped)?;
                }
            }
            BodyStructure::Text { common, other, .. } | BodyStructure::Basic { common, other, .. } => {
                if is(&common.ty.ty, &["message", "multipart"]) || is(&common.ty.subtype, &["ms-tnef", "pkcs7-mime", "x-pkcs7-mime"]) {
                    return None;
                }
                let attached = common.disposition.as_ref().is_some_and(|d| is(&d.ty, &["attachment"]));
                let text = is(&common.ty.ty, &["text"]) && is(&common.ty.subtype, &["plain", "html"]) && !attached;
                if !text {
                    *skipped += u64::from(other.octets);
                }
                out.push((path, if text { Kind::Text } else { Kind::File }));
            }
            BodyStructure::Message { .. } => return None,
        }
        Some(())
    }
    let (mut out, mut skipped) = (vec![], 0);
    walk(b, vec![], &mut out, &mut skipped)?;
    (out[0].1 == Kind::Multipart).then_some((out, skipped))
}

fn boundary_of(headers: &[u8]) -> Option<String> {
    let m = mail_parser::MessageParser::default().parse_headers(headers)?;
    m.content_type()?.attribute("boundary").map(str::to_string)
}

/// The message put back together from its headers and the parts that were
/// downloaded, its files left empty. Reading this gives the same text, names
/// and addresses as reading the whole message, because the same code does it.
/// None when it does not add up.
fn without_files<'a>(head: &[u8], parts: &[Part], section: impl Fn(SectionPath) -> Option<&'a [u8]>) -> Option<Vec<u8>> {
    let mut raw = head.to_vec();
    let mut open = vec![boundary_of(head)?];
    for (path, kind) in &parts[1..] {
        while open.len() > path.len() {
            raw.extend(format!("\r\n--{}--\r\n", open.pop()?).bytes());
        }
        raw.extend(format!("\r\n--{}\r\n", open.last()?).bytes());
        let mime = section(SectionPath::Part(path.clone(), Some(MessageSection::Mime)))?.trim_ascii_end();
        raw.extend(mime);
        raw.extend(if mime.is_empty() { &b"\r\n"[..] } else { b"\r\n\r\n" });
        match kind {
            Kind::Multipart => open.push(boundary_of(&[mime, b"\r\n\r\n"].concat())?),
            Kind::Text => raw.extend(section(SectionPath::Part(path.clone(), None))?),
            Kind::File => {}
        }
    }
    while let Some(b) = open.pop() {
        raw.extend(format!("\r\n--{b}--\r\n").bytes());
    }
    // Same number of parts, and what is shown is text that was downloaded.
    let m = mail_parser::MessageParser::default().parse(&raw)?;
    let shown = [m.text_body.first(), m.html_body.first()];
    let ok = m.parts.len() == parts.len()
        && shown.iter().flatten().all(|i| parts[**i as usize].1 == Kind::Text)
        && shown.iter().flatten().any(|i| m.part(**i).and_then(|p| p.text_contents()).is_some_and(|t| !t.trim().is_empty()));
    ok.then_some(raw)
}

/// What `without_files` makes of message `uid`, given its first bytes.
/// Ok(None): download it whole. Err: the server's answer could not be read,
/// or never ended, and nothing more can be on this connection.
async fn text_only<T: Stream>(s: &mut async_imap::Session<T>, uid: u32, start: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let Some(end) = start.windows(4).position(|w| w == b"\r\n\r\n") else { return Ok(None) };
    let ask = async { s.uid_fetch(uid.to_string(), "(UID BODYSTRUCTURE)").await?.try_collect::<Vec<Fetch>>().await };
    let fetched = tokio::time::timeout(STRUCTURE_TIMEOUT, ask).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let structure = fetched.iter().filter(|f| f.uid == Some(uid)).find_map(|f| f.bodystructure());
    let Some((parts, skipped)) = structure.and_then(parts_of) else { return Ok(None) };
    if skipped < SKIP_BYTES {
        return Ok(None);
    }
    let mut want = String::from("(UID");
    for (path, kind) in &parts[1..] {
        let n = path.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
        want += &format!(" BODY.PEEK[{n}.MIME]");
        if *kind == Kind::Text {
            want += &format!(" BODY.PEEK[{n}]");
        }
    }
    let stream = s.uid_fetch(uid.to_string(), want + ")").await.map_err(|e| e.to_string())?;
    let fetched: Vec<Fetch> = stream.try_collect().await.map_err(|e| e.to_string())?;
    Ok(without_files(&start[..end + 4], &parts, |p| fetched.iter().filter(|f| f.uid == Some(uid)).find_map(|f| f.section(&p))))
}

/// `raw` as the Inbox shows it. `read` as in `summary_of`.
fn full(account: &str, f: &Fetch, raw: &[u8], read: usize) -> Result<FullMessage, String> {
    let summary = summary_of(account, f, raw, read).ok_or("That message could not be read.")?;
    let m = mail_parser::MessageParser::default().parse(raw).ok_or("That message could not be read.")?;
    let text = m.body_text(0).map(|t| t.into_owned()).unwrap_or_default();
    let html = match m.body_html(0) {
        Some(h) if m.html_body_count() > 0 && !m.html_body.iter().all(|i| m.text_body.contains(i)) => sanitize(&h),
        _ => text_to_html(&text),
    };
    let attachments = m.attachments().map(|a| a.attachment_name().unwrap_or("attachment").to_string()).collect();
    Ok(FullMessage { to: addresses(m.to()), cc: addresses(m.cc()), summary, html, text, attachments, web_url: String::new() })
}

/// Message `uid` of the open folder, marked read. With `whole`, all of it is
/// downloaded; without, big files are left on the server where that shows the
/// same, and None means to try again with `whole` on a new connection.
async fn read<T: Stream>(s: &mut async_imap::Session<T>, account: &str, uid: u32, whole: bool) -> Result<Option<FullMessage>, String> {
    let failed = |e| format!("Could not open the message: {e}");
    let mut part = if whole { String::new() } else { format!("<0.{OPEN_BYTES}>") };
    let message = loop {
        let stream = s.uid_fetch(uid.to_string(), format!("(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[]{part})")).await.map_err(failed)?;
        let fetched: Vec<Fetch> = stream.try_collect().await.map_err(failed)?;
        let f = fetched.iter().find(|f| f.uid == Some(uid)).ok_or("That message is gone. It may have been moved or deleted.")?;
        let raw = f.body().or_else(|| f.header()).ok_or("That message could not be read.")?;
        // The size too: a server may send less than was asked for.
        if part.is_empty() || raw.len().max(f.size.unwrap_or(0) as usize) < OPEN_BYTES {
            break full(account, f, raw, raw.len())?;
        }
        match text_only(s, uid, raw).await {
            Ok(Some(small)) => break full(account, f, &small, OPEN_BYTES)?,
            Ok(None) => part.clear(),
            Err(_) => return Ok(None),
        }
    };
    if message.summary.unread {
        let _ = store(s, uid, "+FLAGS.SILENT (\\Seen)").await;
    }
    Ok(Some(message))
}

/// A message, made safe to show. Marks it read.
pub async fn get(cfg: &Config, account: &str, id: &str) -> Result<FullMessage, String> {
    let uid: u32 = id.parse().map_err(|_| "bad message id")?;
    for whole in [false, true] {
        let cfg2 = cfg.clone();
        let account = account.to_string();
        let message = with_session(cfg, move |s| {
            Box::pin(async move {
                home_folder(&cfg2, s).await?;
                read(s, &account, uid, whole).await
            })
        })
        .await?;
        if let Some(m) = message {
            return Ok(m);
        }
    }
    Err("That message could not be read.".into())
}

async fn store<T: Stream>(s: &mut async_imap::Session<T>, uid: u32, what: &str) -> Result<(), String> {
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

/// How much of the inbox is unread. The server knows the number; searching
/// instead downloads the id of every unread mail, so that is only for a
/// server that doesn't give it.
async fn inbox_unread<T: Wire>(s: &mut async_imap::Session<T>) -> Result<i64, String> {
    if let Some(n) = s.status("INBOX", "(UNSEEN)").await.ok().and_then(|m| m.unseen) {
        return Ok(n as i64);
    }
    s.examine("INBOX").await.map_err(|e| e.to_string())?;
    Ok(s.uid_search("UNSEEN").await.map_err(|e| e.to_string())?.len() as i64)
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
                let n = inbox_unread(s).await?;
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

    /// A made-up mail server on a plain socket: `uids` in the inbox, those
    /// divisible by `unread` unread. Keeps every command it was sent.
    struct Fake {
        uids: Vec<u32>,
        /// How many newer mails were deleted: their ids are not used again.
        deleted: u32,
        unread: u32,
        /// Commands starting with this get a "BAD".
        refuse: &'static str,
    }

    type Log = Arc<std::sync::Mutex<Vec<String>>>;

    async fn fake(f: Fake) -> (async_imap::Session<TcpStream>, Mailbox, Log) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let log = Log::default();
        let seen = log.clone();
        tokio::spawn(async move {
            let (tcp, _) = l.accept().await.unwrap();
            let (r, mut w) = tcp.into_split();
            let mut lines = tokio::io::BufReader::new(r).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let (tag, cmd) = line.split_once(' ').unwrap();
                seen.lock().unwrap().push(cmd.to_string());
                let last = f.uids.last().copied().unwrap_or(0);
                let unread = |u: &u32| u.is_multiple_of(f.unread);
                let body = if !f.refuse.is_empty() && cmd.starts_with(f.refuse) {
                    w.write_all(format!("{tag} BAD no\r\n").as_bytes()).await.unwrap();
                    continue;
                } else if cmd.starts_with("SELECT") {
                    format!("* {} EXISTS\r\n* OK [UIDNEXT {}] ok\r\n", f.uids.len(), last + f.deleted + 1)
                } else if cmd.starts_with("STATUS") {
                    format!("* STATUS INBOX (UNSEEN {})\r\n", f.uids.iter().filter(|u| unread(u)).count())
                } else if let Some(keys) = cmd.strip_prefix("UID SEARCH ") {
                    let (low, high) = match keys.strip_prefix("UID ").map(|k| k.split(' ').next().unwrap().split_once(':').unwrap()) {
                        // RFC 3501: * is the newest mail, and a range may be written either way round.
                        Some((a, "*")) => (a.parse::<u32>().unwrap().min(last), last),
                        Some((a, b)) => (a.parse().unwrap(), b.parse().unwrap()),
                        None => (1, u32::MAX),
                    };
                    let ids = f.uids.iter().filter(|u| (low..=high).contains(*u) && (!keys.ends_with("UNSEEN") || unread(u)));
                    format!("* SEARCH{}\r\n", ids.map(|u| format!(" {u}")).collect::<String>())
                } else {
                    String::new()
                };
                w.write_all(format!("{body}{tag} OK done\r\n").as_bytes()).await.unwrap();
            }
        });
        let client = async_imap::Client::new(TcpStream::connect(addr).await.unwrap());
        let mut s = client.login("me", "x").await.map_err(|e| e.0).unwrap();
        let mailbox = s.select("INBOX").await.unwrap();
        log.lock().unwrap().clear();
        (s, mailbox, log)
    }

    #[tokio::test]
    async fn unread_asks_for_the_number_not_every_id() {
        let inbox = |refuse| Fake { uids: (1..=3000).collect(), deleted: 0, unread: 3, refuse };
        let (mut s, _, log) = fake(inbox("")).await;
        assert_eq!(inbox_unread(&mut s).await, Ok(1000));
        assert_eq!(*log.lock().unwrap(), ["STATUS \"INBOX\" (UNSEEN)"]);
        // A server without it is searched, as before.
        let (mut s, _, log) = fake(inbox("STATUS")).await;
        assert_eq!(inbox_unread(&mut s).await, Ok(1000));
        assert_eq!(log.lock().unwrap().last().unwrap(), "UID SEARCH UNSEEN");
    }

    /// Every page, for full, gappy and nearly empty folders and searches, is
    /// what searching the whole folder gives.
    #[tokio::test]
    async fn pages_match_a_search_of_the_whole_folder() {
        let gappy: Vec<u32> = (1..=9_000).chain(60_000..60_010).chain((100_000..=140_000).step_by(9)).chain([900_000]).collect();
        // Mails, how many of the newest were deleted, 1 in how many is unread, what the server refuses.
        for (uids, deleted, unread, refuse) in [
            ((1..=12_000).collect(), 0, 1, ""),
            ((1..=12_000).collect(), 0, 997, ""),
            ((1..=12_000).collect(), 0, 1, "UID SEARCH UID"),
            ((1..=12_000).collect(), 5_000, 1, ""),
            (gappy, 0, 1, ""),
            ((1..=30).collect(), 0, 1, ""),
            (vec![], 0, 1, ""),
        ] {
            let matches: Vec<u32> = uids.iter().copied().filter(|u| u.is_multiple_of(unread)).collect();
            let (mut s, mailbox, _) = fake(Fake { uids, deleted, unread, refuse }).await;
            for (below, max) in [(None, 1), (None, 2), (None, 25), (Some(1), 25), (Some(2), 25), (Some(2_002), 25), (Some(2_027), 25), (Some(100_000), 25), (Some(u32::MAX), 25)] {
                let page = search_page(&mut s, &mailbox, "UNSEEN", below, max).await.unwrap();
                assert_eq!(page, page_of(matches.clone(), below, max), "{} mails, 1 in {unread}, below {below:?}, {max} a page", mailbox.exists);
            }
        }
    }

    /// Words in other letters reach the server whole, each after its go-ahead.
    #[tokio::test]
    async fn searches_in_any_language() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut tcp, _) = l.accept().await.unwrap();
            let mut hear = async |want: &str, answer: &str| {
                let mut got = vec![0; want.len()];
                tcp.read_exact(&mut got).await.unwrap();
                assert_eq!(String::from_utf8(got).unwrap(), want);
                tcp.write_all(answer.as_bytes()).await.unwrap();
            };
            hear("A0001 LOGIN \"me\" \"x\"\r\n", "A0001 OK in\r\n").await;
            hear("A0002 UID SEARCH CHARSET UTF-8 FROM {5}\r\n", "+ go on\r\n").await;
            hear("josé TEXT {6}\r\n", "+ go on\r\n").await;
            hear("发票\r\n", "* SEARCH 4 9\r\nA0002 OK done\r\n").await;
            hear("A0003 UID SEARCH CHARSET UTF-8 TEXT {6}\r\n", "A0003 NO [BADCHARSET (US-ASCII)] no\r\n").await;
            hear("A0004 UID SEARCH TEXT \"tax\"\r\n", "* SEARCH 7\r\nA0004 OK done\r\n").await;
        });
        let client = async_imap::Client::new(TcpStream::connect(addr).await.unwrap());
        let mut s = client.login("me", "x").await.map_err(|e| e.0).unwrap();
        assert_eq!(search(&mut s, &translate_query("from:josé 发票")).await, Ok(HashSet::from([4, 9])));
        assert!(search(&mut s, &translate_query("发票")).await.unwrap_err().contains("English"));
        // The connection is still good.
        assert_eq!(search(&mut s, &translate_query("tax")).await, Ok(HashSet::from([7])));
    }

    #[tokio::test]
    async fn a_page_searches_the_newest_mail_first() {
        let asked = |uids: Vec<u32>, unread, keys: &'static str, below| async move {
            let (mut s, mailbox, log) = fake(Fake { uids, deleted: 0, unread, refuse: "" }).await;
            search_page(&mut s, &mailbox, keys, below, 25).await.unwrap();
            let log = log.lock().unwrap().clone();
            log
        };
        let big = || (1..=50_000).collect::<Vec<u32>>();
        assert_eq!(asked(big(), 1, "ALL", None).await, ["UID SEARCH UID 48001:* ALL"]);
        assert_eq!(asked(big(), 1, "ALL", Some(49_976)).await, ["UID SEARCH UID 47976:49975 ALL"]);
        assert_eq!(asked(big().iter().map(|u| u * 10).collect(), 1, "ALL", None).await, ["UID SEARCH UID 480001:* ALL"]);
        // Never more than one extra question, and none in an ordinary folder.
        assert_eq!(asked(big(), 997, "UNSEEN", None).await, ["UID SEARCH UID 48001:* UNSEEN", "UID SEARCH UNSEEN"]);
        assert_eq!(asked((1..=10_000).collect(), 1, "ALL", None).await, ["UID SEARCH ALL"]);
    }

    #[test]
    fn paper_clip_for_files_past_the_first_part() {
        let show = |kind: &str, text: usize| {
            let raw = format!(
                "Content-Type: multipart/{kind}; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\n{}\r\n--b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=a.pdf\r\n\r\nx\r\n--b--\r\n",
                "word ".repeat(text)
            );
            let raw = &raw.as_bytes()[..raw.len().min(LIST_BYTES)];
            has_attachment(&mail_parser::MessageParser::default().parse(raw).unwrap(), raw.len())
        };
        assert!(show("mixed", 10));
        assert!(show("mixed", 10_000));
        assert!(!show("alternative", 10_000), "a long newsletter has no files");
    }
    /// Against a real local bridge-like server (self-signed cert, STARTTLS):
    /// ARU_LOCAL_IMAP_PORT=1143 ARU_LOCAL_IMAP_PASS=... cargo test local_bridge -- --ignored
    #[tokio::test]
    #[ignore]
    async fn local_bridge_starttls() {
        let port: u16 = std::env::var("ARU_LOCAL_IMAP_PORT").unwrap().parse().unwrap();
        let password = std::env::var("ARU_LOCAL_IMAP_PASS").unwrap();
        let cfg = Config { host: "127.0.0.1".into(), port, user: "me@proton.me".into(), password, cert: None };
        let cert = verify(&cfg).await.unwrap();
        assert!(cert.is_some());
        assert_eq!(verify(&Config { cert: cert.clone(), ..cfg.clone() }).await.unwrap(), cert);
        let bad = Config { password: "wrong".into(), ..cfg.clone() };
        assert!(verify(&bad).await.is_err());
        let other = Config { cert: Some(fingerprint(b"another")), ..cfg };
        assert!(verify(&other).await.unwrap_err().contains("didn't send your password"));
    }

    #[test]
    fn a_password_saved_before_certificates_still_reads() {
        let old = r#"{"host":"127.0.0.1","port":1143,"user":"me@proton.me","password":"x"}"#;
        let cfg: Config = serde_json::from_str(old).unwrap();
        assert_eq!(cfg.cert, None);
        assert_eq!(serde_json::to_string(&cfg).unwrap(), old);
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
        assert_eq!(app_password_url("imap.gmail.com", "a@gmail.com").as_deref(), Some("https://myaccount.google.com/apppasswords?authuser=a%40gmail.com"));
        assert_eq!(app_password_url("imap.company.io", "a@company.io"), None);
        assert_eq!(server_for("x@outlook.com").0, "outlook.office365.com");
        assert_eq!(server_for("x@yahoo.co.in").0, "imap.mail.yahoo.com");
        assert_eq!(server_for("x@gmail.com."), ("imap.gmail.com".into(), 993));
    }

    #[test]
    fn app_passwords() {
        // Keep these examples aligned with src/app/accounts.test.ts. The rules
        // differ on purpose: this one fills the box from the clipboard by
        // itself, so it's stricter than the check on what someone typed.

        // Google: lowercase letters, together or in four groups.
        assert!(looks_like_app_password("abcd efgh ijkl mnop"));
        assert!(looks_like_app_password("abcdefghijklmnop"));

        // Rust rejects uppercase, mixed case, and arbitrary grouping.
        assert!(!looks_like_app_password("ABCD EFGH IJKL MNOP"));
        assert!(!looks_like_app_password("AbCdEfGhIjKlMnOp"));
        assert!(!looks_like_app_password("abcdefgh ijklmnop"));

        // Apple format.
        assert!(looks_like_app_password("abcd-efgh-ijkl-mnop"));

        // Invalid inputs.
        assert!(!looks_like_app_password("abcdefghijklmno"));
        assert!(!looks_like_app_password("abcdefghijklmnopq"));
        assert!(!looks_like_app_password("abcd efgh ijkl mno1"));
        assert!(!looks_like_app_password("hunter2"));
        assert!(!looks_like_app_password("hello world"));
        assert!(!looks_like_app_password("https://example.com/abcdefghijklmn"));
        assert!(!looks_like_app_password(""));

        // Invisible characters and copied web-page formatting.
        assert!(looks_like_app_password(
            "abcd\u{a0}efgh\u{a0}ijkl\u{a0}mnop"
        ));
        assert!(looks_like_app_password(
            "\u{200b}abcd efgh ijkl mnop\u{200b}\n"
        ));

        // Password cleaning.
        assert_eq!(
            clean_password("imap.gmail.com", " abcd efgh ijkl mnop "),
            "abcdefghijklmnop"
        );
        assert_eq!(
            clean_password("imap.company.io", "my secret pw"),
            "my secret pw"
        );
        assert_eq!(
            clean_password("imap.gmail.com", "abcd\u{a0}efgh\u{200b} ijkl\tmnop"),
            "abcdefghijklmnop"
        );
        assert_eq!(
            clean_password("imap.mail.me.com", "\u{feff}abcd-efgh-ijkl-mnop "),
            "abcd-efgh-ijkl-mnop"
        );
        assert_eq!(
            clean_password("imap.gmail.com", "\"abcd efgh ijkl mnop\""),
            "abcdefghijklmnop"
        );
        assert_eq!(
            clean_password("imap.company.io", "\"quoted\""),
            "\"quoted\""
        );
        assert_eq!(
            clean_password("imap.gmail.com", "“abcd efgh ijkl mnop”"),
            "abcdefghijklmnop"
        );
    }

    /// Aru's real sign-in path against real servers, with made-up accounts:
    /// every refusal must come back as a plain sentence, never raw server
    /// output. Run by .github/workflows/mail-probe.yml:
    /// cargo test real_servers -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn real_servers() {
        for (host, user, pw) in [
            ("imap.gmail.com", "aru.probe.test.4821@gmail.com", "abcdefghijklmnop"),
            ("imap.mail.yahoo.com", "aru.probe.test.4821@yahoo.com", "abcdefghijklmnop"),
            ("imap.mail.me.com", "aru.probe.test.4821@icloud.com", "abcd-efgh-ijkl-mnop"),
            ("imap.zoho.com", "aru.probe.test.4821@zohomail.com", "abcdefghijklmnop"),
            ("imap.fastmail.com", "aru.probe.test.4821@fastmail.com", "abcdefghijklmnop"),
            ("imap.gmx.com", "aru.probe.test.4821@gmx.com", "pässwörd"),
            ("outlook.office365.com", "aru.probe.test.4821@outlook.com", "abcdefghijklmnop"),
        ] {
            let cfg = Config { host: host.into(), port: 993, user: user.into(), password: pw.into(), cert: None };
            let Err(err) = open(&cfg).await else { panic!("{host}: a made-up account signed in") };
            println!("{host}: {err}");
            assert!(err.contains("didn't accept") || err == MICROSOFT_NO, "{host}: {err}");
        }
    }

    /// What real servers answered a wrong password (scripts/mail_probe.py,
    /// 10 Dec 2026), as async-imap reports it.
    #[test]
    fn login_errors() {
        let cfg = |host: &str| Config { host: host.into(), port: 993, user: "me@example.com".into(), password: String::new(), cert: None };
        let no = |info: &str| format!("no response: code: Some(AuthenticationFailed), info: Some(\"{info}\")");
        let gmail = friendly_login_error(&cfg("imap.gmail.com"), &no("Invalid credentials (Failure)"));
        assert!(gmail.contains("app password") && gmail.contains("me@example.com"), "{gmail}");
        let app = Config { password: "abcdefghijklmnop".into(), ..cfg("imap.gmail.com") };
        let m = friendly_login_error(&app, &no("Invalid credentials (Failure)"));
        assert!(m.contains("didn't accept that app password") && m.contains("me@example.com"), "{m}");
        let normal = Config { password: "MyGmail2026!".into(), ..cfg("imap.gmail.com") };
        let m = friendly_login_error(&normal, &no("Invalid credentials (Failure)"));
        assert!(m.contains("isn't an app password") && m.contains("2-Step Verification"), "{m}");
        for (host, info) in [
            ("imap.mail.yahoo.com", "LOGIN Invalid credentials"),
            ("imap.mail.me.com", "Authentication Failed"),
            ("imap.zoho.com", "Invalid credentials(Failure)"),
            ("imap.aol.com", "LOGIN Invalid credentials"),
            ("imap.gmx.com", "authentication failed"),
            ("imap.yandex.com", "LOGIN invalid credentials or IMAP is disabled sc=abc"),
            ("imap.acme.io", "LOGIN failed."),
        ] {
            let m = friendly_login_error(&cfg(host), &no(info));
            assert!(m.contains("didn't accept"), "{host}: {m}");
            assert!(!m.contains("Some("), "{host}: {m}");
        }
        let fm = friendly_login_error(&cfg("imap.fastmail.com"), "no response: code: None, info: Some(\"Incorrect username, password or access token.\")");
        assert!(fm.starts_with("Fastmail didn't accept"), "{fm}");
        let ms = friendly_login_error(&cfg("outlook.office365.com"), "no response: code: None, info: Some(\"Basic authentication is disabled.\")");
        assert_eq!(ms, MICROSOFT_NO);
        let web = friendly_login_error(&cfg("imap.gmail.com"), &no("[ALERT] Please log in via your web browser: https://support.google.com/mail/accounts/answer/78754 (Failure)"));
        assert!(web.contains("confirm it was you"), "{web}");
        let zoho = friendly_login_error(&cfg("imap.zoho.com"), "no response: code: None, info: Some(\"You are yet to enable IMAP for your account.\")");
        assert!(zoho.contains("IMAP Access"), "{zoho}");
        let odd = friendly_login_error(&cfg("imap.acme.io"), "no response: code: None, info: Some(\"Account \\\"x\\\" suspended\")");
        assert_eq!(odd, "Your mail server didn't let Aru sign in. It said: \"Account \"x\" suspended\"");
    }

    #[test]
    fn query_translation() {
        assert_eq!(translate_query("in:inbox category:primary"), "ALL");
        assert_eq!(translate_query("in:inbox is:unread"), "UNSEEN");
        assert_eq!(translate_query("is:starred"), "FLAGGED");
        assert_eq!(translate_query("From:Alice SUBJECT:Tax"), "FROM \"Alice\" SUBJECT \"Tax\"");
        assert!(is_microsoft_host("outlook.office365.com") && is_microsoft_host("live.com"));
        assert!(!is_microsoft_host("imap.olive.com") && !is_microsoft_host("mail.stayalive.com"));
        assert_eq!(translate_query("in:inbox from:amazon invoice"), "FROM \"amazon\" TEXT \"invoice\"");
        assert_eq!(translate_query("say \"hi\" newer_than:2d"), "TEXT \"say\" TEXT \"\\\"hi\\\"\"");
        assert_eq!(quote("back\\slash"), "\"back\\\\slash\"");
        // Its length in bytes, then the word as it is.
        assert_eq!(translate_query("is:unread from:josé नमस्ते"), "UNSEEN FROM {5}\r\njosé TEXT {18}\r\nनमस्ते");
    }

    #[test]
    fn gmail_uses_its_own_search() {
        let g = Config { host: "imap.gmail.com".into(), port: 993, user: "a@gmail.com".into(), password: "x".into(), cert: None };
        assert_eq!(search_keys(&g, "in:inbox category:primary"), "X-GM-RAW \"in:inbox category:primary\"");
        let k = money_keys(&g, 1_700_000_000);
        assert!(k.starts_with("X-GM-RAW \"(from:("), "{k}");
        assert!(k.ends_with("after:1700000000\""));
    }

    #[test]
    fn money_search_for_other_servers() {
        let z = Config { host: "imap.zoho.in".into(), port: 993, user: "a@zohomail.in".into(), password: "x".into(), cert: None };
        let k = money_keys(&z, 1_700_000_000);
        assert!(k.starts_with("SINCE 14-Nov-2023 (OR FROM \"famapp.in\" (OR FROM"), "{k}");
        assert!(k.contains("SUBJECT \"order confirmation\""));
        assert_eq!(k.matches('(').count(), k.matches(')').count());
    }

    #[test]
    fn paging_newest_first() {
        let uids: Vec<u32> = (1..=60).collect();
        let (p1, next) = page_of(uids.clone(), None, 25);
        assert_eq!(p1.first(), Some(&60));
        assert_eq!(p1.len(), 25);
        assert_eq!(next.as_deref(), Some("36"));
        let (p3, next3) = page_of(uids, Some(11), 25);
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

    /// A made-up message: its bytes, and what a mail server says about its parts.
    enum Made {
        /// headers, body
        One(String, Vec<u8>),
        /// extra headers, kind, boundary, parts
        Many(&'static str, &'static str, &'static str, Vec<Made>),
    }
    use Made::{Many, One};

    impl Made {
        fn headers(&self) -> String {
            match self {
                One(h, _) => h.clone(),
                Many(h, kind, b, _) => format!("{h}Content-Type: multipart/{kind};\r\n boundary=\"{b}\"\r\n"),
            }
        }
        fn body(&self) -> Vec<u8> {
            match self {
                One(_, b) => b.clone(),
                Many(_, _, b, parts) => {
                    let mut out = b"A message in several parts.\r\n".to_vec();
                    for p in parts {
                        out.extend(format!("\r\n--{b}\r\n{}\r\n", p.headers()).bytes());
                        out.extend(p.body());
                    }
                    out.extend(format!("\r\n--{b}--\r\n").bytes());
                    out
                }
            }
        }
        fn structure(&self) -> String {
            match self {
                Many(_, kind, _, parts) => format!("({} \"{kind}\" NIL NIL NIL NIL)", parts.iter().map(Made::structure).collect::<String>()),
                One(h, b) => {
                    let h = h.to_ascii_lowercase();
                    let kind = h.split("content-type: ").nth(1).map_or("text/plain", |t| t.split([';', '\r']).next().unwrap());
                    let (a, z) = kind.split_once('/').unwrap();
                    let lines = if a == "text" { " 1" } else { "" };
                    let to = if h.contains("disposition: attachment") { "(\"attachment\" NIL)" } else { "NIL" };
                    format!("(\"{a}\" \"{z}\" NIL NIL NIL \"7bit\" {}{lines} NIL {to} NIL NIL)", b.len())
                }
            }
        }
        fn part(&self, path: &[usize]) -> &Made {
            match (self, path) {
                (Many(_, _, _, parts), [n, rest @ ..]) => parts[n - 1].part(rest),
                _ => self,
            }
        }
        fn section(&self, name: &str) -> Vec<u8> {
            let path: Vec<usize> = name.split('.').filter_map(|n| n.parse().ok()).collect();
            let p = self.part(&path);
            if name.ends_with("MIME") { format!("{}\r\n", p.headers()).into_bytes() } else { p.body() }
        }
    }

    /// Opens `m` as message 7 on a small mail server that says `structure`
    /// about it. Also returns what was asked and how many bytes were sent.
    async fn open_made(m: &Made, structure: &str, whole: bool) -> (Result<Option<FullMessage>, String>, Vec<String>, usize) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let raw = [format!("{}\r\n", m.headers()).into_bytes(), m.body()].concat();
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let server = async move {
            let (r, mut w) = tokio::io::split(theirs);
            let mut lines = tokio::io::BufReader::new(r).lines();
            let (mut asked, mut sent) = (vec![], 0);
            while let Ok(Some(l)) = lines.next_line().await {
                let (tag, cmd) = l.split_once(' ').unwrap();
                let mut out = vec![];
                if cmd.starts_with("UID FETCH") {
                    out.extend(b"* 1 FETCH (UID 7 FLAGS () INTERNALDATE \"17-Dec-2026 10:00:00 +0000\"");
                    if cmd.contains("BODYSTRUCTURE") {
                        out.extend(format!(" BODYSTRUCTURE {structure}").bytes());
                    }
                    for item in cmd.split("BODY.PEEK[").skip(1) {
                        let (name, after) = item.split_once(']').unwrap();
                        let (body, from) = match after.strip_prefix("<0.") {
                            Some(n) => (raw[..raw.len().min(n.split('>').next().unwrap().parse().unwrap())].to_vec(), "<0>"),
                            None if name.is_empty() => (raw.clone(), ""),
                            None => (m.section(name), ""),
                        };
                        out.extend(format!(" BODY[{name}]{from} {{{}}}\r\n", body.len()).bytes());
                        out.extend(body);
                    }
                    out.extend(b")\r\n");
                }
                out.extend(format!("{tag} OK done\r\n").bytes());
                sent += out.len();
                asked.push(cmd.to_string());
                if w.write_all(&out).await.is_err() {
                    break;
                }
            }
            (asked, sent)
        };
        let client = async move {
            let mut s = async_imap::Client::new(ours).login("me", "x").await.map_err(|(e, _)| e).unwrap();
            read(&mut s, "me@example.com", 7, whole).await
        };
        let (got, (asked, sent)) = tokio::join!(client, server);
        (got, asked, sent)
    }

    fn top(parts: Vec<Made>) -> Made {
        Many("From: =?UTF-8?Q?Zo=C3=AB?= <zoe@example.com>\r\nTo: Me <me@example.com>, b@example.com\r\nCc: c@example.com\r\nSubject: =?ISO-8859-1?Q?Caf=E9?= plans\r\nMIME-Version: 1.0\r\n", "mixed", "top", parts)
    }
    fn one(h: &str, b: &[u8]) -> Made {
        One(h.into(), b.to_vec())
    }
    fn file(names: &str) -> Made {
        One(format!("Content-Type: application/pdf\r\nContent-Transfer-Encoding: base64\r\n{names}"), "QUJD".repeat(19).into_bytes().iter().copied().chain(*b"\r\n").collect::<Vec<u8>>().repeat(4_000))
    }
    const PDF: &str = "Content-Disposition: attachment; filename=\"a b.pdf\"\r\n";

    /// Opening mail with a big file used to download the file too. It must
    /// not, and must show exactly what reading the whole message shows.
    #[tokio::test]
    async fn opens_without_downloading_files() {
        let plain = || one("Content-Type: text/plain; charset=utf-8\r\n", "Total ₹50 & <thanks>\r\n".as_bytes());
        let html = || one("Content-Type: text/html; charset=utf-8\r\n", "<p>Hello <b>you</b> <img src=\"cid:p1\"></p>".as_bytes());
        let image = || One("Content-Type: image/png; name=p.png\r\nContent-ID: <p1>\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: inline; filename=p.png\r\n".into(), b"iVBORw0KGgo=\r\n".repeat(20_000));
        let made = [
            ("plain", top(vec![plain(), file(PDF)])),
            ("only HTML", top(vec![html(), file(PDF)])),
            ("alternative", top(vec![Many("", "alternative", "in", vec![plain(), html()]), file(PDF)])),
            ("related, nested", top(vec![Many("", "alternative", "in", vec![plain(), Many("", "related", "deep", vec![html(), image()])]), file(PDF), file("")])),
            ("image between texts", top(vec![plain(), image(), plain()])),
            ("no text headers", top(vec![one("", b"Just words"), file(PDF)])),
            ("base64 text", top(vec![one("Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n", b"4oK5NTAgcGFpZA==\r\n"), file(PDF)])),
            ("quoted-printable, Latin", top(vec![one("Content-Type: text/plain; charset=ISO-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n", b"Caf=E9 =\r\nau lait"), file(PDF)])),
            ("8bit, Latin", top(vec![one("Content-Type: text/plain; charset=ISO-8859-1\r\nContent-Transfer-Encoding: 8bit\r\n", b"Caf\xe9"), file(PDF)])),
            ("unknown charset and encoding", top(vec![one("Content-Type: text/plain; charset=x-made-up\r\nContent-Transfer-Encoding: x-uuencode\r\n", b"Hi \xff"), file(PDF)])),
            ("flowed", top(vec![one("Content-Type: text/plain; format=flowed; delsp=yes\r\n", b"One long \r\nline.\r\n\r\n"), file(PDF)])),
            ("file names", top(vec![
                plain(),
                file("Content-Disposition: attachment; filename=\"=?UTF-8?B?w6kucGRm?=\"\r\n"),
                file("Content-Disposition: attachment; filename*=UTF-8''%E2%82%B9%20bill.pdf\r\n"),
                file("Content-Disposition: attachment;\r\n filename*0=\"part one \";\r\n filename*1=\"two.pdf\"\r\n"),
                one("Content-Type: text/html; name=page.html\r\nContent-Disposition: attachment; filename=page.html\r\n", b"<p>a file"),
                one("Content-Type: text/calendar; method=REQUEST\r\n", b"BEGIN:VCALENDAR"),
            ])),
        ];
        for (name, m) in &made {
            let (small, asked, sent) = open_made(m, &m.structure(), false).await;
            let (all, _, before) = open_made(m, &m.structure(), true).await;
            let (small, all) = (small.unwrap().unwrap(), all.unwrap().unwrap());
            assert_eq!(serde_json::to_string(&small).unwrap(), serde_json::to_string(&all).unwrap(), "{name}");
            assert!(small.summary.has_attachment && small.summary.unread, "{name}");
            assert!(sent < OPEN_BYTES + 10_000 && before > 280_000, "{name}: {sent} bytes, was {before}");
            assert!(asked.last().unwrap().contains("+FLAGS.SILENT (\\Seen)"), "{name}: marked read");
        }
    }

    /// Anything unusual is downloaded whole, as before, and a short message
    /// still takes one request.
    #[tokio::test]
    async fn odd_mail_is_downloaded_whole() {
        let plain = || one("Content-Type: text/plain\r\n", b"Hello");
        let small = top(vec![plain(), one(PDF, b"tiny")]);
        let (got, asked, _) = open_made(&small, "", false).await;
        assert_eq!(got.unwrap().unwrap().attachments, ["a b.pdf"]);
        assert_eq!(asked.iter().filter(|a| a.contains("FETCH")).count(), 1);

        let usual = top(vec![plain(), file(PDF)]);
        let signed = Many("Subject: x\r\n", "signed", "s", vec![plain(), file(PDF)]);
        let forward = top(vec![plain(), one("Content-Type: message/rfc822\r\n", &[&b"Subject: inner\r\n\r\n"[..], &b"words\r\n".repeat(50_000)].concat())]);
        let empty = top(vec![one("Content-Type: text/plain\r\n", b" \r\n"), file(PDF)]);
        let long = top(vec![one("Content-Type: text/plain\r\n", &b"words\r\n".repeat(50_000)), one(PDF, b"tiny")]);
        let winmail = top(vec![plain(), one("Content-Type: application/ms-tnef; name=winmail.dat\r\n", &b"x".repeat(300_000))]);
        for (name, m, structure) in [
            ("signed", &signed, signed.structure()),
            ("forwarded message", &forward, forward.structure()),
            ("no text", &empty, empty.structure()),
            ("long text, small file", &long, long.structure()),
            ("winmail", &winmail, winmail.structure()),
            ("no structure", &usual, "NIL".into()),
            ("unreadable structure", &usual, "(oops)".into()),
            ("structure cut short", &usual, "((".into()),
        ] {
            let (got, asked, _) = open_made(m, &structure, false).await;
            let (all, ..) = open_made(m, &structure, true).await;
            // An answer that can't be read ends the connection: `get` opens another.
            match got.unwrap() {
                Some(got) => assert_eq!(serde_json::to_string(&got).unwrap(), serde_json::to_string(&all.unwrap()).unwrap(), "{name}"),
                None => assert_eq!(name, "structure cut short"),
            }
            assert_eq!(asked.iter().any(|a| a.contains("BODY.PEEK[])")), name != "structure cut short", "{name}: {asked:?}");
        }
        // The server counts the parts differently from the message.
        let parts = [(vec![], Kind::Multipart), (vec![1], Kind::Text), (vec![2], Kind::File)];
        let head = format!("{}\r\n", usual.headers());
        let wrong = |p: SectionPath| match p { SectionPath::Part(_, Some(_)) => Some(&b"Content-Type: multipart/mixed; boundary=zz"[..]), _ => Some(&b"--zz\r\n\r\na\r\n--zz--"[..]) };
        assert!(without_files(head.as_bytes(), &parts, wrong).is_none());
        assert!(without_files(head.as_bytes(), &parts, |_| None).is_none());
    }
}
