//! Drag windows anywhere: Move or resize a window by holding a key and dragging anywhere in it.
//! Called from the UI as `api.tool("drag-windows", action, args)`. Owner: "Build screen and mouse tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("drag-windows", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
