//! Task Manager's "Startup apps": what Windows opens at sign-in, with the
//! same on/off switch (`Explorer\StartupApproved`), so a change here shows in
//! Task Manager and Settings too. On a Mac, Login Items live in System
//! Settings, which Aru opens.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct StartupItem {
    /// "<scope>|<name>", passed back to `set`.
    pub id: String,
    pub name: String,
    pub command: String,
    pub exe: Option<String>,
    /// "You", "All users".
    pub scope: String,
    pub enabled: bool,
    /// All-users entries need an administrator to change.
    pub can_change: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The program a Run command starts: `"C:\a b\x.exe" --flag` or
/// `C:\x.exe /min` -> the path.
pub fn command_exe(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    if let Some(rest) = c.strip_prefix('"') {
        return rest
            .split('"')
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
    }
    let lower = c.to_ascii_lowercase();
    if let Some(i) = lower.find(".exe") {
        return Some(c[..i + 4].to_string());
    }
    c.split_whitespace().next().map(str::to_string)
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The 12-byte StartupApproved value: byte 0 = 2 (on) or 3 (off), then the
/// FILETIME it was switched off.
pub fn approved_bytes(enabled: bool, unix_secs: u64) -> [u8; 12] {
    let mut b = [0u8; 12];
    if enabled {
        b[0] = 2;
    } else {
        b[0] = 3;
        let ft = (unix_secs + 11_644_473_600) * 10_000_000;
        b[4..].copy_from_slice(&ft.to_le_bytes());
    }
    b
}

pub use imp::{list, open_settings, set};
#[cfg(windows)]
pub(super) use imp::{expand, list_all, utf16, values};
#[cfg(target_os = "linux")]
pub use imp::{enabled, user_dir};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::startup::approved_off;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE,
        KEY_WOW64_64KEY, REG_BINARY, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ,
        REG_VALUE_TYPE,
    };

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn utf16(b: &[u8]) -> String {
        let w: Vec<u16> = b
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&c| c != 0)
            .collect();
        String::from_utf16_lossy(&w)
    }

    pub fn expand(s: &str) -> String {
        let mut out = s.to_string();
        for var in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "LOCALAPPDATA",
            "APPDATA",
            "USERPROFILE",
            "SystemRoot",
            "windir",
        ] {
            if let Ok(v) = std::env::var(var) {
                let pat = format!("%{var}%");
                if let Some(i) = out.to_ascii_lowercase().find(&pat.to_ascii_lowercase()) {
                    out.replace_range(i..i + pat.len(), &v);
                }
            }
        }
        out
    }

    /// (name, type, data) for every value under `hive\path`.
    pub fn values(hive: HKEY, path: &str) -> Vec<(String, REG_VALUE_TYPE, Vec<u8>)> {
        let mut out = vec![];
        let mut key = HKEY::default();
        let p = wide(path);
        unsafe {
            if RegOpenKeyExW(
                hive,
                PCWSTR(p.as_ptr()),
                None,
                KEY_READ | KEY_WOW64_64KEY,
                &mut key,
            ) != ERROR_SUCCESS
            {
                return out;
            }
            // The longest name Windows allows, and far more than any command line.
            let mut name = vec![0u16; 16_384];
            let mut buf = vec![0u8; 65_536];
            for i in 0..512u32 {
                let mut nlen = name.len() as u32;
                let mut kind = REG_VALUE_TYPE::default();
                let mut dlen = buf.len() as u32;
                let r = RegEnumValueW(
                    key,
                    i,
                    Some(windows::core::PWSTR(name.as_mut_ptr())),
                    &mut nlen,
                    None,
                    Some(&mut kind.0),
                    Some(buf.as_mut_ptr()),
                    Some(&mut dlen),
                );
                // Even longer: skip this one, not the ones after it.
                if r == ERROR_MORE_DATA {
                    continue;
                }
                if r != ERROR_SUCCESS {
                    break;
                }
                out.push((String::from_utf16_lossy(&name[..nlen as usize]), kind, buf[..dlen as usize].to_vec()));
            }
            let _ = RegCloseKey(key);
        }
        out
    }

    fn approved(hive: HKEY, sub: &str, name: &str) -> Option<Vec<u8>> {
        let mut key = HKEY::default();
        let p = wide(&format!("{APPROVED}{sub}"));
        let n = wide(name);
        unsafe {
            if RegOpenKeyExW(
                hive,
                PCWSTR(p.as_ptr()),
                None,
                KEY_READ | KEY_WOW64_64KEY,
                &mut key,
            ) != ERROR_SUCCESS
            {
                return None;
            }
            let mut buf = vec![0u8; 64];
            let mut len = buf.len() as u32;
            let r = RegQueryValueExW(
                key,
                PCWSTR(n.as_ptr()),
                None,
                None,
                Some(buf.as_mut_ptr()),
                Some(&mut len),
            );
            let _ = RegCloseKey(key);
            (r == ERROR_SUCCESS).then(|| {
                buf.truncate(len as usize);
                buf
            })
        }
    }

    struct Source {
        scope: &'static str,
        hive: HKEY,
        sub: &'static str,
    }

    fn source(scope: &str) -> Option<Source> {
        Some(match scope {
            "user-run" => Source {
                scope: "You",
                hive: HKEY_CURRENT_USER,
                sub: "Run",
            },
            "all-run" => Source {
                scope: "All users",
                hive: HKEY_LOCAL_MACHINE,
                sub: "Run",
            },
            "all-run32" => Source {
                scope: "All users",
                hive: HKEY_LOCAL_MACHINE,
                sub: "Run32",
            },
            "user-folder" => Source {
                scope: "You",
                hive: HKEY_CURRENT_USER,
                sub: "StartupFolder",
            },
            "all-folder" => Source {
                scope: "All users",
                hive: HKEY_LOCAL_MACHINE,
                sub: "StartupFolder",
            },
            _ => return None,
        })
    }

    fn item(scope_id: &str, name: String, command: String) -> StartupItem {
        let s = source(scope_id).expect("known scope");
        let enabled = !approved_off(approved(s.hive, s.sub, &name).as_deref());
        let exe = command_exe(&expand(&command));
        StartupItem {
            id: format!("{scope_id}|{name}"),
            name,
            command,
            exe,
            scope: s.scope.into(),
            enabled,
            can_change: s.hive == HKEY_CURRENT_USER,
        }
    }

    pub fn list() -> Result<Vec<StartupItem>, String> {
        // Aru's own start-up has its switch in Aru's settings.
        Ok(list_all().into_iter().filter(|i| i.id != "user-run|Aru").collect())
    }

    /// With Aru's own: something else could use its name to stay out of sight.
    pub fn list_all() -> Vec<StartupItem> {
        let mut out = vec![];
        for (scope, hive, path) in [
            ("user-run", HKEY_CURRENT_USER, RUN),
            ("all-run", HKEY_LOCAL_MACHINE, RUN),
            ("all-run32", HKEY_LOCAL_MACHINE, RUN32),
        ] {
            for (name, kind, data) in values(hive, path) {
                if name.is_empty() || !(kind == REG_SZ || kind == REG_EXPAND_SZ) {
                    continue;
                }
                out.push(item(scope, name, utf16(&data)));
            }
        }
        let folders = [
            (
                "user-folder",
                std::env::var("APPDATA")
                    .ok()
                    .map(|a| format!("{a}\\Microsoft\\Windows\\Start Menu\\Programs\\Startup")),
            ),
            (
                "all-folder",
                std::env::var("ProgramData")
                    .ok()
                    .map(|a| format!("{a}\\Microsoft\\Windows\\Start Menu\\Programs\\StartUp")),
            ),
        ];
        for (scope, dir) in folders {
            let Some(dir) = dir else { continue };
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let path = e.path().to_string_lossy().to_string();
                let mut it = item(scope, name.clone(), path.clone());
                it.name = name
                    .trim_end_matches(".lnk")
                    .trim_end_matches(".url")
                    .to_string();
                it.exe = Some(path);
                out.push(it);
            }
        }
        out.sort_by_key(|i| (!i.enabled, i.name.to_lowercase()));
        out
    }

    pub fn set(id: &str, enabled: bool) -> Result<(), String> {
        let (scope, name) = id.split_once('|').ok_or("Unknown start-up item")?;
        let s = source(scope).ok_or("Unknown start-up item")?;
        if s.hive != HKEY_CURRENT_USER {
            return Err("This one starts for every user, so changing it needs an administrator. Use Task Manager > Startup apps.".into());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let bytes = approved_bytes(enabled, now);
        let p = wide(&format!("{APPROVED}{}", s.sub));
        let n = wide(name);
        let mut key = HKEY::default();
        unsafe {
            if RegCreateKeyExW(
                s.hive,
                PCWSTR(p.as_ptr()),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_WOW64_64KEY,
                None,
                &mut key,
                None,
            ) != ERROR_SUCCESS
            {
                return Err("Couldn't open the start-up settings.".into());
            }
            let r = RegSetValueExW(key, PCWSTR(n.as_ptr()), None, REG_BINARY, Some(&bytes));
            let _ = RegCloseKey(key);
            if r != ERROR_SUCCESS {
                return Err("Couldn't change it.".into());
            }
        }
        Ok(())
    }

    pub fn open_settings() -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            .arg("ms-settings:startupapps")
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Linux: XDG autostart, `~/.config/autostart/*.desktop` (yours) over
/// `/etc/xdg/autostart` (everyone's). Turning one off writes your own copy
/// with `Hidden=true`, which is what GNOME Tweaks and KDE's settings do.
#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::path::PathBuf;

    use crate::system::linux::{desktop_keys, first_word, for_this_desktop, has, locale, name_in, runs};
    use std::collections::HashMap;

    pub fn user_dir() -> Option<PathBuf> {
        let own = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
        Some(own.or_else(|| crate::system::linux::home().map(|h| h.join(".config")))?.join("autostart"))
    }

    /// Everyone's, the most important first.
    fn shared_dirs() -> Vec<PathBuf> {
        shared_from(std::env::var("XDG_CONFIG_DIRS").ok().as_deref())
    }

    pub(super) fn shared_from(set: Option<&str>) -> Vec<PathBuf> {
        let set = set.filter(|s| !s.is_empty()).unwrap_or("/etc/xdg");
        set.split(':').map(PathBuf::from).filter(|d| d.is_absolute()).map(|d| d.join("autostart")).collect()
    }

    fn says(kv: &HashMap<String, String>, key: &str, value: &str) -> bool {
        kv.get(key).is_some_and(|v| v.eq_ignore_ascii_case(value))
    }

    pub fn enabled(text: &str) -> bool {
        let kv = desktop_keys(text);
        !says(&kv, "Hidden", "true") && !says(&kv, "X-GNOME-Autostart-enabled", "false")
    }

    pub fn list() -> Result<Vec<StartupItem>, String> {
        let mut out: Vec<StartupItem> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let locale = locale();
        let dirs = user_dir().map(|d| (d, "You")).into_iter().chain(shared_dirs().into_iter().map(|d| (d, "All users")));
        for (dir, scope) in dirs {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let file = e.file_name().to_string_lossy().to_string();
                if !file.ends_with(".desktop") || !seen.insert(file.clone()) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&p) else { continue };
                // Desktop-only helpers (OnlyShowIn another desktop) aren't startup apps here.
                let kv = desktop_keys(&text);
                let value = |k: &str| kv.get(k).map(String::as_str);
                // Nothing starts from an empty file or a link to a page.
                if !runs(&kv) {
                    continue;
                }
                if !for_this_desktop(value("OnlyShowIn"), value("NotShowIn")) {
                    continue;
                }
                if says(&kv, "NoDisplay", "true") && scope == "All users" {
                    continue;
                }
                // Its program isn't installed (any more), so nothing starts.
                if value("TryExec").is_some_and(|p| !p.is_empty() && !has(p)) {
                    continue;
                }
                let name = name_in(&kv, locale.as_deref()).unwrap_or_else(|| file.trim_end_matches(".desktop").to_string());
                let command = value("Exec").unwrap_or_default().to_string();
                out.push(StartupItem {
                    id: file.clone(),
                    exe: first_word(&command),
                    name,
                    command,
                    scope: scope.to_string(),
                    enabled: enabled(&text),
                    // Your own copy overrides a system entry, so every one can change.
                    can_change: true,
                });
            }
        }
        out.sort_by_key(|i| i.name.to_lowercase());
        Ok(out)
    }

    pub fn set(id: &str, on: bool) -> Result<(), String> {
        if id.contains('/') || !id.ends_with(".desktop") {
            return Err("unknown startup app".into());
        }
        let dir = user_dir().ok_or("no home folder")?;
        let mine = dir.join(id);
        let mut files = std::iter::once(mine.clone()).chain(shared_dirs().into_iter().map(|d| d.join(id)));
        let text = files.find_map(|f| std::fs::read_to_string(f).ok()).ok_or("That startup app is gone.")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&mine, switched(&text, on)).map_err(|e| e.to_string())
    }

    /// A .desktop file's text with the app switched on or off. Other sections
    /// (its menu actions) have keys of the same names and are left alone.
    pub(super) fn switched(text: &str, on: bool) -> String {
        const MAIN: &str = "[Desktop Entry]";
        let ours = format!("Hidden={}\nX-GNOME-Autostart-enabled={on}\n", !on);
        let (mut out, mut section, mut done) = (String::new(), String::new(), false);
        for l in text.lines() {
            let t = l.trim();
            if t.starts_with('[') {
                section = t.to_string();
            }
            let key = t.split('=').next().unwrap_or("").trim();
            if section == MAIN && t.contains('=') && matches!(key, "Hidden" | "X-GNOME-Autostart-enabled") {
                continue;
            }
            out += l;
            out.push('\n');
            if t == MAIN && !done {
                out += &ours;
                done = true;
            }
        }
        if done {
            out
        } else {
            format!("{MAIN}\n{ours}{out}")
        }
    }

    /// GNOME Tweaks or KDE's Autostart page when installed, else the folder.
    pub fn open_settings() -> Result<(), String> {
        let try_spawn = |c: &str, a: &[&str]| crate::system::linux::start(crate::system::linux::command(c).args(a)).is_ok();
        if has("gnome-tweaks") && try_spawn("gnome-tweaks", &[]) {
            return Ok(());
        }
        if has("systemsettings") && try_spawn("systemsettings", &["kcm_autostart"]) {
            return Ok(());
        }
        let dir = user_dir().ok_or("no home folder")?;
        let _ = std::fs::create_dir_all(&dir);
        crate::system::linux::xdg_open(&dir.to_string_lossy())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    pub fn list() -> Result<Vec<StartupItem>, String> {
        Ok(vec![])
    }

    pub fn set(_id: &str, _enabled: bool) -> Result<(), String> {
        Err("On a Mac, change Login Items in System Settings.".into())
    }

    pub fn open_settings() -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("/usr/bin/open")
                .arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "macos"))]
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn switching_touches_only_the_main_section() {
        let f = "# made by an app\n[Desktop Entry]\nName=App\nHidden=false\n\n[Desktop Action New]\nName=New\nHidden=true\n";
        assert_eq!(
            imp::switched(f, false),
            "# made by an app\n[Desktop Entry]\nHidden=true\nX-GNOME-Autostart-enabled=false\nName=App\n\n[Desktop Action New]\nName=New\nHidden=true\n"
        );
        assert_eq!(imp::switched(&imp::switched(f, false), true), imp::switched(f, true));
        assert_eq!(imp::switched("", true), "[Desktop Entry]\nHidden=false\nX-GNOME-Autostart-enabled=true\n");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_autostart_files() {
        assert!(!enabled("[Desktop Entry]\nHidden = true\n"));
        assert!(!enabled("[Desktop Entry]\nX-GNOME-Autostart-enabled = false\n"));
        assert!(enabled("[Desktop Entry]\nName=A\n[Desktop Action x]\nHidden=true\n"));
        let dirs = |d: &[&str]| d.iter().map(std::path::PathBuf::from).collect::<Vec<_>>();
        assert_eq!(imp::shared_from(None), dirs(&["/etc/xdg/autostart"]));
        assert_eq!(imp::shared_from(Some("/a:b:/etc/xdg")), dirs(&["/a/autostart", "/etc/xdg/autostart"]));
    }

    #[test]
    fn exe_from_run_command() {
        assert_eq!(
            command_exe(r#""C:\Program Files\Spotify\Spotify.exe" --autostart"#).as_deref(),
            Some(r"C:\Program Files\Spotify\Spotify.exe")
        );
        assert_eq!(
            command_exe(r"C:\Windows\system32\SecurityHealthSystray.exe").as_deref(),
            Some(r"C:\Windows\system32\SecurityHealthSystray.exe")
        );
        assert_eq!(
            command_exe(r"C:\Tools\x.EXE /min").as_deref(),
            Some(r"C:\Tools\x.EXE")
        );
        assert_eq!(command_exe(""), None);
    }

    #[test]
    fn approved_value_layout() {
        assert_eq!(
            approved_bytes(true, 0),
            [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        let off = approved_bytes(false, 0);
        assert_eq!(off[0], 3);
        assert_eq!(
            u64::from_le_bytes(off[4..].try_into().unwrap()),
            11_644_473_600 * 10_000_000
        );
    }
}
