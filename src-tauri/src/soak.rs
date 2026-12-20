//! `aru --soak [rounds]`: run each reader that Aru polls all day (now
//! playing, screen time, clipboard, machine stats, the volume mixer, agent
//! logs) many times in a row, and report how much the process grew after
//! each one: private memory, handles and GDI/USER objects. A reader that
//! leaks a little per call is what takes a PC down after a day of running
//! (14-15 Dec 2026: 0.2.12 ran the laptop out of commit memory after about
//! 24 hours), so CI holds each one to a small budget (soak.yml).
//!
//! Prints JSON; never prints what was read, like `--diagnose`.

use serde::Serialize;
use serde_json::json;

use crate::system::{audio, clipboard, media, screentime, stats};

#[derive(Serialize, Clone, Copy, Default, Debug)]
pub struct Usage {
    /// Private bytes (commit charge), as Task Manager's "Commit size".
    pub private_bytes: u64,
    pub handles: u32,
    pub gdi: u32,
    pub user: u32,
}

#[cfg(windows)]
pub fn usage() -> Usage {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS, GR_USEROBJECTS};
    unsafe {
        let p = GetCurrentProcess();
        let mut m = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let _ = K32GetProcessMemoryInfo(p, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, m.cb);
        let mut handles = 0u32;
        let _ = GetProcessHandleCount(p, &mut handles);
        Usage {
            private_bytes: m.PrivateUsage as u64,
            handles,
            gdi: GetGuiResources(p, GR_GDIOBJECTS),
            user: GetGuiResources(p, GR_USEROBJECTS),
        }
    }
}

#[cfg(not(windows))]
pub fn usage() -> Usage {
    // Linux: VmRSS-ish private memory from /proc; elsewhere nothing.
    let private_bytes = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("RssAnon:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        })
        .map(|kb| kb * 1024)
        .unwrap_or(0);
    let handles = std::fs::read_dir("/proc/self/fd").map(|d| d.count() as u32).unwrap_or(0);
    Usage {
        private_bytes,
        handles,
        gdi: 0,
        user: 0,
    }
}

/// The whole PC's commit charge and limit, in bytes (Task Manager's
/// "Committed" figure). None where it isn't read.
#[cfg(windows)]
pub fn system_commit() -> Option<(u64, u64)> {
    use windows::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
    let mut p = PERFORMANCE_INFORMATION { cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    unsafe { K32GetPerformanceInfo(&mut p, p.cb) }.as_bool().then(|| {
        let page = p.PageSize as u64;
        (p.CommitTotal as u64 * page, p.CommitLimit as u64 * page)
    })
}

#[cfg(not(windows))]
pub fn system_commit() -> Option<(u64, u64)> {
    None
}

/// One line for aru.log: this process and the PC, so a slow leak or a
/// starved PC shows up in a log a user can send.
pub fn health_line(uptime_min: u64) -> String {
    let u = usage();
    let mb = |b: u64| b / (1024 * 1024);
    let pc = system_commit().map(|(used, limit)| format!(", PC commit {} of {} MB", mb(used), mb(limit))).unwrap_or_default();
    format!(
        "health after {uptime_min} min: {} MB private, {} handles, {} GDI, {} USER{pc}",
        mb(u.private_bytes),
        u.handles,
        u.gdi,
        u.user
    )
}

/// Whether the PC has room to start Aru again: commit under 92% of the limit.
pub fn pc_has_room() -> bool {
    system_commit().is_none_or(|(used, limit)| limit == 0 || used * 100 < limit * 92)
}

#[derive(Serialize, Debug)]
pub struct Step {
    pub name: &'static str,
    pub rounds: u32,
    /// Growth over the second half of the run, after warm-up (caches,
    /// thread-local COM, lazy statics) has settled.
    pub grew_bytes: i64,
    pub grew_handles: i64,
    pub grew_gdi: i64,
    pub grew_user: i64,
    /// Bytes per call, extrapolated to a day of polling at Aru's real pace.
    pub per_day_bytes: i64,
    pub handles_per_day: i64,
}

/// One poller: what it calls and how often Aru calls it in real use.
struct Poller {
    name: &'static str,
    every_secs: f64,
    run: fn(),
}

fn pollers() -> Vec<Poller> {
    vec![
        Poller {
            name: "media.now_playing",
            every_secs: 1.0,
            run: || {
                let _ = std::hint::black_box(media::now_playing(false));
            },
        },
        // Cover art is read on each track change; with a player that keeps
        // reporting new tracks this is the worst case.
        Poller {
            name: "media.now_playing+art",
            every_secs: 60.0,
            run: || {
                let _ = std::hint::black_box(media::now_playing(true));
            },
        },
        Poller {
            name: "screentime.foreground_app",
            every_secs: 5.0,
            run: || {
                let _ = std::hint::black_box(screentime::foreground_app());
            },
        },
        Poller {
            name: "screentime.idle_secs",
            every_secs: 5.0,
            run: || {
                let _ = std::hint::black_box(screentime::idle_secs());
            },
        },
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        Poller {
            name: "clipboard.sequence",
            every_secs: 0.6,
            run: || {
                let _ = std::hint::black_box(clipboard::native::sequence());
            },
        },
        Poller {
            name: "stats.read",
            every_secs: 2.0,
            run: || {
                let _ = std::hint::black_box(stats::read());
            },
        },
        Poller {
            name: "audio.mixer",
            every_secs: 4.0,
            run: || {
                let _ = std::hint::black_box(audio::mixer());
            },
        },
        Poller {
            name: "usage.codex",
            every_secs: 3.0,
            run: || {
                let now = chrono::Utc::now().timestamp();
                let _ = std::hint::black_box(crate::usage::codex_completions_since(now - 60, now));
                let _ = std::hint::black_box(crate::usage::codex_live(now));
            },
        },
        Poller {
            name: "agents.apps",
            every_secs: 4.0,
            run: || {
                let now = chrono::Utc::now().timestamp();
                let _ = std::hint::black_box(crate::agent_apps::live(now, |_| true));
            },
        },
    ]
}

fn delta(a: Usage, b: Usage) -> (i64, i64, i64, i64) {
    (
        b.private_bytes as i64 - a.private_bytes as i64,
        b.handles as i64 - a.handles as i64,
        b.gdi as i64 - a.gdi as i64,
        b.user as i64 - a.user as i64,
    )
}

pub fn measure(rounds: u32, only: Option<&str>) -> Vec<Step> {
    let mut out = vec![];
    for p in pollers() {
        if only.is_some_and(|o| !p.name.contains(o)) {
            continue;
        }
        // Warm-up half: first calls load DLLs, start COM, fill caches.
        let half = (rounds / 2).max(1);
        for _ in 0..half {
            (p.run)();
        }
        let before = usage();
        for _ in 0..half {
            (p.run)();
        }
        let after = usage();
        let (bytes, handles, gdi, user) = delta(before, after);
        let per_day_calls = 86_400.0 / p.every_secs;
        out.push(Step {
            name: p.name,
            rounds: half * 2,
            grew_bytes: bytes,
            grew_handles: handles,
            grew_gdi: gdi,
            grew_user: user,
            per_day_bytes: (bytes as f64 / half as f64 * per_day_calls) as i64,
            handles_per_day: (handles as f64 / half as f64 * per_day_calls) as i64,
        });
    }
    out
}

/// `aru --soak [rounds] [name]`.
pub fn run(rounds: Option<u32>, only: Option<&str>) {
    let start = usage();
    let steps = measure(rounds.unwrap_or(4000), only);
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "start": start,
            "end": usage(),
            "steps": steps,
        }))
        .unwrap_or_default()
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn usage_reads_something_on_this_os() {
        let u = super::usage();
        if cfg!(any(windows, target_os = "linux")) {
            assert!(u.private_bytes > 0);
            assert!(u.handles > 0);
        }
    }
}
