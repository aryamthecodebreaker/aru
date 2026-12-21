//! Notices when Aru's main thread stops answering, and doesn't let it sit
//! there.
//!
//! 19 Dec 2026: on the laptop the main thread hung (Windows showed "not
//! responding", the frozen notch covered the screen) after the PC came back
//! from sleep. On 18 Dec the same kind of stall let Aru.exe grow to 3.6 GB:
//! with the main thread stuck, everything the background loops sent to the
//! pages piled up in memory.
//!
//! A small thread asks the main thread to answer every few seconds. If it
//! stays silent for 20 s of awake time, Aru logs it and (on Windows) saves a
//! small crash dump in `diag\` next to aru.log, so the cause can be found.
//! After 60 s it ends with exit code 3, and the watchdog starts a fresh copy.
//! That last step avoids anything that could wait on the stuck main thread.
//!
//! Time is counted in ticks of `thread::sleep`, which doesn't run while the
//! PC sleeps, so a long sleep never looks like a hang.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::AppHandle;

const TICK: Duration = Duration::from_secs(5);
/// Silent ticks before Aru logs and saves a dump (20 s).
pub const DUMP_AFTER: u32 = 4;
/// Silent ticks before Aru ends itself so the watchdog restarts it (60 s).
pub const EXIT_AFTER: u32 = 12;
/// Exit code for "ended itself after a hang" (the watchdog restarts it).
pub const EXIT_HUNG: i32 = 3;

/// What to do after one tick.
#[derive(Debug, PartialEq)]
pub enum Act {
    /// The last ping was answered: send a new one.
    Ping,
    Wait,
    Dump,
    Exit,
}

/// One tick: `answered` = the main thread answered the last ping.
pub fn tick(silent: &mut u32, answered: bool) -> Act {
    if answered {
        *silent = 0;
        return Act::Ping;
    }
    *silent += 1;
    match *silent {
        DUMP_AFTER => Act::Dump,
        EXIT_AFTER.. => Act::Exit,
        _ => Act::Wait,
    }
}

pub fn start(app: AppHandle) {
    let _ = std::thread::Builder::new().name("aru-hang-watch".into()).spawn(move || {
        let answered = Arc::new(AtomicU64::new(0));
        let mut sent = 0u64;
        let mut silent = 0u32;
        loop {
            std::thread::sleep(TICK);
            let ok = answered.load(Ordering::SeqCst) >= sent;
            match tick(&mut silent, ok) {
                Act::Ping => {
                    sent += 1;
                    let a = answered.clone();
                    let n = sent;
                    let _ = app.run_on_main_thread(move || a.store(n, Ordering::SeqCst));
                }
                Act::Wait => {}
                Act::Dump => {
                    let saved = dump();
                    crate::life::log(&format!(
                        "main thread not responding for {} s{}",
                        DUMP_AFTER as u64 * TICK.as_secs(),
                        saved.map(|p| format!("; saved {p}")).unwrap_or_default()
                    ));
                }
                Act::Exit => {
                    // No health line here: its GUI-object count is a win32k
                    // call, and on 21 Dec 2026 the main thread was stuck in
                    // win32k (SetWindowLongPtr). This exit never ran, and
                    // Windows killed the frozen Aru about 85 s in instead.
                    crate::life::log(&format!(
                        "main thread still not responding after {} s; ending so the watchdog restarts Aru",
                        EXIT_AFTER as u64 * TICK.as_secs()
                    ));
                    end_now();
                }
            }
        }
    });
}

/// End with EXIT_HUNG straight away. `std::process::exit` runs exit
/// handlers and DLL detach (WebView2 included), which can wait on the hung
/// main thread; terminating skips them.
#[cfg(windows)]
fn end_now() -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: ending our own process.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), EXIT_HUNG as u32) };
    std::process::exit(EXIT_HUNG)
}

#[cfg(not(windows))]
fn end_now() -> ! {
    std::process::exit(EXIT_HUNG)
}

/// A small dump of this process (threads and their stacks, no heap) in
/// `diag\aru-hang-<time>.dmp` next to aru.log. Keeps the newest three.
#[cfg(windows)]
fn dump() -> Option<String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Diagnostics::Debug::{
        MiniDumpNormal, MiniDumpWithThreadInfo, MiniDumpWithUnloadedModules, MiniDumpWriteDump, MINIDUMP_TYPE,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
    let dir = crate::life::data_dir()?.join("diag");
    std::fs::create_dir_all(&dir).ok()?;
    let mut old: Vec<_> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("aru-hang-"))
        .map(|e| e.path())
        .collect();
    old.sort();
    while old.len() >= 3 {
        let _ = std::fs::remove_file(old.remove(0));
    }
    let path = dir.join(format!("aru-hang-{}.dmp", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    let file = std::fs::File::create(&path).ok()?;
    let kind = MINIDUMP_TYPE(MiniDumpNormal.0 | MiniDumpWithThreadInfo.0 | MiniDumpWithUnloadedModules.0);
    // SAFETY: our own process and an open, writable file handle.
    let ok = unsafe {
        MiniDumpWriteDump(GetCurrentProcess(), GetCurrentProcessId(), HANDLE(file.as_raw_handle()), kind, None, None, None)
    };
    ok.is_ok().then(|| path.display().to_string())
}

#[cfg(not(windows))]
fn dump() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dumps_once_then_exits() {
        let mut s = 0;
        assert_eq!(tick(&mut s, true), Act::Ping);
        let acts: Vec<Act> = (0..EXIT_AFTER).map(|_| tick(&mut s, false)).collect();
        assert_eq!(acts.iter().filter(|a| **a == Act::Dump).count(), 1);
        assert_eq!(acts[(DUMP_AFTER - 1) as usize], Act::Dump);
        assert_eq!(*acts.last().unwrap(), Act::Exit);
        assert!(acts[..(EXIT_AFTER - 1) as usize].iter().all(|a| *a != Act::Exit));
    }

    #[test]
    fn a_slow_answer_resets_the_count() {
        let mut s = 0;
        for _ in 0..DUMP_AFTER - 1 {
            assert_eq!(tick(&mut s, false), Act::Wait);
        }
        assert_eq!(tick(&mut s, true), Act::Ping);
        assert_eq!(s, 0);
        assert!(crate::life::should_restart(EXIT_HUNG as u32, Duration::from_secs(3600)));
    }
}
