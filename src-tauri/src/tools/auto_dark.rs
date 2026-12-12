//! Auto dark mode: Switch between light and dark at the times you pick.
//! Called from the UI as `api.tool("auto-dark", action, args)`. Owner: "Add PowerToys-style tools to Aru".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("auto-dark", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
