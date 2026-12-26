//! Shortcut cheat sheet: see the keyboard shortcuts for Windows and your apps.
//! Called from the UI as `api.tool("shortcut-sheet", action, args)`. Owner: "Build window and keyboard tools".
//!
//! The lists themselves are in the UI. This side knows which app you're in
//! (so the sheet can show its shortcuts) and, on Windows, shows the sheet
//! while you hold the Windows key (`tool.shortcut-sheet.hold` = "1").

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use super::wk;

/// How long Win must be held, in ms; 0 when the setting is off.
pub fn hold_ms(app: &AppHandle) -> u64 {
    if cfg!(windows) && wk::setting(app, "tool.shortcut-sheet.hold").as_deref() == Some("1") {
        wk::setting(app, "tool.shortcut-sheet.hold_ms").and_then(|v| v.parse().ok()).unwrap_or(800u64).clamp(300, 3000)
    } else {
        0
    }
}

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "apply" => {
            super::key_remapper::apply(app)?;
            Ok(Value::Null)
        }
        // The program you were using before opening the notch: "code.exe" / "Safari" / "code".
        "front_app" => Ok(json!({ "app": front_app(), "desktop": std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default() })),
        _ => Err(super::unknown("shortcut-sheet", action)),
    }
}

#[cfg(windows)]
fn front_app() -> Option<String> {
    use super::wk::win;
    let h = win::target_window()?;
    win::exe_of_pid(win::pid_of(h)).map(|p| win::exe_name(&p))
}

#[cfg(target_os = "macos")]
fn front_app() -> Option<String> {
    wk::mac::target_app().map(|(_, n)| n)
}

#[cfg(target_os = "linux")]
fn front_app() -> Option<String> {
    if crate::system::x11::can().windows {
        return wk::linux::target().map(|w| w.app);
    }
    crate::system::linux::frontmost().filter(|n| n != "aru")
}

/// "shortcut-sheet:hold" true while the Windows key is held long enough,
/// false when it's let go.
pub fn start(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    wk::keys::hold_events(tx);
    let app = app.clone();
    let _ = std::thread::Builder::new().name("aru-sheet-hold".into()).spawn(move || {
        let mut before: Option<String> = None;
        for show in rx {
            if show {
                // Open the board on Tools, showing this sheet. Keep the panel
                // the user last chose; repeated key-down events must not
                // replace it with "tools".
                before.get_or_insert_with(|| {
                    wk::setting(&app, "notch.panel").unwrap_or_else(|| "home".into())
                });
                set_panel(&app, "tools");
                let _ = app.emit("shortcut-sheet:hold", true);
                app.state::<crate::notch::NotchState>().held.store(true, std::sync::atomic::Ordering::SeqCst);
                crate::notch::open_now(&app);
            } else {
                let _ = app.emit("shortcut-sheet:hold", false);
                let st = app.state::<crate::notch::NotchState>();
                st.held.store(false, std::sync::atomic::Ordering::SeqCst);
                if st.open.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    let _ = app.emit_to("notch", "notch:hover", false);
                }
                if let Some(p) = before.take() {
                    set_panel(&app, &p);
                }
            }
        }
    });
}

fn set_panel(app: &AppHandle, id: &str) {
    // Transient: holding Win must not overwrite the panel remembered in SQLite.
    let _ = app.emit("settings:changed", ("notch.panel", id));
}
