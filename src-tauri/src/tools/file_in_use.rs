//! What's using this file: See which apps hold a file open, and close them.
//! Called from the UI as `api.tool("file-in-use", action, args)`. Owner: "Build file tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("file-in-use", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
