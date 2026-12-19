//! Quick controls (keep awake, dark mode, lock) and the Downloads list.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

// ------------------------------------------------------------- keep awake

/// Unix seconds until which the PC stays awake. 0 = off, -1 = until turned off.
static AWAKE_UNTIL: AtomicI64 = AtomicI64::new(0);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// `minutes`: 0 turns it off, negative means until turned off.
pub fn keep_awake(minutes: i64) {
    let v = match minutes {
        0 => 0,
        m if m < 0 => -1,
        m => now() + m * 60,
    };
    AWAKE_UNTIL.store(v, Ordering::SeqCst);
}

/// 0 = off, -1 = indefinitely, else unix seconds when it ends.
pub fn awake_state() -> i64 {
    let v = AWAKE_UNTIL.load(Ordering::SeqCst);
    if v > 0 && v <= now() {
        AWAKE_UNTIL.store(0, Ordering::SeqCst);
        return 0;
    }
    v
}

/// One thread owns the execution state; Windows ties it to the calling thread.
pub fn start_awake_thread() {
    std::thread::Builder::new()
        .name("aru-awake".into())
        .spawn(|| {
            let mut on = false;
            loop {
                let want = awake_state() != 0;
                if want != on {
                    imp::set_awake(want);
                    on = want;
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

pub fn downloads_dir() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    return crate::system::linux::downloads_dir();
    #[cfg(not(target_os = "linux"))]
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join("Downloads"))
}

/// Files in `dir` changed in the last `days`, newest first. Partial browser
/// downloads are skipped.
pub fn recent_files(dir: &Path, days: u64) -> Vec<Download> {
    let cutoff = SystemTime::now() - Duration::from_secs(days * 86_400);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out: Vec<Download> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if name.starts_with('.')
                || lower.ends_with(".crdownload")
                || lower.ends_with(".part")
                || lower.ends_with(".tmp")
                || lower == "desktop.ini"
            {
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
                modified: modified
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0),
                is_dir: meta.is_dir(),
            })
        })
        .collect();
    out.sort_by_key(|d| std::cmp::Reverse(d.modified));
    out.truncate(200);
    out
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
        let child = std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .spawn();
        #[cfg(not(target_os = "macos"))]
        let child = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{path}"))
            .spawn();
        child.map(|_| ()).map_err(|e| e.to_string())
    }
}

pub use imp::{dark_mode, lock_pc, set_dark_mode};

#[cfg(windows)]
mod imp {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };
    use windows::Win32::System::Registry::{
        RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD,
    };
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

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

    fn read_dword(name: PCWSTR) -> Option<u32> {
        let mut v: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                name,
                RRF_RT_REG_DWORD,
                None,
                Some(&mut v as *mut u32 as *mut _),
                Some(&mut len),
            )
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
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    KEY,
                    name,
                    REG_DWORD.0,
                    Some(&v as *const u32 as *const _),
                    4,
                )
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
            let running = c
                .as_mut()
                .is_some_and(|ch| matches!(ch.try_wait(), Ok(None)));
            if !running {
                *c = Command::new("/usr/bin/caffeinate")
                    .args(["-di", "-w", &std::process::id().to_string()])
                    .spawn()
                    .ok();
            }
        } else if let Some(mut ch) = c.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }

    pub fn dark_mode() -> bool {
        Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleInterfaceStyle"])
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .eq_ignore_ascii_case("dark")
            })
            .unwrap_or(false)
    }

    /// macOS asks once whether Aru may control System Events.
    pub fn set_dark_mode(dark: bool) -> Result<(), String> {
        osascript(&format!("tell application \"System Events\" to tell appearance preferences to set dark mode to {dark}"))
            .map(|_| ())
            .map_err(|_| "macOS didn't allow the change. Allow Aru under System Settings > Privacy & Security > Automation.".to_string())
    }

    /// Sleeps the display, which locks the Mac when "Require password
    /// after screen saver begins or display is turned off" is immediate
    /// (the default).
    pub fn lock_pc() -> Result<(), String> {
        Command::new("/usr/bin/pmset")
            .arg("displaysleepnow")
            .status()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use crate::system::linux::{desktop, has, run};
    use std::process::{Child, Command};
    use std::sync::Mutex;

    /// `systemd-inhibit` holds off idle blanking and suspend while it runs;
    /// it is told to die with Aru so a crash can't keep the PC awake.
    static INHIBIT: Mutex<Option<Child>> = Mutex::new(None);

    pub fn set_awake(on: bool) {
        let mut c = INHIBIT.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            let running = c
                .as_mut()
                .is_some_and(|ch| matches!(ch.try_wait(), Ok(None)));
            if !running {
                use std::os::unix::process::CommandExt;
                let mut cmd = Command::new("systemd-inhibit");
                cmd.args([
                    "--what=idle:sleep",
                    "--who=Aru",
                    "--why=Keep awake is on",
                    "--mode=block",
                    "sleep",
                    "infinity",
                ]);
                // SAFETY: prctl only sets a flag on the child before exec.
                unsafe {
                    cmd.pre_exec(|| {
                        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                        Ok(())
                    });
                }
                *c = cmd.spawn().ok();
            }
        } else if let Some(mut ch) = c.take() {
            let _ = ch.kill();
            let _ = ch.wait();
        }
    }

    fn kde() -> bool {
        desktop().contains("kde")
    }

    pub fn dark_mode() -> bool {
        if kde() {
            let home = std::env::var("HOME").unwrap_or_default();
            if let Ok(t) = std::fs::read_to_string(format!("{home}/.config/kdeglobals")) {
                if let Some(l) = t.lines().find(|l| l.starts_with("ColorScheme=")) {
                    return l.to_lowercase().contains("dark");
                }
            }
        }
        if let Ok(v) = run(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "color-scheme"],
        ) {
            if v.contains("prefer-dark") {
                return true;
            }
        }
        run(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "gtk-theme"],
        )
        .is_ok_and(|v| v.to_lowercase().contains("dark"))
    }

    pub fn set_dark_mode(dark: bool) -> Result<(), String> {
        if kde() && has("plasma-apply-colorscheme") {
            return run(
                "plasma-apply-colorscheme",
                &[if dark { "BreezeDark" } else { "BreezeLight" }],
            )
            .map(|_| ());
        }
        run(
            "gsettings",
            &[
                "set",
                "org.gnome.desktop.interface",
                "color-scheme",
                if dark { "prefer-dark" } else { "default" },
            ],
        )
        .map(|_| ())
        .map_err(|_| {
            "This desktop doesn't let Aru switch dark mode. Change it in your system settings."
                .to_string()
        })?;
        // Ubuntu's Yaru and plain Adwaita also have a -dark GTK theme for older apps.
        if let Ok(theme) = run(
            "gsettings",
            &["get", "org.gnome.desktop.interface", "gtk-theme"],
        ) {
            let t = theme.trim().trim_matches('\'').to_string();
            let base = t.trim_end_matches("-dark");
            if base.starts_with("Yaru") || base == "Adwaita" {
                let want = if dark {
                    format!("{base}-dark")
                } else {
                    base.to_string()
                };
                if want != t {
                    let _ = run(
                        "gsettings",
                        &["set", "org.gnome.desktop.interface", "gtk-theme", &want],
                    );
                }
            }
        }
        Ok(())
    }

    pub fn lock_pc() -> Result<(), String> {
        if run("loginctl", &["lock-session"]).is_ok() {
            return Ok(());
        }
        run("xdg-screensaver", &["lock"])
            .map(|_| ())
            .map_err(|_| "Couldn't lock the screen.".to_string())
    }

    /// The file manager with the file selected (FileManager1, which Files,
    /// Dolphin, Nemo and Thunar answer), else its folder.
    pub fn show_in_folder(path: &str) -> Result<(), String> {
        let uri = url::Url::from_file_path(path)
            .map(|u| u.to_string())
            .unwrap_or_default();
        let shown = run(
            "gdbus",
            &[
                "call",
                "--session",
                "--timeout",
                "3",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{}']", uri.replace('\'', "%27")),
                "",
            ],
        );
        if shown.is_ok() {
            return Ok(());
        }
        let dir = std::path::Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string());
        crate::system::linux::xdg_open(&dir)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    pub fn set_awake(_on: bool) {}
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
}
