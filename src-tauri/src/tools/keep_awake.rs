//! Keep awake: Stop the computer sleeping for a while, or until you say.
//! Called from the UI as `api.tool("keep-awake", action, args)`. Owner: "Add PowerToys-style tools to Aru".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("keep-awake", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
