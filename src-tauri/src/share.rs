//! Keep Aru out of screen sharing and recordings, for people who ask for it.
//!
//! Setting `share.hide`: "1" hides, "0" was asked and wants Aru shown, unset
//! means never asked. Aru is always shown unless it's "1".
//!
//! Hides the notch and the main window, where mail, money and notes are. The
//! screen tools' overlays (spotlight, ruler, zoom) stay visible: people turn
//! them on to point things out to whoever is watching.

use tauri::{AppHandle, Manager, WebviewWindow};

pub const KEY: &str = "share.hide";

/// Whether this system really keeps a window out of a shared screen.
/// Windows 10 2004 and later do. From macOS 15 the system shares every
/// window whatever its app says, and Linux has no way to ask, so there Aru
/// doesn't offer it rather than promise something that isn't true.
pub fn supported() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| hides(std::env::consts::OS, sysinfo::System::os_version().as_deref(), sysinfo::System::kernel_version().as_deref()))
}

/// `version` is macOS's ("15.1"), `kernel` is Windows' build number ("26100").
fn hides(os: &str, version: Option<&str>, kernel: Option<&str>) -> bool {
    let first = |v: Option<&str>| v.and_then(|v| v.split('.').next()).and_then(|n| n.trim().parse::<u32>().ok());
    match os {
        "windows" => first(kernel).is_some_and(|b| b >= 19041),
        "macos" => first(version).is_some_and(|v| v < 15),
        _ => false,
    }
}

pub fn wanted(app: &AppHandle) -> bool {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::db::get_setting(&db, KEY).as_deref() == Some("1")
}

/// Hide or show one window, as the setting says.
pub fn apply_to(app: &AppHandle, w: &WebviewWindow) {
    if supported() {
        let _ = w.set_content_protected(wanted(app));
    }
}

/// The setting changed: every open window follows at once.
pub fn apply(app: &AppHandle) {
    for label in [crate::notch::LABEL, crate::MAIN] {
        if let Some(w) = app.get_webview_window(label) {
            apply_to(app, &w);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hides;

    #[test]
    fn only_offered_where_it_works() {
        assert!(hides("windows", Some("11 (26100)"), Some("26100")));
        assert!(!hides("windows", Some("10 (18363)"), Some("18363")));
        assert!(hides("macos", Some("14.7.1"), Some("23.6.0")));
        assert!(!hides("macos", Some("15.0"), Some("24.0.0")));
        assert!(!hides("macos", Some("26.1"), None));
        assert!(!hides("linux", Some("24.04"), Some("6.8")));
        assert!(!hides("windows", None, None));
    }
}
