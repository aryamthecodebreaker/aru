//! Screen time: seconds per foreground app per day. Idle time (no input for
//! two minutes) is not counted.

use std::collections::BTreeMap;
use std::sync::Mutex;

use rusqlite::{params, Connection};
use serde::Serialize;

pub const TICK_SECS: i64 = 5;
/// The most a crash can lose.
const WRITE_SECS: i64 = 60;

pub fn add(conn: &Connection, day: &str, app: &str, secs: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO screentime(day, app, seconds) VALUES (?1, ?2, ?3)
         ON CONFLICT(day, app) DO UPDATE SET seconds = seconds + excluded.seconds",
        params![day, app, secs],
    )?;
    Ok(())
}

/// Ticks counted but not yet in the database. Every write is flushed to the
/// disk, so they go in about once a minute instead of one by one; whoever
/// reads the numbers writes these first, so nothing shown is ever behind.
#[derive(Default)]
pub struct Held {
    /// (day, app) -> seconds
    rows: BTreeMap<(String, String), i64>,
    secs: i64,
}

/// What the running Aru has counted since its last write.
pub static HELD: Mutex<Held> = Mutex::new(Held { rows: BTreeMap::new(), secs: 0 });

impl Held {
    /// Count one tick. True when it's time to `write`: a minute is waiting,
    /// or a new day has begun.
    pub fn count(&mut self, day: &str, app: &str, secs: i64) -> bool {
        let new_day = self.rows.keys().any(|(d, _)| d != day);
        *self.rows.entry((day.into(), app.into())).or_default() += secs;
        self.secs += secs;
        new_day || self.secs >= WRITE_SECS
    }

    /// Put them in the database, all or none; after an error they are still
    /// here for the next try.
    pub fn write(&mut self, conn: &Connection) -> rusqlite::Result<()> {
        if self.rows.is_empty() {
            return Ok(());
        }
        let tx = conn.unchecked_transaction()?;
        for ((day, app), secs) in &self.rows {
            add(&tx, day, app, *secs)?;
        }
        tx.commit()?;
        *self = Self::default();
        Ok(())
    }
}

/// Delete every screen-time record.
pub fn clear(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM screentime", [])?;
    Ok(())
}

#[derive(Serialize)]
pub struct AppTime {
    pub app: String,
    pub seconds: i64,
}

pub fn day(conn: &Connection, day: &str) -> rusqlite::Result<Vec<AppTime>> {
    let mut s = conn.prepare("SELECT app, seconds FROM screentime WHERE day = ?1 ORDER BY seconds DESC")?;
    let rows = s.query_map([day], |r| Ok(AppTime { app: r.get(0)?, seconds: r.get(1)? }))?;
    rows.collect()
}

#[derive(Serialize)]
pub struct DayTotal {
    pub day: String,
    pub seconds: i64,
}

/// Total seconds for each of the `n` days ending at `last_day` (YYYY-MM-DD),
/// oldest first, with zero for days that have no data.
pub fn days(conn: &Connection, last_day: &str, n: i64) -> rusqlite::Result<Vec<DayTotal>> {
    let end = chrono::NaiveDate::parse_from_str(last_day, "%Y-%m-%d").map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let mut s = conn.prepare("SELECT COALESCE(SUM(seconds), 0) FROM screentime WHERE day = ?1")?;
    (0..n)
        .rev()
        .map(|i| {
            let day = (end - chrono::Duration::days(i)).format("%Y-%m-%d").to_string();
            let seconds: i64 = s.query_row([&day], |r| r.get(0))?;
            Ok(DayTotal { day, seconds })
        })
        .collect()
}

/// "chrome.exe" -> "Chrome", "windowsterminal.exe" -> "Windows Terminal".
pub fn pretty(exe: &str) -> String {
    let base = exe.trim_end_matches(".exe").trim_end_matches(".EXE");
    match base.to_lowercase().as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "windowsterminal" => "Windows Terminal".into(),
        "explorer" => "File Explorer".into(),
        "code" => "VS Code".into(),
        "claude" => "Claude".into(),
        "chatgpt" => "ChatGPT".into(),
        "obsidian" => "Obsidian".into(),
        "spotify" => "Spotify".into(),
        _ => {
            let mut c = base.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => exe.to_string(),
            }
        }
    }
}

#[cfg(windows)]
pub fn foreground_app() -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        process_exe(pid)
    }
}

/// Lower-case exe file name of a running process, e.g. "spotify.exe".
#[cfg(windows)]
pub fn process_exe(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(|s| s.to_lowercase())
    }
}

#[cfg(windows)]
pub fn idle_secs() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    unsafe {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if !GetLastInputInfo(&mut info).as_bool() {
            return 0;
        }
        (GetTickCount().wrapping_sub(info.dwTime) / 1000) as u64
    }
}

#[cfg(target_os = "macos")]
pub fn foreground_app() -> Option<String> {
    crate::system::macos::frontmost()
}

#[cfg(target_os = "macos")]
pub fn idle_secs() -> u64 {
    crate::system::macos::idle_secs()
}

#[cfg(target_os = "linux")]
pub fn foreground_app() -> Option<String> {
    crate::system::linux::frontmost()
}

#[cfg(target_os = "linux")]
pub fn idle_secs() -> u64 {
    crate::system::linux::idle_secs()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn foreground_app() -> Option<String> {
    None
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn idle_secs() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_per_day() {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        add(&c, "2026-12-03", "chrome.exe", 5).unwrap();
        add(&c, "2026-12-03", "chrome.exe", 5).unwrap();
        add(&c, "2026-12-03", "code.exe", 5).unwrap();
        add(&c, "2026-12-04", "code.exe", 5).unwrap();
        let d = day(&c, "2026-12-03").unwrap();
        assert_eq!(d[0].app, "chrome.exe");
        assert_eq!(d[0].seconds, 10);
        assert_eq!(d.len(), 2);
        assert_eq!(pretty("windowsterminal.exe"), "Windows Terminal");
        assert_eq!(pretty("zcode.exe"), "Zcode");
        let week = days(&c, "2026-12-04", 3).unwrap();
        assert_eq!(week.iter().map(|d| d.seconds).collect::<Vec<_>>(), vec![0, 15, 5]);
        assert_eq!(week[0].day, "2026-12-02");
    }

    #[test]
    fn an_hour_is_sixty_writes_with_the_same_totals() {
        let open = || {
            let c = Connection::open_in_memory().unwrap();
            crate::db::migrate(&c).unwrap();
            c
        };
        let (each, minute) = (open(), open());
        let mut writes = 0;
        let mut held = Held::default();
        // An hour across midnight, hopping between three apps.
        for t in 0..720 {
            let (d, app) = (if t < 355 { "2026-12-03" } else { "2026-12-04" }, ["a.exe", "b.exe", "c.exe"][t % 7 % 3]);
            add(&each, d, app, TICK_SECS).unwrap();
            if held.count(d, app, TICK_SECS) {
                held.write(&minute).unwrap();
                writes += 1;
            }
        }
        assert!((60..=61).contains(&writes), "{writes} writes");
        // Someone looks, a few ticks after the last write.
        held.count("2026-12-04", "a.exe", TICK_SECS);
        add(&each, "2026-12-04", "a.exe", TICK_SECS).unwrap();
        held.write(&minute).unwrap();
        for d in ["2026-12-03", "2026-12-04"] {
            let all = |c| day(c, d).unwrap().into_iter().map(|a| (a.app, a.seconds)).collect::<BTreeMap<_, _>>();
            assert_eq!(all(&each), all(&minute));
        }
    }

    #[test]
    fn a_failed_write_loses_and_doubles_nothing() {
        let c = Connection::open_in_memory().unwrap();
        crate::db::migrate(&c).unwrap();
        let mut held = Held::default();
        held.count("2026-12-03", "a.exe", 5);
        held.count("2026-12-03", "b.exe", 5);
        c.execute_batch("CREATE TRIGGER full BEFORE INSERT ON screentime WHEN NEW.app = 'b.exe' BEGIN SELECT RAISE(ABORT, 'disk full'); END").unwrap();
        assert!(held.write(&c).is_err());
        assert!(day(&c, "2026-12-03").unwrap().is_empty());
        c.execute_batch("DROP TRIGGER full").unwrap();
        held.write(&c).unwrap();
        held.write(&c).unwrap();
        assert_eq!(day(&c, "2026-12-03").unwrap().iter().map(|a| a.seconds).collect::<Vec<_>>(), [5, 5]);
    }
}
