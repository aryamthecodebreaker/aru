//! Song lyrics for the Now playing panel, from LRCLIB (lrclib.net): free,
//! no key, no account.
//!
//! Off until the user turns it on. Even then a song is looked up only while
//! the panel is open (the page asks; nothing here runs by itself), and what
//! is sent is its title, artist and length. Answers are kept in memory for
//! the last few songs, never on disk.

use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::system::media::NowPlaying;
use crate::{db, AppState};

pub const ON: &str = "lyrics.on";
const API: &str = "https://lrclib.net/api";
/// LRCLIB asks apps to say who they are, with a version and a home page.
const CLIENT: &str = concat!("Aru/", env!("CARGO_PKG_VERSION"), " (https://tryaru.app)");
const TIMEOUT: Duration = Duration::from_secs(12);
/// A search answers with up to 20 songs, words included.
const MAX_BYTES: usize = 2 * 1024 * 1024;
const KEEP: usize = 30;
/// Shorter is a jingle, longer a podcast or a film: neither is looked up.
const SONG_SECS: std::ops::RangeInclusive<f64> = 30.0..=900.0;
/// Timed lines only fit a recording of the same length.
const SAME_LENGTH_SECS: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Found,
    Instrumental,
    /// LRCLIB doesn't have it.
    Missing,
    /// Not looked up: no artist, or not the length of a song.
    NotASong,
}

/// What the panel shows. `title` and `artist` are the track's own, so the
/// page can tell an answer for the song before.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lyrics {
    pub title: String,
    pub artist: String,
    pub status: Status,
    /// LRC text: "[01:23.45] words", one line each.
    pub synced: Option<String>,
    pub plain: Option<String>,
}

/// One LRCLIB record.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// What is asked for: the names without the extras players add.
#[derive(Debug, Clone, PartialEq)]
struct Query {
    title: String,
    artist: String,
    secs: Option<f64>,
}

// ------------------------------------------------------------------ names

/// "(Official Video)", "[4K Remaster]", "(feat. Someone)". "(Live)" and
/// "(Acoustic)" stay: those are other recordings.
static EXTRAS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*[\(\[][^\)\]]*\b(official|video|audio|lyrics?|visuali[sz]er|remaster(ed)?|hd|hq|4k|mv|m/v|feat|ft|featuring)\b[^\)\]]*[\)\]]").unwrap()
});
/// "Song - Remastered 2011", "Song - 2009 Remaster".
static REMASTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+-\s+[^-]*\bremaster(ed)?\b[^-]*$").unwrap());
/// YouTube's channel names: "Someone - Topic", "SomeoneVEVO".
static CHANNEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(\s+-\s+topic|\s*vevo)$").unwrap());
/// Where a list of artists goes on past the first.
static MORE_ARTISTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*(,|;|\s(feat|ft|featuring)\b).*$").unwrap());

/// Lower-case letters and digits only, to compare names.
fn plain_name(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn is_browser(app: &str) -> bool {
    matches!(app, "Chrome" | "Edge" | "Firefox" | "YouTube Music") || ["brave", "opera", "vivaldi", "chromium", "arc"].contains(&app.to_lowercase().as_str())
}

/// The song to ask for, or None when this isn't one.
fn query(np: &NowPlaying) -> Option<Query> {
    if np.duration_s.is_some_and(|d| !SONG_SECS.contains(&d)) {
        return None;
    }
    let mut artist = CHANNEL.replace(np.artist.trim(), "").trim().to_string();
    let bare = EXTRAS.replace_all(np.title.trim(), "");
    let mut title = REMASTER.replace(&bare, "").trim().to_string();
    // Videos are often named "Artist - Song", with the channel as the artist.
    if let Some((a, t)) = title.split_once(" - ").map(|(a, t)| (a.trim().to_string(), t.trim().to_string())) {
        if !a.is_empty() && !t.is_empty() && (is_browser(&np.app) || plain_name(&a) == plain_name(&artist)) {
            (artist, title) = (a, t);
        }
    }
    (!artist.is_empty() && !title.is_empty()).then_some(Query { title, artist, secs: np.duration_s })
}

// ---------------------------------------------------------------- answers

fn text(s: &Option<String>) -> Option<String> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The words without their times, for a recording of another length.
fn untimed(lrc: &str) -> String {
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(\s*\[[^\]\n]*\])+[ \t]*").unwrap());
    TAGS.replace_all(lrc, "").trim().to_string()
}

fn same_length(r: &Record, q: &Query) -> bool {
    match (r.duration, q.secs) {
        (Some(a), Some(b)) => (a - b).abs() <= SAME_LENGTH_SECS,
        // No length to compare: trust the name.
        _ => true,
    }
}

/// A record as (status, timed, plain); None when it has nothing to show.
fn usable(r: &Record, q: &Query) -> Option<(Status, Option<String>, Option<String>)> {
    let synced = text(&r.synced_lyrics);
    let plain = text(&r.plain_lyrics).or_else(|| synced.as_deref().map(untimed).filter(|t| !t.is_empty()));
    let synced = synced.filter(|_| same_length(r, q));
    match (&synced, &plain) {
        (None, None) => r.instrumental.then_some((Status::Instrumental, None, None)),
        _ => Some((Status::Found, synced, plain)),
    }
}

/// Whether `artist` (as `plain_name` gives it) is one of the names in
/// `credit`: "Ash" is in "Ana & Ash" but not in "Johnny Cash".
fn credits(credit: &str, artist: &str) -> bool {
    let words: Vec<String> = credit.split(|c: char| !c.is_alphanumeric()).map(plain_name).filter(|w| !w.is_empty()).collect();
    (0..words.len()).any(|from| {
        let mut name = String::new();
        words[from..].iter().any(|w| {
            name.push_str(w);
            name == artist
        })
    })
}

/// The best of a search: the same song by the same artist, timed before
/// plain, then the nearest length. A search also returns other people's
/// songs with similar names; those are never shown.
fn best<'a>(list: &'a [Record], q: &Query) -> Option<&'a Record> {
    let (title, artist) = (plain_name(&q.title), plain_name(MORE_ARTISTS.replace(&q.artist, "").as_ref()));
    if title.is_empty() || artist.is_empty() {
        return None;
    }
    let off = |r: &Record| match (r.duration, q.secs) {
        (Some(a), Some(b)) => (a - b).abs(),
        _ => 0.0,
    };
    list.iter()
        .filter(|r| {
            let t = plain_name(&EXTRAS.replace_all(r.track_name.as_deref().unwrap_or(""), ""));
            t == title && credits(r.artist_name.as_deref().unwrap_or(""), &artist)
        })
        .filter_map(|r| usable(r, q).map(|u| (r, u.1.is_none())))
        .min_by(|(a, x), (b, y)| x.cmp(y).then(off(a).total_cmp(&off(b))))
        .map(|(r, _)| r)
}

// ---------------------------------------------------------------- network

const UNREACHABLE: &str = "Couldn't reach LRCLIB. Check your connection.";

/// GET as JSON; None for "not found". A busy LRCLIB (503) is asked once more.
async fn get<T: serde::de::DeserializeOwned>(http: &reqwest::Client, path: &str, params: &[(&str, String)]) -> Result<Option<T>, String> {
    let mut url = url::Url::parse(&format!("{API}/{path}")).map_err(|e| e.to_string())?;
    url.query_pairs_mut().extend_pairs(params);
    let mut again = true;
    loop {
        let mut res = http
            .get(url.clone())
            .header("User-Agent", CLIENT)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|_| UNREACHABLE.to_string())?;
        match res.status().as_u16() {
            404 => return Ok(None),
            503 if again => {
                again = false;
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
            429 | 503 => return Err("LRCLIB is busy. Try again in a minute.".into()),
            s if !res.status().is_success() => return Err(format!("LRCLIB couldn't answer (error {s}).")),
            _ => {}
        }
        let mut body = Vec::new();
        while let Some(part) = res.chunk().await.map_err(|_| UNREACHABLE.to_string())? {
            if body.len() + part.len() > MAX_BYTES {
                return Err("LRCLIB sent more than lyrics.".into());
            }
            body.extend_from_slice(&part);
        }
        return serde_json::from_slice(&body).map(Some).map_err(|_| "LRCLIB sent something Aru can't read.".into());
    }
}

/// The exact song first; if LRCLIB doesn't have it under these names, one
/// search with only the first artist.
async fn look_up(http: &reqwest::Client, q: &Query) -> Result<Option<(Status, Option<String>, Option<String>)>, String> {
    let mut params = vec![("track_name", q.title.clone()), ("artist_name", q.artist.clone())];
    if let Some(d) = q.secs {
        params.push(("duration", format!("{}", d.round())));
    }
    if let Some(found) = get::<Record>(http, "get", &params).await?.and_then(|r| usable(&r, q)) {
        return Ok(Some(found));
    }
    let first = MORE_ARTISTS.replace(&q.artist, "").to_string();
    let list: Vec<Record> = get(http, "search", &[("track_name", q.title.clone()), ("artist_name", first)]).await?.unwrap_or_default();
    Ok(best(&list, q).and_then(|r| usable(r, q)))
}

// ---------------------------------------------------------------- command

type Key = (String, String, Option<i64>);
static RECENT: Mutex<VecDeque<(Key, Lyrics)>> = Mutex::new(VecDeque::new());

/// Lyrics for what's playing now. Refuses while lyrics are off, whatever
/// the page thinks.
#[tauri::command]
pub async fn lyrics_now(state: State<'_, AppState>) -> Result<Option<Lyrics>, String> {
    let on = {
        let db = state.db.lock().map_err(|_| "database busy")?;
        db::get_setting(&db, ON).as_deref() == Some("1")
    };
    if !on {
        return Err("Lyrics are off.".into());
    }
    let Some(np) = state.media.lock().map_err(|_| "media busy")?.clone() else { return Ok(None) };
    let answer = |(status, synced, plain)| Lyrics { title: np.title.clone(), artist: np.artist.clone(), status, synced, plain };
    let Some(q) = query(&np) else { return Ok(Some(answer((Status::NotASong, None, None)))) };
    let key: Key = (np.title.clone(), np.artist.clone(), np.duration_s.map(|d| d.round() as i64));
    if let Some(hit) = RECENT.lock().ok().and_then(|r| r.iter().find(|(k, _)| *k == key).map(|(_, l)| l.clone())) {
        return Ok(Some(hit));
    }
    let got = answer(look_up(&state.http, &q).await?.unwrap_or((Status::Missing, None, None)));
    if let Ok(mut r) = RECENT.lock() {
        r.retain(|(k, _)| *k != key);
        if r.len() >= KEEP {
            r.pop_front();
        }
        r.push_back((key, got.clone()));
    }
    Ok(Some(got))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn np(app: &str, title: &str, artist: &str, secs: f64) -> NowPlaying {
        NowPlaying { title: title.into(), artist: artist.into(), app: app.into(), duration_s: Some(secs), ..Default::default() }
    }

    fn asks(app: &str, title: &str, artist: &str) -> (String, String) {
        let q = query(&np(app, title, artist, 200.0)).unwrap();
        (q.title, q.artist)
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn names_lose_what_players_add() {
        assert_eq!(asks("Spotify", "Paper Boats", "Lumen Tide"), pair("Paper Boats", "Lumen Tide"));
        assert_eq!(asks("Spotify", "Paper Boats - Remastered 2011", "Lumen Tide"), pair("Paper Boats", "Lumen Tide"));
        assert_eq!(asks("Spotify", "Paper Boats (feat. Ana)", "Lumen Tide"), pair("Paper Boats", "Lumen Tide"));
        assert_eq!(asks("Chrome", "Lumen Tide - Paper Boats (Official Video) [4K]", "LumenTideVEVO"), pair("Paper Boats", "Lumen Tide"));
        assert_eq!(asks("Chrome", "Paper Boats", "Lumen Tide - Topic"), pair("Paper Boats", "Lumen Tide"));
        // Other recordings and real names stay whole.
        assert_eq!(asks("Spotify", "Paper Boats (Live)", "Lumen Tide"), pair("Paper Boats (Live)", "Lumen Tide"));
        assert_eq!(asks("Spotify", "Paper - Boats", "Lumen Tide"), pair("Paper - Boats", "Lumen Tide"));
    }

    #[test]
    fn only_songs_are_looked_up() {
        assert!(query(&np("Chrome", "Weekly call", "", 200.0)).is_none(), "no artist");
        assert!(query(&np("Chrome", "Long talk", "Someone", 3600.0)).is_none(), "too long");
        assert!(query(&np("Chrome", "Jingle", "Someone", 8.0)).is_none(), "too short");
        assert!(query(&NowPlaying { duration_s: None, ..np("VLC", "Paper Boats", "Lumen Tide", 0.0) }).is_some(), "length unknown");
    }

    fn rec(track: &str, artist: &str, secs: f64, synced: bool) -> Record {
        Record {
            track_name: Some(track.into()),
            artist_name: Some(artist.into()),
            duration: Some(secs),
            synced_lyrics: synced.then(|| "[00:01.00] one\n[00:02.00] two".into()),
            plain_lyrics: Some("one\ntwo".into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_search_never_shows_someone_elses_song() {
        let q = Query { title: "Paper Boats".into(), artist: "Lumen Tide, Ana".into(), secs: Some(200.0) };
        assert!(best(&[rec("Paper Boats", "Other Band", 200.0, true), rec("Paper Planes", "Lumen Tide", 200.0, true)], &q).is_none());
        let short = Query { artist: "Ash".into(), ..q.clone() };
        assert!(best(&[rec("Paper Boats", "Johnny Cash", 200.0, true)], &short).is_none(), "part of another name");
        for same in ["Ash", "Ana & Ash", "A.S.H.", "ash feat. Ana"] {
            assert!(best(&[rec("Paper Boats", same, 200.0, true)], &short).is_some(), "{same}");
        }
        let list = [rec("Paper Boats", "Lumen Tide", 200.0, false), rec("Paper boats (feat. Ana)", "Lumen Tide & Ana", 202.0, true), rec("Paper Boats", "Lumen Tide", 203.0, true)];
        assert_eq!(best(&list, &q).unwrap().duration, Some(202.0), "timed first, then the nearest length");
    }

    #[test]
    fn times_are_dropped_for_another_length() {
        let q = Query { title: "Paper Boats".into(), artist: "Lumen Tide".into(), secs: Some(200.0) };
        let mut r = rec("Paper Boats", "Lumen Tide", 240.0, true);
        r.plain_lyrics = None;
        assert_eq!(usable(&r, &q), Some((Status::Found, None, Some("one\ntwo".into()))));
        assert_eq!(usable(&Record { instrumental: true, ..Default::default() }, &q), Some((Status::Instrumental, None, None)));
        assert_eq!(usable(&Record::default(), &q), None);
    }

    #[test]
    fn reads_lrclib_records() {
        let r: Record = serde_json::from_str(r#"{"id":1,"trackName":"Paper Boats","artistName":"Lumen Tide","albumName":null,"duration":200.4,"instrumental":false,"plainLyrics":"one","syncedLyrics":null}"#).unwrap();
        assert_eq!((r.track_name.as_deref(), r.duration, r.synced_lyrics), (Some("Paper Boats"), Some(200.4), None));
    }

    /// Asks the real LRCLIB (`--ignored`, see lyrics-probe.yml). Prints
    /// counts only: no words from a real song belong in a log.
    #[tokio::test]
    #[ignore]
    async fn real_lyrics() {
        let http = reqwest::Client::new();
        for (app, title, artist, secs) in [
            ("Spotify", "Bohemian Rhapsody - Remastered 2011", "Queen", 354.0),
            ("Chrome", "Rick Astley - Never Gonna Give You Up (Official Video) (4K Remaster)", "Rick Astley", 213.0),
            ("Spotify", "Blinding Lights", "The Weeknd", 200.0),
        ] {
            let q = query(&np(app, title, artist, secs)).unwrap();
            let (status, synced, plain) = look_up(&http, &q).await.unwrap().unwrap_or_else(|| panic!("nothing for {title}"));
            let lines = |t: &Option<String>| t.as_ref().map_or(0, |t| t.lines().count());
            println!("{title}: {status:?}, {} timed lines, {} plain", lines(&synced), lines(&plain));
            assert_eq!(status, Status::Found);
            assert!(lines(&synced) > 10, "{title} should be timed");
        }
        let none = Query { title: "Zzqx Not A Song 77123".into(), artist: "Nobody Zzqx".into(), secs: Some(200.0) };
        assert_eq!(look_up(&http, &none).await.unwrap(), None);
    }
}
