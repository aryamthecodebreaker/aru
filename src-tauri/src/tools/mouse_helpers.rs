//! Mouse helpers: find my pointer (double-tap Ctrl), click rings,
//! crosshairs, cursor jump, edge wrap, hide the pointer while typing
//! (Windows) and click lock (Windows' own ClickLock).
//! Also home of the shared screen kit used by the ruler, zoom, crop,
//! drag-windows and accent tools, and of the overlay page's calls.
//! Called from the UI as `api.tool("mouse-helpers", action, args)`. Owner: "Build screen and mouse tools".

#[path = "screen_kit/mod.rs"]
pub mod kit;

use kit::hotkeys::Key;
use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    if let Some(r) = kit::overlay_call(action, &args) {
        return r;
    }
    match action {
        "status" => Ok(status(app)),
        "spotlight" => {
            kit::spotlight();
            Ok(json!({ "ok": true }))
        }
        "follow" => {
            kit::follow(true);
            Ok(json!({ "ok": true }))
        }
        "jump" => kit::jump(),
        "click-lock" => click_lock(args.get("on").and_then(Value::as_bool).unwrap_or(false)),
        _ => Err(super::unknown("mouse-helpers", action)),
    }
}

#[cfg(windows)]
fn click_lock(on: bool) -> Result<Value, String> {
    kit::win::click_lock_set(on)?;
    Ok(json!({ "on": kit::win::click_lock_get() }))
}

#[cfg(not(windows))]
fn click_lock(_on: bool) -> Result<Value, String> {
    Err("Click lock is a Windows setting. On a Mac, use Accessibility → Pointer Control → Trackpad Options → Dragging style.".into())
}

fn status(app: &AppHandle) -> Value {
    #[cfg(windows)]
    let click_lock = kit::win::click_lock_get();
    #[cfg(not(windows))]
    let click_lock = false;
    json!({
        "find": kit::on(app, "tool.mouse-helpers.find", false),
        "follow": kit::on(app, "tool.mouse-helpers.follow", false),
        "wrap": kit::on(app, "tool.mouse-helpers.wrap", false),
        "hide": kit::on(app, "tool.mouse-helpers.hide", false),
        "clickLock": click_lock,
        "windows": cfg!(windows),
        "manyScreens": kit::several_screens(),
        "keys": {
            "jump": kit::key_status(app, Key::Jump),
            "rings": kit::key_status(app, Key::Rings),
            "cross": kit::key_status(app, Key::Cross),
        },
    })
}

pub fn start(app: &AppHandle) {
    kit::start(app);
}
