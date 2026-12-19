//! `aru --diagnose`: read every platform integration once, outside the app,
//! and print what came back as JSON. Used by the Mac smoke test in CI and
//! handy for bug reports. Reads only; the one write is a throwaway secret
//! that is deleted again straight away.
//!
//! The report is meant to be safe to paste into a public issue, so it says
//! whether each integration works and never what it read: no clipboard text,
//! no song or app names, no paths, no raw error strings (they can carry
//! paths or account names). `--check-clipboard <marker>` lets a test compare
//! the clipboard against a known marker and get back only true or false.

use serde_json::{json, Value};

use crate::system::{audio, controls, media, screentime, stats};

/// Bump when a field changes, so support tooling can read either format.
pub const SCHEMA: u32 = 2;

/// What the native readers returned, before anything is made shareable.
pub struct Raw {
    pub stats: Value,
    pub foreground_app: Option<String>,
    pub idle_secs: u64,
    /// Some(true) playing, Some(false) paused, None nothing.
    pub media: Option<bool>,
    pub mixer: Result<(f32, usize), String>,
    pub dark_mode: bool,
    pub downloads_dir: Option<std::path::PathBuf>,
    /// None: no reader on this platform. Some((sequence, text)).
    pub clipboard: Option<(Option<u64>, Option<String>)>,
    pub app_count: usize,
    pub app_icon_bytes: Option<usize>,
    pub secret_store: Result<bool, String>,
}

/// A stable, content-free class for an error string.
pub fn error_class(e: &str) -> &'static str {
    let l = e.to_ascii_lowercase();
    if l.contains("denied")
        || l.contains("not authorized")
        || l.contains("not permitted")
        || l.contains("-1743")
    {
        "permission"
    } else if l.contains("not found")
        || l.contains("no such")
        || l.contains("unavailable")
        || l.contains("no device")
    {
        "unavailable"
    } else if l.contains("timed out") || l.contains("timeout") {
        "timeout"
    } else {
        "other"
    }
}

/// Turn raw readings into the shareable report. `marker` is the
/// `--check-clipboard` value, if one was given.
pub fn shareable(r: &Raw, marker: Option<&str>) -> Value {
    let clipboard = match &r.clipboard {
        None => json!({ "reader": "unsupported" }),
        Some((seq, text)) => {
            let mut c = json!({
                "reader": "ok",
                "sequence_readable": seq.is_some(),
                "has_text": text.as_deref().is_some_and(|t| !t.is_empty()),
            });
            if let Some(m) = marker {
                c["matches_marker"] = json!(text.as_deref() == Some(m));
            }
            c
        }
    };
    json!({
        "schema": SCHEMA,
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "stats": r.stats,
        "foreground_app": if r.foreground_app.is_some() { "readable" } else { "unavailable" },
        "idle_secs": r.idle_secs,
        "now_playing": match r.media { Some(true) => "playing", Some(false) => "paused", None => "none" },
        "mixer": match &r.mixer {
            Ok((volume, apps)) => json!({ "ok": true, "volume": volume, "apps": apps }),
            Err(e) => json!({ "ok": false, "error": error_class(e) }),
        },
        "dark_mode": r.dark_mode,
        "downloads_dir": r.downloads_dir.as_ref().is_some_and(|d| d.is_dir()),
        "clipboard": clipboard,
        "apps": { "count": r.app_count },
        "app_icon": r.app_icon_bytes.is_some_and(|n| n > 0),
        "secret_store": match &r.secret_store {
            Ok(true) => json!("ok"),
            Ok(false) => json!("mismatch"),
            Err(e) => json!(format!("error: {}", error_class(e))),
        },
    })
}

fn secret_roundtrip() -> Result<bool, String> {
    let name = "diagnose-check";
    crate::secrets::write(name, "ok")
        .and_then(|_| {
            let back = crate::secrets::read(name);
            crate::secrets::delete(name)?;
            Ok(back.as_deref() == Some("ok"))
        })
        .map_err(|e| e.to_string())
}

fn read() -> Raw {
    // CPU and network are rates: take two readings a second apart.
    let _ = stats::read();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let s = stats::read();
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    let clipboard = Some((
        Some(crate::system::clipboard::native::sequence() as u64),
        crate::system::clipboard::native::read_text(),
    ));
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let clipboard = None;
    let apps = crate::launcher::apps();
    Raw {
        stats: serde_json::to_value(s).unwrap_or(Value::Null),
        foreground_app: screentime::foreground_app(),
        idle_secs: screentime::idle_secs(),
        media: media::now_playing(false).map(|m| m.playing),
        mixer: audio::mixer()
            .map(|m| (m.volume, m.apps.len()))
            .map_err(|e| e.to_string()),
        dark_mode: controls::dark_mode(),
        downloads_dir: controls::downloads_dir(),
        clipboard,
        app_count: apps.len(),
        app_icon_bytes: apps
            .first()
            .and_then(|a| crate::launcher::icon(&a.id))
            .map(|u| u.len()),
        secret_store: secret_roundtrip(),
    }
}

pub fn report(marker: Option<&str>) -> Value {
    shareable(&read(), marker)
}

pub fn run(marker: Option<&str>) {
    println!(
        "{}",
        serde_json::to_string_pretty(&report(marker)).unwrap_or_default()
    );
}

/// `aru --font-at X Y`: what the font finder reads at one screen point.
pub fn font_at(x: i32, y: i32) {
    println!(
        "{}",
        serde_json::to_string_pretty(&crate::system::font::at(x, y)).unwrap_or_default()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canaries(err: &str) -> Raw {
        Raw {
            stats: json!({ "mem_total": 1 }),
            foreground_app: Some("CANARY_APP_7f3a".into()),
            idle_secs: 3,
            media: Some(true),
            mixer: Err(format!(
                "{err} CANARY_ERR_c41d at C:\\Users\\CANARY_USER\\x"
            )),
            dark_mode: true,
            downloads_dir: Some("/home/CANARY_PATH_9b2e/Downloads".into()),
            clipboard: Some((Some(41), Some("CANARY_CLIP_secret_e88a".into()))),
            app_count: 12,
            app_icon_bytes: Some(100),
            secret_store: Err("CANARY_ERR_KEYCHAIN user@example.com".into()),
        }
    }

    #[test]
    fn report_never_contains_what_was_read() {
        for err in ["access denied", "boom"] {
            for marker in [None, Some("CANARY_CLIP_secret_e88a"), Some("other")] {
                let out = serde_json::to_string(&shareable(&canaries(err), marker)).unwrap();
                for c in ["CANARY", "example.com", "Downloads", "Users"] {
                    assert!(!out.contains(c), "{c} leaked: {out}");
                }
            }
        }
    }

    #[test]
    fn marker_check_is_a_boolean() {
        let r = canaries("x");
        assert_eq!(
            shareable(&r, Some("CANARY_CLIP_secret_e88a"))["clipboard"]["matches_marker"],
            json!(true)
        );
        assert_eq!(
            shareable(&r, Some("nope"))["clipboard"]["matches_marker"],
            json!(false)
        );
        assert!(shareable(&r, None)["clipboard"]
            .get("matches_marker")
            .is_none());
        assert_eq!(shareable(&r, None)["schema"], json!(SCHEMA));
    }

    #[test]
    fn errors_become_classes() {
        assert_eq!(
            error_class("Not authorized to send Apple events (-1743)"),
            "permission"
        );
        assert_eq!(error_class("device not found"), "unavailable");
        assert_eq!(error_class("weird"), "other");
    }
}
