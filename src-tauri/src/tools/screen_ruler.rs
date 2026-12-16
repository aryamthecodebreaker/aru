//! Screen ruler: freeze the screen and measure gaps, edges and boxes in
//! pixels. The measuring happens in the overlay page (src/overlay); this
//! side takes the screenshot and owns the shortcut.
//! Called from the UI as `api.tool("screen-ruler", action, args)`. Owner: "Build screen and mouse tools".

use super::mouse_helpers::kit;
use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "open" => kit::ruler(),
        "status" => Ok(json!({ "shortcut": kit::key_status(app, kit::hotkeys::Key::Ruler) })),
        _ => Err(super::unknown("screen-ruler", action)),
    }
}

pub fn start(app: &AppHandle) {
    kit::start(app);
}
