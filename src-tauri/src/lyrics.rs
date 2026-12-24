//! Song lyrics for the Now playing panel, from LRCLIB (lrclib.net): free,
//! no key, no account.
//!
//! Off until the user turns it on. Even then a song is looked up only while
//! the panel is open (the page asks; nothing here runs by itself), and what
//! is sent is its title, artist and length. Answers are kept in memory for
//! the last few songs, never on disk.

use std::collections::{HashMap, VecDeque};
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
/// Spotify can give a length short of the recording: 185.95 s for a song of
/// 191 s (24 Dec 2026). Most likely that is crossfade, which overlaps songs
/// by up to 12 s.
const CROSSFADE_SECS: f64 = 12.0;
/// Two versions whose lines come this close together tell the same timing.
const SAME_TIMING_SECS: f64 = 1.5;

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
    id: Option<i64>,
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
    /// How much longer than `secs` the recording may really be.
    cut: f64,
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
    (!artist.is_empty() && !title.is_empty()).then_some(Query { title, artist, secs: np.duration_s, cut: if np.app == "Spotify" { CROSSFADE_SECS } else { 0.0 } })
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

/// Seconds the record is longer than the player says; None when either is
/// silent about it (then the name is trusted).
fn longer(r: &Record, q: &Query) -> Option<f64> {
    Some(r.duration? - q.secs?)
}

fn same_length(r: &Record, q: &Query) -> bool {
    longer(r, q).is_none_or(|d| d.abs() <= SAME_LENGTH_SECS)
}

/// Whether the times in `r` can be right for what's playing.
fn could_fit(r: &Record, q: &Query) -> bool {
    longer(r, q).is_none_or(|d| (-SAME_LENGTH_SECS..=q.cut + SAME_LENGTH_SECS).contains(&d))
}

type Found = (Status, Option<String>, Option<String>);

/// A record as (status, timed, plain); None when it has nothing to show.
fn usable(r: &Record, timed: bool) -> Option<Found> {
    let synced = text(&r.synced_lyrics);
    let plain = text(&r.plain_lyrics).or_else(|| synced.as_deref().map(untimed).filter(|t| !t.is_empty()));
    let synced = synced.filter(|_| timed);
    match (&synced, &plain) {
        (None, None) => r.instrumental.then_some((Status::Instrumental, None, None)),
        _ => Some((Status::Found, synced, plain)),
    }
}

/// When each line is first sung, by its words. Only used to compare versions.
fn sung_at(lrc: &str) -> HashMap<String, f64> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\[(\d{1,3}):(\d{1,2}(?:[.:]\d{1,3})?)\](?:\s*\[[^\]]*\])*(.*)$").unwrap());
    static OFFSET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^\s*\[offset:\s*([+-]?\d+)\s*\]").unwrap());
    let offset = OFFSET.captures(lrc).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(0.0) / 1000.0;
    let mut out = HashMap::new();
    for c in lrc.lines().filter_map(|l| LINE.captures(l)) {
        let words = plain_name(&c[3]);
        let (Ok(m), Ok(s)) = (c[1].parse::<f64>(), c[2].replace(':', ".").parse::<f64>()) else { continue };
        if !words.is_empty() {
            out.entry(words).or_insert(m * 60.0 + s - offset);
        }
    }
    out
}

/// How many seconds later `b` sings the same lines than `a` (the middle
/// one); None when they share too few lines to say.
fn shift(a: &HashMap<String, f64>, b: &HashMap<String, f64>) -> Option<f64> {
    let mut by: Vec<f64> = a.iter().filter_map(|(w, t)| Some(b.get(w)? - t)).collect();
    by.sort_by(f64::total_cmp);
    (by.len() >= 3).then(|| by[by.len() / 2])
}

/// The version whose timing most others share. One badly timed version of
/// the right length used to be enough to put every line seconds ahead of the
/// voice ("High Hopes", 24 Dec 2026). None when nothing timed can fit, or
/// when versions of another length say something else and it isn't clear who
/// is right: then the words are shown without times.
fn agreed<'a>(list: &[&'a Record], q: &Query) -> Option<&'a Record> {
    let timed: Vec<_> = list.iter().filter(|r| could_fit(r, q)).filter_map(|r| Some((*r, sung_at(r.synced_lyrics.as_deref()?)))).filter(|(_, t)| !t.is_empty()).collect();
    let votes: Vec<usize> = timed.iter().map(|(_, a)| timed.iter().filter(|(_, b)| shift(a, b).is_some_and(|d| d.abs() <= SAME_TIMING_SECS)).count().max(1)).collect();
    // The first of the most agreed: the list starts with the best match.
    let win = (0..timed.len()).rev().max_by_key(|i| votes[*i])?;
    let (record, times) = &timed[win];
    let near = same_length(record, q);
    let against = (0..timed.len()).filter(|i| same_length(timed[*i].0, q) != near && shift(times, &timed[*i].1).is_none_or(|d| d.abs() > SAME_TIMING_SECS)).map(|i| votes[i]).max().unwrap_or(0);
    // Another length needs a clearer majority than the length being played.
    let sure = if near { votes[win] > against } else { votes[win] >= 2 && votes[win] >= 3 * against };
    sure.then_some(*record)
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

/// What to show from LRCLIB's exact match and its search: agreed times if
/// there are any, else plain words, nearest length first. A search also
/// returns other people's songs with similar names; those are never shown.
fn choose(exact: Option<&Record>, search: &[Record], q: &Query) -> Option<Found> {
    let (title, artist) = (plain_name(&q.title), plain_name(MORE_ARTISTS.replace(&q.artist, "").as_ref()));
    let mut list: Vec<&Record> = search
        .iter()
        .filter(|r| {
            let t = plain_name(&EXTRAS.replace_all(r.track_name.as_deref().unwrap_or(""), ""));
            !title.is_empty() && !artist.is_empty() && t == title && credits(r.artist_name.as_deref().unwrap_or(""), &artist)
        })
        // The same record again would vote twice.
        .filter(|r| exact.is_none_or(|e| e.id.is_none() || e.id != r.id))
        .collect();
    let off = |r: &Record| longer(r, q).map_or(0.0, f64::abs);
    list.sort_by(|a, b| off(a).total_cmp(&off(b)));
    list.splice(0..0, exact);
    if let Some(r) = agreed(&list, q) {
        return usable(r, true);
    }
    list.iter().find_map(|r| usable(r, false))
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

/// Asks for the exact song, and for every version of it to check the times
/// against. One of the two answers is enough to show something.
async fn look_up(http: &reqwest::Client, q: &Query) -> Result<Option<Found>, String> {
    let mut params = vec![("track_name", q.title.clone()), ("artist_name", q.artist.clone())];
    if let Some(d) = q.secs {
        params.push(("duration", format!("{}", d.round())));
    }
    let first = MORE_ARTISTS.replace(&q.artist, "").to_string();
    let all = [("track_name", q.title.clone()), ("artist_name", first)];
    let (exact, search) = tokio::join!(get::<Record>(http, "get", &params), get::<Vec<Record>>(http, "search", &all));
    let (exact, search, failed) = match (exact, search) {
        (Err(e), Err(_)) => return Err(e),
        (Ok(x), Ok(s)) => (x, s.unwrap_or_default(), None),
        (Ok(x), Err(e)) => (x, vec![], Some(e)),
        (Err(e), Ok(s)) => (None, s.unwrap_or_default(), Some(e)),
    };
    match (choose(exact.as_ref(), &search, q), failed) {
        // Half an answer with nothing in it isn't "LRCLIB doesn't have it".
        (None, Some(e)) => Err(e),
        (found, _) => Ok(found),
    }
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

    /// Made-up words, one line every 2.5 s from `start`.
    fn at(start: f64) -> String {
        ["one", "two", "three", "four", "five"].iter().enumerate().map(|(i, w)| format!("[00:{:05.2}] {w}\n", start + i as f64 * 2.5)).collect()
    }

    fn timed(secs: f64, start: f64) -> Record {
        Record { synced_lyrics: Some(at(start)), ..rec("Paper Boats", "Lumen Tide", secs, false) }
    }

    /// When the first line of what's shown is sung; None for plain words.
    fn starts(exact: Option<&Record>, search: &[Record], q: &Query) -> Option<f64> {
        choose(exact, search, q).unwrap().1.map(|t| sung_at(&t)["one"])
    }

    fn song(app: &str, secs: f64) -> Query {
        query(&np(app, "Paper Boats", "Lumen Tide", secs)).unwrap()
    }

    fn rec(track: &str, artist: &str, secs: f64, synced: bool) -> Record {
        Record {
            track_name: Some(track.into()),
            artist_name: Some(artist.into()),
            duration: Some(secs),
            synced_lyrics: synced.then(|| at(1.0)),
            plain_lyrics: Some("one\ntwo".into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_search_never_shows_someone_elses_song() {
        let q = Query { artist: "Lumen Tide, Ana".into(), ..song("VLC", 200.0) };
        assert!(choose(None, &[rec("Paper Boats", "Other Band", 200.0, true), rec("Paper Planes", "Lumen Tide", 200.0, true)], &q).is_none());
        let short = Query { artist: "Ash".into(), ..q.clone() };
        assert!(choose(None, &[rec("Paper Boats", "Johnny Cash", 200.0, true)], &short).is_none(), "part of another name");
        for same in ["Ash", "Ana & Ash", "A.S.H.", "ash feat. Ana"] {
            assert!(choose(None, &[rec("Paper Boats", same, 200.0, true)], &short).is_some(), "{same}");
        }
        let list = [rec("Paper Boats", "Lumen Tide", 200.0, false), rec("Paper boats (feat. Ana)", "Lumen Tide & Ana", 202.0, true)];
        assert_eq!(starts(None, &list, &q), Some(1.0), "timed before plain");
    }

    #[test]
    fn times_are_dropped_for_another_length() {
        let q = song("VLC", 200.0);
        let mut r = rec("Paper Boats", "Lumen Tide", 240.0, true);
        r.plain_lyrics = None;
        assert_eq!(choose(Some(&r), &[], &q), Some((Status::Found, None, Some("one\ntwo\nthree\nfour\nfive".into()))));
        assert_eq!(choose(Some(&Record { instrumental: true, ..Default::default() }), &[], &q), Some((Status::Instrumental, None, None)));
        assert_eq!(choose(Some(&Record::default()), &[], &q), None);
    }

    /// 24 Dec 2026, "High Hopes" on Spotify: singing from about 9 s, a length
    /// given 5 s short, and one version of that length timed 5 s early.
    #[test]
    fn one_early_version_loses_to_the_many() {
        let early = timed(185.7, 3.68);
        let others: Vec<Record> = [8.50, 8.52, 8.58, 8.58, 9.02, 9.07, 9.92, 10.29].iter().map(|t| timed(191.0, *t)).collect();
        assert!(starts(Some(&early), &others, &song("Spotify", 185.947)).unwrap() > 8.4);
        // A player whose lengths are right: another length has no say.
        assert_eq!(starts(Some(&early), &others, &song("Apple Music", 185.947)), Some(3.68));
        // One bad version among several of the right length.
        let same: Vec<Record> = others.iter().map(|r| Record { duration: Some(186.0), ..r.clone() }).collect();
        assert!(starts(Some(&early), &same, &song("Apple Music", 185.947)).unwrap() > 8.4);
    }

    #[test]
    fn words_stand_still_when_versions_disagree_and_nobody_can_tell() {
        let q = song("Spotify", 186.0);
        assert_eq!(starts(Some(&timed(186.0, 3.7)), &[timed(191.0, 8.6), timed(191.0, 8.7)], &q), None);
        assert_eq!(starts(None, &[timed(191.0, 8.6)], &q), None, "one version of another length is only a guess");
        assert_eq!(starts(None, &[timed(191.0, 8.6), timed(191.0, 8.7)], &q), Some(8.6));
        assert_eq!(starts(Some(&timed(186.0, 3.7)), &[], &q), Some(3.7), "nobody disagrees");
        assert_eq!(starts(Some(&timed(186.0, 3.7)), &[timed(191.0, 4.0)], &q), Some(3.7), "a longer version that agrees");
    }

    #[test]
    fn versions_are_compared_by_their_words() {
        let credits = format!("[00:00.00] Written by nobody\n{}", at(5.0));
        assert_eq!(shift(&sung_at(&at(5.0)), &sung_at(&credits)), Some(0.0), "a credit line isn't singing");
        assert_eq!(shift(&sung_at(&at(5.0)), &sung_at("[00:01.00] else")), None);
        assert_eq!(sung_at("[offset:+500]\n[01:02.50][01:09.00] one")["one"], 62.0);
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
        // Sung from about 9 s; the version nearest Spotify's length says 3.7.
        let q = query(&np("Spotify", "High Hopes", "Panic! At The Disco", 185.947)).unwrap();
        let (_, synced, _) = look_up(&http, &q).await.unwrap().unwrap();
        let first = sung_at(&synced.expect("High Hopes should be timed")).into_values().fold(f64::MAX, f64::min);
        println!("High Hopes: first line at {first} s");
        assert!((8.0..11.0).contains(&first));
        let none = Query { title: "Zzqx Not A Song 77123".into(), artist: "Nobody Zzqx".into(), secs: Some(200.0), cut: 0.0 };
        assert_eq!(look_up(&http, &none).await.unwrap(), None);
    }
}
