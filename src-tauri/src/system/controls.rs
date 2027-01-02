//! Quick controls (keep awake, dark mode, lock) and the Downloads list.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

// ------------------------------------------------------------- keep awake

/// Unix seconds until which the PC stays awake. 0 = off, -1 = until turned off.
static AWAKE_UNTIL: AtomicI64 = AtomicI64::new(0);

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `minutes`: 0 turns it off, negative means until turned off.
pub fn keep_awake(minutes: i64) {
    let v = match minutes {
        0 => 0,
        m if m < 0 => -1,
        m => now().saturating_add(m.saturating_mul(60)),
    };
    AWAKE_UNTIL.store(v, Ordering::SeqCst);
}

/// 0 = off, -1 = indefinitely, else unix seconds when it ends.
pub fn awake_state() -> i64 {
    loop {
        let v = AWAKE_UNTIL.load(Ordering::SeqCst);
        if v <= 0 || v > now() {
            return v;
        }
        // Over. Unless somebody just asked for a new one.
        if AWAKE_UNTIL.compare_exchange(v, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            return 0;
        }
    }
}

/// When to ask again for something that stopped holding: soon, then less and
/// less often.
#[derive(Default)]
struct Again {
    tries: u32,
    at: Option<std::time::Instant>,
}

impl Again {
    fn due(&mut self, holds: bool, now: std::time::Instant) -> bool {
        if holds {
            // It has to last a while before it counts as well again.
            if self.at.is_some_and(|t| now > t + Duration::from_secs(60)) {
                *self = Again::default();
            }
            return false;
        }
        if self.at.is_some_and(|t| now < t) {
            return false;
        }
        self.tries += 1;
        self.at = Some(now + Duration::from_secs(5) * 2u32.pow(self.tries.min(7)));
        true
    }
}

/// One thread owns the execution state; Windows ties it to the calling thread.
pub fn start_awake_thread() {
    std::thread::Builder::new()
        .name("aru-awake".into())
        .spawn(|| {
            let (mut on, mut again) = (false, Again::default());
            loop {
                let want = awake_state() != 0;
                if want != on {
                    imp::set_awake(want);
                    (on, again) = (want, Again::default());
                } else if on && again.due(imp::awake_holds(), std::time::Instant::now()) {
                    // What kept it awake has ended (somebody stopped it).
                    crate::life::log("keep awake: it stopped holding; asking again");
                    imp::set_awake(true);
                }
                std::thread::sleep(Duration::from_secs(5));
            }
        })
        .expect("spawn awake thread");
}

// ------------------------------------------------------------- downloads

#[derive(Serialize, Debug)]
pub struct Download {
    pub name: String,
    pub path: String,
    pub size: u64,
    /// Unix ms.
    pub modified: i64,
    pub is_dir: bool,
}

/// One of the user's own folders, where they really keep it: OneDrive or
/// another drive on Windows, a name in their language on Linux.
pub fn user_folder(name: &str) -> Option<PathBuf> {
    let known = match name {
        "Desktop" => dirs::desktop_dir(),
        "Documents" => dirs::document_dir(),
        "Downloads" => dirs::download_dir(),
        "Pictures" => dirs::picture_dir(),
        _ => None,
    };
    known.filter(|d| d.is_dir()).or_else(|| dirs::home_dir().map(|h| h.join(name)))
}

pub fn downloads_dir() -> Option<PathBuf> {
    user_folder("Downloads")
}

/// 1 day is today, from local midnight; more count back from now.
fn downloads_since(now: chrono::DateTime<chrono::Local>, days: u64) -> SystemTime {
    if days == 1 {
        let midnight = now.date_naive().and_time(chrono::NaiveTime::MIN);
        let start = (0..=3).find_map(|h| (midnight + chrono::Duration::hours(h)).and_local_timezone(chrono::Local).earliest());
        if let Some(start) = start {
            return start.into();
        }
    }
    SystemTime::from(now).checked_sub(Duration::from_secs(days.saturating_mul(86_400))).unwrap_or(UNIX_EPOCH)
}

/// Files in `dir` changed in the last `days`, newest first. Partial browser
/// downloads are skipped.
pub fn recent_files(dir: &Path, days: u64) -> Vec<Download> {
    files_since(dir, downloads_since(chrono::Local::now(), days))
}

fn files_since(dir: &Path, cutoff: SystemTime) -> Vec<Download> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<Download> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if name.starts_with('.') || lower.ends_with(".crdownload") || lower.ends_with(".part") || lower.ends_with(".tmp") || lower == "desktop.ini" {
                return None;
            }
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?;
            if modified < cutoff {
                return None;
            }
            Some(Download {
                name,
                path: e.path().to_string_lossy().to_string(),
                size: if meta.is_dir() { 0 } else { meta.len() },
                modified: modified.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0),
                is_dir: meta.is_dir(),
            })
        })
        .collect();
    out.sort_by_key(|d| std::cmp::Reverse(d.modified));
    out.truncate(200);
    out
}

/// Writes a day ticket to `dir`, beside any saved before: it never replaces a file.
pub fn save_ticket(dir: &Path, png: &str, day: &str) -> Result<String, String> {
    use base64::Engine;
    if day.len() != 10 || !day.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return Err("That isn't a day.".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(png).map_err(|_| "The picture didn't come through.")?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("The picture didn't come through.".into());
    }
    save_new(dir, &format!("Aru day ticket {day}"), "png", &bytes)
}

/// Writes a new file to `dir`, with a number in its name when there is one already; returns where.
pub fn save_new(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<String, String> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for n in 1..1000 {
        let name = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes) {
                    let _ = std::fs::remove_file(&path);
                    return Err(e.to_string());
                }
                return Ok(path.to_string_lossy().into_owned());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("There are too many files with that name already.".into())
}

/// Open Explorer (or Finder) with the file selected.
pub fn show_in_folder(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err("That file is no longer there.".into());
    }
    #[cfg(target_os = "linux")]
    return imp::show_in_folder(path);
    #[cfg(not(target_os = "linux"))]
    {
        #[cfg(target_os = "macos")]
        {
            // It ends as soon as Finder has the file.
            let out = std::process::Command::new("/usr/bin/open").arg("-R").arg(path).output().map_err(|e| e.to_string())?;
            if out.status.success() {
                return Ok(());
            }
            let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if why.is_empty() { "Finder couldn't show that file.".into() } else { why })
        }
        // (Explorer's own answer says nothing: it is 1 when all went well.)
        #[cfg(not(target_os = "macos"))]
        std::process::Command::new("explorer.exe").arg(format!("/select,{path}")).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

pub use imp::{dark_mode, lock_pc, set_dark_mode};

#[cfg(windows)]
mod imp {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    use windows::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD};
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

    const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

    pub fn set_awake(on: bool) {
        unsafe {
            if on {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            } else {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }

    /// Windows holds on to it by itself.
    pub fn awake_holds() -> bool {
        true
    }

    fn read_dword(name: PCWSTR) -> Option<u32> {
        let mut v: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, KEY, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut len))
        };
        r.is_ok().then_some(v)
    }

    pub fn dark_mode() -> bool {
        read_dword(w!("AppsUseLightTheme")) == Some(0)
    }

    pub fn set_dark_mode(dark: bool) -> Result<(), String> {
        let v: u32 = if dark { 0 } else { 1 };
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let r = unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, KEY, name, REG_DWORD.0, Some(&v as *const u32 as *const _), 4)
            };
            if r.is_err() {
                return Err(format!("Windows refused the theme change ({})", r.0));
            }
        }
        // Tell open apps (and the taskbar) to re-read the theme.
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                200,
                None,
            );
        }
        Ok(())
    }

    pub fn lock_pc() -> Result<(), String> {
        unsafe { LockWorkStation().map_err(|e| e.to_string()) }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::process::{Child, Command};
    use std::sync::Mutex;

    use crate::system::macos::osascript;

    /// `caffeinate` keeps the Mac and display awake while it runs; `-w`
    /// ends it with Aru, so a crash can't leave the Mac awake forever.
    static CAFFEINATE: Mutex<Option<Child>> = Mutex::new(None);

    pub fn set_awake(on: bool) {
        let mut c = CAFFEINATE.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            let running = c.as_mut().is_some_and(|ch| matches!(ch.try_wait(), Ok(None)));
            if !running {
                *c = Command::new("/usr/bin/caffeinate").args(["-di", "-w", &std::process::id().to_string()]).spawn().ok();
            }
        } else if let Some(mut ch) = c.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }

    pub fn awake_holds() -> bool {
        CAFFEINATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().is_some_and(|ch| matches!(ch.try_wait(), Ok(None)))
    }

    pub fn dark_mode() -> bool {
        Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark"))
            .unwrap_or(false)
    }

    /// macOS asks once whether Aru may control System Events.
    pub fn set_dark_mode(dark: bool) -> Result<(), String> {
        osascript(&format!("tell application \"System Events\" to tell appearance preferences to set dark mode to {dark}"))
            .map(|_| ())
            .map_err(|_| "macOS didn't allow the change. Allow Aru under System Settings > Privacy & Security > Automation.".to_string())
    }

    /// Locks at once, like Control-Command-Q. The call has no public name;
    /// should a macOS drop it, sleeping the display still locks a Mac that is
    /// set to ask for the password right away.
    pub fn lock_pc() -> Result<(), String> {
        const LOGIN: &std::ffi::CStr = c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login";
        // SAFETY: the function takes nothing and answers 0 when it locked.
        let locked = unsafe {
            let lib = libc::dlopen(LOGIN.as_ptr(), libc::RTLD_LAZY);
            let lock = if lib.is_null() { lib } else { libc::dlsym(lib, c"SACLockScreenImmediate".as_ptr()) };
            !lock.is_null() && std::mem::transmute::<*mut libc::c_void, extern "C" fn() -> i32>(lock)() == 0
        };
        if locked {
            return Ok(());
        }
        crate::life::log("lock: macOS didn't take the direct way; sleeping the display");
        let status = Command::new("/usr/bin/pmset")
            .arg("displaysleepnow")
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Couldn't lock the screen (pmset: {status})."))
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use crate::system::linux::{self, desktop, has, run, run_in_english};
    use std::path::Path;
    use std::process::Child;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use zbus::blocking::{connection::Builder, Connection};

    /// What keeps the computer awake while it's on. All of it ends with Aru,
    /// so a crash can't leave the computer awake forever.
    #[derive(Default)]
    struct Awake {
        /// `systemd-inhibit` (`elogind-inhibit` without systemd) holds off sleep.
        sleep: Option<Child>,
        /// Desktops dim and lock the screen by themselves and have to be asked
        /// too. They forget the wish when the connection it came over closes.
        screen: Option<Connection>,
    }

    static AWAKE: Mutex<Awake> = Mutex::new(Awake { sleep: None, screen: None });

    pub fn set_awake(on: bool) {
        let mut a = AWAKE.lock().unwrap_or_else(|e| e.into_inner());
        // Whatever the desktop, X11 has a screen saver of its own.
        let x11 = !linux::wayland_session() && linux::hold_screen_saver(on);
        if on {
            let running = a.sleep.as_mut().is_some_and(|ch| matches!(ch.try_wait(), Ok(None)));
            if !running {
                a.sleep = INHIBITORS.into_iter().filter(|c| has(c)).find_map(hold_sleep);
            }
            // (Asking on a new connection before the old one closes leaves no gap.)
            a.screen = ask_desktop().inspect_err(|e| crate::life::log(&format!("keep awake: the desktop has no switch for it ({e})"))).ok();
            let (sleep, screen) = (a.sleep.is_some(), a.screen.is_some() || x11);
            crate::life::log(&format!("keep awake on: sleep {}, screen {}", if sleep { "held off" } else { "can't be" }, if screen { "stays on" } else { "can't be" }));
        } else {
            if let Some(mut ch) = a.sleep.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            a.screen = None;
        }
    }

    const INHIBITORS: [&str; 2] = ["systemd-inhibit", "elogind-inhibit"];

    /// Is sleep still held off, where it can be?
    pub fn awake_holds() -> bool {
        let mut a = AWAKE.lock().unwrap_or_else(|e| e.into_inner());
        a.sleep.as_mut().map_or_else(|| !INHIBITORS.into_iter().any(has), |ch| matches!(ch.try_wait(), Ok(None)))
    }

    fn hold_sleep(program: &str) -> Option<Child> {
        use std::os::unix::process::CommandExt;
        let mut cmd = linux::command(program);
        cmd.args(["--what=idle:sleep", "--who=Aru", "--why=Keep awake is on", "--mode=block", "sleep", "infinity"]);
        // SAFETY: prctl only sets a flag on the child before exec.
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let mut child = cmd.spawn().ok()?;
        // Without its service it gives up at once.
        std::thread::sleep(Duration::from_millis(300));
        matches!(child.try_wait(), Ok(None)).then_some(child)
    }

    /// GNOME, KDE, Cinnamon and most others answer to the first name, and
    /// Xfce's power manager to the second.
    fn ask_desktop() -> zbus::Result<Connection> {
        let bus = Builder::session()?.method_timeout(Duration::from_secs(3)).build()?;
        let ask = |name: &str, path: &str| bus.call_method(Some(name), path, Some(name), "Inhibit", &("Aru", "Keep awake is on")).map(drop);
        ask("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver")
            .or_else(|e| ask("org.freedesktop.PowerManagement.Inhibit", "/org/freedesktop/PowerManagement/Inhibit").map_err(|_| e))?;
        Ok(bus)
    }

    fn kde() -> bool {
        desktop().contains("kde")
    }

    /// Where a desktop that has a setting of its own for the theme of its
    /// apps keeps it. The rest go by GNOME's.
    enum Themes {
        Settings(&'static str),
        Xfce,
        Gnome,
    }

    fn themes() -> Themes {
        let d = desktop();
        if d.contains("cinnamon") {
            Themes::Settings("org.cinnamon.desktop.interface")
        } else if d.contains("mate") {
            Themes::Settings("org.mate.interface")
        } else if d.contains("xfce") && has("xfconf-query") {
            Themes::Xfce
        } else {
            Themes::Gnome
        }
    }

    impl Themes {
        fn get(&self) -> Option<String> {
            let out = match self {
                Themes::Settings(schema) => run("gsettings", &["get", schema, "gtk-theme"]),
                Themes::Xfce => run("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName"]),
                Themes::Gnome => run("gsettings", &["get", "org.gnome.desktop.interface", "gtk-theme"]),
            };
            out.ok().map(|t| t.trim().trim_matches('\'').to_string()).filter(|t| !t.is_empty())
        }

        fn set(&self, name: &str) -> Result<String, String> {
            match self {
                Themes::Settings(schema) => run("gsettings", &["set", schema, "gtk-theme", name]),
                Themes::Xfce => run("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName", "-n", "-t", "string", "-s", name]),
                Themes::Gnome => run("gsettings", &["set", "org.gnome.desktop.interface", "gtk-theme", name]),
            }
        }
    }

    fn installed(theme: &str) -> bool {
        let home = linux::home().unwrap_or_default();
        // Adwaita is built into GTK.
        theme.trim_end_matches("-dark") == "Adwaita"
            || [home.join(".themes"), home.join(".local/share/themes"), "/usr/share/themes".into(), "/usr/local/share/themes".into()].iter().any(|d| d.join(theme).is_dir())
    }

    /// The dark (or light) theme that goes with `theme`: "Yaru-dark" for
    /// "Yaru", "Mint-Y-Dark-Aqua" for "Mint-Y-Aqua". None: there isn't one.
    pub(super) fn counterpart(theme: &str, dark: bool, installed: impl Fn(&str) -> bool) -> Option<String> {
        if theme.to_lowercase().contains("dark") == dark {
            return Some(theme.to_string());
        }
        // Written as "Dark", "dark" or "DARK".
        let swap = |from: &str, to: [&str; 3]| {
            let at = theme.to_lowercase().rfind(from).filter(|at| theme.is_char_boundary(*at) && theme.is_char_boundary(at + from.len()));
            at.map(|at| to.map(|t| format!("{}{t}{}", &theme[..at], &theme[at + from.len()..]))).into_iter().flatten()
        };
        let names: Vec<String> = if dark {
            let parts: Vec<&str> = theme.split('-').collect();
            // Right after the name, then further along.
            let inside = (1..=parts.len()).rev().map(|i| [&parts[..i], &["Dark"], &parts[i..]].concat().join("-"));
            let ends = [format!("{theme}-dark"), format!("{theme}-DARK"), format!("{theme}Dark")];
            swap("light", ["Dark", "dark", "DARK"]).chain(ends).chain(inside).collect()
        } else {
            swap("-dark", [""; 3]).chain(swap("dark", [""; 3])).chain(swap("dark", ["Light", "light", "LIGHT"])).collect()
        };
        names.into_iter().find(|n| n != theme && installed(n))
    }

    /// The colour schemes KDE has, and the one in use.
    pub(super) fn kde_schemes(listed: &str) -> (Vec<String>, Option<String>) {
        // " * BreezeDark (current color scheme)"
        let rows: Vec<&str> = listed.lines().filter_map(|l| l.trim().strip_prefix("* ")).collect();
        let name = |r: &str| r.split(" (").next().unwrap_or(r).trim().to_string();
        (rows.iter().map(|r| name(r)).collect(), rows.iter().find(|r| r.ends_with(')')).map(|r| name(r)))
    }

    /// The scheme to go to: back to the one Aru switched away from, else the
    /// one that goes with this one, else KDE's own.
    pub(super) fn scheme_for(now: Option<&str>, dark: bool, swapped: Option<&(String, String)>, have: &[String]) -> String {
        let is_dark = |s: &str| s.to_lowercase().contains("dark");
        let back = swapped.filter(|(from, to)| Some(to.as_str()) == now && is_dark(from) == dark && have.contains(from)).map(|(from, _)| from.clone());
        let pair = || counterpart(now?, dark, |n| have.iter().any(|h| h == n));
        back.or_else(pair).unwrap_or_else(|| if dark { "BreezeDark" } else { "BreezeLight" }.into())
    }

    fn set_kde_scheme(dark: bool) -> Result<(), String> {
        const TOOL: &str = "plasma-apply-colorscheme";
        /// The last switch Aru made: from, to.
        static SWAPPED: Mutex<Option<(String, String)>> = Mutex::new(None);
        let mut swapped = SWAPPED.lock().unwrap_or_else(|e| e.into_inner());
        let (have, now) = kde_schemes(&run_in_english(TOOL, &["--list-schemes"]).unwrap_or_default());
        let next = scheme_for(now.as_deref(), dark, swapped.as_ref(), &have);
        run(TOOL, &[&next])?;
        if let Some(now) = now.filter(|n| *n != next) {
            *swapped = Some((now, next));
        }
        Ok(())
    }

    pub fn dark_mode() -> bool {
        if kde() {
            let config = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(Into::into).or_else(|| Some(linux::home()?.join(".config")));
            if let Some(t) = config.and_then(|c: std::path::PathBuf| std::fs::read_to_string(c.join("kdeglobals")).ok()) {
                if let Some(l) = t.lines().find(|l| l.starts_with("ColorScheme=")) {
                    return l.to_lowercase().contains("dark");
                }
            }
        }
        let themes = themes();
        if matches!(themes, Themes::Gnome) && run("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"]).is_ok_and(|v| v.contains("prefer-dark")) {
            return true;
        }
        themes.get().is_some_and(|t| t.to_lowercase().contains("dark"))
    }

    pub fn set_dark_mode(dark: bool) -> Result<(), String> {
        if kde() && has("plasma-apply-colorscheme") {
            return set_kde_scheme(dark);
        }
        let themes = themes();
        // Newer apps go by a wish for dark, older ones by the theme.
        let wish = |schema: &str| run("gsettings", &["set", schema, "color-scheme", if dark { "prefer-dark" } else { "default" }]);
        let wished = wish("org.gnome.desktop.interface").is_ok();
        if matches!(themes, Themes::Settings("org.cinnamon.desktop.interface")) {
            let _ = wish("org.x.apps.portal");
        }
        let now = themes.get();
        let switched = match now.as_deref().and_then(|t| counterpart(t, dark, installed)) {
            Some(t) if Some(&t) != now.as_ref() => themes.set(&t).is_ok(),
            Some(_) => true,
            None => false,
        };
        if switched || (wished && matches!(themes, Themes::Gnome)) {
            return Ok(());
        }
        Err(match now {
            Some(t) if !matches!(themes, Themes::Gnome) => format!("Your theme, {t}, has no {} version. Pick another in your system settings.", if dark { "dark" } else { "light" }),
            _ => "This desktop doesn't let Aru switch dark mode. Change it in your system settings.".into(),
        })
    }

    /// Programs that cover the screen until the password is typed.
    const WAYLAND_LOCKERS: [(&str, &[&str]); 4] = [("hyprlock", &[]), ("swaylock", &["-f"]), ("gtklock", &["-d"]), ("waylock", &[])];
    const X11_LOCKERS: [(&str, &[&str]); 4] = [("i3lock", &[]), ("xsecurelock", &[]), ("slock", &[]), ("xtrlock", &[])];

    /// Has the screen been locked? The desktop tells the system so, and
    /// where there's only a locker, that is running.
    fn locked() -> bool {
        let session = std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "self".into());
        if run("loginctl", &["show-session", &session, "--property=LockedHint"]).is_ok_and(|v| v.trim().ends_with("=yes")) {
            return true;
        }
        let lockers: Vec<&str> = WAYLAND_LOCKERS.iter().chain(&X11_LOCKERS).map(|l| l.0).chain(["kscreenlocker_greet", "kscreenlocker_g"]).collect();
        let Ok(rd) = std::fs::read_dir("/proc") else { return false };
        rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(|c: char| c.is_ascii_digit())).any(|e| is_locker(&e.path(), &lockers))
    }

    fn is_locker(process: &Path, lockers: &[&str]) -> bool {
        std::fs::read_to_string(process.join("comm")).is_ok_and(|n| lockers.contains(&n.trim()))
    }

    fn locked_within(wait: Duration) -> bool {
        let start = Instant::now();
        loop {
            if locked() {
                return true;
            }
            if start.elapsed() > wait {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Asking the system to lock only passes the wish on. A bare window
    /// manager has nobody listening, and answers as if it had been done.
    pub fn lock_pc() -> Result<(), String> {
        if run("loginctl", &["lock-session"]).is_ok() && locked_within(Duration::from_millis(1500)) {
            return Ok(());
        }
        let d = desktop();
        if ["gnome", "unity", "kde", "cinnamon", "mate", "xfce", "lxqt", "budgie", "pantheon", "deepin"].iter().any(|k| d.contains(k)) && run("xdg-screensaver", &["lock"]).is_ok() {
            return Ok(());
        }
        let lockers = if linux::wayland_session() { &WAYLAND_LOCKERS } else { &X11_LOCKERS };
        if !linux::wayland_session() && has("xscreensaver-command") && run("xscreensaver-command", &["-lock"]).is_ok() {
            return Ok(());
        }
        for (name, args) in lockers.iter().filter(|l| has(l.0)) {
            if linux::start(linux::command(name).args(*args)).is_ok() && locked_within(Duration::from_secs(2)) {
                return Ok(());
            }
        }
        Err(format!("The screen didn't lock: no screen locker answered. Install one, such as {}.", if linux::wayland_session() { "swaylock" } else { "i3lock" }))
    }

    /// The file manager with the file selected (FileManager1, which Files,
    /// Dolphin, Nemo and Thunar answer), else its folder.
    pub fn show_in_folder(path: &str) -> Result<(), String> {
        let uri = url::Url::from_file_path(path).map(|u| u.to_string()).unwrap_or_default();
        let shown = run(
            "gdbus",
            &[
                "call", "--session", "--timeout", "3", "--dest", "org.freedesktop.FileManager1", "--object-path", "/org/freedesktop/FileManager1",
                "--method", "org.freedesktop.FileManager1.ShowItems", &format!("['{}']", uri.replace('\'', "%27")), "",
            ],
        );
        if shown.is_ok() {
            return Ok(());
        }
        let dir = std::path::Path::new(path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string());
        crate::system::linux::xdg_open(&dir)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    pub fn set_awake(_on: bool) {}
    pub fn awake_holds() -> bool {
        true
    }
    pub fn dark_mode() -> bool {
        false
    }
    pub fn set_dark_mode(_dark: bool) -> Result<(), String> {
        Err("Not on this system".into())
    }
    pub fn lock_pc() -> Result<(), String> {
        Err("Not on this system".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a computer where Downloads was moved to $ARU_MOVED (tools-smoke.yml).
    #[test]
    #[ignore]
    fn moved_downloads() {
        let moved = PathBuf::from(std::env::var_os("ARU_MOVED").expect("ARU_MOVED"));
        assert_eq!(downloads_dir(), Some(moved));
    }

    #[test]
    fn a_ticket_never_replaces_a_file() {
        use base64::Engine;
        let dir = std::env::temp_dir().join(format!("aru-ticket-{}", std::process::id()));
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nrest");
        let a = save_ticket(&dir, &png, "2026-12-28").unwrap();
        let b = save_ticket(&dir, &png, "2026-12-28").unwrap();
        assert!(a != b && Path::new(&a).exists() && Path::new(&b).exists());
        assert!(save_ticket(&dir, &png, "../../evil1").is_err());
        assert!(save_ticket(&dir, "bm90IGEgcGljdHVyZQ==", "2026-12-28").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keep_awake_states() {
        keep_awake(0);
        assert_eq!(awake_state(), 0);
        keep_awake(-1);
        assert_eq!(awake_state(), -1);
        keep_awake(15);
        assert!(awake_state() > now() + 14 * 60);
        keep_awake(0);
    }

    #[test]
    fn what_stopped_holding_is_asked_for_again() {
        let (mut a, t) = (Again::default(), std::time::Instant::now());
        let after = |s| t + Duration::from_secs(s);
        assert!(!a.due(true, t));
        assert!(a.due(false, t) && !a.due(false, after(5)) && a.due(false, after(11)));
        assert!(!a.due(false, after(20)) && a.due(false, after(32)), "less and less often");
        assert!(!a.due(true, after(200)) && a.due(false, after(201)), "well for a while: soon again");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn kde_goes_back_to_your_own_colours() {
        let (have, now) = imp::kde_schemes("You have the following color schemes on your system:\n * BreezeDark\n * Solar (current color scheme)\n * ExampleLight\n * ExampleDark\n");
        assert_eq!((have.len(), now.as_deref()), (4, Some("Solar")));
        let to = |now, dark, swapped: Option<(&str, &str)>| imp::scheme_for(Some(now), dark, swapped.map(|(a, b)| (a.into(), b.into())).as_ref(), &have);
        assert_eq!((to("ExampleLight", true, None), to("ExampleDark", false, None)), ("ExampleDark".into(), "ExampleLight".into()));
        assert_eq!(to("Solar", true, None), "BreezeDark");
        assert_eq!(to("BreezeDark", false, Some(("Solar", "BreezeDark"))), "Solar");
        assert_eq!(to("BreezeDark", false, Some(("Gone", "BreezeDark"))), "BreezeLight");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn dark_and_light_themes() {
        let have = |t: &str| ["Yaru", "Yaru-dark", "Mint-Y-Aqua", "Mint-Y-Dark-Aqua", "Arc", "Arc-Dark", "Plain"].contains(&t);
        let pair = |t: &str, dark| imp::counterpart(t, dark, have);
        for (light, dark) in [("Yaru", "Yaru-dark"), ("Mint-Y-Aqua", "Mint-Y-Dark-Aqua"), ("Arc", "Arc-Dark")] {
            assert_eq!(pair(light, true).as_deref(), Some(dark));
            assert_eq!(pair(dark, false).as_deref(), Some(light));
            assert_eq!(pair(dark, true).as_deref(), Some(dark));
        }
        assert_eq!(pair("Plain", true), None);
        let have = |t: &str| ["Example-Light", "Example-Dark", "Loud", "Loud-DARK"].contains(&t);
        let pair = |t: &str, dark| imp::counterpart(t, dark, have);
        for (light, dark) in [("Example-Light", "Example-Dark"), ("Loud", "Loud-DARK")] {
            assert_eq!(pair(light, true).as_deref(), Some(dark));
            assert_eq!(pair(dark, false).as_deref(), Some(light));
        }
    }

    #[test]
    fn recent_files_skips_partials_and_old() {
        let dir = std::env::temp_dir().join(format!("aru-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report.pdf"), b"x").unwrap();
        std::fs::write(dir.join("movie.mp4.crdownload"), b"x").unwrap();
        let got = recent_files(&dir, 3);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "report.pdf");
        assert_eq!(got[0].size, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn downloads_today_starts_at_midnight() {
        use chrono::TimeZone;
        let at = |d, h, m| chrono::Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap();
        let dir = std::env::temp_dir().join(format!("aru-dl-today-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, when) in [("today.pdf", at(10, 0, 1)), ("last-night.pdf", at(9, 23, 59)), ("old.pdf", at(7, 8, 59))] {
            std::fs::File::create(dir.join(name)).unwrap().set_modified(when.into()).unwrap();
        }
        let names = |days| files_since(&dir, downloads_since(at(10, 9, 0), days)).into_iter().map(|f| f.name).collect::<Vec<_>>();
        let (today, three) = (names(1), names(3));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(today, ["today.pdf"]);
        assert_eq!(three, ["today.pdf", "last-night.pdf"]);
    }
}
