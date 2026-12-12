//! Screen ruler: Measure distances and edges on screen in pixels.
//! Called from the UI as `api.tool("screen-ruler", action, args)`. Owner: "Build screen and mouse tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("screen-ruler", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
