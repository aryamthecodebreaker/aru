//! Removing Aru on Windows: its uninstaller runs `aru.exe --aru-goodbye`
//! first (windows/hooks.nsh), which takes Aru out of every coding agent, and
//! the task that starts it at login out of Windows. The saved sign-ins go too:
//! whoever uses the computer next must not find someone's mail open.
//! Otherwise Claude Code says "hook failed" under every message, and the
//! user's own status line stays gone. A Mac or Linux has no uninstaller, so
//! the hooks there look for Aru themselves (agents.rs).

use std::path::{Path, PathBuf};

/// Left behind for an Aru that is installed again. The other agents have a
/// setting that says so; Claude Code's own file was the only record.
fn note(data_dir: &Path) -> PathBuf {
    data_dir.join("claude-was-connected")
}

/// `for_good`: not just to make room for another version.
pub fn run(for_good: bool) {
    #[cfg(windows)]
    if for_good && !crate::leftovers::store_copy() {
        crate::leftovers::forget_sign_ins();
    }
    #[cfg(windows)]
    if !for_good {
        crate::leftovers::being_replaced();
    }
    #[cfg(not(windows))]
    let _ = for_good;
    if let Some(dir) = crate::agents::data_dir_guess() {
        if crate::usage::claude_connected(&dir) && crate::usage::disconnect_claude(&dir).is_ok() {
            let _ = std::fs::write(note(&dir), "");
        }
    }
    let _ = crate::terminal_cat::off();
    let _ = crate::usage::disconnect_codex();
    let _ = crate::copilot::disconnect();
    let _ = crate::antigravity_ask::disconnect();
    for app in [crate::opencode::ID, crate::opencode::KILO] {
        let _ = crate::opencode::disconnect(app);
    }
    crate::startup::delete_task();
}

/// Whether an uninstall took Claude Code's hooks out. Says so once.
pub fn was_connected(data_dir: &Path) -> bool {
    std::fs::remove_file(note(data_dir)).is_ok()
}
