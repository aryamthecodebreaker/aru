//! Window crop (Windows): pick part of a window and keep a live view of
//! just that part in its own small window (a DWM thumbnail).
//! Called from the UI as `api.tool("window-crop", action, args)`. Owner: "Build screen and mouse tools".

use super::mouse_helpers::kit;
use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "open" => kit::crop(),
        "status" => Ok(json!({ "shortcut": kit::key_status(app, kit::hotkeys::Key::Crop) })),
        _ => Err(super::unknown("window-crop", action)),
    }
}

pub fn start(app: &AppHandle) {
    kit::start(app);
}
