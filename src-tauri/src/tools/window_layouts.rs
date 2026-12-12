//! Window layouts: Snap windows into layouts you design.
//! Called from the UI as `api.tool("window-layouts", action, args)`. Owner: "Build window and keyboard tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("window-layouts", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
