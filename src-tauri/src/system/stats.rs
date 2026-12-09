//! Live machine readings for the Stats panel and the pill ticker: CPU load,
//! memory, system disk, battery and network throughput. CPU and network are
//! rates, so each reading is the change since the previous call.

use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Stats {
    /// 0..=100
    pub cpu: f64,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    /// None on desktops without a battery.
    pub battery: Option<u8>,
    pub charging: bool,
    /// Bytes per second since the previous reading.
    pub net_down: f64,
    pub net_up: f64,
    pub uptime_secs: u64,
}

struct Prev {
    idle: u64,
    total: u64,
    rx: u64,
    tx: u64,
    at: Instant,
}

static PREV: Mutex<Option<Prev>> = Mutex::new(None);

/// CPU busy share between two (idle, total) samples.
pub fn cpu_share(prev: (u64, u64), now: (u64, u64)) -> f64 {
    let total = now.1.saturating_sub(prev.1);
    let idle = now.0.saturating_sub(prev.0);
    if total == 0 {
        return 0.0;
    }
    ((total - idle.min(total)) as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
}

pub fn read() -> Stats {
    let mut s = Stats::default();
    let (idle, total) = imp::cpu_times();
    let (rx, tx) = imp::net_bytes();
    let now = Instant::now();
    {
        let mut prev = PREV.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = prev.as_ref() {
            s.cpu = cpu_share((p.idle, p.total), (idle, total));
            let secs = now.duration_since(p.at).as_secs_f64().max(0.001);
            s.net_down = rx.saturating_sub(p.rx) as f64 / secs;
            s.net_up = tx.saturating_sub(p.tx) as f64 / secs;
        }
        *prev = Some(Prev { idle, total, rx, tx, at: now });
    }
    (s.mem_used, s.mem_total) = imp::memory();
    (s.disk_used, s.disk_total) = imp::disk();
    (s.battery, s.charging) = imp::battery();
    s.uptime_secs = imp::uptime();
    s
}

#[cfg(windows)]
mod imp {
    use windows::core::w;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;

    fn ft(f: FILETIME) -> u64 {
        ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
    }

    /// (idle, kernel + user). Kernel time already includes idle time.
    pub fn cpu_times() -> (u64, u64) {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe {
            if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_err() {
                return (0, 0);
            }
        }
        (ft(idle), ft(kernel) + ft(user))
    }

    pub fn memory() -> (u64, u64) {
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            if GlobalMemoryStatusEx(&mut m).is_err() {
                return (0, 0);
            }
        }
        (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
    }

    pub fn disk() -> (u64, u64) {
        let (mut free, mut total) = (0u64, 0u64);
        unsafe {
            if GetDiskFreeSpaceExW(w!("C:\\"), None, Some(&mut total), Some(&mut free)).is_err() {
                return (0, 0);
            }
        }
        (total.saturating_sub(free), total)
    }

    pub fn battery() -> (Option<u8>, bool) {
        let mut p = SYSTEM_POWER_STATUS::default();
        unsafe {
            if GetSystemPowerStatus(&mut p).is_err() {
                return (None, false);
            }
        }
        // 128 = no system battery, 255 = unknown
        if p.BatteryFlag & 128 != 0 || p.BatteryLifePercent > 100 {
            return (None, p.ACLineStatus == 1);
        }
        (Some(p.BatteryLifePercent), p.ACLineStatus == 1)
    }

    pub fn uptime() -> u64 {
        unsafe { GetTickCount64() / 1000 }
    }

    /// Total bytes received and sent on interfaces that are up, excluding
    /// loopback (type 24).
    pub fn net_bytes() -> (u64, u64) {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        unsafe {
            if GetIfTable2(&mut table).is_err() || table.is_null() {
                return (0, 0);
            }
            let t = &*table;
            let rows = std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize);
            let (mut rx, mut tx) = (0u64, 0u64);
            for r in rows {
                // Only real hardware interfaces, so filter-driver duplicates
                // of the same adapter aren't counted twice.
                if r.Type == 24 || r.OperStatus != IfOperStatusUp || r.InterfaceAndOperStatusFlags._bitfield & 1 == 0 {
                    continue;
                }
                rx += r.InOctets;
                tx += r.OutOctets;
            }
            FreeMibTable(table as *const _);
            (rx, tx)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn cpu_times() -> (u64, u64) {
        (0, 0)
    }
    pub fn memory() -> (u64, u64) {
        (0, 0)
    }
    pub fn disk() -> (u64, u64) {
        (0, 0)
    }
    pub fn battery() -> (Option<u8>, bool) {
        (None, false)
    }
    pub fn uptime() -> u64 {
        0
    }
    pub fn net_bytes() -> (u64, u64) {
        (0, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_share_from_samples() {
        assert_eq!(cpu_share((0, 0), (0, 0)), 0.0);
        // 100 ticks passed, 75 idle -> 25% busy
        assert_eq!(cpu_share((1000, 4000), (1075, 4100)), 25.0);
        // counters never go backwards; if they do, report 0 rather than garbage
        assert_eq!(cpu_share((5000, 9000), (4000, 8000)), 0.0);
    }

    #[test]
    fn readings_are_sane_on_this_machine() {
        let s = read();
        if cfg!(windows) {
            assert!(s.mem_total > 0 && s.mem_used <= s.mem_total);
            assert!(s.disk_total > 0);
        }
        assert!((0.0..=100.0).contains(&s.cpu));
    }
}
