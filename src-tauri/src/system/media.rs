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
}

impl NowPlaying {
    pub fn track_key(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{}", self.app, self.title, self.artist)
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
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

    fn session() -> Option<Session> {
        let mgr = Manager::RequestAsync().ok()?.get().ok()?;
        mgr.GetCurrentSession().ok()
    }

    fn art(r: &IRandomAccessStreamReference) -> Option<String> {
        let stream = r.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()? as u32;
        if size == 0 || size > 4_000_000 {
            return None;
        }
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
        let playing = s
            .GetPlaybackInfo()
            .ok()
            .and_then(|i| i.PlaybackStatus().ok())
            .is_some_and(|st| st == Status::Playing);
        let timeline = s.GetTimelineProperties().ok();
        let secs = |d: windows::Foundation::TimeSpan| d.Duration as f64 / 10_000_000.0;
        Some(NowPlaying {
            title,
            artist: props.Artist().map(|h| h.to_string()).unwrap_or_default(),
            album: props.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(),
            app: app_label(&s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()),
            playing,
            art: if with_art { props.Thumbnail().ok().and_then(|t| art(&t)) } else { None },
            position_s: timeline.as_ref().and_then(|t| t.Position().ok()).map(secs),
            duration_s: timeline.as_ref().and_then(|t| t.EndTime().ok()).map(secs).filter(|d| *d > 0.0),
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

/// One field per line, as the AppleScripts below print them:
/// title, artist, album, state, position (s), duration (s), artwork URL.
/// Numbers may use a decimal comma, depending on the Mac's region.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_mac_track(app: &str, out: &str) -> Option<NowPlaying> {
    let f: Vec<&str> = out.lines().map(str::trim).collect();
    let title = f.first().copied().unwrap_or("").to_string();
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
        playing: f.get(3).is_some_and(|s| *s == "playing"),
        art: Some(text(6)).filter(|u| u.starts_with("https://")),
        position_s: num(4),
        duration_s: num(5).filter(|d| *d > 0.0),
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
             return (name of t) & linefeed & (artist of t) & linefeed & (album of t) & linefeed & (player state as string) & linefeed & (player position as string) & linefeed & ({dur} as string) & linefeed & ({art})\n\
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

#[cfg(any(windows, target_os = "macos"))]
pub use imp::{control, now_playing};

#[cfg(not(any(windows, target_os = "macos")))]
pub fn now_playing(_with_art: bool) -> Option<NowPlaying> {
    None
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn control(_action: &str) -> Result<(), String> {
    Err("media controls need Windows or macOS".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_tracks() {
        let out = "Song\nSinger\nRecord\nplaying\n12,5\n200.0\nhttps://i.scdn.co/image/x\n";
        let np = parse_mac_track("Spotify", out).unwrap();
        assert_eq!((np.title.as_str(), np.artist.as_str(), np.playing), ("Song", "Singer", true));
        assert_eq!((np.position_s, np.duration_s), (Some(12.5), Some(200.0)));
        assert_eq!(np.art.as_deref(), Some("https://i.scdn.co/image/x"));
        let music = parse_mac_track("Apple Music", "Song\nmissing value\nAlbum\npaused\n3\n180\n").unwrap();
        assert_eq!((music.artist.as_str(), music.playing, music.art), ("", false, None));
        assert!(parse_mac_track("Spotify", "").is_none());
    }

    #[test]
    fn app_labels() {
        assert_eq!(app_label("Spotify.exe"), "Spotify");
        assert_eq!(app_label("Chrome"), "Chrome");
        assert_eq!(app_label("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_label("C:\\apps\\foo.exe"), "foo");
    }
}
