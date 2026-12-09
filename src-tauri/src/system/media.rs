//! Now playing, from Windows' own media controls (the same source as the
//! volume flyout), so Spotify, browsers, YouTube Music etc. all work.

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

#[cfg(windows)]
pub use imp::{control, now_playing};

#[cfg(not(windows))]
pub fn now_playing(_with_art: bool) -> Option<NowPlaying> {
    None
}

#[cfg(not(windows))]
pub fn control(_action: &str) -> Result<(), String> {
    Err("media controls need Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_labels() {
        assert_eq!(app_label("Spotify.exe"), "Spotify");
        assert_eq!(app_label("Chrome"), "Chrome");
        assert_eq!(app_label("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
        assert_eq!(app_label("C:\\apps\\foo.exe"), "foo");
    }
}
