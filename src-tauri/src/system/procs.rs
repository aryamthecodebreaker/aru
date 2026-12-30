//! Task manager: running programs grouped the way Task Manager and Activity
//! Monitor show them, with CPU, memory and disk per program, End task, and a
//! per-core CPU view. One `sysinfo` refresh per call; nothing runs while the
//! panel is closed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// Stable key: the app bundle or executable path, else the process name.
    pub key: String,
    pub name: String,
    pub exe: Option<String>,
    pub pids: Vec<u32>,
    /// Share of the whole machine, 0..=100, like Task Manager.
    pub cpu: f64,
    pub mem: u64,
    /// Disk read + write, bytes per second.
    pub disk: f64,
    /// Has a window you can switch to (Task Manager's "Apps").
    pub app: bool,
    /// Windows and macOS need it; Aru won't end it.
    pub critical: bool,
    /// Can be closed and started again (restart.rs).
    pub restart: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Core {
    pub usage: f64,
    pub mhz: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Snapshot {
    pub groups: Vec<Group>,
    pub processes: usize,
    pub cpu_name: String,
    pub cores: Vec<Core>,
    pub physical_cores: usize,
}

struct State {
    sys: System,
    at: Instant,
    names: HashMap<String, String>,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .with_cpu()
        .with_memory()
        .with_disk_usage()
        .with_exe(UpdateKind::OnlyIfNotSet)
}

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        let mut sys = System::new_with_specifics(RefreshKind::nothing());
        sys.refresh_cpu_all();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
        // CPU shares need two samples; give the first one a baseline.
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        Mutex::new(State {
            sys,
            at: Instant::now(),
            names: HashMap::new(),
        })
    })
}

/// Names that are part of the operating system: ending them logs you out,
/// crashes the machine, or simply fails.
pub fn is_critical(name: &str) -> bool {
    const SYSTEM: &[&str] = &[
        "system",
        "system idle process",
        "idle",
        "registry",
        "secure system",
        "memory compression",
        "smss.exe",
        "csrss.exe",
        "wininit.exe",
        "winlogon.exe",
        "services.exe",
        "lsass.exe",
        "lsaiso.exe",
        "fontdrvhost.exe",
        "dwm.exe",
        "kernel_task",
        "launchd",
        "windowserver",
        "loginwindow",
        // Linux: init, the display server and the desktop shell.
        "systemd",
        "init",
        "xorg",
        "xwayland",
        "gnome-shell",
        "plasmashell",
        "kwin_wayland",
        "kwin_x11",
        "gdm",
        "gdm-x-session",
        "gdm-wayland-session",
        "sddm",
        "lightdm",
        "dbus-daemon",
        "dbus-broker",
        "pipewire",
        "wireplumber",
        "pulseaudio",
        "logd",
        "svchost.exe",
        "sihost.exe",
        "taskhostw.exe",
        "spoolsv.exe",
        "audiodg.exe",
        "kextd",
        "opendirectoryd",
        "securityd",
        "configd",
        "notifyd",
        "mds",
        "fseventsd",
        "userEventAgent",
    ];
    let n = name.to_ascii_lowercase();
    SYSTEM.iter().any(|s| s.eq_ignore_ascii_case(&n))
}

/// Whether ending it would hurt the system. A program that only borrows a
/// Windows name, from a folder that isn't Windows' own, can be ended.
pub(super) fn protected(name: &str, exe: Option<&str>) -> bool {
    is_critical(name) && !exe.is_some_and(super::running::borrows_name)
}

/// Processes that work for another program rather than being one.
pub fn is_helper(name: &str) -> bool {
    const HELPERS: &[&str] = &[
        "msedgewebview2.exe",
        "conhost.exe",
        "openconsole.exe",
        "werfault.exe",
        // Linux web views, as cut by the kernel at 15 letters.
        "WebKitWebProces",
        "WebKitNetworkPr",
    ];
    HELPERS.iter().any(|h| h.eq_ignore_ascii_case(name))
}

/// Where processes of one program meet: a Mac app bundle (so "Google Chrome
/// Helper (Renderer)" counts as Chrome), the executable path, or the name.
pub fn group_key(name: &str, exe: Option<&str>) -> String {
    key_on(name, exe, cfg!(target_os = "linux"))
}

/// On Linux a folder may end in ".app" without being one, and capitals make
/// another file.
fn key_on(name: &str, exe: Option<&str>, linux: bool) -> String {
    match exe.filter(|e| !e.is_empty()) {
        Some(e) if linux => e.to_string(),
        Some(e) => match e.find(".app/") {
            Some(i) => e[..i + 4].to_string(),
            None => e.to_ascii_lowercase(),
        },
        None => name.to_ascii_lowercase(),
    }
}

/// A Mac app's folder.
fn is_bundle(key: &str) -> bool {
    !cfg!(target_os = "linux") && key.ends_with(".app")
}

/// Linux cuts process names at 15 letters ("xdg-desktop-por"); the program's
/// file has the whole one.
fn full_name<'a>(name: &'a str, exe: Option<&'a str>) -> &'a str {
    let file = exe.and_then(|e| e.rsplit('/').next()).unwrap_or("");
    if name.len() == 15 && file.starts_with(name) { file } else { name }
}

/// "Google Chrome.app" -> "Google Chrome", "chrome.exe" -> "chrome".
pub fn plain_name(key: &str, name: &str) -> String {
    if is_bundle(key) {
        return bundle_name(key).to_string();
    }
    let n = name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name);
    n.to_string()
}

/// Only the last ".app" is the bundle's: "Test.app.app" is "Test.app".
fn bundle_name(key: &str) -> &str {
    let base = key.rsplit('/').next().unwrap_or(key);
    base.strip_suffix(".app").unwrap_or(base)
}

/// Every process: its name, its program's file and who started it.
pub(super) type Info = HashMap<u32, (String, Option<String>, Option<u32>)>;

pub(super) fn info(sys: &System) -> Info {
    sys.processes()
        .iter()
        // Linux threads show up as processes; nothing else does.
        .filter(|(_, p)| p.thread_kind() != Some(sysinfo::ThreadKind::Userland))
        .map(|(pid, p)| {
            let exe = p
                .exe()
                .map(|e| e.to_string_lossy().to_string())
                .filter(|e| !e.is_empty());
            #[cfg(target_os = "linux")]
            let exe = exe.map(|e| super::linux::not_deleted(&e).to_string());
            (
                pid.as_u32(),
                (
                    p.name().to_string_lossy().to_string(),
                    exe,
                    p.parent().map(|x| x.as_u32()),
                ),
            )
        })
        .collect()
}

/// Shared helpers (WebView2, consoles) belong to whoever started them, so
/// ending "WebView2" can't take down every app that embeds it.
fn owner(info: &Info, mut pid: u32) -> u32 {
    for _ in 0..8 {
        let Some((name, _, parent)) = info.get(&pid) else {
            break;
        };
        if !is_helper(name) {
            break;
        }
        match parent {
            Some(pp) if *pp != pid && info.contains_key(pp) => pid = *pp,
            _ => break,
        }
    }
    pid
}

/// The key of the group a process is listed in.
pub(super) fn key_in(info: &Info, pid: u32) -> String {
    let (name, exe, _) = &info[&owner(info, pid)];
    group_key(name, exe.as_deref())
}

/// The name a group is listed under.
pub(super) fn shown_name(key: &str, name: &str, exe: Option<&str>) -> String {
    exe.filter(|_| !is_bundle(key)).and_then(imp::display_name).unwrap_or_else(|| plain_name(key, full_name(name, exe)))
}

pub(super) fn windowed() -> HashSet<u32> {
    imp::windowed_pids()
}

pub fn snapshot() -> Snapshot {
    let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
    let st = &mut *st;
    st.sys.refresh_cpu_usage();
    st.sys
        .refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
    let now = Instant::now();
    let secs = now.duration_since(st.at).as_secs_f64().max(0.05);
    st.at = now;
    let ncpu = st.sys.cpus().len().max(1) as f64;
    let me = std::process::id();
    let windowed = imp::windowed_pids();

    let info = info(&st.sys);

    let mut groups: HashMap<String, Group> = HashMap::new();
    for (pid, p) in st.sys.processes() {
        // Linux threads show up as processes; nothing else does.
        if p.thread_kind()
            .is_some_and(|k| k == sysinfo::ThreadKind::Userland)
        {
            continue;
        }
        let pid = pid.as_u32();
        let name = p.name().to_string_lossy().to_string();
        if pid == 0 && name.is_empty() {
            continue;
        }
        let (oname, oexe, _) = &info[&owner(&info, pid)];
        // Linux lists its kernel's workers one by one (dozens of "kworker/…").
        let kernel = p.thread_kind().is_some();
        let key = if kernel { "linux kernel".to_string() } else { group_key(oname, oexe.as_deref()) };
        let g = groups.entry(key.clone()).or_insert_with(|| Group {
            name: if kernel { "Linux kernel".into() } else { plain_name(&key, full_name(oname, oexe.as_deref())) },
            exe: oexe.clone().map(|e| {
                if is_bundle(&key) {
                    key.clone()
                } else {
                    e
                }
            }),
            key,
            ..Default::default()
        });
        let d = p.disk_usage();
        g.pids.push(pid);
        g.cpu += p.cpu_usage() as f64 / ncpu;
        g.mem += p.memory();
        g.disk += (d.read_bytes + d.written_bytes) as f64 / secs;
        g.app |= windowed.contains(&pid);
        g.critical |= kernel || protected(&name, info[&pid].1.as_deref()) || pid <= 4 || pid == me;
    }

    let mut groups: Vec<Group> = groups.into_values().collect();
    for g in &mut groups {
        g.cpu = (g.cpu * 10.0).round() / 10.0;
        g.cpu = g.cpu.clamp(0.0, 100.0);
        g.pids.sort_unstable();
        g.restart = super::restart::offered(g);
        if let Some(exe) = &g.exe {
            if let Some(n) = st.names.get(exe) {
                g.name = n.clone();
            } else if let Some(n) = imp::display_name(exe) {
                st.names.insert(exe.clone(), n.clone());
                g.name = n;
            } else {
                st.names.insert(exe.clone(), g.name.clone());
            }
        }
    }
    groups.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem.cmp(&a.mem)));

    let cpus = st.sys.cpus();
    Snapshot {
        // Linux lists each thread too.
        processes: st.sys.processes().values().filter(|p| p.thread_kind().is_none()).count(),
        groups,
        cpu_name: cpus
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default(),
        cores: cpus
            .iter()
            .map(|c| Core {
                usage: c.cpu_usage() as f64,
                mhz: c.frequency(),
            })
            .collect(),
        physical_cores: System::physical_core_count().unwrap_or(0),
    }
}

/// Ends every process in `pids` (one program's group). Refuses system
/// processes and Aru itself. Returns how many ended.
/// With `file`, leaves alone any number that now belongs to another program.
pub fn end(pids: &[u32], file: Option<&str>) -> Result<usize, String> {
    let mut st = state().lock().unwrap_or_else(|e| e.into_inner());
    let mut list: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
    st.sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&list),
        true,
        ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
    );
    if let Some(file) = file {
        list.retain(|p| st.sys.process(*p).is_some_and(|p| p.name().to_string_lossy().eq_ignore_ascii_case(file)));
    }
    let me = std::process::id();
    let (mut ended, mut failed, mut explorer) = (0usize, 0usize, false);
    // Check them all first, so a refusal never comes after some have ended.
    for pid in &list {
        let Some(p) = st.sys.process(*pid) else {
            continue;
        };
        let name = p.name().to_string_lossy().to_string();
        if pid.as_u32() == me || pid.as_u32() <= 4 || protected(&name, p.exe().and_then(|e| e.to_str())) {
            return Err(format!(
                "{name} is part of the system, so Aru won't end it."
            ));
        }
        explorer |= name.eq_ignore_ascii_case("explorer.exe");
    }
    for pid in &list {
        let Some(p) = st.sys.process(*pid) else {
            continue;
        };
        // Ask nicely first where the platform has a way to.
        let ok = p.kill_with(sysinfo::Signal::Term).unwrap_or(false) || p.kill();
        if ok {
            ended += 1;
        } else {
            failed += 1;
        }
    }
    drop(st);
    if explorer {
        // The taskbar and desktop live in Explorer; bring them back, as Task
        // Manager's Restart does.
        std::thread::sleep(std::time::Duration::from_millis(800));
        imp::restart_explorer();
    }
    if ended == 0 && failed > 0 {
        return Err("Couldn't end it. It may be running as administrator.".into());
    }
    Ok(ended)
}

#[cfg(windows)]
pub(super) use imp::{version_text, windowed_pids};

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    };

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let set = &mut *(lp.0 as *mut HashSet<u32>);
        let visible = IsWindowVisible(hwnd).as_bool();
        let owned = GetWindow(hwnd, GW_OWNER)
            .map(|o| !o.is_invalid())
            .unwrap_or(false);
        let tool = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if visible && !owned && !tool && GetWindowTextLengthW(hwnd) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            set.insert(pid);
        }
        BOOL(1)
    }

    /// Processes that own a visible, titled top-level window: what Task
    /// Manager lists under "Apps".
    pub fn windowed_pids() -> HashSet<u32> {
        let mut set: HashSet<u32> = HashSet::new();
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut set as *mut _ as isize));
        }
        set
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The executable's "File description", e.g. "Google Chrome" for
    /// chrome.exe: the name Task Manager shows.
    pub fn display_name(exe: &str) -> Option<String> {
        version_text(exe, "FileDescription")
    }

    /// One line of what a program's file says about itself.
    pub fn version_text(exe: &str, field: &str) -> Option<String> {
        let path = wide(exe);
        unsafe {
            let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
            if size == 0 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            GetFileVersionInfoW(
                PCWSTR(path.as_ptr()),
                None,
                size,
                buf.as_mut_ptr() as *mut _,
            )
            .ok()?;
            // First language/code page in the translation table.
            let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut len = 0u32;
            let q = wide("\\VarFileInfo\\Translation");
            let lang = if VerQueryValueW(
                buf.as_ptr() as *const _,
                PCWSTR(q.as_ptr()),
                &mut ptr,
                &mut len,
            )
            .as_bool()
                && len >= 4
                && !ptr.is_null()
            {
                let t = std::slice::from_raw_parts(ptr as *const u16, 2);
                format!("{:04x}{:04x}", t[0], t[1])
            } else {
                "040904b0".to_string()
            };
            let q = wide(&format!("\\StringFileInfo\\{lang}\\{field}"));
            if !VerQueryValueW(
                buf.as_ptr() as *const _,
                PCWSTR(q.as_ptr()),
                &mut ptr,
                &mut len,
            )
            .as_bool()
                || len == 0
                || ptr.is_null()
            {
                return None;
            }
            let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
            let s = String::from_utf16_lossy(s)
                .trim_end_matches('\0')
                .trim()
                .to_string();
            (!s.is_empty() && s.len() <= 80).then_some(s)
        }
    }

    pub fn restart_explorer() {
        use std::os::windows::process::CommandExt;
        let running = {
            let s = System::new_with_specifics(
                RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
            );
            s.processes()
                .values()
                .any(|p| p.name().eq_ignore_ascii_case("explorer.exe"))
        };
        if !running {
            let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
            let _ = std::process::Command::new(Path::new(&dir).join("explorer.exe"))
                .creation_flags(0x0800_0000)
                .spawn();
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    pub fn windowed_pids() -> HashSet<u32> {
        crate::system::macos::regular_app_pids()
    }

    /// Mac groups are named after their bundle already.
    pub fn display_name(_exe: &str) -> Option<String> {
        None
    }

    /// Finder and the Dock relaunch themselves.
    pub fn restart_explorer() {
        let _ = Path::new("/");
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;

    pub fn windowed_pids() -> HashSet<u32> {
        crate::system::linux::windowed_pids()
    }
    pub fn display_name(_exe: &str) -> Option<String> {
        None
    }
    /// The desktop shell restarts itself (or can't be restarted from here).
    pub fn restart_explorer() {
        let _ = Path::new("/");
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use super::*;

    pub fn windowed_pids() -> HashSet<u32> {
        HashSet::new()
    }
    pub fn display_name(_exe: &str) -> Option<String> {
        None
    }
    pub fn restart_explorer() {
        let _ = Path::new("/");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_come_from_the_file() {
        assert_eq!(full_name("xdg-desktop-por", Some("/usr/libexec/xdg-desktop-portal")), "xdg-desktop-portal");
        assert_eq!(full_name("python3", Some("/usr/bin/python3.12")), "python3");
        assert_eq!(full_name("kworker/0:1-eve", None), "kworker/0:1-eve");
    }

    #[test]
    fn groups_by_bundle_or_exe() {
        let k = key_on("Google Chrome Helper (Renderer)", Some("/Applications/Google Chrome.app/Contents/Frameworks/x/Helpers/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)"), false);
        assert_eq!(k, "/Applications/Google Chrome.app");
        assert_eq!(bundle_name(&k), "Google Chrome");
        assert_eq!(bundle_name("/Applications/Test.app.app"), "Test.app");
        let k = key_on(
            "chrome.exe",
            Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            false,
        );
        assert_eq!(k, r"c:\program files\google\chrome\application\chrome.exe");
        assert_eq!(plain_name(&k, "chrome.exe"), "chrome");
        // Linux tells files apart by capitals, and a folder there can end in ".app".
        for path in ["/opt/Foo/bin/edit", "/srv/domain.app/browser"] {
            assert_eq!(key_on("edit", Some(path), true), path);
        }
        assert_eq!(group_key("System", None), "system");
    }

    #[test]
    fn system_processes_are_protected() {
        assert!(is_critical("csrss.exe"));
        assert!(is_critical("WindowServer"));
        assert!(is_critical("kernel_task"));
        assert!(!is_critical("chrome.exe"));
        assert!(!is_critical("explorer.exe"));
        assert!(is_helper("msedgewebview2.exe"));
        assert!(is_helper("WebKitWebProces"));
    }

    #[test]
    fn snapshot_lists_this_process() {
        let s = snapshot();
        assert!(s.processes > 0);
        assert!(!s.cores.is_empty());
        let me = std::process::id();
        let g = s
            .groups
            .iter()
            .find(|g| g.pids.contains(&me))
            .expect("own process listed");
        assert!(g.critical, "Aru must not offer to end itself");
        assert!(s.groups.iter().all(|g| (0.0..=100.0).contains(&g.cpu)));
    }

    /// Between the look and the click, a number can go to another program.
    #[cfg(unix)]
    #[test]
    fn ends_only_the_program_that_was_meant() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        // Until it runs, it still has this test's name.
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(end(&[child.id()], Some("other")), Ok(0));
        assert!(child.try_wait().unwrap().is_none());
        assert_eq!(end(&[child.id()], Some("sleep")), Ok(1));
        assert!(!child.wait().unwrap().success());
    }

    #[test]
    fn refuses_to_end_itself() {
        assert!(end(&[std::process::id()], None).is_err());
    }
}
