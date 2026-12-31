//! The Tools panel's native side. Each tool is one module with
//! `call(app, action, args)` (reached through the single `tool_call`
//! command, so adding a tool never touches lib.rs) and `start(app)` for
//! background work. See src/notch/tools/README.md.

use serde_json::Value;
use tauri::AppHandle;

pub mod text_grab;
pub mod paste_as;
pub mod auto_dark;
pub mod pin_on_top;
pub mod keep_awake;
pub mod colour_picker;
pub mod command_bar;
pub mod app_launcher;
pub mod image_resizer;
pub mod screen_ruler;
pub mod mouse_helpers;
pub mod window_crop;
pub mod zoom_draw;
pub mod drag_windows;
pub mod accent_picker;
pub mod bulk_rename;
pub mod file_in_use;
pub mod quick_look;
pub mod file_templates;
pub mod file_previews;
pub mod registry_viewer;
pub mod hosts_file;
pub mod env_vars;
pub mod window_layouts;
pub mod app_sets;
pub mod key_remapper;
pub mod shortcut_sheet;
pub mod share_mouse;
pub mod command_helper;
pub mod monitor_controls;
pub mod window_hopper;
pub mod chrome_tabs;
pub mod cloud_tasks;
// Shared by the window and keyboard tools (window-layouts, app-sets, key-remapper...).
pub mod wk;

pub fn unknown(tool: &str, action: &str) -> String {
    format!("{tool} has no action \"{action}\" yet")
}

/// A path in the temp folder that nothing else can be using or predict:
/// some of these files are read back by an administrator step.
pub fn temp_path(kind: &str, ext: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("aru-{kind}-{:032x}.{ext}", rand::random::<u128>()))
}

/// Run one tool action. Runs off the main thread, so it may block.
pub fn call(app: &AppHandle, tool: &str, action: &str, args: Value) -> Result<Value, String> {
    match tool {
        "text-grab" => text_grab::call(app, action, args),
        "paste-as" => paste_as::call(app, action, args),
        "auto-dark" => auto_dark::call(app, action, args),
        "pin-on-top" => pin_on_top::call(app, action, args),
        "keep-awake" => keep_awake::call(app, action, args),
        "colour-picker" => colour_picker::call(app, action, args),
        "command-bar" => command_bar::call(app, action, args),
        "app-launcher" => app_launcher::call(app, action, args),
        "image-resizer" => image_resizer::call(app, action, args),
        "screen-ruler" => screen_ruler::call(app, action, args),
        "mouse-helpers" => mouse_helpers::call(app, action, args),
        "window-crop" => window_crop::call(app, action, args),
        "zoom-draw" => zoom_draw::call(app, action, args),
        "drag-windows" => drag_windows::call(app, action, args),
        "accent-picker" => accent_picker::call(app, action, args),
        "bulk-rename" => bulk_rename::call(app, action, args),
        "file-in-use" => file_in_use::call(app, action, args),
        "quick-look" => quick_look::call(app, action, args),
        "file-templates" => file_templates::call(app, action, args),
        "file-previews" => file_previews::call(app, action, args),
        "registry-viewer" => registry_viewer::call(app, action, args),
        "hosts-file" => hosts_file::call(app, action, args),
        "env-vars" => env_vars::call(app, action, args),
        "window-layouts" => window_layouts::call(app, action, args),
        "app-sets" => app_sets::call(app, action, args),
        "key-remapper" => key_remapper::call(app, action, args),
        "shortcut-sheet" => shortcut_sheet::call(app, action, args),
        "share-mouse" => share_mouse::call(app, action, args),
        "command-helper" => command_helper::call(app, action, args),
        "monitor-controls" => monitor_controls::call(app, action, args),
        "window-hopper" => window_hopper::call(app, action, args),
        "chrome-tabs" => chrome_tabs::call(app, action, args),
        "cloud-tasks" => cloud_tasks::call(app, action, args),
        _ => Err(format!("No tool called {tool}")),
    }
}

/// Start every tool's background work. A panic in one doesn't stop the rest.
pub fn start(app: &AppHandle) {
    crate::life::guarded(|| text_grab::start(app));
    crate::life::guarded(|| paste_as::start(app));
    crate::life::guarded(|| auto_dark::start(app));
    crate::life::guarded(|| pin_on_top::start(app));
    crate::life::guarded(|| keep_awake::start(app));
    crate::life::guarded(|| colour_picker::start(app));
    crate::life::guarded(|| command_bar::start(app));
    crate::life::guarded(|| app_launcher::start(app));
    crate::life::guarded(|| image_resizer::start(app));
    crate::life::guarded(|| screen_ruler::start(app));
    crate::life::guarded(|| mouse_helpers::start(app));
    crate::life::guarded(|| window_crop::start(app));
    crate::life::guarded(|| zoom_draw::start(app));
    crate::life::guarded(|| drag_windows::start(app));
    crate::life::guarded(|| accent_picker::start(app));
    crate::life::guarded(|| bulk_rename::start(app));
    crate::life::guarded(|| file_in_use::start(app));
    crate::life::guarded(|| quick_look::start(app));
    crate::life::guarded(|| file_templates::start(app));
    crate::life::guarded(|| file_previews::start(app));
    crate::life::guarded(|| registry_viewer::start(app));
    crate::life::guarded(|| hosts_file::start(app));
    crate::life::guarded(|| env_vars::start(app));
    crate::life::guarded(|| window_layouts::start(app));
    crate::life::guarded(|| app_sets::start(app));
    crate::life::guarded(|| key_remapper::start(app));
    crate::life::guarded(|| shortcut_sheet::start(app));
    crate::life::guarded(|| share_mouse::start(app));
    crate::life::guarded(|| command_helper::start(app));
    crate::life::guarded(|| monitor_controls::start(app));
    crate::life::guarded(|| window_hopper::start(app));
    crate::life::guarded(|| chrome_tabs::start(app));
    crate::life::guarded(|| cloud_tasks::start(app));
}

/// Tools live in the notch, and the one that draws over the screen on its own
/// overlays. The main window, which shows mail and calendars from other
/// people, has none.
fn has_tool(window: &str, tool: &str) -> bool {
    window == "notch" || (tool == "mouse-helpers" && window.starts_with("tool-ovl-"))
}

#[tauri::command]
pub async fn tool_call(app: AppHandle, window: tauri::WebviewWindow, tool: String, action: String, args: Option<Value>) -> Result<Value, String> {
    if !has_tool(window.label(), &tool) {
        return Err("Tools open from the notch".into());
    }
    tokio::task::spawn_blocking(move || call(&app, &tool, &action, args.unwrap_or(Value::Null)))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_main_window_has_no_tools() {
        assert!(!super::has_tool("main", "mouse-helpers"));
        assert!(super::has_tool("notch", "env-vars") && super::has_tool("tool-ovl-0", "mouse-helpers"));
        assert!(!super::has_tool("tool-ovl-0", "env-vars"));
    }
}
