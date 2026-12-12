//! File previews: Previews and thumbnails for more file types.
//! Called from the UI as `api.tool("file-previews", action, args)`. Owner: "Build file tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("file-previews", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
