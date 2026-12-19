//! Drag windows (Windows): hold Alt and drag anywhere in a window to move
//! it; Alt + right-drag resizes from the nearest corner. On while
//! `tool.drag-windows.on` is "1" (the hook lives in screen_kit/win.rs).
//! Called from the UI as `api.tool("drag-windows", action, args)`. Owner: "Build screen and mouse tools".

use super::mouse_helpers::kit;
use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "status" => Ok(
            json!({ "on": kit::on(app, "tool.drag-windows.on", false), "supported": cfg!(windows) }),
        ),
        _ => Err(super::unknown("drag-windows", action)),
    }
}

pub fn start(app: &AppHandle) {
    kit::start(app);
}
