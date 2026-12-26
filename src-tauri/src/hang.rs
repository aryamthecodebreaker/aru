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
//! 22 Dec 2026: six of seven stalls on 0.3.14 and 0.3.15 ended by
//! themselves. In all three dumps kept from that morning, soon after the PC
//! woke up, the main thread sat inside GetMessageW using no CPU while the
//! other threads ran, so it wasn't busy in Aru's code. A dump can't say what
//! the kernel was waiting for, so the log now does, and how long it took.
//!
//! Time is counted in ticks of `thread::sleep`, which doesn't run while the
//! PC sleeps, so a long sleep never looks like a hang.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

/// The main thread left the last ping unanswered for a whole tick.
static STALLED: AtomicBool = AtomicBool::new(false);

/// Whether the main thread is stalled right now, as of the last tick.
pub fn stalled() -> bool {
    STALLED.load(Ordering::Relaxed)
}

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

/// Windows' own name for what a waiting thread waits on (KWAIT_REASON), for
/// the ones that tell a stall's causes apart.
#[cfg_attr(not(windows), allow(dead_code))]
fn wait_name(reason: u32) -> &'static str {
    match reason {
        2 | 9 => "memory read back from disk",
        5 | 12 => "suspended",
        6 | 13 => "a message or an object",
        16 | 17 => "another process",
        27 => "a kernel resource lock",
        28 | 34 | 35 => "a kernel lock",
        _ => "other",
    }
}

pub fn start(app: AppHandle) {
    #[cfg(windows)]
    // SAFETY: no arguments. (Called on the main thread, from setup.)
    let main_id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    #[cfg(not(windows))]
    let main_id = 0;
    let _ = std::thread::Builder::new().name("aru-hang-watch".into()).spawn(move || {
        let answered = Arc::new(AtomicU64::new(0));
        let mut sent = 0u64;
        let mut silent = 0u32;
        let began = std::time::Instant::now();
        loop {
            std::thread::sleep(TICK);
            let ok = answered.load(Ordering::SeqCst) >= sent;
            if ok && silent >= DUMP_AFTER {
                crate::life::log(&format!("main thread answers again after about {} s", silent as u64 * TICK.as_secs()));
            }
            STALLED.store(!ok, Ordering::Relaxed);
            match tick(&mut silent, ok) {
                Act::Ping => {
                    sent += 1;
                    let a = answered.clone();
                    let n = sent;
                    let _ = app.run_on_main_thread(move || a.store(n, Ordering::SeqCst));
                }
                Act::Wait => {}
                Act::Dump => {
                    // Before the dump, which can take half a minute.
                    let waiting = main_state(main_id);
                    let dumping = std::time::Instant::now();
                    let saved = dump();
                    crate::life::log(&format!(
                        "main thread not responding for {} s{}{}",
                        DUMP_AFTER as u64 * TICK.as_secs(),
                        waiting.map(|w| format!("; {w}")).unwrap_or_default(),
                        // Slow here means the whole PC was struggling, not just Aru.
                        saved.map(|p| format!("; saved {p} in {:.1} s", dumping.elapsed().as_secs_f32())).unwrap_or_default()
                    ));
                }
                Act::Exit => {
                    // No health line here: its GUI-object count is a win32k
                    // call, and on 21 Dec 2026 the main thread was stuck in
                    // win32k (SetWindowLongPtr). This exit never ran, and
                    // Windows killed the frozen Aru about 85 s in instead.
                    crate::life::log(&format!(
                        "main thread still not responding after {} s; ending so Aru can start again",
                        EXIT_AFTER as u64 * TICK.as_secs()
                    ));
                    end_now(began.elapsed());
                }
            }
        }
    });
}

/// End with EXIT_HUNG straight away. `std::process::exit` runs exit
/// handlers and DLL detach (WebView2 included), which can wait on the hung
/// main thread; terminating skips them.
#[cfg(windows)]
fn end_now(_up: Duration) -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: ending our own process.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), EXIT_HUNG as u32) };
    std::process::exit(EXIT_HUNG)
}

/// Only Windows has the watchdog (life.rs), so here Aru leaves a shell behind
/// that starts it again. Not when it hung right from the start: it would only
/// do so again, over and over.
#[cfg(not(windows))]
fn end_now(up: Duration) -> ! {
    if worth_restarting(up) {
        if let Ok(exe) = crate::commands::exe_path() {
            let _ = restart_after(1, &exe).spawn();
        }
    }
    std::process::exit(EXIT_HUNG)
}

#[cfg_attr(windows, allow(dead_code))]
fn worth_restarting(up: Duration) -> bool {
    up >= Duration::from_secs(180)
}

/// Starts `exe` in the background once this Aru, `secs` from now, is gone.
#[cfg(not(windows))]
fn restart_after(secs: u32, exe: &str) -> std::process::Command {
    use std::process::Stdio;
    let mut c = std::process::Command::new("/bin/sh");
    // `$0` is the path as it is, whatever is in it.
    c.args(["-c", &format!("sleep {secs}; exec \"$0\" --background"), exe]);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

/// What the main thread is doing, from the kernel's own list: "waiting for a
/// kernel lock (28)". Asks nothing of the window system, which may be what's
/// stuck.
#[cfg(windows)]
fn main_state(thread: u32) -> Option<String> {
    use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::System::WindowsProgramming::{SYSTEM_PROCESS_INFORMATION, SYSTEM_THREAD_INFORMATION};
    const WAITING: u32 = 5;
    let (entry, row) = (size_of::<SYSTEM_PROCESS_INFORMATION>(), size_of::<SYSTEM_THREAD_INFORMATION>());
    // The list grows while it's read: ask again with more room.
    let mut buf: Vec<u8> = vec![0; 1 << 20];
    let mut len = 0u32;
    // SAFETY: the buffer's real size is passed.
    while unsafe { NtQuerySystemInformation(SystemProcessInformation, buf.as_mut_ptr().cast(), buf.len() as u32, &mut len) }.is_err() {
        if buf.len() >= 16 << 20 {
            return None;
        }
        buf = vec![0; buf.len() * 2];
    }
    // SAFETY: no arguments.
    let me = unsafe { GetCurrentProcessId() };
    let mut at = 0usize;
    loop {
        if at + entry > buf.len() {
            return None;
        }
        // SAFETY: in bounds, checked above; the struct is plain data.
        let p: SYSTEM_PROCESS_INFORMATION = unsafe { buf.as_ptr().add(at).cast::<SYSTEM_PROCESS_INFORMATION>().read_unaligned() };
        if p.UniqueProcessId.0 as usize as u32 == me {
            for i in 0..p.NumberOfThreads as usize {
                let off = at + entry + i * row;
                if off + row > buf.len() {
                    return None;
                }
                // SAFETY: in bounds, checked above; the struct is plain data.
                let t: SYSTEM_THREAD_INFORMATION = unsafe { buf.as_ptr().add(off).cast::<SYSTEM_THREAD_INFORMATION>().read_unaligned() };
                if t.ClientId.UniqueThread.0 as usize as u32 == thread {
                    return Some(if t.ThreadState == WAITING {
                        format!("waiting for {} ({})", wait_name(t.WaitReason), t.WaitReason)
                    } else {
                        format!("not waiting (state {})", t.ThreadState)
                    });
                }
            }
            return None;
        }
        if p.NextEntryOffset == 0 {
            return None;
        }
        at += p.NextEntryOffset as usize;
    }
}

#[cfg(not(windows))]
fn main_state(_thread: u32) -> Option<String> {
    None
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

    /// Reads the real list: a thread parked on a channel is found, waiting.
    #[cfg(windows)]
    #[test]
    fn says_what_a_thread_waits_for() {
        let (id_tx, id_rx) = std::sync::mpsc::channel();
        let (stop, wait) = std::sync::mpsc::channel::<()>();
        let t = std::thread::spawn(move || {
            // SAFETY: no arguments.
            id_tx.send(unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }).unwrap();
            let _ = wait.recv();
        });
        let id = id_rx.recv().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let state = main_state(id).expect("the thread is in the list");
        assert!(state.starts_with("waiting for "), "{state}");
        drop(stop);
        t.join().unwrap();
        assert_eq!(main_state(0), None);
    }

    #[cfg(unix)]
    #[test]
    fn starts_again_where_there_is_no_watchdog() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("aru $(x) 'again' {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("aru");
        std::fs::write(&exe, "#!/bin/sh\necho \"$1\" > \"$(dirname \"$0\")/started\"\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(restart_after(0, &exe.to_string_lossy()).status().unwrap().success());
        assert_eq!(std::fs::read_to_string(dir.join("started")).unwrap(), "--background\n");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(worth_restarting(Duration::from_secs(3600)) && !worth_restarting(Duration::from_secs(70)), "hung from the start");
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
