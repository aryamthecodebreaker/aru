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

/// Battery level and charging from `pmset -g batt`, e.g.
/// ` -InternalBattery-0 (id=1)<tab>83%; charging; 1:02 remaining`.
/// Desktops print no InternalBattery line.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_pmset(out: &str) -> (Option<u8>, bool) {
    let ac = out.contains("'AC Power'");
    let Some(line) = out.lines().find(|l| l.contains("InternalBattery")) else { return (None, ac) };
    let pct = line
        .split(|c: char| c.is_whitespace() || c == ';')
        .find_map(|w| w.strip_suffix('%').and_then(|n| n.parse::<u8>().ok()))
        .filter(|p| *p <= 100);
    let charging = line.contains("; charging") || line.contains("; charged") || (ac && !line.contains("discharging"));
    (pct, charging)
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

#[cfg(target_os = "macos")]
#[allow(deprecated)] // libc points at the mach2 crate for mach_host_self; same call.
mod imp {
    use std::ffi::CString;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    fn sysctl<T: Copy + Default>(name: &str) -> Option<T> {
        let name = CString::new(name).ok()?;
        let mut v = T::default();
        let mut len = std::mem::size_of::<T>();
        let r = unsafe { libc::sysctlbyname(name.as_ptr(), &mut v as *mut T as *mut _, &mut len, std::ptr::null_mut(), 0) };
        (r == 0 && len == std::mem::size_of::<T>()).then_some(v)
    }

    /// (idle, total) ticks summed over all cores.
    pub fn cpu_times() -> (u64, u64) {
        let mut info = libc::host_cpu_load_info { cpu_ticks: [0; 4] };
        let mut count = (std::mem::size_of::<libc::host_cpu_load_info>() / std::mem::size_of::<libc::integer_t>()) as libc::mach_msg_type_number_t;
        let r = unsafe {
            libc::host_statistics(
                libc::mach_host_self(),
                libc::HOST_CPU_LOAD_INFO,
                &mut info as *mut _ as libc::host_info_t,
                &mut count,
            )
        };
        if r != 0 {
            return (0, 0);
        }
        let t = info.cpu_ticks.map(|v| v as u64);
        (t[libc::CPU_STATE_IDLE as usize], t.iter().sum())
    }

    /// Used = what Activity Monitor calls "memory used": app (active +
    /// wired) plus compressed.
    pub fn memory() -> (u64, u64) {
        let total: u64 = sysctl("hw.memsize").unwrap_or(0);
        let mut vm: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut count = (std::mem::size_of::<libc::vm_statistics64>() / std::mem::size_of::<libc::integer_t>()) as libc::mach_msg_type_number_t;
        let r = unsafe {
            libc::host_statistics64(libc::mach_host_self(), libc::HOST_VM_INFO64, &mut vm as *mut _ as libc::host_info64_t, &mut count)
        };
        if r != 0 || total == 0 {
            return (0, total);
        }
        let page: u64 = sysctl::<u64>("hw.pagesize").or_else(|| sysctl::<u32>("hw.pagesize").map(u64::from)).unwrap_or(4096);
        let used = (vm.active_count as u64 + vm.wire_count as u64 + vm.compressor_page_count as u64) * page;
        (used.min(total), total)
    }

    /// The Data volume holds everything the user stores (APFS shares free
    /// space between volumes, so used = total - available).
    pub fn disk() -> (u64, u64) {
        for path in ["/System/Volumes/Data", "/"] {
            let Ok(c) = CString::new(path) else { continue };
            let mut st: libc::statfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statfs(c.as_ptr(), &mut st) } == 0 {
                let bs = st.f_bsize as u64;
                let total = st.f_blocks * bs;
                let avail = st.f_bavail * bs;
                return (total.saturating_sub(avail), total);
            }
        }
        (0, 0)
    }

    type Battery = (Option<u8>, bool);
    static BATTERY: Mutex<Option<(Instant, Battery)>> = Mutex::new(None);

    /// From `pmset -g batt`, cached for 30 s.
    pub fn battery() -> (Option<u8>, bool) {
        let mut cache = BATTERY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = *cache {
            if at.elapsed() < Duration::from_secs(30) {
                return v;
            }
        }
        let v = std::process::Command::new("/usr/bin/pmset")
            .args(["-g", "batt"])
            .output()
            .ok()
            .map(|o| super::parse_pmset(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or((None, false));
        *cache = Some((Instant::now(), v));
        v
    }

    pub fn uptime() -> u64 {
        let boot: libc::timeval = sysctl("kern.boottime").unwrap_or(libc::timeval { tv_sec: 0, tv_usec: 0 });
        if boot.tv_sec <= 0 {
            return 0;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        now.saturating_sub(boot.tv_sec as u64)
    }

    /// Bytes in and out on every interface but loopback. These counters are
    /// 32-bit and wrap; a wrapped reading shows as 0 for one tick.
    pub fn net_bytes() -> (u64, u64) {
        let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
        if unsafe { libc::getifaddrs(&mut head) } != 0 {
            return (0, 0);
        }
        let (mut rx, mut tx) = (0u64, 0u64);
        let mut p = head;
        while !p.is_null() {
            let a = unsafe { &*p };
            p = a.ifa_next;
            if a.ifa_addr.is_null() || a.ifa_data.is_null() || a.ifa_flags & libc::IFF_LOOPBACK as u32 != 0 {
                continue;
            }
            if unsafe { (*a.ifa_addr).sa_family } as i32 != libc::AF_LINK {
                continue;
            }
            let d = unsafe { &*(a.ifa_data as *const libc::if_data) };
            rx += d.ifi_ibytes as u64;
            tx += d.ifi_obytes as u64;
        }
        unsafe { libc::freeifaddrs(head) };
        (rx, tx)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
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
    fn battery_from_pmset() {
        let lap = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=4653155)\t83%; discharging; 4:12 remaining present: true\n";
        assert_eq!(parse_pmset(lap), (Some(83), false));
        let plugged = "Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t100%; charged; 0:00 remaining present: true\n";
        assert_eq!(parse_pmset(plugged), (Some(100), true));
        assert_eq!(parse_pmset("Now drawing from 'AC Power'\n"), (None, true));
    }

    #[test]
    fn readings_are_sane_on_this_machine() {
        let s = read();
        if cfg!(any(windows, target_os = "macos")) {
            assert!(s.mem_total > 0 && s.mem_used <= s.mem_total);
            assert!(s.disk_total > 0);
        }
        assert!((0.0..=100.0).contains(&s.cpu));
    }
}
