//! Shortcuts for the window tools on Linux: each tool hands over the ones it
//! wants held right now. They arrive on the command bar's one channel.

use std::sync::{Mutex, Once};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use tauri::AppHandle;

type Run = fn(&AppHandle, u32);
struct Held {
    tool: &'static str,
    key: HotKey,
    n: u32,
    run: Run,
}
static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

/// Hold these keys for `tool` instead of the ones it had; `run` gets the
/// number that goes with the key.
pub fn set(app: &AppHandle, tool: &'static str, keys: Vec<(Modifiers, Code, u32)>, run: Run) {
    if keys.is_empty() && held(tool) == 0 {
        return;
    }
    static LISTEN: Once = Once::new();
    LISTEN.call_once(|| {
        let app = app.clone();
        crate::launcher::add_hotkey_handler(Box::new(move |id| {
            let hit = HELD.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.key.id() == id).map(|h| (h.n, h.run));
            let Some((n, run)) = hit else { return false };
            let app = app.clone();
            std::thread::spawn(move || crate::life::guarded(move || run(&app, n)));
            true
        }));
    });
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let manager = match crate::launcher::hotkey_manager() {
            Ok(m) => m,
            Err(e) => return crate::life::log(&format!("{tool}: shortcuts unavailable: {e}")),
        };
        let mut all = HELD.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|h| {
            let other = h.tool != tool;
            if !other {
                let _ = manager.unregister(h.key);
            }
            other
        });
        for (mods, code, n) in keys {
            let key = HotKey::new(Some(mods), code);
            if manager.register(key).is_ok() {
                all.push(Held { tool, key, n, run });
            }
        }
        let _ = tx.send(());
    });
    // So the answer to "did it work?" is there. Not on the main thread,
    // which would wait for itself.
    if std::thread::current().name() != Some("main") {
        let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
    }
}

/// How many of a tool's keys are held (the others are taken).
pub fn held(tool: &str) -> usize {
    HELD.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|h| h.tool == tool).count()
}
