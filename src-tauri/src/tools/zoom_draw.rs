//! Zoom and draw: Zoom into the screen and draw on it while presenting.
//! Called from the UI as `api.tool("zoom-draw", action, args)`. Owner: "Build screen and mouse tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("zoom-draw", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
