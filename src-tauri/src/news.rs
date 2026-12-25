//! News: off until the user turns it on, and then only the feeds (RSS or
//! Atom) they added themselves. Aru ships no sources and never suggests
//! any. A quiet poll reads each feed every 15 minutes with a conditional
//! GET; stories that aren't family friendly are dropped before they are
//! stored; breaking or genuinely cool stories may pop up on the notch,
//! everything else waits in the News panel. Plain keyword rules, no AI, no
//! API keys, nothing sent anywhere but the feeds themselves.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use quick_xml::events::Event;
use quick_xml::Reader;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{db, AppState};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS news_stories (
  id        TEXT PRIMARY KEY,
  source    TEXT NOT NULL,
  title     TEXT NOT NULL,
  link      TEXT NOT NULL,
  published INTEGER,
  kind      TEXT NOT NULL,
  seen_at   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_news_seen ON news_stories(seen_at);
"#;

const ON: &str = "news.on";
const SOURCES: &str = "news.sources";
/// Each feed is read at most this often.
const EVERY: Duration = Duration::from_secs(15 * 60);
/// At most one news pop-up in this long, however much breaks.
const ALERT_GAP: Duration = Duration::from_secs(20 * 60);
/// Only stories this fresh pop up (older ones wait in the panel).
const FRESH_SECS: i64 = 6 * 3600;
/// Feeds bigger than this are cut off: a feed is a few hundred KB at most.
const MAX_BYTES: usize = 3 * 1024 * 1024;
const MAX_SOURCES: usize = 20;
/// Stories kept on disk for each source (newest first), and for how long.
/// Each source has its own room, so a busy one can't push out another's.
const KEEP_ROWS: usize = 300;
const KEEP_SECS: i64 = 7 * 86_400;
/// Stories the panel always gets from each source: its two lists show 5 and 8.
const PER_SOURCE: i64 = 13;

// ------------------------------------------------------------------ types

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub url: String,
    pub title: String,
    /// The user's own "this is my local news" mark.
    #[serde(default)]
    pub local: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Story {
    pub id: String,
    pub source: String,
    pub title: String,
    pub link: String,
    /// Unix seconds, when the feed says.
    pub published: Option<i64>,
    /// "breaking", "cool" or "other".
    pub kind: String,
    pub seen_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct NewsState {
    pub on: bool,
    pub sources: Vec<Source>,
    pub stories: Vec<Story>,
    /// url -> the last error reading it, in plain words.
    pub errors: HashMap<String, String>,
    pub checked_at: Option<i64>,
}

/// One entry as read from a feed.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Item {
    pub guid: String,
    pub title: String,
    pub link: String,
    pub published: Option<i64>,
    /// The first few hundred characters of the summary, only for the
    /// family-friendly check; never stored.
    pub summary: String,
    pub categories: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Feed {
    pub title: String,
    pub items: Vec<Item>,
}

// ---------------------------------------------------------------- parsing

/// HTML/XML entities and tags out of feed text: titles arrive as plain
/// text, escaped HTML or CDATA HTML depending on the feed.
pub fn clean_text(s: &str) -> String {
    let mut out = decode_entities(s);
    // Twice-escaped feeds ("&amp;#8217;") need a second pass.
    if out.contains('&') && out.contains(';') {
        out = decode_entities(&out);
    }
    let mut plain = String::with_capacity(out.len());
    let mut in_tag = false;
    for (i, c) in out.char_indices() {
        match c {
            // "Inflation < 2%" isn't a tag.
            '<' if !in_tag && starts_tag(&out[i + 1..]) => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                plain.push(' ');
            }
            _ if !in_tag => plain.push(c),
            _ => {}
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether the text after a `<` makes it an HTML tag: a name, `/` or `!`, and a `>` to end it.
fn starts_tag(rest: &str) -> bool {
    rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') && rest.contains('>')
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let end = tail.char_indices().take(12).find(|&(_, c)| c == ';').map(|(j, _)| j);
        let Some(end) = end else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "lsquo" => Some('‘'),
            "rsquo" => Some('’'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "hellip" => Some('…'),
            _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc2822(s) {
        return Some(d.timestamp());
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(d.timestamp());
    }
    // Common slips: "GMT" spelled out as "UTC", or a bare date.
    if let Ok(d) = chrono::DateTime::parse_from_rfc2822(&s.replace("UTC", "+0000")) {
        return Some(d.timestamp());
    }
    chrono::NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc().timestamp())
}

fn local(name: &str) -> String {
    let n = name.to_ascii_lowercase();
    match n.rsplit_once(':') {
        Some((_, l)) => l.to_string(),
        None => n,
    }
}

/// Read an RSS 2.0, RSS 1.0 (RDF) or Atom feed. Lenient: a feed that breaks
/// halfway keeps what was read before the break.
pub fn parse_feed(xml: &str) -> Feed {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(false);
    let mut feed = Feed::default();
    let mut path: Vec<String> = Vec::new();
    let mut item: Option<Item> = None;
    let mut text = String::new();
    let mut atom_link_rel_ok = false;
    while let Ok(ev) = r.read_event() {
        match ev {
            Event::Start(e) => {
                let name = local(e.name().as_ref());
                if (name == "item" || name == "entry") && item.is_none() {
                    item = Some(Item::default());
                }
                if name == "link" {
                    // Atom: <link rel="alternate" href="..."> (no rel = alternate).
                    atom_link_rel_ok = take_atom_link(&e, &mut item);
                }
                if name == "category" {
                    if let (Some(it), Some(term)) = (item.as_mut(), attr(&e, "term")) {
                        it.categories.push(clean_text(&term));
                    }
                }
                path.push(name);
                text.clear();
            }
            Event::Empty(e) => {
                let name = local(e.name().as_ref());
                if name == "link" {
                    take_atom_link(&e, &mut item);
                }
                if name == "category" {
                    if let (Some(it), Some(term)) = (item.as_mut(), attr(&e, "term")) {
                        it.categories.push(clean_text(&term));
                    }
                }
            }
            Event::Text(t) => text.push_str(&t.into_inner()),
            Event::CData(t) => text.push_str(&t.into_inner()),
            Event::GeneralRef(g) => {
                text.push('&');
                text.push_str(&g.into_inner());
                text.push(';');
            }
            Event::End(_) => {
                let Some(name) = path.pop() else { continue };
                let parent = path.last().map(String::as_str).unwrap_or("");
                if let Some(it) = item.as_mut() {
                    let in_item = parent == "item" || parent == "entry";
                    match name.as_str() {
                        "title" if in_item => it.title = clean_text(&text),
                        "link" if in_item && it.link.is_empty() && !text.trim().is_empty() && !atom_link_rel_ok => it.link = decode_entities(text.trim()),
                        "guid" | "id" if in_item => it.guid = decode_entities(text.trim()),
                        "pubdate" | "published" | "date" | "issued" if in_item => it.published = it.published.or(parse_date(&text)),
                        "updated" | "modified" if in_item && it.published.is_none() => it.published = parse_date(&text),
                        "description" | "summary" | "content" | "encoded" if in_item && it.summary.len() < 500 => {
                            let s = clean_text(&text);
                            let room = 500 - it.summary.len();
                            it.summary.push(' ');
                            it.summary.push_str(&s.chars().take(room).collect::<String>());
                        }
                        "category" | "subject" if in_item && !text.trim().is_empty() => it.categories.push(clean_text(&text)),
                        "item" | "entry" => {
                            if let Some(mut done) = item.take() {
                                if done.link.is_empty() && done.guid.starts_with("http") {
                                    done.link = done.guid.clone();
                                }
                                if !done.title.is_empty() && feed.items.len() < 200 {
                                    feed.items.push(done);
                                }
                            }
                        }
                        _ => {}
                    }
                    if name == "link" {
                        atom_link_rel_ok = false;
                    }
                } else if name == "title" && feed.title.is_empty() && (parent == "channel" || parent == "feed") {
                    feed.title = clean_text(&text);
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    feed
}

fn attr(e: &quick_xml::events::BytesStart, key: &str) -> Option<String> {
    // Raw value, entities decoded by our own (lenient) decoder.
    e.attributes().flatten().find(|a| a.key.as_ref() == key).map(|a| decode_entities(&a.value))
}

/// An Atom <link>: take its href when it's the story's page. Returns true
/// when it set the link (so the element's text isn't read as one).
fn take_atom_link(e: &quick_xml::events::BytesStart, item: &mut Option<Item>) -> bool {
    let Some(it) = item.as_mut() else { return false };
    let Some(href) = attr(e, "href") else { return false };
    let rel = attr(e, "rel").unwrap_or_else(|| "alternate".into());
    if rel == "alternate" && it.link.is_empty() {
        it.link = href.trim().to_string();
        return true;
    }
    false
}

fn looks_like_feed(body: &str) -> bool {
    let head: String = body.chars().take(2000).collect::<String>().to_ascii_lowercase();
    head.contains("<rss") || head.contains("<feed") || head.contains("<rdf:rdf")
}

/// A web page's own feed link (`<link rel="alternate" type="application/rss+xml" href=...>`).
pub fn discover_feed(page_url: &str, html: &str) -> Option<String> {
    let re = regex::Regex::new(r#"(?is)<link\b[^>]*>"#).ok()?;
    let href = regex::Regex::new(r#"(?is)\bhref\s*=\s*["']([^"']+)["']|(?is)\bhref\s*=\s*([^\s"'>]+)"#).ok()?;
    let base = url::Url::parse(page_url).ok()?;
    for m in re.find_iter(html) {
        let tag = m.as_str().to_ascii_lowercase();
        if tag.contains("alternate") && (tag.contains("application/rss+xml") || tag.contains("application/atom+xml")) {
            let Some(h) = href.captures(m.as_str()).and_then(|c| c.get(1).or(c.get(2))) else { continue };
            let Ok(u) = base.join(&clean_text(h.as_str())) else { continue };
            // A public page has no business sending Aru to this PC or the home network.
            if matches!(u.scheme(), "http" | "https") && (is_private(&base) || !is_private(&u)) {
                return Some(u.to_string());
            }
        }
    }
    None
}

/// This PC or the local network. You can follow a feed there by typing its address.
fn is_private(u: &url::Url) -> bool {
    match u.host() {
        Some(url::Host::Ipv4(ip)) => private_ip(ip.into()),
        Some(url::Host::Ipv6(ip)) => private_ip(ip.into()),
        Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost") || d.ends_with(".local"),
        None => true,
    }
}

fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified(),
        IpAddr::V6(ip) => {
            let first = ip.segments()[0];
            ip.to_ipv4_mapped().is_some_and(|v| private_ip(v.into()))
                || ip.is_loopback()
                || ip.is_unspecified()
                || first & 0xfe00 == 0xfc00
                || first & 0xffc0 == 0xfe80
        }
    }
}

/// Keeps a public site from sending Aru to this PC or the home network, by a
/// redirect or by a name that leads there. The name you typed yourself may
/// (your own server at home), and then so may what it points to.
#[derive(Clone)]
struct Doors {
    typed: Arc<str>,
    /// Where the typed name led the first time. It can't change its mind.
    home: Arc<OnceLock<bool>>,
}

impl Doors {
    fn at_home(&self) -> bool {
        self.home.get() == Some(&true)
    }

    /// The addresses of `name` that Aru may connect to.
    fn admit(&self, name: &str, found: Vec<SocketAddr>) -> Vec<SocketAddr> {
        if name.eq_ignore_ascii_case(&self.typed) && !found.is_empty() {
            let home = *self.home.get_or_init(|| found.iter().all(|a| private_ip(a.ip())));
            return found.into_iter().filter(|a| private_ip(a.ip()) == home).collect();
        }
        found.into_iter().filter(|a| self.at_home() || !private_ip(a.ip())).collect()
    }

    fn client(&self) -> reqwest::ClientBuilder {
        let doors = self.clone();
        crate::http_client().dns_resolver(Arc::new(self.clone())).redirect(reqwest::redirect::Policy::custom(move |next| {
            if is_private(next.url()) && !doors.at_home() {
                return next.error("leads into the home network");
            }
            reqwest::redirect::Policy::limited(10).redirect(next)
        }))
    }
}

impl reqwest::dns::Resolve for Doors {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let doors = self.clone();
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let open = doors.admit(name.as_str(), found);
            if open.is_empty() {
                return Err("leads into the home network".into());
            }
            Ok(Box::new(open.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// The client for a feed or page at an address you typed.
fn client_for(http: &reqwest::Client, typed: &str) -> Result<reqwest::Client, String> {
    let url = url::Url::parse(typed).map_err(|e| e.to_string())?;
    if is_private(&url) {
        return Ok(http.clone());
    }
    let doors = Doors { typed: url.host_str().unwrap_or_default().into(), home: Arc::default() };
    doors.client().build().map_err(|e| e.to_string())
}

// ---------------------------------------------------------- keyword rules

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '+')).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// " word word " so phrases can be matched on whole words.
fn spaced(s: &str) -> String {
    format!(" {} ", words(s).join(" "))
}

/// Words that keep a story off a family-friendly notch. Whole words only,
/// so "Essex" or "Sussex" never trip "sex".
const UNFRIENDLY_WORDS: &[&str] = &[
    "sex", "sexual", "sexually", "sexy", "porn", "porno", "pornography", "pornographic", "nude", "nudes", "nudity", "naked", "topless", "erotic", "erotica", "explicit", "nsfw", "xxx", "onlyfans", "fetish",
    "rape", "raped", "rapes", "rapist", "raping", "murder", "murders", "murdered", "murderer", "murdering", "homicide", "stabbed", "stabbing", "stabbings", "beheaded", "beheading", "decapitated", "dismembered",
    "mutilated", "massacre", "massacred", "gore", "gory", "gruesome", "torture", "tortured", "corpse", "corpses", "suicide", "suicides", "overdose", "overdosed", "cocaine", "heroin", "fentanyl", "meth",
    "molested", "molestation", "molester", "paedophile", "pedophile", "paedophilia", "pedophilia", "incest", "prostitute", "prostitution", "brothel", "gunman", "gunmen", "fuck", "fucking", "shit", "bitch", "slut", "whore",
];

const UNFRIENDLY_PHRASES: &[&str] = &[
    "shot dead", "mass shooting", "school shooting", "terror attack", "suicide bomber", "sexual assault", "child abuse", "self harm", "adult content", "strip club", "sex tape", "18+",
    "graphic content", "graphic video", "graphic images", "warning graphic", "dead body", "body found", "bodies found", "found dead", "hacked to death", "beaten to death", "burned alive",
];

/// "Developing", "urgent" and "flash" alone are left out: "developing
/// countries", "urgent care" and "flash sale" aren't breaking news.
const BREAKING_WORDS: &[&str] = &["breaking"];
const BREAKING_PHRASES: &[&str] = &["just in", "developing story", "live updates", "news alert"];

const COOL_WORDS: &[&str] = &[
    "discovery", "discovered", "discovers", "discover", "breakthrough", "fossil", "fossils", "dinosaur", "dinosaurs", "telescope", "nasa", "isro", "esa", "spacex", "rocket", "astronaut", "astronauts", "mars", "moon",
    "eclipse", "aurora", "meteor", "comet", "asteroid", "galaxy", "supernova", "invention", "invented", "inventor", "robot", "robots", "scientists", "quantum", "rover", "satellite", "species",
];

const COOL_PHRASES: &[&str] = &["world record", "record breaking", "first ever", "for the first time", "new species", "northern lights", "black hole"];

fn has_any(text_words: &HashSet<String>, spaced_text: &str, ws: &[&str], phrases: &[&str]) -> bool {
    ws.iter().any(|w| text_words.contains(*w)) || phrases.iter().any(|p| spaced_text.contains(&format!(" {} ", words(p).join(" "))) || (p.contains('+') && spaced_text.contains(p)))
}

/// True unless the title, summary or tags carry adult, graphic or crude
/// content. Errs on the side of leaving a story out.
pub fn family_friendly(it: &Item) -> bool {
    let all = format!("{} {} {}", it.title, it.summary, it.categories.join(" "));
    let ws: HashSet<String> = words(&all).into_iter().collect();
    !has_any(&ws, &spaced(&all), UNFRIENDLY_WORDS, UNFRIENDLY_PHRASES)
}

/// "breaking", "cool" or "other", from the title and the feed's own tags.
pub fn classify(it: &Item) -> &'static str {
    let tags = it.categories.join(" ");
    let head = format!("{} {}", it.title, tags);
    let ws: HashSet<String> = words(&head).into_iter().collect();
    if has_any(&ws, &spaced(&head), BREAKING_WORDS, BREAKING_PHRASES) {
        return "breaking";
    }
    if has_any(&ws, &spaced(&head), COOL_WORDS, COOL_PHRASES) {
        return "cool";
    }
    "other"
}

/// The story's page without its #fragment: feeds (the BBC's, for one) list
/// a story twice with different guids but the same page.
fn link_key(link: &str) -> &str {
    link.split('#').next().unwrap_or(link).trim_end_matches('/')
}

fn story_id(source: &str, it: &Item) -> String {
    let key = if !it.link.is_empty() { link_key(&it.link) } else if !it.guid.is_empty() { &it.guid } else { &it.title };
    let h = Sha256::digest(format!("{source}\n{key}").as_bytes());
    h.iter().take(10).map(|b| format!("{b:02x}")).collect()
}

/// Which new stories may pop up: fresh, newsworthy, newest first.
pub fn alert_pick(new: &[Story], now: i64) -> Option<&Story> {
    let fresh = |s: &&Story| s.published.is_none_or(|p| now - p <= FRESH_SECS && p <= now + 3600);
    new.iter().filter(|s| s.kind == "breaking").find(fresh).or_else(|| new.iter().filter(|s| s.kind == "cool").find(fresh))
}

// --------------------------------------------------------------- storage

fn get_sources(conn: &Connection) -> Vec<Source> {
    db::get_setting(conn, SOURCES).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn put_sources(conn: &Connection, s: &[Source]) -> Result<(), String> {
    db::set_setting(conn, SOURCES, &serde_json::to_string(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn is_on(conn: &Connection) -> bool {
    db::get_setting(conn, ON).as_deref() == Some("1")
}

/// Store what's new (family-friendly only) and return those stories. A story
/// the feed still lists is never dropped, so it can't come back as new, and a
/// feed with nothing new writes nothing.
pub fn store(conn: &Connection, source: &str, items: &[Item], now: i64) -> Vec<Story> {
    // Without a date (or with one still to come), a story is as old as our first look at it.
    let time = |published: Option<i64>, seen: i64| published.map_or(seen, |p| p.min(seen));
    // Everything kept from this source: id, title, time, seen_at.
    let kept = conn.prepare("SELECT id, title, published, seen_at FROM news_stories WHERE source = ?1 ORDER BY rowid").and_then(|mut q| {
        let rows = q.query_map([source], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, time(r.get(2)?, r.get(3)?), r.get::<_, i64>(3)?)))?;
        rows.collect::<Result<Vec<_>, _>>()
    });
    let Ok(mut kept) = kept else { return vec![] };
    let mut by_id: HashMap<String, usize> = kept.iter().enumerate().map(|(i, k)| (k.0.clone(), i)).collect();
    let mut by_title: HashMap<String, usize> = kept.iter().enumerate().map(|(i, k)| (k.1.clone(), i)).collect();
    // A feed longer than the room there is: only its newest.
    let mut items: Vec<&Item> = items.iter().collect();
    if items.len() > KEEP_ROWS {
        items.sort_by_key(|it| std::cmp::Reverse(time(it.published, now)));
        items.truncate(KEEP_ROWS);
    }
    let mut listed = HashSet::new();
    let mut new = Vec::new();
    for it in items {
        // The same headline twice from one source (a repeated story, or a
        // podcast whose episodes all share a title) is shown once.
        let title: String = it.title.chars().take(300).collect();
        let id = story_id(source, it);
        let (a, b) = (by_id.get(&id), by_title.get(&title));
        if a.is_some() || b.is_some() {
            listed.extend(a.into_iter().chain(b));
            continue;
        }
        if !family_friendly(it) {
            continue;
        }
        let link = if it.link.starts_with("http://") || it.link.starts_with("https://") { it.link.clone() } else { String::new() };
        listed.insert(kept.len());
        by_id.insert(id.clone(), kept.len());
        by_title.insert(title.clone(), kept.len());
        kept.push((id.clone(), title.clone(), time(it.published, now), now));
        new.push(Story { id, source: source.into(), title, link, published: it.published, kind: classify(it).into(), seen_at: now });
    }
    // What the feed lists stays; the newest of the rest fill the room left.
    let mut order: Vec<usize> = (0..kept.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse((listed.contains(&i), kept[i].2)));
    let gone: Vec<&str> = order.iter().enumerate().filter(|(rank, i)| !listed.contains(*i) && (*rank >= KEEP_ROWS || kept[**i].3 < now - KEEP_SECS)).map(|(_, &i)| kept[i].0.as_str()).collect();
    if new.is_empty() && gone.is_empty() {
        return new;
    }
    // All in one write: a commit per story waits for the disk every time.
    let write = || -> rusqlite::Result<Vec<Story>> {
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        let mut added = Vec::new();
        {
            let mut put = tx.prepare("INSERT OR IGNORE INTO news_stories(id, source, title, link, published, kind, seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
            for st in new {
                if put.execute(params![st.id, st.source, st.title, st.link, st.published, st.kind, st.seen_at])? > 0 {
                    added.push(st);
                }
            }
            let mut drop = tx.prepare("DELETE FROM news_stories WHERE id = ?1")?;
            for id in gone {
                drop.execute([id])?;
            }
        }
        tx.commit()?;
        Ok(added)
    };
    // Nothing was saved: they are still new at the next look.
    write().unwrap_or_default()
}

/// The newest stories, and always the newest few of each source, so a quiet
/// local paper still shows beside busy ones.
pub fn recent(conn: &Connection, limit: i64) -> Vec<Story> {
    let sql = "WITH top AS (SELECT rowid AS r FROM news_stories ORDER BY COALESCE(published, seen_at) DESC, rowid LIMIT ?1),
        own AS (SELECT r FROM (SELECT rowid AS r, ROW_NUMBER() OVER (PARTITION BY source ORDER BY COALESCE(published, seen_at) DESC, rowid) AS n FROM news_stories) WHERE n <= ?2)
        SELECT id, source, title, link, published, kind, seen_at FROM news_stories
        WHERE rowid IN (SELECT r FROM top UNION SELECT r FROM own) ORDER BY COALESCE(published, seen_at) DESC, rowid";
    let Ok(mut q) = conn.prepare(sql) else { return vec![] };
    q.query_map([limit, PER_SOURCE], |r| Ok(Story { id: r.get(0)?, source: r.get(1)?, title: r.get(2)?, link: r.get(3)?, published: r.get(4)?, kind: r.get(5)?, seen_at: r.get(6)? }))
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

fn has_stories(conn: &Connection, source: &str) -> bool {
    conn.query_row("SELECT 1 FROM news_stories WHERE source = ?1 LIMIT 1", [source], |_| Ok(())).is_ok()
}

// ----------------------------------------------------------------- polling

#[derive(Default)]
struct Poll {
    last: HashMap<String, Instant>,
    /// url -> (ETag, Last-Modified) for conditional requests.
    cache: HashMap<String, (Option<String>, Option<String>)>,
    errors: HashMap<String, String>,
    last_alert: Option<Instant>,
    checked_at: Option<i64>,
}

fn poll() -> &'static Mutex<Poll> {
    static P: OnceLock<Mutex<Poll>> = OnceLock::new();
    P.get_or_init(Mutex::default)
}

enum Got {
    Body(String),
    NotModified,
}

async fn fetch(http: &reqwest::Client, url: &str, cond: Option<(Option<String>, Option<String>)>) -> Result<(Got, Option<String>, Option<String>), String> {
    let mut req = http.get(url).header("Accept", "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.9, text/html;q=0.5");
    if let Some((etag, lm)) = cond {
        if let Some(e) = etag {
            req = req.header("If-None-Match", e);
        }
        if let Some(l) = lm {
            req = req.header("If-Modified-Since", l);
        }
    }
    let mut resp = req.send().await.map_err(|e| if e.is_timeout() { "Timed out".to_string() } else { "Couldn't reach it".to_string() })?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok((Got::NotModified, None, None));
    }
    if !resp.status().is_success() {
        return Err(format!("The site answered {}", resp.status().as_u16()));
    }
    let h = |k: &str| resp.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let (etag, lm) = (h("etag"), h("last-modified"));
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| "The download broke off".to_string())? {
        let room = MAX_BYTES.saturating_sub(buf.len());
        buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if buf.len() >= MAX_BYTES {
            break;
        }
    }
    Ok((Got::Body(String::from_utf8_lossy(&buf).into_owned()), etag, lm))
}

/// Fetch a URL the user typed: a feed, or a page that names its feed.
async fn resolve(http: &reqwest::Client, url: &str) -> Result<(String, Feed), String> {
    let http = &client_for(http, url)?;
    let (got, _, _) = fetch(http, url, None).await?;
    let Got::Body(body) = got else { return Err("No feed there".into()) };
    if looks_like_feed(&body) {
        return Ok((url.to_string(), parse_feed(&body)));
    }
    let Some(feed_url) = discover_feed(url, &body) else {
        return Err("That page has no RSS or Atom feed. Look for an RSS link on the site and paste that.".into());
    };
    let (got, _, _) = fetch(http, &feed_url, None).await?;
    match got {
        Got::Body(b) if looks_like_feed(&b) => Ok((feed_url, parse_feed(&b))),
        _ => Err("That page's feed link doesn't lead to a feed".into()),
    }
}

fn normalise_url(raw: &str) -> Result<String, String> {
    let t = raw.trim();
    let with_scheme = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let u = url::Url::parse(&with_scheme).map_err(|_| "That isn't a web address".to_string())?;
    if u.scheme() != "https" && u.scheme() != "http" {
        return Err("Only http and https addresses work".into());
    }
    if u.host_str().is_none_or(|h| !h.contains('.') && h != "localhost") {
        return Err("That isn't a web address".into());
    }
    Ok(u.to_string())
}

/// One pass: read the feeds that are due, store what's new, maybe pop one up.
async fn tick(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (on, sources) = match st.db.lock() {
        Ok(db) => (is_on(&db), get_sources(&db)),
        Err(_) => return,
    };
    if !on || sources.is_empty() {
        return;
    }
    let mut fresh: Vec<Story> = Vec::new();
    let mut any = false;
    for s in &sources {
        let (due, cond) = {
            let p = poll().lock().unwrap_or_else(|e| e.into_inner());
            (p.last.get(&s.url).is_none_or(|t| t.elapsed() >= EVERY), p.cache.get(&s.url).cloned())
        };
        if !due {
            continue;
        }
        any = true;
        let res = match client_for(&st.http, &s.url) {
            Ok(http) => fetch(&http, &s.url, cond).await,
            Err(e) => Err(e),
        };
        // Removed while it was downloading: don't bring its stories back.
        let followed = |db: &Connection| get_sources(db).iter().any(|x| x.url == s.url);
        if st.db.lock().is_ok_and(|db| !followed(&db)) {
            continue;
        }
        let mut p = poll().lock().unwrap_or_else(|e| e.into_inner());
        p.last.insert(s.url.clone(), Instant::now());
        match res {
            Ok((Got::NotModified, _, _)) => {
                p.errors.remove(&s.url);
            }
            Ok((Got::Body(body), etag, lm)) => {
                p.errors.remove(&s.url);
                p.cache.insert(s.url.clone(), (etag, lm));
                drop(p);
                let feed = parse_feed(&body);
                drop(body);
                let now = chrono::Utc::now().timestamp();
                if let Some(db) = st.db.lock().ok().filter(|db| followed(db)) {
                    // A feed read for the first time fills the panel quietly.
                    let seeded = has_stories(&db, &s.url);
                    let new = store(&db, &s.url, &feed.items, now);
                    if seeded {
                        fresh.extend(new);
                    }
                }
            }
            Err(e) => {
                p.errors.insert(s.url.clone(), e);
            }
        }
    }
    if !any {
        return;
    }
    poll().lock().unwrap_or_else(|e| e.into_inner()).checked_at = Some(chrono::Utc::now().timestamp());
    let _ = app.emit("news:changed", ());
    let now = chrono::Utc::now().timestamp();
    if let Some(pick) = alert_pick(&fresh, now) {
        let mut p = poll().lock().unwrap_or_else(|e| e.into_inner());
        if p.last_alert.is_none_or(|t| t.elapsed() >= ALERT_GAP) {
            p.last_alert = Some(Instant::now());
            drop(p);
            let name = sources.iter().find(|s| s.url == pick.source).map(|s| s.title.clone()).unwrap_or_default();
            let body = if pick.kind == "breaking" { format!("Breaking · {name}") } else { name };
            crate::notch::alert(app, "news", pick.title.clone(), body, None);
        }
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        loop {
            let task = tauri::async_runtime::spawn({
                let app = app.clone();
                async move { tick(&app).await }
            });
            if task.await.is_err() {
                crate::life::log("news tick failed; continuing");
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

// ---------------------------------------------------------------- commands

type R<T> = Result<T, String>;

fn snapshot(st: &AppState) -> R<NewsState> {
    let db = st.db.lock().map_err(|_| "database busy")?;
    let p = poll().lock().unwrap_or_else(|e| e.into_inner());
    Ok(NewsState { on: is_on(&db), sources: get_sources(&db), stories: recent(&db, 80), errors: p.errors.clone(), checked_at: p.checked_at })
}

#[tauri::command]
pub fn news_state(state: State<AppState>) -> R<NewsState> {
    snapshot(&state)
}

#[tauri::command]
pub fn news_set_on(app: AppHandle, state: State<AppState>, on: bool) -> R<NewsState> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        db::set_setting(&db, ON, if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
    }
    let _ = app.emit("news:changed", ());
    snapshot(&state)
}

#[tauri::command]
pub async fn news_add_source(app: AppHandle, state: State<'_, AppState>, url: String, local: bool) -> R<NewsState> {
    let url = normalise_url(&url)?;
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        let have = get_sources(&db);
        if have.len() >= MAX_SOURCES {
            return Err(format!("You can follow up to {MAX_SOURCES} sources"));
        }
        if have.iter().any(|s| s.url == url) {
            return Err("You already follow that".into());
        }
    }
    let (feed_url, feed) = resolve(&state.http, &url).await?;
    if feed.items.is_empty() && feed.title.is_empty() {
        return Err("That feed is empty or isn't RSS or Atom".into());
    }
    let title = if feed.title.is_empty() { url::Url::parse(&feed_url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| feed_url.clone()) } else { feed.title.chars().take(80).collect() };
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        let mut have = get_sources(&db);
        if have.iter().any(|s| s.url == feed_url) {
            return Err("You already follow that".into());
        }
        have.push(Source { url: feed_url.clone(), title, local });
        put_sources(&db, &have)?;
        // Adding a source is also saying yes to News.
        db::set_setting(&db, ON, "1").map_err(|e| e.to_string())?;
        store(&db, &feed_url, &feed.items, chrono::Utc::now().timestamp());
    }
    {
        let mut p = poll().lock().unwrap_or_else(|e| e.into_inner());
        p.last.insert(feed_url.clone(), Instant::now());
        p.errors.remove(&feed_url);
    }
    let _ = app.emit("news:changed", ());
    snapshot(&state)
}

#[tauri::command]
pub fn news_remove_source(app: AppHandle, state: State<AppState>, url: String) -> R<NewsState> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        let have: Vec<Source> = get_sources(&db).into_iter().filter(|s| s.url != url).collect();
        put_sources(&db, &have)?;
        let _ = db.execute("DELETE FROM news_stories WHERE source = ?1", [&url]);
    }
    {
        let mut p = poll().lock().unwrap_or_else(|e| e.into_inner());
        p.last.remove(&url);
        p.cache.remove(&url);
        p.errors.remove(&url);
    }
    let _ = app.emit("news:changed", ());
    snapshot(&state)
}

#[tauri::command]
pub fn news_set_local(app: AppHandle, state: State<AppState>, url: String, local: bool) -> R<NewsState> {
    {
        let db = state.db.lock().map_err(|_| "database busy")?;
        let mut have = get_sources(&db);
        for s in have.iter_mut().filter(|s| s.url == url) {
            s.local = local;
        }
        put_sources(&db, &have)?;
    }
    let _ = app.emit("news:changed", ());
    snapshot(&state)
}

/// Read every feed now (the panel's Refresh).
#[tauri::command]
pub async fn news_refresh(app: AppHandle, state: State<'_, AppState>) -> R<NewsState> {
    poll().lock().unwrap_or_else(|e| e.into_inner()).last.clear();
    tick(&app).await;
    snapshot(&state)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel>
<title>Example Town &amp; Valley News</title><link>https://example.com/</link>
<item><title>BREAKING: Bridge reopens after repairs</title><link>https://example.com/a</link><guid>a-1</guid><pubDate>Thu, 17 Dec 2026 10:00:00 +0000</pubDate><category>Local</category></item>
<item><title><![CDATA[Scientists find a <b>new species</b> of frog]]></title><link>https://example.com/b</link><description>&lt;p&gt;Tiny &amp;amp; green&lt;/p&gt;</description><dc:date>2026-12-17T09:00:00Z</dc:date></item>
<item><title>Library extends weekend hours</title><link>https://example.com/c</link></item>
<item><title>Man stabbed outside bar</title><link>https://example.com/d</link></item>
<item><title>Council vote</title><link>https://example.com/e</link><description>Contains graphic content</description></item>
</channel></rss>"#;

    const ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title type="text">Sample Atom</title>
<link href="https://example.org/"/>
<entry><title>Telescope spots a comet</title><link rel="self" href="https://example.org/self"/><link href="https://example.org/comet"/><id>tag:example.org,2026:1</id><updated>2026-12-17T08:00:00Z</updated><category term="Space"/></entry>
<entry><title type="html">Rock &amp;amp; roll fair</title><link rel="alternate" href="https://example.org/fair"/><id>tag:example.org,2026:2</id><published>2026-12-16T08:00:00+01:00</published></entry>
</feed>"#;

    #[test]
    fn reads_rss() {
        let f = parse_feed(RSS);
        assert_eq!(f.title, "Example Town & Valley News");
        assert_eq!(f.items.len(), 5);
        assert_eq!(f.items[0].title, "BREAKING: Bridge reopens after repairs");
        assert_eq!(f.items[0].link, "https://example.com/a");
        assert_eq!(f.items[0].guid, "a-1");
        assert_eq!(f.items[0].published, Some(chrono::DateTime::parse_from_rfc3339("2026-12-17T10:00:00Z").unwrap().timestamp()));
        assert_eq!(f.items[1].title, "Scientists find a new species of frog");
        assert_eq!(f.items[1].summary.trim(), "Tiny & green");
        assert!(f.items[1].published.is_some());
        assert_eq!(f.items[0].categories, vec!["Local"]);
    }

    #[test]
    fn reads_atom() {
        let f = parse_feed(ATOM);
        assert_eq!(f.title, "Sample Atom");
        assert_eq!(f.items.len(), 2);
        assert_eq!(f.items[0].link, "https://example.org/comet");
        assert_eq!(f.items[0].categories, vec!["Space"]);
        assert_eq!(f.items[1].title, "Rock & roll fair");
        assert_eq!(f.items[1].link, "https://example.org/fair");
        assert_eq!(f.items[1].published, Some(chrono::DateTime::parse_from_rfc3339("2026-12-16T07:00:00Z").unwrap().timestamp()));
    }

    #[test]
    fn broken_feed_keeps_what_it_read() {
        let f = parse_feed("<rss><channel><title>T</title><item><title>One</title></item><item><title>Two</ti");
        assert_eq!(f.items.len(), 1);
        assert!(parse_feed("not xml at all").items.is_empty());
    }

    #[test]
    fn entities_and_tags() {
        assert_eq!(clean_text("It&#8217;s &amp;amp; <i>fine</i>&hellip;"), "It’s & fine …");
        assert_eq!(clean_text("A &unknown; B & C"), "A &unknown; B & C");
        assert_eq!(clean_text("&#x1F680; launch"), "🚀 launch");
    }

    fn item(title: &str) -> Item {
        Item { title: title.into(), ..Default::default() }
    }

    #[test]
    fn family_filter() {
        assert!(family_friendly(&item("Essex and Sussex share a new cycle path")));
        assert!(family_friendly(&item("Bridge reopens after repairs")));
        assert!(!family_friendly(&item("Man stabbed outside bar")));
        assert!(!family_friendly(&item("Police: body found near river")));
        assert!(!family_friendly(&item("Star's sex tape leaks")));
        assert!(!family_friendly(&item("New 18+ show announced")));
        assert!(!family_friendly(&Item { title: "Council vote".into(), summary: "Warning: graphic content".into(), ..Default::default() }));
        assert!(!family_friendly(&Item { title: "Story".into(), categories: vec!["NSFW".into()], ..Default::default() }));
    }

    #[test]
    fn breaking_and_cool() {
        assert_eq!(classify(&item("BREAKING: Bridge reopens")), "breaking");
        assert_eq!(classify(&item("Just in: schools open late tomorrow")), "breaking");
        assert_eq!(classify(&item("Scientists find a new species of frog")), "cool");
        assert_eq!(classify(&item("Teen sets a world record in speed cubing")), "cool");
        assert_eq!(classify(&item("Library extends weekend hours")), "other");
        assert_eq!(classify(&item("Aid for developing countries")), "other");
        // Whole words only: "Breakingham" isn't breaking, "Lemars" isn't Mars.
        assert_eq!(classify(&item("Breakingham fair returns to Lemars")), "other");
        assert_eq!(classify(&Item { title: "Road closures".into(), categories: vec!["Breaking News".into()], ..Default::default() }), "breaking");
    }

    #[test]
    fn stores_only_friendly_once_and_picks_alerts() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let f = parse_feed(RSS);
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-17T11:00:00Z").unwrap().timestamp();
        let new = store(&conn, "https://example.com/feed", &f.items, now);
        assert_eq!(new.len(), 3, "stabbing and graphic stories are dropped");
        assert!(store(&conn, "https://example.com/feed", &f.items, now).is_empty(), "seen once only");
        let pick = alert_pick(&new, now).unwrap();
        assert_eq!(pick.kind, "breaking");
        // Old news doesn't pop up.
        assert!(alert_pick(&new, now + 2 * 86_400).filter(|s| s.published.is_some()).is_none());
        assert_eq!(recent(&conn, 10).len(), 3);
        assert!(has_stories(&conn, "https://example.com/feed"));
    }

    #[test]
    fn repeats_are_stored_once_and_links_are_decoded() {
        let xml = r#"<rss><channel><title>T</title>
<item><title>Galaxy discovery casts light on stars</title><link>https://example.com/s1?at_medium=RSS&amp;at_campaign=rss</link><guid>https://example.com/s1#0</guid></item>
<item><title>Galaxy discovery casts light on stars</title><link>https://example.com/s1?at_medium=RSS&amp;at_campaign=rss</link><guid>https://example.com/s1#1</guid></item>
<item><title>Same page, new headline</title><link>https://example.com/s1?at_medium=RSS&amp;at_campaign=rss#x</link></item>
<item><title>Inside Science</title><link>https://example.com/ep1</link></item>
<item><title>Inside Science</title><link>https://example.com/ep2</link></item>
</channel></rss>"#;
        let f = parse_feed(xml);
        assert_eq!(f.items[0].link, "https://example.com/s1?at_medium=RSS&at_campaign=rss");
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let new = store(&conn, "src", &f.items, 1);
        let titles: Vec<&str> = new.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, vec!["Galaxy discovery casts light on stars", "Inside Science"]);
    }

    fn dated(title: &str, published: Option<i64>) -> Item {
        Item { title: title.into(), link: format!("https://example.com/{}", title.replace(' ', "-")), published, ..Item::default() }
    }

    /// `n` ordinary stories, ten minutes apart, newest first.
    fn feed_of(name: &str, n: i64, newest: i64) -> Vec<Item> {
        (0..n).map(|i| dated(&format!("{name} story {i}"), Some(newest - i * 600))).collect()
    }

    fn news_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn
    }

    #[test]
    fn an_unchanged_feed_writes_nothing_and_never_pops_up_again() {
        let conn = news_db();
        let now = 2_000_000_000;
        let mut feeds: Vec<(String, Vec<Item>)> = (0..20).map(|s| (format!("s{s}"), feed_of(&format!("s{s}"), 64, now - s * 60))).collect();
        // One feed gives no dates, one lists a date to come.
        feeds[0].1.push(dated("Breaking: bridge closed", None));
        feeds[1].1.push(dated("Breaking: storm on its way", Some(now + 3000)));
        let poll = |at: i64| feeds.iter().flat_map(|(s, items)| store(&conn, s, items, at)).collect::<Vec<_>>();
        assert_eq!(poll(now).len(), 20 * 64 + 2);
        let written = conn.total_changes();
        // Four polls an hour, then once more after more than a week.
        for at in [900, 1800, 2700, 3600, 8 * 86_400] {
            let again = poll(now + at);
            assert_eq!(alert_pick(&again, now + at), None, "an old story popped up again after {at} s");
            assert_eq!(again.len(), 0);
        }
        assert_eq!(conn.total_changes(), written);
        // Something that really is new still gets through, once.
        let mut items = feeds[7].1.clone();
        items.insert(0, dated("Breaking: ferry back in service", Some(now + 3700)));
        let new = store(&conn, "s7", &items, now + 4000);
        assert_eq!(alert_pick(&new, now + 4000).map(|s| s.title.as_str()), Some("Breaking: ferry back in service"));
        assert!(store(&conn, "s7", &items, now + 4900).is_empty());
    }

    #[test]
    fn a_story_that_changes_its_date_link_or_headline_isnt_new() {
        let conn = news_db();
        let now = 2_000_000_000;
        let first = dated("Breaking: vote tonight", Some(now - 5 * 86_400));
        assert_eq!(store(&conn, "a", std::slice::from_ref(&first), now).len(), 1);
        store(&conn, "b", &feed_of("b", 400, now), now);
        let redated = Item { published: Some(now + 60), ..first.clone() };
        let moved = Item { link: "https://example.com/elsewhere".into(), ..redated.clone() };
        let renamed = Item { title: "Breaking: vote is tonight".into(), ..redated.clone() };
        for it in [redated, moved, renamed] {
            assert_eq!(store(&conn, "a", &[it], now + 60), vec![]);
        }
    }

    #[test]
    fn a_busy_source_never_empties_a_quiet_one() {
        let conn = news_db();
        let now = 2_000_000_000;
        store(&conn, "quiet", &feed_of("quiet", 20, now - 60 * 86_400), now);
        for s in 0..19 {
            store(&conn, &format!("busy{s}"), &feed_of(&format!("busy{s}"), 100, now), now);
        }
        assert!(has_stories(&conn, "quiet"));
        let got = recent(&conn, 80);
        let quiet: Vec<&str> = got.iter().filter(|s| s.source == "quiet").map(|s| s.title.as_str()).collect();
        assert_eq!(quiet.len() as i64, PER_SOURCE);
        assert_eq!(quiet[0], "quiet story 0");
        assert!(got.windows(2).all(|w| w[0].published >= w[1].published), "newest first");
    }

    #[test]
    fn a_story_that_couldnt_be_saved_is_new_at_the_next_look() {
        let file = std::env::temp_dir().join(format!("aru-news-{}.db", rand::random::<u64>()));
        let open = || Connection::open(&file).unwrap();
        let (conn, other) = (open(), open());
        conn.execute_batch(SCHEMA).unwrap();
        conn.busy_timeout(Duration::ZERO).unwrap();
        let items = feed_of("a", 5, 1000);
        other.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert_eq!(store(&conn, "a", &items, 1000), vec![]);
        other.execute_batch("COMMIT").unwrap();
        assert_eq!(store(&conn, "a", &items, 1900).len(), 5);
        drop((conn, other));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_long_feed_keeps_its_newest_and_stays_put() {
        let conn = news_db();
        let now = 2_000_000_000;
        // Oldest first, as some podcasts list theirs.
        let mut items = feed_of("pod", 2000, now);
        items.reverse();
        assert_eq!(store(&conn, "pod", &items, now).len(), KEEP_ROWS);
        assert_eq!(recent(&conn, 1)[0].title, "pod story 0");
        assert_eq!(store(&conn, "pod", &items, now + 900), vec![]);
        // What the feed no longer lists makes room, and goes after a week.
        assert_eq!(store(&conn, "pod", &feed_of("pod two", 300, now + 900), now + 900).len(), KEEP_ROWS);
        assert_eq!(recent(&conn, 10_000).len(), KEEP_ROWS);
        store(&conn, "pod", &feed_of("pod three", 1, now + 8 * 86_400), now + 8 * 86_400);
        assert_eq!(recent(&conn, 10_000).len(), 1);
    }

    #[test]
    fn finds_feed_on_a_page() {
        let html = r#"<html><head><link rel="stylesheet" href="/a.css"><link rel="alternate" type="application/rss+xml" title="RSS" href="/feed.xml"></head></html>"#;
        assert_eq!(discover_feed("https://news.example.com/town/", html).as_deref(), Some("https://news.example.com/feed.xml"));
        assert_eq!(discover_feed("https://x.example.com", "<html></html>"), None);
        // A link without an address, or one into the home network, doesn't stop the search.
        let link = |href: &str| format!("<link rel=alternate type=application/rss+xml {href}>");
        let html = [link(""), link("href=\"http://127.0.0.1:47615/x\""), link("href=http://[::1]/x"), link("href='http://192.168.1.1/x'"), link("href=/feed.xml")].concat();
        assert_eq!(discover_feed("https://x.example.com/a", &html).as_deref(), Some("https://x.example.com/feed.xml"));
        // Someone following a page on their own network means it.
        assert_eq!(discover_feed("http://192.168.1.5/", &link("href=/feed.xml")).as_deref(), Some("http://192.168.1.5/feed.xml"));
    }

    #[test]
    fn a_public_name_cant_lead_home() {
        let at = |ips: &[&str]| -> Vec<SocketAddr> { ips.iter().map(|ip| SocketAddr::new(ip.parse().unwrap(), 0)).collect() };
        let doors = |typed: &str| Doors { typed: typed.into(), home: Arc::default() };
        let d = doors("news.example.com");
        assert_eq!(d.admit("news.example.com", at(&["93.184.216.34", "10.0.0.1"])), at(&["93.184.216.34"]));
        assert_eq!(d.admit("news.example.com", at(&["127.0.0.1"])), at(&[]), "it led elsewhere before");
        assert_eq!(d.admit("cdn.example.com", at(&["169.254.169.254", "::ffff:192.168.1.1", "1.1.1.1"])), at(&["1.1.1.1"]));
        // Your own server at home, under a name of its own.
        let d = doors("rss.my-home.com");
        assert_eq!(d.admit("rss.my-home.com", at(&["192.168.1.5"])), at(&["192.168.1.5"]));
        assert_eq!(d.admit("nas.my-home.com", at(&["192.168.1.6"])), at(&["192.168.1.6"]));
    }

    #[tokio::test]
    async fn a_redirect_cant_lead_home() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = server.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = server.accept().await.unwrap();
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).await.unwrap();
                let path = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap_or_default().to_string();
                let to = match path.as_str() {
                    "/feed" => format!("http://127.0.0.1:{}/secret", addr.port()),
                    "/moved" => format!("http://feeds.example:{}/new", addr.port()),
                    _ => String::new(),
                };
                log.lock().unwrap().push(path);
                let head = if to.is_empty() { "200 OK".to_string() } else { format!("302 Found\r\nLocation: {to}") };
                let _ = s.write_all(format!("HTTP/1.1 {head}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await;
            }
        });
        let doors = Doors { typed: "feeds.example".into(), home: Arc::default() };
        // Stands in for a public server.
        let http = doors.client().no_proxy().resolve("feeds.example", addr).build().unwrap();
        assert!(fetch(&http, &format!("http://feeds.example:{}/feed", addr.port()), None).await.is_err());
        assert!(fetch(&http, &format!("http://feeds.example:{}/moved", addr.port()), None).await.is_ok());
        assert_eq!(*seen.lock().unwrap(), ["/feed", "/moved", "/new"]);
        // By a name that really leads to this PC: only if it's the one you typed.
        let get = |typed: &str| {
            let http = Doors { typed: typed.into(), home: Arc::default() }.client().no_proxy().build().unwrap();
            async move { fetch(&http, &format!("http://localhost:{}/named", addr.port()), None).await.is_ok() }
        };
        assert!(!get("feeds.example").await);
        assert!(get("localhost").await);
    }

    #[test]
    fn a_less_than_sign_isnt_a_tag() {
        assert_eq!(clean_text("Inflation &lt; 2% target reached"), "Inflation < 2% target reached");
        assert_eq!(clean_text("a &lt; b &lt;b&gt;bold&lt;/b&gt; I <3 it"), "a < b bold I <3 it");
        assert_eq!(clean_text("ends with <b"), "ends with <b");
    }

    #[test]
    fn urls() {
        assert_eq!(normalise_url("example.com/rss").unwrap(), "https://example.com/rss");
        assert!(normalise_url("file:///etc/passwd").is_err());
        assert!(normalise_url("javascript:alert(1)").is_err());
        assert!(normalise_url("hello").is_err());
    }
}
