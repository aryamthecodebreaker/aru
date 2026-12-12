//! Text grab: Drag a box over anything on screen and copy its text.
//! Called from the UI as `api.tool("text-grab", action, args)`. Owner: "Add PowerToys-style tools to Aru".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("text-grab", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
