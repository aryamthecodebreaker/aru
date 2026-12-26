//! Shared code for the window and keyboard tools (window layouts, app sets,
//! key remapper, shortcut sheet, share mouse, window hopper): geometry that
//! is tested everywhere, plus the window plumbing of each system.

pub mod appsets;
pub mod geom;
pub mod keys;
pub mod zones;

#[cfg(target_os = "linux")]
pub mod keys_linux;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(windows)]
pub mod pump;
#[cfg(windows)]
pub mod win;

use serde_json::Value;
use tauri::{AppHandle, Manager};

/// A saved setting (the UI writes them with `useSettings`).
pub fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let state = app.try_state::<crate::AppState>()?;
    let db = state.db.lock().ok()?;
    crate::db::get_setting(&db, key)
}

/// Turn a result into the JSON the UI gets.
pub fn json<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// An argument from the UI, or a plain error naming it.
pub fn arg<T: serde::de::DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null)).map_err(|_| format!("missing or bad \"{name}\""))
}
