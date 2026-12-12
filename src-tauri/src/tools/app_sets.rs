//! App sets: Open a set of apps in their places with one click.
//! Called from the UI as `api.tool("app-sets", action, args)`. Owner: "Build window and keyboard tools".

use serde_json::Value;
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    Err(super::unknown("app-sets", action))
}

/// Background work started once at launch (hooks, timers). Most tools need none.
pub fn start(_app: &AppHandle) {}
