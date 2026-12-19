//! Accent picker (Windows): hold a letter, tap Space (or an arrow) and pick
//! an accented version from a strip at the top of the screen. Macs have
//! this built in (press and hold a key). The hook lives in
//! screen_kit/win.rs, the table in screen_kit/accents.rs.
//! Called from the UI as `api.tool("accent-picker", action, args)`. Owner: "Build screen and mouse tools".

use super::mouse_helpers::kit;
use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "status" => Ok(
            json!({ "on": kit::on(app, "tool.accent-picker.on", false), "supported": cfg!(windows) }),
        ),
        // The choices for one key, for the panel's cheat sheet.
        "list" => {
            let key = args
                .get("key")
                .and_then(Value::as_str)
                .and_then(|s| s.chars().next())
                .unwrap_or('a');
            Ok(json!(kit::accents::for_key(
                key.to_ascii_lowercase(),
                key.is_uppercase()
            )))
        }
        _ => Err(super::unknown("accent-picker", action)),
    }
}

pub fn start(app: &AppHandle) {
    kit::start(app);
}
