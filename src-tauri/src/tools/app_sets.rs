//! App sets: open a set of apps in their places with one click.
//! Called from the UI as `api.tool("app-sets", action, args)`. Owner: "Build window and keyboard tools".
//!
//! The sets themselves live in the `tool.app-sets.items` setting (the UI
//! keeps them); this side captures what's open and launches a set.

use serde_json::Value;
use tauri::AppHandle;

use super::wk::{self, appsets};

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        // The apps open right now, with where their windows are.
        "capture" => {
            let list = appsets::capture();
            if list.is_empty() {
                return Err(empty_reason());
            }
            crate::picked::keep_apps(app, &list.iter().map(program).collect::<Vec<_>>())?;
            wk::json(list)
        }
        "launch" => {
            let apps: Vec<appsets::AppWin> = wk::arg(&args, "apps")?;
            if apps.is_empty() {
                return Err("This set has no apps in it".into());
            }
            crate::picked::may_start(app, apps.iter().map(program).collect())?;
            wk::json(appsets::launch(apps))
        }
        _ => Err(super::unknown("app-sets", action)),
    }
}

fn program(a: &appsets::AppWin) -> crate::picked::App {
    crate::picked::App { path: a.path.clone(), aumid: a.aumid.clone(), args: a.args.clone() }
}

fn empty_reason() -> String {
    #[cfg(target_os = "macos")]
    if let Some(p) = wk::mac::move_problem() {
        return p;
    }
    "No app windows are open to save".into()
}

pub fn start(_app: &AppHandle) {}
