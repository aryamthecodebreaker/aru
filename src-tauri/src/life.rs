//! Keeping Aru alive, and a record of when it wasn't.
//!
//! - `aru.log` in the data folder gets a line on start, on every panic (with
//!   where it happened) and when the watchdog brings Aru back.
//! - The watchdog is a second, tiny copy of aru.exe (`--watchdog <pid>`) that
//!   waits for the main process to end. If it ended any way but a deliberate
//!   Quit (exit code 0), it starts Aru again in the background. It gives up if
//!   Aru died within a minute of starting, so a crash on launch can't loop.
//! - Background loops catch their own panics, so one bad tick (a malformed
//!   email, an odd log line) can't take the whole app down.

use std::fs::OpenOptions;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::time::Duration;

/// Same folder Tauri uses for app data (identifier `dev.aru.app`):
/// %APPDATA% on Windows, ~/Library/Application Support on macOS,
/// ~/.local/share (XDG_DATA_HOME) on Linux.
fn log_path() -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    } else if cfg!(target_os = "linux") {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
            })
    } else {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }?;
    Some(base.join("dev.aru.app").join("aru.log"))
}

/// Append one timestamped line to aru.log. Keeps the file under ~256 KB.
pub fn log(msg: &str) {
    let Some(path) = log_path() else { return };
    if std::fs::metadata(&path)
        .map(|m| m.len() > 256 * 1024)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(
            f,
            "{} [{}] {msg}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            std::process::id()
        );
    }
}

/// Log every panic, with the thread and source location, before it unwinds.
pub fn install_panic_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("main").to_string();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        log(&format!("panic in {thread} at {at}: {what}"));
        default(info);
    }));
}

/// Run one iteration of a background loop; a panic is logged (by the hook)
/// and the loop carries on.
pub fn guarded(f: impl FnOnce()) {
    let _ = catch_unwind(AssertUnwindSafe(f));
}

/// Exit code Windows gives a process it ends while signing out or shutting
/// down (DBG_TERMINATE_PROCESS). Starting Aru again then is pointless: the
/// new copy dies with the session, and the sign-in task starts it next time.
pub const ENDED_BY_SIGN_OUT: u32 = 0x4001_0004;

/// Whether a watched process should be started again.
pub fn should_restart(exit_code: u32, lived: Duration) -> bool {
    exit_code != 0 && exit_code != ENDED_BY_SIGN_OUT && lived >= Duration::from_secs(60)
}

/// Plain words for the exit codes Aru has been seen to stop with.
pub fn exit_meaning(code: u32) -> Option<&'static str> {
    Some(match code {
        0xC000_00FD => "stack overflow, usually the PC running out of memory",
        0xC000_0005 => "access violation",
        0xC000_0409 => "aborted (a fatal error, or out of memory)",
        0xC000_0017 | 0xC000_012D => "the PC ran out of memory",
        101 => "panic",
        _ => return None,
    })
}

/// Start the watchdog for this process. Installed builds only: a dev build's
/// exe can't run without the dev server. Windows only: elsewhere a process
/// can't read another's exit code, so there is nothing for it to go on.
pub fn start_watchdog() {
    if cfg!(debug_assertions) || !cfg!(windows) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Err(e) = std::process::Command::new(exe)
        .arg("--watchdog")
        .arg(std::process::id().to_string())
        .spawn()
    {
        log(&format!("watchdog did not start: {e}"));
    }
}

/// The watchdog itself: `aru.exe --watchdog <pid>`. Never returns to Tauri.
pub fn run_watchdog(pid: u32) {
    let started = std::time::Instant::now();
    let Some(code) = imp::wait_for_exit(pid) else {
        return;
    };
    let lived = started.elapsed();
    if should_restart(code, lived) {
        log(&format!(
            "Aru stopped (exit code {code:#x}{}) after {} min; starting it again",
            exit_meaning(code)
                .map(|m| format!(", {m}"))
                .unwrap_or_default(),
            lived.as_secs() / 60
        ));
        // A PC that ran out of memory takes Aru down with everything else
        // (14-15 Dec 2026). Starting again straight away would die the same
        // way and then not be retried: wait, up to 15 minutes, for room.
        if !crate::soak::pc_has_room() {
            log("the PC is nearly out of memory; waiting for room before starting Aru again");
            let waited = std::time::Instant::now();
            while !crate::soak::pc_has_room() && waited.elapsed() < Duration::from_secs(15 * 60) {
                std::thread::sleep(Duration::from_secs(15));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--background").spawn();
        }
    } else if code == ENDED_BY_SIGN_OUT {
        log("Aru was closed by Windows signing out or shutting down; not restarting");
    } else if code != 0 {
        log(&format!(
            "Aru stopped (exit code {code:#x}) {}s after starting; not restarting",
            lived.as_secs()
        ));
    }
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, WaitForSingleObject, INFINITE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };

    /// Block until `pid` exits; its exit code, or None if it can't be watched.
    pub fn wait_for_exit(pid: u32) -> Option<u32> {
        unsafe {
            let h = OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
            .ok()?;
            WaitForSingleObject(h, INFINITE);
            let mut code = 0u32;
            let ok = GetExitCodeProcess(h, &mut code).is_ok();
            let _ = CloseHandle(h);
            ok.then_some(code)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn wait_for_exit(_pid: u32) -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_only_after_a_real_run_that_did_not_quit() {
        let hour = Duration::from_secs(3600);
        // Quit from the tray: exit code 0, leave it.
        assert!(!should_restart(0, hour));
        // A panic (101), an abort (0xC0000409) or End task (1) after running a while.
        assert!(should_restart(101, hour));
        assert!(should_restart(0xC000_0409, hour));
        assert!(should_restart(1, hour));
        // Windows signing out or shutting down: leave it to the sign-in task.
        assert!(!should_restart(ENDED_BY_SIGN_OUT, hour));
        // Dying straight after launch: don't loop.
        assert!(!should_restart(101, Duration::from_secs(5)));
    }

    #[test]
    fn crash_codes_in_plain_words() {
        assert!(exit_meaning(0xC000_00FD).unwrap().contains("memory"));
        assert_eq!(exit_meaning(1), None);
    }
}
