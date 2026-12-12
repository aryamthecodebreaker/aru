//! Paste as: Copy text as plain text, tidy JSON, or in another case.
//! Called from the UI as `api.tool("paste-as", action, args)`. Owner: "Add PowerToys-style tools to Aru".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("paste-as", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
