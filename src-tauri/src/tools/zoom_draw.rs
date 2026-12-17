//! Zoom and draw: freeze the screen, zoom in around the pointer and draw
//! on it (for demos and calls). Drawing happens in the overlay page.
//! Called from the UI as `api.tool("zoom-draw", action, args)`. Owner: "Build screen and mouse tools".

use super::mouse_helpers::kit;
use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "open" => kit::zoom(),
        "status" => Ok(json!({ "shortcut": kit::key_status(app, kit::hotkeys::Key::Zoom) })),
        _ => Err(super::unknown("zoom-draw", action)),
    }
}

pub fn start(app: &AppHandle) {
    kit::start(app);
}
