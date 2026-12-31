//! Clipboard history (text) and "clean links": strip tracking parameters
//! from a copied URL and put the clean one back on the clipboard.

use rusqlite::{params, Connection};
use serde::Serialize;

const TRACKING: &[&str] = &[
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid",
    "igsh", "ref_src", "ref_url", "_hsenc", "_hsmi", "mkt_tok", "yclid", "twclid",
    "ttclid", "s_cid",
];
/// Too short to belong to one site, so only these sites' links lose them.
const TRACKING_AT: &[(&str, &[&str])] = &[
    ("si", &["youtube.com", "youtube-nocookie.com", "youtu.be", "spotify.com", "spotify.link"]),
    ("feature", &["youtube.com", "youtube-nocookie.com", "youtu.be"]),
    ("pp", &["youtube.com", "youtube-nocookie.com", "youtu.be"]),
];

/// Returns the cleaned URL when `text` is a single http(s) URL carrying
/// tracking parameters; `None` otherwise (including when nothing changes).
/// Everything else in it stays exactly as it was written.
pub fn clean_url(text: &str) -> Option<String> {
    let t = text.trim();
    if t.contains(char::is_whitespace) {
        return None;
    }
    let u = url::Url::parse(t).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let host = u.host_str()?.trim_end_matches('.');
    let at = |site: &str| host.strip_suffix(site).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
    let tracks = |field: &str| {
        let Some((k, _)) = url::form_urlencoded::parse(field.as_bytes()).next() else { return false };
        let k = k.to_lowercase();
        k.starts_with("utm_") || TRACKING.contains(&k.as_str()) || TRACKING_AT.iter().any(|(name, sites)| *name == k && sites.iter().any(|s| at(s)))
    };
    let (link, after) = t.split_at(t.find('#').unwrap_or(t.len()));
    let (page, query) = link.split_once('?')?;
    let keep: Vec<&str> = query.split('&').filter(|f| !tracks(f)).collect();
    let keep = keep.join("&");
    if keep.len() == query.len() {
        return None;
    }
    Some(if keep.is_empty() { format!("{page}{after}") } else { format!("{page}?{keep}{after}") })
}

#[derive(Serialize)]
pub struct Clip {
    pub id: i64,
    pub text: String,
    pub at: i64,
    pub pinned: bool,
}

/// Whether automatic collection may run now. `mode` is the "on"/"off"
/// setting (unset means on, so existing installs keep working);
/// `pause_until` is a Unix time in milliseconds from "Pause for 15 minutes".
/// Shared by clipboard history and screen time.
pub fn collecting(mode: Option<&str>, pause_until: Option<&str>, now_ms: i64) -> bool {
    if mode == Some("off") || mode == Some("0") {
        return false;
    }
    match pause_until.and_then(|p| p.trim().parse::<i64>().ok()) {
        Some(until) => now_ms >= until,
        None => true,
    }
}

/// Secrets copied during setup that must never land in history: Google
/// client secrets / key files and private calendar links.
pub fn looks_like_setup_secret(text: &str) -> bool {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    if t.contains("GOCSPX-") || lower.contains("\"client_secret\"") {
        return true;
    }
    crate::mail::ical::looks_like_calendar_link(t) && (lower.starts_with("webcal") || lower.contains("/private"))
}

pub fn remember(conn: &Connection, text: &str) -> rusqlite::Result<()> {
    // App passwords, Google keys and private calendar links copied while
    // setting up an account stay out of history.
    if text.trim().is_empty()
        || text.len() > 100_000
        || (crate::mail::imap::looks_like_app_password(text) && text.trim().contains(|c: char| c.is_whitespace() || c == '-'))
        || looks_like_setup_secret(text)
    {
        return Ok(());
    }
    let now = chrono::Utc::now().timestamp();
    conn.execute("DELETE FROM clipboard WHERE text = ?1 AND pinned = 0", [text])?;
    // A pinned clip copied again is that same clip, not a second row.
    if conn.execute("UPDATE clipboard SET at = ?2 WHERE text = ?1 AND pinned = 1", params![text, now])? > 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO clipboard(text, at, pinned) VALUES (?1, ?2, 0)",
        params![text, now],
    )?;
    conn.execute(
        "DELETE FROM clipboard WHERE pinned = 0 AND id NOT IN
         (SELECT id FROM clipboard WHERE pinned = 0 ORDER BY at DESC, id DESC LIMIT 200)",
        [],
    )?;
    Ok(())
}

/// Pin or unpin a clip. Unpinning takes other rows with the same text along,
/// which older versions left behind.
pub fn set_pinned(conn: &Connection, id: i64, pinned: bool) -> rusqlite::Result<()> {
    conn.execute("UPDATE clipboard SET pinned = ?2 WHERE id = ?1", params![id, pinned])?;
    if !pinned {
        conn.execute("DELETE FROM clipboard WHERE pinned = 0 AND id != ?1 AND text = (SELECT text FROM clipboard WHERE id = ?1)", [id])?;
    }
    Ok(())
}

pub fn history(conn: &Connection) -> rusqlite::Result<Vec<Clip>> {
    let mut s = conn.prepare("SELECT id, text, at, pinned FROM clipboard ORDER BY pinned DESC, at DESC, id DESC LIMIT 200")?;
    let rows = s.query_map([], |r| Ok(Clip { id: r.get(0)?, text: r.get(1)?, at: r.get(2)?, pinned: r.get::<_, i64>(3)? != 0 }))?;
    rows.collect()
}

/// Whether a copy must stay out of history (and out of clean links).
/// Password managers mark copies with `ExcludeClipboardContentFromMonitorProcessing`
/// (any content) or `CanIncludeInClipboardHistory` = 0, as Windows' own
/// clipboard history honours; KeePass-style apps add `Clipboard Viewer Ignore`.
/// `can_include` is `Some(None)` when the format is present but unreadable,
/// which we treat as private too.
pub fn is_private(exclude_marker: bool, can_include: Option<Option<u32>>) -> bool {
    exclude_marker || matches!(can_include, Some(None) | Some(Some(0)))
}

#[cfg(windows)]
pub mod win {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::core::w;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    pub fn sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn open() -> bool {
        for _ in 0..5 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    fn has(format: u32) -> bool {
        format != 0 && unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    }

    /// Call with the clipboard open.
    unsafe fn private_copy() -> bool {
        let exclude = has(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")))
            || has(RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")));
        let fmt = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        let can_include = has(fmt).then(|| {
            let h = GetClipboardData(fmt).ok()?;
            let g = HGLOBAL(h.0);
            if GlobalSize(g) < std::mem::size_of::<u32>() {
                return None;
            }
            let p = GlobalLock(g) as *const u32;
            if p.is_null() {
                return None;
            }
            let v = std::ptr::read_unaligned(p);
            let _ = GlobalUnlock(g);
            Some(v)
        });
        super::is_private(exclude, can_include)
    }

    /// The copied text, or `None` when there is none or the copying app
    /// marked it private (password managers).
    pub fn read_text() -> Option<String> {
        unsafe {
            IsClipboardFormatAvailable(CF_UNICODETEXT).ok()?;
            if !open() {
                return None;
            }
            let out = (|| {
                if private_copy() {
                    return None;
                }
                let h = GetClipboardData(CF_UNICODETEXT).ok()?;
                let g = HGLOBAL(h.0);
                let p = GlobalLock(g) as *const u16;
                if p.is_null() {
                    return None;
                }
                // The app that copied may not have ended its text with a zero.
                let max = (GlobalSize(g) / 2).min(2_000_000);
                let all = std::slice::from_raw_parts(p, max);
                let len = all.iter().position(|c| *c == 0).unwrap_or(max);
                let s = String::from_utf16_lossy(&all[..len]);
                let _ = GlobalUnlock(g);
                Some(s)
            })();
            let _ = CloseClipboard();
            out
        }
    }

    pub fn write_text(text: &str) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            if !open() {
                return Err("clipboard is busy".into());
            }
            let result = (|| {
                EmptyClipboard().map_err(|e| e.to_string())?;
                let g = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
                let p = GlobalLock(g) as *mut u16;
                if p.is_null() {
                    let _ = GlobalFree(Some(g));
                    return Err("could not lock memory".to_string());
                }
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(g);
                // Windows owns the memory only once this succeeds.
                if let Err(e) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(g.0))) {
                    let _ = GlobalFree(Some(g));
                    return Err(e.to_string());
                }
                Ok(())
            })();
            let _ = CloseClipboard();
            result
        }
    }
}

/// Pasteboard types that password managers and other apps add to mark a
/// copy as private (see nspasteboard.org); copies carrying any stay out of
/// history, the same as Windows' exclusion formats.
#[cfg(target_os = "macos")]
pub const MAC_PRIVATE_TYPES: &[&str] = &[
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    "org.nspasteboard.AutoGeneratedType",
    "com.agilebits.onepassword",
    "com.typeit4me.clipping",
    "de.petermaurer.TransientPasteboardType",
    "Pasteboard generator type",
];

#[cfg(target_os = "macos")]
pub mod mac {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;

    /// Changes whenever anything is copied.
    pub fn sequence() -> u32 {
        autoreleasepool(|_| NSPasteboard::generalPasteboard().changeCount() as u32)
    }

    /// The copied text, or `None` when there is none or the copying app
    /// marked it private (password managers).
    pub fn read_text() -> Option<String> {
        autoreleasepool(|_| {
            let pb = NSPasteboard::generalPasteboard();
            let types = pb.types()?;
            let private = types.iter().any(|t| super::MAC_PRIVATE_TYPES.contains(&t.to_string().as_str()));
            if super::is_private(private, None) {
                return None;
            }
            let text = pb.stringForType(unsafe { NSPasteboardTypeString })?;
            Some(text.to_string())
        })
    }

    pub fn write_text(text: &str) -> Result<(), String> {
        autoreleasepool(|_| {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            if pb.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString }) {
                Ok(())
            } else {
                Err("could not write to the clipboard".to_string())
            }
        })
    }
}

/// Linux: X11, or Wayland itself where the desktop lets apps follow the
/// clipboard (KDE, Sway, Hyprland...). GNOME doesn't, but keeps XWayland's
/// clipboard up to date. There's no change counter, so `sequence` is a hash of
/// what's on the clipboard.
/// KeePassXC, KDE Wallet and other password managers mark copies with
/// `x-kde-passwordManagerHint`; those stay out of history.
#[cfg(target_os = "linux")]
pub mod linux {
    use std::sync::Mutex;

    /// arboard serves our own copies for as long as it lives, so keep it.
    static CLIP: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

    fn with<T>(f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
        let mut g = CLIP.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        f(g.as_mut().ok_or("no clipboard")?).map_err(|e| e.to_string())
    }

    pub const PRIVATE_TARGETS: &[&str] = &["x-kde-passwordManagerHint"];

    pub fn sequence() -> u32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        with(|c| c.get_text()).ok().hash(&mut h);
        h.finish() as u32
    }

    /// The formats of what's on the clipboard, from the same side as the text.
    fn formats() -> Option<Vec<String>> {
        use wl_clipboard_rs::paste::{get_mime_types, ClipboardType, Error, Seat};
        if crate::system::linux::wayland_session() {
            match get_mime_types(ClipboardType::Regular, Seat::Unspecified) {
                Ok(types) => return Some(types.into_iter().collect()),
                Err(Error::ClipboardEmpty | Error::NoSeats) => return None,
                Err(_) => {} // no such protocol here: XWayland has it
            }
        }
        crate::system::linux::clipboard_targets()
    }

    pub fn read_text() -> Option<String> {
        // Not knowing the formats is not knowing whether it's a password.
        let targets = formats()?;
        if super::is_private(targets.iter().any(|t| PRIVATE_TARGETS.contains(&t.as_str())), None) {
            return None;
        }
        with(|c| c.get_text()).ok()
    }

    pub fn write_text(text: &str) -> Result<(), String> {
        with(|c| c.set_text(text.to_string())).map_err(|_| "could not write to the clipboard".to_string())
    }

    pub fn write_picture(img: &image::RgbaImage) -> Result<(), String> {
        let data = arboard::ImageData { width: img.width() as usize, height: img.height() as usize, bytes: img.as_raw().into() };
        with(|c| c.set_image(data)).map_err(|_| "could not write to the clipboard".to_string())
    }
}

/// This platform's clipboard (Windows, macOS or Linux).
#[cfg(windows)]
pub use win as native;
#[cfg(target_os = "macos")]
pub use mac as native;
#[cfg(target_os = "linux")]
pub use linux as native;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tracking_keeps_real_params() {
        assert_eq!(
            clean_url("https://example.com/a?id=5&utm_source=x&utm_medium=y&fbclid=abc").as_deref(),
            Some("https://example.com/a?id=5")
        );
        assert_eq!(
            clean_url("https://www.youtube.com/watch?v=dQw4&si=TRACK&pp=ygU").as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4")
        );
        assert_eq!(clean_url("https://x.com/a?utm_source=t").as_deref(), Some("https://x.com/a"));
    }

    #[test]
    fn leaves_clean_and_non_urls_alone() {
        assert_eq!(clean_url("https://example.com/a?id=5"), None);
        assert_eq!(clean_url("hello world"), None);
        assert_eq!(clean_url("see https://x.com?utm_source=1 now"), None);
        // `feature` only counts as tracking on YouTube.
        assert_eq!(clean_url("https://docs.rs/?feature=x"), None);
        // Only on the sites that track with them, not ones that look alike.
        assert_eq!(clean_url("https://notyoutube.example/?feature=editor"), None);
        assert_eq!(clean_url("https://youtube.com.example/?si=a"), None);
        assert_eq!(clean_url("https://example.org/?si=metric"), None);
        assert_eq!(clean_url("https://open.spotify.com/track/1?si=a").as_deref(), Some("https://open.spotify.com/track/1"));
        assert_eq!(clean_url("https://music.youtube.com/watch?v=1&feature=share#t=3").as_deref(), Some("https://music.youtube.com/watch?v=1#t=3"));
    }

    #[test]
    fn a_cleaned_link_keeps_the_rest_as_it_was() {
        for (dirty, clean) in [
            ("https://example.org/?flag&utm_source=news", "https://example.org/?flag"),
            ("https://example.org/?q=%FF&utm_source=x", "https://example.org/?q=%FF"),
            ("https://example.org/?a=b%20c+d&fbclid=1&e=~#top?utm_x=1", "https://example.org/?a=b%20c+d&e=~#top?utm_x=1"),
            ("HTTPS://example.org/?utm_source=test", "HTTPS://example.org/"),
            ("https://example.org/?%75tm_source=test&a=1", "https://example.org/?a=1"),
        ] {
            assert_eq!(clean_url(dirty).as_deref(), Some(clean));
        }
        assert_eq!(clean_url("ftp://example.org/?utm_source=x"), None);
    }

    #[test]
    fn private_copies_are_detected() {
        assert!(!is_private(false, None));
        assert!(is_private(true, None));
        assert!(is_private(false, Some(Some(0))));
        assert!(!is_private(false, Some(Some(1))));
        assert!(is_private(false, Some(None)));
    }

    #[test]
    fn setup_secrets_stay_out() {
        assert!(looks_like_setup_secret("GOCSPX-abcdefghijklmnop"));
        assert!(looks_like_setup_secret(r#"{"installed":{"client_id":"x","client_secret":"y"}}"#));
        assert!(looks_like_setup_secret("https://calendar.google.com/calendar/ical/me%40gmail.com/private-abc123/basic.ics"));
        assert!(looks_like_setup_secret("webcal://p01-caldav.icloud.com/published/2/abc"));
        assert!(!looks_like_setup_secret("https://example.com/holidays.ics"));
        assert!(!looks_like_setup_secret("hello world"));
    }

    #[test]
    fn app_passwords_stay_out_however_the_page_spaced_them() {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        for gap in [" ", "\u{a0}", "\t", "\u{202f}", "-"] {
            remember(&c, &["abcd", "efgh", "ijkl", "mnop"].join(gap)).unwrap();
        }
        assert!(history(&c).unwrap().is_empty());
        // One long word is still kept: it can be any word.
        remember(&c, "characterization\n").unwrap();
        assert_eq!(history(&c).unwrap().len(), 1);
    }

    #[test]
    fn collecting_respects_off_and_pause() {
        assert!(collecting(None, None, 0));
        assert!(collecting(Some("on"), Some(""), 0));
        assert!(!collecting(Some("off"), None, 0));
        assert!(!collecting(None, Some("1000"), 999));
        assert!(collecting(None, Some("1000"), 1000));
        assert!(!collecting(Some("off"), Some("1000"), 5000));
    }

    #[test]
    fn copying_a_pinned_clip_updates_it_without_duplicating() {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        remember(&c, "my address").unwrap();
        let id = history(&c).unwrap()[0].id;
        set_pinned(&c, id, true).unwrap();
        c.execute("UPDATE clipboard SET at = 1", []).unwrap();
        remember(&c, "my address").unwrap();
        let h = history(&c).unwrap();
        assert_eq!(h.len(), 1);
        assert!(h[0].pinned);
        assert!(h[0].at > 1);
        // Older versions left an unpinned twin. Copying or unpinning clears it away.
        let twin = || c.execute("INSERT INTO clipboard(text, at, pinned) VALUES ('my address', 2, 0)", []).unwrap();
        twin();
        remember(&c, "my address").unwrap();
        assert_eq!(history(&c).unwrap().len(), 1);
        twin();
        remember(&c, "something else").unwrap();
        set_pinned(&c, id, false).unwrap();
        let h = history(&c).unwrap();
        assert_eq!(h.len(), 2);
        assert!(h.iter().any(|x| x.id == id && !x.pinned));
    }

    #[test]
    fn history_dedupes_and_caps() {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        remember(&c, "a").unwrap();
        remember(&c, "b").unwrap();
        remember(&c, "a").unwrap();
        let h = history(&c).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].text, "a");
        for i in 0..250 {
            remember(&c, &format!("x{i}")).unwrap();
        }
        assert_eq!(history(&c).unwrap().len(), 200);
    }
}
