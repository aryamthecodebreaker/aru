//! Key remapper: remap keys and make your own shortcuts.
//! Called from the UI as `api.tool("key-remapper", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Rules live in `tool.key-remapper.rules` (JSON, see `wk::keys::Rule`);
//! `tool.key-remapper.on` = "0" pauses them all. The shortcut sheet's
//! "hold Win" setting rides on the same keyboard hook, so both are applied
//! here.

use serde_json::{json, Value};
use tauri::AppHandle;

use super::wk::{self, keys};

/// Hand the saved rules and the hold setting to the keyboard hook.
pub fn apply(app: &AppHandle) -> Result<(), String> {
    let on = wk::setting(app, "tool.key-remapper.on").as_deref() != Some("0");
    let rules = if on {
        keys::parse_rules(wk::setting(app, "tool.key-remapper.rules").as_deref())
    } else {
        Vec::new()
    };
    let hold_ms = super::shortcut_sheet::hold_ms(app);
    keys::configure(keys::HookConfig { rules, hold_ms })
}

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "apply" => {
            apply(app)?;
            Ok(Value::Null)
        }
        // Programs with windows open, for "only in this app".
        "apps" => Ok(json!(running_apps())),
        _ => Err(super::unknown("key-remapper", action)),
    }
}

#[cfg(windows)]
fn running_apps() -> Vec<String> {
    use super::wk::win;
    let mut out: Vec<String> = win::app_windows()
        .into_iter()
        .filter_map(|h| win::exe_of_pid(win::pid_of(h)))
        .map(|p| win::exe_name(&p))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(not(windows))]
fn running_apps() -> Vec<String> {
    Vec::new()
}

pub fn start(app: &AppHandle) {
    if let Err(e) = apply(app) {
        crate::life::log(&format!("key remapper: {e}"));
    }
}
