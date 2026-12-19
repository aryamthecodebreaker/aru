//! Window layouts: snap windows into layouts you design.
//! Called from the UI as `api.tool("window-layouts", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Settings (written by the UI): `tool.window-layouts.zones` (JSON list of
//! fractions), `.gap` (px), `.drag` and `.keys` ("0" turns them off).

use serde_json::{json, Value};
use tauri::AppHandle;

use super::wk::{self, zones};

fn read(app: &AppHandle) -> zones::Config {
    let s = |k: &str| wk::setting(app, &format!("tool.window-layouts.{k}"));
    zones::Config::from_settings(
        s("zones").as_deref(),
        s("gap").as_deref(),
        s("drag").as_deref(),
        s("keys").as_deref(),
    )
}

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        // After the UI saves a setting.
        "apply" => {
            zones::configure(app, read(app));
            Ok(Value::Null)
        }
        "snap" => {
            let i: usize = wk::arg(&args, "index")?;
            let name = zones::snap(i)?;
            Ok(json!({ "app": name }))
        }
        "step" => {
            let forward: bool = wk::arg(&args, "forward")?;
            Ok(json!({ "app": zones::step(forward)? }))
        }
        "fill" => Ok(json!({ "placed": zones::fill()? })),
        "screens" => wk::json(zones::screens()),
        _ => Err(super::unknown("window-layouts", action)),
    }
}

/// The drag-with-Shift watcher, the overlay and the Ctrl+Alt+Win shortcuts.
pub fn start(app: &AppHandle) {
    zones::configure(app, read(app));
    zones::start(app);
}
