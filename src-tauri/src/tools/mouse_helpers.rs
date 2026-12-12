//! Mouse helpers: Find your pointer, highlight clicks, crosshairs, hide the cursor and more.
//! Called from the UI as `api.tool("mouse-helpers", action, args)`. Owner: "Build screen and mouse tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("mouse-helpers", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
