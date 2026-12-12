//! Shortcut cheat sheet: See the keyboard shortcuts for Windows and your apps.
//! Called from the UI as `api.tool("shortcut-sheet", action, args)`. Owner: "Build window and keyboard tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("shortcut-sheet", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
