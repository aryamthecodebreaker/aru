//! Now playing. On Windows from its own media controls (the same source as
//! the volume flyout), so Spotify, browsers, YouTube Music etc. all work. On
//! macOS from Spotify and Apple Music (see `imp` below).

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// e.g. "Spotify.exe" or "Chrome"
    pub app: String,
    pub playing: bool,
    /// data: URL of the cover art, when the app provides one.
    pub art: Option<String>,
    pub position_s: Option<f64>,
    pub duration_s: Option<f64>,
    /// Playback speed, when it's known and isn't normal.
    pub rate: Option<f64>,
    /// When `position_s` was true (unix ms), so a page opened later can still
    /// work out where the song is. Set by the background loop as it sends.
    pub at_ms: Option<i64>,
    /// How many seconds of `position_s` were counted on from the player's
    /// own last report, for `Tracker` to check.
    #[serde(skip)]
    pub counted_s: Option<f64>,
}

impl NowPlaying {
    pub fn track_key(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{}", self.app, self.title, self.artist)
    }
}

/// What the background media loop should do after one reading.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    /// Send this to the pages (`media:changed`).
    pub emit: Option<Option<NowPlaying>>,
    /// Pop the pill for this track.
    pub alert: Option<NowPlaying>,
}

/// Keeps the media loop cheap on a busy PC. Cover art is read once per
/// track and kept for the last few tracks, so a player that flips between
/// two sessions (two tabs, a tab and Spotify) doesn't re-read and re-send
/// a large picture every second. The pages hear about a track only when
/// something they show changes: the playhead is extrapolated in the page,
/// so it's sent again only after a seek. A track pops the pill at most once
/// a minute.
///
/// 18-19 Dec 2026: on 0.3.6 the old loop sent the full reading, picture
/// included, every second while something played, and Aru.exe grew from
/// 24 MB to 3.6 GB overnight.
#[derive(Default)]
pub struct Tracker {
    last: Option<NowPlaying>,
    last_at: Option<std::time::Instant>,
    last_key: String,
    art: std::collections::VecDeque<Art>,
    alerted: std::collections::VecDeque<(String, std::time::Instant)>,
    /// The last reading's time, and whether it was this track, playing.
    seen: Option<(std::time::Instant, String, bool)>,
    /// The latest moment this track was known not to be playing yet, and
    /// whether it was seen paused then. If not, another one was on show, and
    /// this one may have been playing behind it.
    not_before: Option<(std::time::Instant, bool)>,
    /// When a small drift was last put right.
    nudged: Option<std::time::Instant>,
}

/// A track's cover, as far as it's known.
struct Art {
    key: String,
    data: Option<String>,
    tries: u32,
    at: std::time::Instant,
}

const ART_KEEP: usize = 4;
/// Some players name the track before its cover is ready, so a missing one is
/// asked for a few more times, then left alone.
const ART_TRIES: u32 = 3;
const ART_RETRY: std::time::Duration = std::time::Duration::from_secs(5);
const SEEK_SECS: f64 = 2.0;
/// The oldest a position can be when it was given for a song about to start:
/// Spotify repeats a paused one every 4.5 s.
const REPEAT_SECS: f64 = 5.0;
/// Off by less than a seek but enough to put lyrics ahead of the voice: put
/// right too, but not over and over for a player whose clock is unsteady.
const DRIFT_SECS: f64 = 0.4;
const DRIFT_AGAIN: std::time::Duration = std::time::Duration::from_secs(10);
const ALERT_AGAIN: std::time::Duration = std::time::Duration::from_secs(60);

impl Tracker {
    /// One reading (`probe`, without art). `read_art` is called only for a
    /// track whose picture isn't known yet.
    pub fn step(
        &mut self,
        probe: Option<NowPlaying>,
        read_art: impl FnOnce() -> Option<String>,
        now: std::time::Instant,
    ) -> Step {
        let mut out = Step::default();
        let np = probe.map(|mut n| {
            let key = n.track_key();
            n.art = match self.art.iter_mut().find(|a| a.key == key) {
                Some(a) => {
                    if a.data.is_none() && a.tries < ART_TRIES && now.duration_since(a.at) >= ART_RETRY {
                        a.data = read_art();
                        a.tries += 1;
                        a.at = now;
                    }
                    a.data.clone()
                }
                None => {
                    let data = read_art();
                    if self.art.len() >= ART_KEEP {
                        self.art.pop_front();
                    }
                    self.art.push_back(Art { key, data: data.clone(), tries: 1, at: now });
                    data
                }
            };
            n
        });
        let np = np.map(|n| self.settle(n, now));
        let key = np.as_ref().map(NowPlaying::track_key).unwrap_or_default();
        if key != self.last_key {
            self.last_key = key.clone();
            if let Some(n) = np.as_ref().filter(|n| n.playing) {
                self.alerted
                    .retain(|(_, t)| now.duration_since(*t) < ALERT_AGAIN);
                if !self.alerted.iter().any(|(k, _)| *k == key) {
                    self.alerted.push_back((key, now));
                    out.alert = Some(n.clone());
                }
            }
        }
        let elapsed = self
            .last_at
            .map(|t| now.duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        let mut changed = differs(self.last.as_ref(), np.as_ref(), elapsed, SEEK_SECS);
        if !changed && self.nudged.is_none_or(|t| now.duration_since(t) >= DRIFT_AGAIN) && differs(self.last.as_ref(), np.as_ref(), elapsed, DRIFT_SECS) {
            self.nudged = Some(now);
            changed = true;
        }
        if changed {
            self.last = np.clone();
            self.last_at = Some(now);
            out.emit = Some(np);
        }
        out
    }

    /// Takes back time that was counted before the song was playing. Spotify
    /// repeats a paused position every 4.5 s with a new time on it, so just
    /// after Play that time is up to 4.5 s before the music started.
    fn settle(&mut self, mut n: NowPlaying, now: std::time::Instant) -> NowPlaying {
        let key = n.track_key();
        if let Some((at, was, playing)) = &self.seen {
            if *was != key || !*playing {
                self.not_before = Some((*at, *was == key));
            }
        }
        self.seen = Some((now, key, n.playing));
        if let (true, Some(pos), Some(counted), Some((start, paused))) = (n.playing, n.position_s, n.counted_s, self.not_before) {
            let early = counted - now.duration_since(start).as_secs_f64();
            // Older than that behind another song: it was playing all along.
            if early > 0.0 && (paused || early <= REPEAT_SECS) {
                n.position_s = Some((pos - early * n.rate.unwrap_or(1.0)).max(0.0));
            }
        }
        n
    }
}

/// Whether `new` shows something the pages don't have yet. `elapsed`:
/// seconds since `old` was sent; `slack`: how far off the playhead may be.
fn differs(old: Option<&NowPlaying>, new: Option<&NowPlaying>, elapsed: f64, slack: f64) -> bool {
    match (old, new) {
        (None, None) => false,
        (Some(a), Some(b)) => {
            let same_but_playhead = NowPlaying {
                position_s: None,
                counted_s: None,
                ..a.clone()
            } == NowPlaying {
                position_s: None,
                counted_s: None,
                ..b.clone()
            };
            if !same_but_playhead {
                return true;
            }
            match (a.position_s, b.position_s) {
                (Some(p), Some(q)) => {
                    let expected = if a.playing { p + elapsed * a.rate.unwrap_or(1.0) } else { p };
                    // The very same number again is a player that doesn't
                    // say when it read it, not a seek.
                    p != q && (q - expected).abs() > slack
                }
                (None, None) => false,
                _ => true,
            }
        }
        _ => true,
    }
}

/// Where the song is now. Windows hands out the position a player last
/// reported, with when it did: seconds ago for Spotify, at the last play or
/// seek for a browser. Times are Windows' own, 100 ns since 1601.
#[cfg_attr(not(windows), allow(dead_code))]
fn live_position(position: f64, reported: i64, now: i64, rate: f64, duration: Option<f64>) -> f64 {
    let age = (now - reported) as f64 / 1e7;
    // Some players never fill in when: a day old means "don't know".
    if reported <= 0 || !(0.0..86_400.0).contains(&age) {
        return position;
    }
    (position + age * rate).min(duration.unwrap_or(f64::INFINITY))
}

#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub fn app_label(aumid: &str) -> String {
    let a = aumid.to_lowercase();
    for (needle, name) in [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("zunemusic", "Media Player"),
        ("applemusic", "Apple Music"),
        ("youtube", "YouTube Music"),
        ("vlc", "VLC"),
    ] {
        if a.contains(needle) {
            return name.into();
        }
    }
    aumid.rsplit(['!', '\\']).next().unwrap_or(aumid).trim_end_matches(".exe").to_string()
}

#[cfg(windows)]
mod imp {
    use super::*;
    use base64::Engine;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};

    thread_local! {
        /// One session manager per thread, made once. Asking Windows for a
        /// new one on every reading (once a second) leaked ~2.4 KB a call
        /// whenever something was playing: ~200 MB a day (soak, 19 Dec 2026).
        /// Leaked on purpose: releasing a WinRT object from a thread-local
        /// destructor at exit (under the loader lock) can hang the process.
        static MANAGER: std::cell::Cell<Option<&'static Manager>> = const { std::cell::Cell::new(None) };
    }

    fn session() -> Option<Session> {
        let mgr = match MANAGER.with(|m| m.get()) {
            Some(m) => m,
            None => {
                let m: &'static Manager = Box::leak(Box::new(Manager::RequestAsync().ok()?.get().ok()?));
                MANAGER.with(|c| c.set(Some(m)));
                m
            }
        };
        // Nothing playing comes back as an error (a null session).
        mgr.GetCurrentSession().ok()
    }

    fn art(r: &IRandomAccessStreamReference) -> Option<String> {
        let stream = r.OpenReadAsync().ok()?.get().ok()?;
        let size = u32::try_from(stream.Size().ok()?).ok().filter(|n| (1..=4_000_000).contains(n))?;
        let mime = stream.ContentType().map(|h| h.to_string()).unwrap_or_else(|_| "image/png".into());
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        reader.LoadAsync(size).ok()?.get().ok()?;
        let mut buf = vec![0u8; size as usize];
        reader.ReadBytes(&mut buf).ok()?;
        let mime = if mime.is_empty() { "image/png".to_string() } else { mime };
        Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(buf)))
    }

    /// `with_art`: decoding cover art is the slow part; only do it on track change.
    pub fn now_playing(with_art: bool) -> Option<NowPlaying> {
        let s = session()?;
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let title = props.Title().ok()?.to_string();
        if title.is_empty() {
            return None;
        }
        let info = s.GetPlaybackInfo().ok();
        let playing = info.as_ref().and_then(|i| i.PlaybackStatus().ok()).is_some_and(|st| st == Status::Playing);
        let rate = info.and_then(|i| i.PlaybackRate().ok()?.Value().ok()).filter(|r| (0.1..=10.0).contains(r));
        let timeline = s.GetTimelineProperties().ok();
        let secs = |d: windows::Foundation::TimeSpan| d.Duration as f64 / 10_000_000.0;
        let duration_s = timeline.as_ref().and_then(|t| t.EndTime().ok()).map(secs).filter(|d| *d > 0.0);
        let reported = timeline.as_ref().and_then(|t| t.Position().ok()).map(secs);
        let position_s = timeline.as_ref().and_then(|t| {
            let at = secs(t.Position().ok()?);
            if !playing {
                return Some(at);
            }
            let reported_at = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            // Unix time to Windows time.
            let now = chrono::Utc::now().timestamp_micros() * 10 + 116_444_736_000_000_000;
            Some(live_position(at, reported_at, now, rate.unwrap_or(1.0), duration_s))
        });
        Some(NowPlaying {
            title,
            artist: props.Artist().map(|h| h.to_string()).unwrap_or_default(),
            album: props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(),
            app: app_label(&s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()),
            playing,
            art: if with_art { props.Thumbnail().ok().and_then(|t| art(&t)) } else { None },
            position_s,
            duration_s,
            rate: rate.filter(|r| *r != 1.0),
            at_ms: None,
            counted_s: position_s.zip(reported).filter(|_| playing).map(|(live, at)| (live - at) / rate.unwrap_or(1.0)),
        })
    }

    pub fn control(action: &str) -> Result<(), String> {
        let s = session().ok_or("Nothing is playing.")?;
        let op = match action {
            "toggle" => s.TryTogglePlayPauseAsync(),
            "next" => s.TrySkipNextAsync(),
            "prev" => s.TrySkipPreviousAsync(),
            _ => return Err("unknown media action".into()),
        };
        op.map_err(|e| e.to_string())?.get().map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Fields as the AppleScripts below print them, with a separator no title has:
/// title, artist, album, state, position (s), duration (s), artwork URL.
/// Numbers may use a decimal comma, depending on the Mac's region.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_mac_track(app: &str, out: &str) -> Option<NowPlaying> {
    let f: Vec<String> = out.split('\u{1f}').map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    let title = f.first().cloned().unwrap_or_default();
    if title.is_empty() || title == "missing value" {
        return None;
    }
    let text = |i: usize| f.get(i).map(|s| s.to_string()).filter(|s| s != "missing value").unwrap_or_default();
    let num = |i: usize| f.get(i).and_then(|s| s.replace(',', ".").parse::<f64>().ok()).filter(|n| n.is_finite() && *n >= 0.0);
    Some(NowPlaying {
        title,
        artist: text(1),
        album: text(2),
        app: app.to_string(),
        playing: f.get(3).is_some_and(|s| s == "playing"),
        art: Some(text(6)).filter(|u| u.starts_with("https://")),
        position_s: num(4),
        duration_s: num(5).filter(|d| *d > 0.0),
        ..Default::default()
    })
}

/// macOS has no public "now playing" API for other apps, so Aru asks the
/// two players that can be scripted, Spotify and Apple Music, and only
/// while they're running (asking never launches them). macOS asks once
/// whether Aru may control each.
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::system::macos::{osascript, running};

    const PLAYERS: [(&str, &str, &str); 2] = [
        ("com.spotify.client", "Spotify", "Spotify"),
        ("com.apple.Music", "Music", "Apple Music"),
    ];

    fn script(app: &str) -> String {
        // Spotify gives durations in ms and has artwork URLs; Music doesn't.
        let (dur, art) = if app == "Spotify" {
            ("(duration of current track) / 1000", "artwork url of current track")
        } else {
            ("duration of current track", "\"\"")
        };
        format!(
            "tell application \"{app}\"\n\
             if player state is stopped then return \"\"\n\
             set t to current track\n\
             set s to character id 31\n\
             return (name of t) & s & (artist of t) & s & (album of t) & s & (player state as string) & s & (player position as string) & s & ({dur} as string) & s & ({art})\n\
             end tell"
        )
    }

    pub fn now_playing(_with_art: bool) -> Option<NowPlaying> {
        let mut paused = None;
        for (id, app, label) in PLAYERS {
            if !running(id) {
                continue;
            }
            let Some(np) = osascript(&script(app)).ok().and_then(|o| parse_mac_track(label, &o)) else { continue };
            if np.playing {
                return Some(np);
            }
            paused.get_or_insert(np);
        }
        paused
    }

    pub fn control(action: &str) -> Result<(), String> {
        let verb = match action {
            "toggle" => "playpause",
            "next" => "next track",
            "prev" => "previous track",
            _ => return Err("unknown media action".into()),
        };
        let np = now_playing(false).ok_or("Nothing is playing in Spotify or Music.")?;
        let app = PLAYERS.iter().find(|p| p.2 == np.app).map(|p| p.1).ok_or("Nothing is playing.")?;
        osascript(&format!("tell application \"{app}\" to {verb}")).map(|_| ())
    }
}

/// Linux: every MPRIS player on the session bus (Spotify, browsers, VLC,
/// Rhythmbox...), read over one kept connection. Whatever that can't answer
/// is asked with `gdbus`, which ships with GLib and also drives the players.
#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::system::linux::run;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;
    use zbus::blocking::{connection::Builder, Connection};
    use zbus::zvariant::{OwnedValue, Value};

    const PREFIX: &str = "org.mpris.MediaPlayer2.";
    /// How long a player that doesn't answer is waited for.
    const PATIENCE: Duration = Duration::from_secs(2);

    static BUS: Mutex<Option<Connection>> = Mutex::new(None);
    static CONNECTING: AtomicBool = AtomicBool::new(false);

    /// The kept connection, if there is one. Else one is made on its own
    /// thread for a later look, so a bus that is gone or silent holds up nobody.
    fn bus() -> Option<Connection> {
        let kept = BUS.lock().ok()?.clone().filter(|c| !c.is_closed());
        if kept.is_none() && !CONNECTING.swap(true, Ordering::SeqCst) {
            let made = std::thread::Builder::new().name("aru-media-bus".into()).spawn(|| {
                let new = Builder::session().and_then(|b| b.method_timeout(PATIENCE).build()).ok();
                if let Ok(mut b) = BUS.lock() {
                    *b = new;
                }
                CONNECTING.store(false, Ordering::SeqCst);
            });
            if made.is_err() {
                CONNECTING.store(false, Ordering::SeqCst);
            }
        }
        kept
    }

    fn timed_out(e: &zbus::Error) -> bool {
        matches!(e, zbus::Error::InputOutput(e) if e.kind() == std::io::ErrorKind::TimedOut)
    }

    /// `players` over the connection. None: ask with gdbus.
    fn names(bus: &Connection) -> Option<Vec<String>> {
        let reply = bus.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &());
        let all = match reply {
            Ok(m) => m.body().deserialize::<Vec<String>>().ok()?,
            Err(e) => {
                if let Ok(mut b) = BUS.lock() {
                    *b = None;
                }
                // Already waited; gdbus would wait again for the same silence.
                return timed_out(&e).then(Vec::new);
            }
        };
        Some(all.into_iter().filter(|n| n.starts_with(PREFIX)).collect())
    }

    /// Everything about one player in one question. None: ask with gdbus.
    fn look(bus: &Connection, dest: &str) -> Option<Option<NowPlaying>> {
        let reply = bus.call_method(Some(dest), "/org/mpris/MediaPlayer2", Some("org.freedesktop.DBus.Properties"), "GetAll", &("org.mpris.MediaPlayer2.Player",));
        let mut all = match reply {
            Ok(m) => m.body().deserialize::<HashMap<String, OwnedValue>>().ok()?,
            Err(e) => return timed_out(&e).then_some(None),
        };
        let status = text(all.get("PlaybackStatus")?)?;
        if status.contains("Stopped") {
            return Some(None);
        }
        let meta = HashMap::<String, OwnedValue>::try_from(all.remove("Metadata")?).ok()?;
        let position = whole(all.get("Position")?)?;
        let get = |key| meta.get(key).and_then(|v| text(v)).filter(|t| !t.is_empty());
        let Some(title) = get("xesam:title") else { return Some(None) };
        Some(Some(NowPlaying {
            title,
            artist: get("xesam:artist").unwrap_or_default(),
            album: get("xesam:album").unwrap_or_default(),
            playing: status.contains("Playing"),
            art: get("mpris:artUrl"),
            position_s: Some(position as f64 / 1e6),
            duration_s: meta.get("mpris:length").and_then(|v| whole(v)).map(|us| us as f64 / 1e6).filter(|d| *d > 0.0),
            ..Default::default()
        }))
    }

    /// One string, or the first of a list, on one line.
    fn text(v: &Value) -> Option<String> {
        match v {
            Value::Str(s) => Some(s.replace(['\n', '\r', '\t'], " ")),
            Value::Array(a) => a.first().filter(|v| matches!(v, Value::Str(_))).and_then(text),
            _ => None,
        }
    }

    fn whole(v: &Value) -> Option<i64> {
        match *v {
            Value::I64(n) => Some(n),
            Value::U64(n) => n.try_into().ok(),
            Value::I32(n) => Some(n.into()),
            Value::U32(n) => Some(n.into()),
            _ => None,
        }
    }

    fn call(dest: &str, method: &str, args: &[&str]) -> Result<String, String> {
        let mut a = vec!["call", "--session", "--timeout", "2", "--dest", dest, "--object-path", "/org/mpris/MediaPlayer2", "--method", method];
        a.extend_from_slice(args);
        run("gdbus", &a)
    }

    fn players() -> Vec<String> {
        let Ok(out) = run(
            "gdbus",
            &["call", "--session", "--timeout", "2", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.ListNames"],
        ) else {
            return vec![];
        };
        out.split('\'').filter(|n| n.starts_with(PREFIX)).map(str::to_string).collect()
    }

    fn prop(dest: &str, name: &str) -> Option<String> {
        call(dest, "org.freedesktop.DBus.Properties.Get", &["org.mpris.MediaPlayer2.Player", name]).ok()
    }

    /// One player with gdbus, a question at a time.
    fn ask(dest: &str) -> Option<NowPlaying> {
        let status = prop(dest, "PlaybackStatus")?;
        if status.contains("Stopped") {
            return None;
        }
        let meta = prop(dest, "Metadata")?;
        let mut np = parse_mpris(&meta)?;
        np.playing = status.contains("Playing");
        np.position_s = prop(dest, "Position").and_then(|p| super::gvariant_int(&p)).map(|us| us as f64 / 1e6);
        Some(np)
    }

    fn read(bus: Option<&Connection>, dest: &str, with_art: bool) -> Option<NowPlaying> {
        let mut np = bus.and_then(|b| look(b, dest)).unwrap_or_else(|| ask(dest))?;
        np.app = app_label(dest.trim_start_matches(PREFIX).split('.').next().unwrap_or(""));
        if !with_art {
            np.art = None;
        } else if let Some(path) = np.art.as_deref().filter(|a| a.starts_with("file://")).and_then(|a| url::Url::parse(a).ok()?.to_file_path().ok()) {
            use base64::Engine;
            // Any app on the bus can name any file here, so only pictures are read out.
            np.art = std::fs::metadata(&path)
                .ok()
                .filter(|m| m.is_file() && m.len() < 4_000_000)
                .and_then(|_| std::fs::read(&path).ok())
                .and_then(|b| Some(format!("data:{};base64,{}", super::picture_mime(&b)?, base64::engine::general_purpose::STANDARD.encode(&b))));
        } else if !np.art.as_deref().is_some_and(|a| a.starts_with("https://")) {
            np.art = None;
        }
        Some(np)
    }

    pub fn now_playing(with_art: bool) -> Option<NowPlaying> {
        now_playing_on(bus().as_ref(), with_art)
    }

    fn now_playing_on(bus: Option<&Connection>, with_art: bool) -> Option<NowPlaying> {
        let mut paused = None;
        for p in bus.and_then(names).unwrap_or_else(players) {
            let Some(np) = read(bus, &p, with_art) else { continue };
            if np.playing {
                return Some(np);
            }
            paused.get_or_insert(np);
        }
        paused
    }

    pub fn control(action: &str) -> Result<(), String> {
        let method = match action {
            "toggle" => "org.mpris.MediaPlayer2.Player.PlayPause",
            "next" => "org.mpris.MediaPlayer2.Player.Next",
            "prev" => "org.mpris.MediaPlayer2.Player.Previous",
            _ => return Err("unknown media action".into()),
        };
        let list = players();
        // The one playing, else the first paused one.
        let target = list
            .iter()
            .find(|p| prop(p, "PlaybackStatus").is_some_and(|s| s.contains("Playing")))
            .or_else(|| list.iter().find(|p| prop(p, "PlaybackStatus").is_some_and(|s| s.contains("Paused"))))
            .ok_or("Nothing is playing.")?;
        call(target, method, &[]).map(|_| ())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::atomic::AtomicUsize;
        use std::sync::Arc;

        struct Player {
            status: &'static str,
            title: &'static str,
            asked: Arc<AtomicUsize>,
        }

        #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
        impl Player {
            #[zbus(property)]
            fn playback_status(&self) -> &str {
                self.asked.fetch_add(1, Ordering::SeqCst);
                self.status
            }
            #[zbus(property)]
            fn metadata(&self) -> HashMap<String, Value<'_>> {
                HashMap::from([
                    ("xesam:title".into(), self.title.into()),
                    ("xesam:artist".into(), vec!["Band", "Guest"].into()),
                    ("mpris:length".into(), 200_000_000i64.into()),
                    ("mpris:artUrl".into(), "https://example.com/a.png".into()),
                ])
            }
            #[zbus(property)]
            fn position(&self) -> i64 {
                1_500_000
            }
        }

        /// On a bus of its own that `gdbus` isn't told about, so an answer
        /// can only have come over the connection, with no program started.
        #[test]
        fn a_look_starts_no_program() {
            use std::io::BufRead;
            let daemon = std::process::Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address"]).stdout(std::process::Stdio::piped()).spawn();
            let Ok(mut daemon) = daemon else { return eprintln!("skipped: no dbus-daemon here") };
            let mut address = String::new();
            std::io::BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
            let connect = || Builder::address(address.trim()).unwrap();
            let asked = Arc::new(AtomicUsize::new(0));
            let player = |name: &str, status, title| {
                let p = Player { status, title, asked: asked.clone() };
                connect().name(format!("{PREFIX}{name}")).unwrap().serve_at("/org/mpris/MediaPlayer2", p).unwrap().build().unwrap()
            };
            let bus = connect().method_timeout(PATIENCE).build().unwrap();
            assert_eq!(now_playing_on(Some(&bus), true), None);
            let _stopped = player("vlc", "Stopped", "Old");
            let _paused = player("firefox.instance_1", "Paused", "Later");
            assert_eq!(now_playing_on(Some(&bus), true).map(|n| (n.app, n.title, n.playing)), Some(("Firefox".into(), "Later".into(), false)));
            let playing = player("spotify", "Playing", "It's\nOn \\ \"air\"");
            let np = now_playing_on(Some(&bus), true).unwrap();
            assert_eq!((np.app.as_str(), np.title.as_str(), np.artist.as_str(), np.playing), ("Spotify", "It's On \\ \"air\"", "Band", true));
            assert_eq!((np.position_s, np.duration_s, np.art.as_deref()), (Some(1.5), Some(200.0), Some("https://example.com/a.png")));
            assert_eq!(now_playing_on(Some(&bus), false).unwrap().art, None);
            // One question a look, not one a detail.
            asked.store(0, Ordering::SeqCst);
            look(&bus, &format!("{PREFIX}spotify")).unwrap().unwrap();
            assert_eq!(asked.load(Ordering::SeqCst), 1);
            drop(playing);
            let _ = daemon.kill();
            let _ = daemon.wait();
        }
    }
}

/// The type of a picture from its first bytes; None if it isn't one.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn picture_mime(b: &[u8]) -> Option<&'static str> {
    use image::ImageFormat::*;
    let f = image::guess_format(b).ok()?;
    matches!(f, Png | Jpeg | Gif | WebP | Bmp).then(|| f.to_mime_type())
}

/// The first integer in a gdbus reply: "(<int64 1234>,)" -> 1234.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn gvariant_int(s: &str) -> Option<i64> {
    let re = regex::Regex::new(r"<(?:u?int(?:64|32) )?(-?\d+)>").ok()?;
    re.captures(s)?.get(1)?.as_str().parse().ok()
}

/// One string (or the first of a string list) for `key` in gdbus's dump of
/// an MPRIS Metadata dictionary.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn gvariant_str(meta: &str, key: &str) -> Option<String> {
    let re = regex::Regex::new(&format!(r#"'{}': <\[?(?:'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)")"#, regex::escape(key))).ok()?;
    let c = re.captures(meta)?;
    let raw = c.get(1).or_else(|| c.get(2))?.as_str();
    // One pass: each backslash belongs to the character after it.
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match (c, if c == '\\' { chars.next() } else { None }) {
            (_, None) => out.push(c),
            (_, Some('n' | 'r' | 't')) => out.push(' '),
            (_, Some(e @ ('\\' | '\'' | '"'))) => out.push(e),
            // An unprintable character, such as the joiner inside many emoji.
            (_, Some(e @ ('u' | 'U'))) => {
                let hex: String = chars.by_ref().take(if e == 'u' { 4 } else { 8 }).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            (_, Some(e)) => out.extend(['\\', e]),
        }
    }
    Some(out)
}

/// Track details from an MPRIS Metadata reply.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_mpris(meta: &str) -> Option<NowPlaying> {
    let title = gvariant_str(meta, "xesam:title").filter(|t| !t.is_empty())?;
    let length = regex::Regex::new(r"'mpris:length': <(?:u?int(?:64|32) )?(\d+)>")
        .ok()
        .and_then(|re| re.captures(meta)?.get(1)?.as_str().parse::<f64>().ok());
    Some(NowPlaying {
        title,
        artist: gvariant_str(meta, "xesam:artist").unwrap_or_default(),
        album: gvariant_str(meta, "xesam:album").unwrap_or_default(),
        app: String::new(),
        playing: false,
        art: gvariant_str(meta, "mpris:artUrl").filter(|a| !a.is_empty()),
        position_s: None,
        duration_s: length.map(|us| us / 1e6).filter(|d| *d > 0.0),
        ..Default::default()
    })
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub use imp::{control, now_playing};

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn now_playing(_with_art: bool) -> Option<NowPlaying> {
    None
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn control(_action: &str) -> Result<(), String> {
    Err("media controls aren't available on this system".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mpris_metadata() {
        let m = r#"(<{'mpris:trackid': <objectpath '/com/spotify/track/1'>, 'mpris:length': <uint64 215000000>, 'mpris:artUrl': <'https://i.scdn.co/image/ab'>, 'xesam:album': <'Album'>, 'xesam:artist': <['Daft Punk', 'Other']>, 'xesam:title': <"It's Me">}>,)"#;
        let np = parse_mpris(m).unwrap();
        assert_eq!(np.title, "It's Me");
        assert_eq!(np.artist, "Daft Punk");
        assert_eq!(np.album, "Album");
        assert_eq!(np.duration_s, Some(215.0));
        assert_eq!(np.art.as_deref(), Some("https://i.scdn.co/image/ab"));
        assert_eq!(gvariant_int("(<int64 1500000>,)"), Some(1_500_000));
        assert!(parse_mpris("(<@a{sv} {}>,)").is_none());
        let quoted = r#"{'xesam:title': <'C:\\ and \\\'x\' \n2'>}"#;
        assert_eq!(gvariant_str(quoted, "xesam:title").as_deref(), Some(r"C:\ and \'x'  2"));
        assert_eq!(gvariant_str(r"{'xesam:title': <'a\u200db\U000e0001 \\u200d'>}", "xesam:title").as_deref(), Some("a\u{200d}b\u{e0001} \\u200d"));
    }

    #[test]
    fn only_pictures_become_cover_art() {
        assert_eq!(picture_mime(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(picture_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(picture_mime(b"root:x:0:0:root:/root:/bin/bash"), None);
    }

    #[test]
    fn mac_tracks() {
        let out = "Song\u{1f}Singer\u{1f}Record\nTwo\u{1f}playing\u{1f}12,5\u{1f}200.0\u{1f}https://i.scdn.co/image/x\n";
        let np = parse_mac_track("Spotify", out).unwrap();
        assert_eq!((np.title.as_str(), np.artist.as_str(), np.playing), ("Song", "Singer", true));
        assert_eq!((np.album.as_str(), np.position_s, np.duration_s), ("Record Two", Some(12.5), Some(200.0)));
        assert_eq!(np.art.as_deref(), Some("https://i.scdn.co/image/x"));
        let music = parse_mac_track("Apple Music", "Song\u{1f}missing value\u{1f}Album\u{1f}paused\u{1f}3\u{1f}180\u{1f}\n").unwrap();
        assert_eq!((music.artist.as_str(), music.playing, music.art), ("", false, None));
        assert!(parse_mac_track("Spotify", "").is_none());
    }

    fn track(title: &str, pos: f64) -> NowPlaying {
        NowPlaying {
            title: title.into(),
            artist: "A".into(),
            app: "Chrome".into(),
            playing: true,
            position_s: Some(pos),
            duration_s: Some(300.0),
            ..Default::default()
        }
    }

    #[test]
    fn tracker_sends_art_once_and_skips_playhead_ticks() {
        use std::time::{Duration, Instant};
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let reads = std::cell::Cell::new(0);
        let art = || {
            reads.set(reads.get() + 1);
            Some("data:image/png;base64,AAAA".to_string())
        };
        let s = t.step(Some(track("One", 10.0)), art, t0);
        assert_eq!(
            s.emit.as_ref().unwrap().as_ref().unwrap().art.as_deref(),
            Some("data:image/png;base64,AAAA")
        );
        assert!(s.alert.is_some());
        // The playhead moves with the clock: nothing to send, art not re-read.
        for i in 1..30 {
            let s = t.step(
                Some(track("One", 10.0 + i as f64)),
                art,
                t0 + Duration::from_secs(i),
            );
            assert_eq!(s, Step::default(), "tick {i}");
        }
        assert_eq!(reads.get(), 1);
        // A seek is sent.
        let s = t.step(Some(track("One", 200.0)), art, t0 + Duration::from_secs(30));
        assert!(s.emit.is_some() && s.alert.is_none());
        // Paused: sent once.
        let mut p = track("One", 200.0);
        p.playing = false;
        assert!(t
            .step(Some(p.clone()), art, t0 + Duration::from_secs(31))
            .emit
            .is_some());
        assert!(t
            .step(Some(p), art, t0 + Duration::from_secs(40))
            .emit
            .is_none());
        assert_eq!(reads.get(), 1);
    }

    #[test]
    fn position_counts_from_when_the_player_reported_it() {
        let now = 134_000_000_000_000_000;
        let ago = |s: i64| now - s * 10_000_000;
        assert_eq!(live_position(10.0, ago(5), now, 1.0, Some(200.0)), 15.0);
        assert_eq!(live_position(10.0, ago(4), now, 1.5, None), 16.0);
        assert_eq!(live_position(190.0, ago(60), now, 1.0, Some(200.0)), 200.0, "never past the end");
        assert_eq!(live_position(10.0, 0, now, 1.0, None), 10.0, "never said when");
        assert_eq!(live_position(10.0, ago(-3), now, 1.0, None), 10.0, "a clock set back");
    }

    /// 24 Dec 2026: lyrics ran ahead of the voice. Spotify's numbers, as read
    /// on a laptop: paused at 74.57 s, repeated every 4.5 s.
    #[test]
    fn a_pause_is_never_counted_as_music() {
        use std::time::{Duration, Instant};
        let (mut t, t0) = (Tracker::default(), Instant::now());
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        t.step(Some(NowPlaying { playing: false, ..track("One", 74.57) }), || None, t0);
        t.step(Some(NowPlaying { playing: false, ..track("One", 74.57) }), || None, at(1000));
        // Play pressed at 1.8 s; the position on offer is 4.4 s old by now.
        let live = |counted: f64| NowPlaying { counted_s: Some(counted), ..track("One", 74.57 + counted) };
        let pos = t.step(Some(live(4.4)), || None, at(2000)).emit.unwrap().unwrap().position_s.unwrap();
        assert!((74.57..=75.6).contains(&pos), "{pos}");
        // Still the old report a second later: nothing new to say.
        assert_eq!(t.step(Some(live(5.4)), || None, at(3000)).emit, None);
        // Spotify's next report is right, and the last bit is put right too.
        let next = NowPlaying { counted_s: Some(0.2), ..track("One", 74.57 + 2.2) };
        let fixed = t.step(Some(next), || None, at(4000)).emit.unwrap().unwrap().position_s.unwrap();
        assert!((fixed - 76.77).abs() < 0.01, "{fixed}");
    }

    /// Spotify closes and the video that ran beside it takes its place, ten
    /// minutes in. Browsers report a position only on play, pause and seek.
    #[test]
    fn a_song_that_already_played_keeps_its_place() {
        use std::time::{Duration, Instant};
        let (mut t, t0) = (Tracker::default(), Instant::now());
        t.step(Some(track("One", 10.0)), || None, t0);
        let video = |s: f64| NowPlaying { app: "Chrome".into(), counted_s: Some(s), ..track("A long talk", s) };
        let pos = t.step(Some(video(600.0)), || None, t0 + Duration::from_secs(1)).emit.unwrap().unwrap().position_s;
        assert_eq!(pos, Some(600.0));
        // The same when only the title changes, as a page's tab title does.
        let renamed = NowPlaying { title: "(1) A long talk".into(), ..video(601.0) };
        let pos = t.step(Some(renamed), || None, t0 + Duration::from_secs(2)).emit.unwrap().unwrap().position_s;
        assert_eq!(pos, Some(601.0));
    }

    #[test]
    fn tracker_corrects_a_small_drift_but_not_every_second() {
        use std::time::{Duration, Instant};
        let (mut t, t0) = (Tracker::default(), Instant::now());
        t.step(Some(track("One", 10.0)), || None, t0);
        assert!(t.step(Some(track("One", 13.5)), || None, t0 + Duration::from_secs(5)).emit.is_some(), "1.5 s ahead of the voice");
        // An unsteady clock, a second out each way: at most one every 10 s.
        let sent = (6..66).filter(|i| t.step(Some(track("One", 8.5 + *i as f64 + (i % 2) as f64)), || None, t0 + Duration::from_secs(*i)).emit.is_some()).count();
        assert!(sent <= 6, "{sent}");
    }

    #[test]
    fn tracker_leaves_a_stuck_position_and_a_faster_song_alone() {
        use std::time::{Duration, Instant};
        let (mut t, t0) = (Tracker::default(), Instant::now());
        t.step(Some(track("One", 5.0)), || None, t0);
        for i in 1..5 {
            assert_eq!(t.step(Some(track("One", 5.0)), || None, t0 + Duration::from_secs(i)).emit, None, "same number again");
        }
        let fast = |pos| NowPlaying { rate: Some(2.0), ..track("Two", pos) };
        t.step(Some(fast(0.0)), || None, t0 + Duration::from_secs(5));
        assert_eq!(t.step(Some(fast(8.0)), || None, t0 + Duration::from_secs(9)).emit, None);
        assert!(t.step(Some(fast(20.0)), || None, t0 + Duration::from_secs(10)).emit.is_some(), "a seek");
    }

    #[test]
    fn tracker_picks_up_a_late_cover() {
        let mut t = Tracker::default();
        let t0 = std::time::Instant::now();
        t.step(Some(track("One", 10.0)), || None, t0);
        let art = || Some("data:image/png;base64,AAAA".to_string());
        assert_eq!(t.step(Some(track("One", 11.0)), art, t0 + ART_RETRY / 5), Step::default());
        let s = t.step(Some(track("One", 15.0)), art, t0 + ART_RETRY);
        assert!(s.emit.unwrap().unwrap().art.is_some());
        assert!(s.alert.is_none());
    }

    #[test]
    fn tracker_flipping_sessions_reads_art_once_and_alerts_once() {
        use std::time::{Duration, Instant};
        let mut t = Tracker::default();
        let t0 = Instant::now();
        let reads = std::cell::Cell::new(0);
        let art = || {
            reads.set(reads.get() + 1);
            None
        };
        let mut alerts = 0;
        for i in 0..50u64 {
            let name = if i % 2 == 0 { "Tab A" } else { "Tab B" };
            let s = t.step(Some(track(name, 5.0)), art, t0 + Duration::from_secs(i));
            alerts += s.alert.is_some() as u32;
        }
        assert_eq!(reads.get(), 2 * ART_TRIES, "a missing picture is asked for a few times, not every second");
        assert_eq!(alerts, 2, "each track pops the pill once a minute at most");
        // Nothing playing any more: sent once.
        assert!(t.step(None, art, t0 + Duration::from_secs(60)).emit == Some(None));
        assert!(t
            .step(None, art, t0 + Duration::from_secs(61))
            .emit
            .is_none());
    }

    #[test]
    fn app_labels() {
        assert_eq!(app_label("Spotify.exe"), "Spotify");
        assert_eq!(app_label("Chrome"), "Chrome");
        assert_eq!(app_label("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_label("C:\\apps\\foo.exe"), "foo");
    }
}
