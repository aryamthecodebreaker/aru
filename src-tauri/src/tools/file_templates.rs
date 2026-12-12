//! File templates: Make new files and folders from your own templates.
//! Called from the UI as `api.tool("file-templates", action, args)`. Owner: "Build file tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("file-templates", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
