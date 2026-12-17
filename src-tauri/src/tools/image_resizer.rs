//! Image resizer: Resize and convert a batch of images at once.
//! Called from the UI as `api.tool("image-resizer", action, args)`. Owner: "Add PowerToys-style tools to Aru".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("image-resizer", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
