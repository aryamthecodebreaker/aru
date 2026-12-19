//! Google Chrome profiles, for the Links panel and the command bar: pick
//! which Chrome profile (or Incognito) a site opens in.
//!
//! Everything comes from Chrome's own files on this computer. The profile
//! list is Chrome's `Local State` file (the same list its profile picker
//! shows), and a profile opens by running Chrome with
//! `--profile-directory=<dir>`. Nothing leaves the machine.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Profile {
    /// Chrome's folder name for it: "Default", "Profile 1"...
    pub dir: String,
    /// The name Chrome shows in its profile menu.
    pub name: String,
    /// The Google account signed in to it, if any.
    pub email: Option<String>,
    /// Chrome's colour for the profile, as #rrggbb.
    pub color: Option<String>,
    /// The account picture, as a PNG data URL, when Chrome has saved one.
    pub picture: Option<String>,
}

/// Chrome's profiles, in the order its own profile menu lists them. `None`
/// when Chrome isn't installed.
pub fn profiles() -> Option<Vec<Profile>> {
    imp::chrome_binary()?;
    let dir = imp::user_data_dir()?;
    let mut list = std::fs::read_to_string(dir.join("Local State"))
        .ok()
        .map(|s| parse_local_state(&s))
        .unwrap_or_default();
    // A fresh install with no Local State yet still has its Default profile.
    if list.is_empty() {
        list.push(Profile {
            dir: "Default".into(),
            name: "Chrome".into(),
            email: None,
            color: None,
            picture: None,
        });
    }
    for p in &mut list {
        p.picture = picture(&dir.join(&p.dir));
    }
    Some(list)
}

/// The signed-in account's picture Chrome keeps in the profile folder.
fn picture(profile_dir: &Path) -> Option<String> {
    let path = profile_dir.join("Google Profile Picture.png");
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() == 0 || meta.len() > 512 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    use base64::Engine;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Profiles out of Chrome's `Local State` JSON.
pub fn parse_local_state(json: &str) -> Vec<Profile> {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(cache) = v.pointer("/profile/info_cache").and_then(Value::as_object) else {
        return Vec::new();
    };
    let text = |p: &Value, k: &str| {
        p.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };

    let mut out: Vec<Profile> = cache
        .iter()
        // Guest and other throwaway profiles aren't ones you'd pick.
        .filter(|(dir, p)| {
            !p.get("is_ephemeral")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                && !dir.eq_ignore_ascii_case("Guest Profile")
                && !dir.eq_ignore_ascii_case("System Profile")
        })
        .map(|(dir, p)| {
            let local = text(p, "name");
            let default_name = p
                .get("is_using_default_name")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            // Chrome shows the Google first name for a profile still called "Person 1".
            let gaia = text(p, "gaia_given_name").or_else(|| text(p, "gaia_name"));
            let name = match (default_name, gaia, local) {
                (true, Some(g), _) => g,
                (_, _, Some(l)) => l,
                (_, Some(g), None) => g,
                _ => dir.clone(),
            };
            let color = p
                .get("profile_highlight_color")
                .or_else(|| p.get("default_avatar_fill_color"))
                .and_then(Value::as_i64)
                .map(|c| format!("#{:06x}", (c as u32) & 0xFF_FFFF));
            Profile {
                dir: dir.clone(),
                name,
                email: text(p, "user_name"),
                color,
                picture: None,
            }
        })
        .collect();

    // Chrome's own order when it saved one, else Default first then by folder.
    let order: Vec<String> = v
        .pointer("/profile/profiles_order")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let rank = |d: &str| order.iter().position(|o| o == d).unwrap_or(usize::MAX);
    let folder_num = |d: &str| {
        if d == "Default" {
            0
        } else {
            d.trim_start_matches("Profile ")
                .parse::<u32>()
                .map(|n| n + 1)
                .unwrap_or(u32::MAX)
        }
    };
    out.sort_by(|a, b| {
        rank(&a.dir)
            .cmp(&rank(&b.dir))
            .then(folder_num(&a.dir).cmp(&folder_num(&b.dir)))
            .then(a.dir.cmp(&b.dir))
    });
    out
}

/// Chrome's command-line switches for a launch. Only web addresses go on it,
/// so a saved link can't smuggle in a switch of its own.
pub fn launch_args(
    profile: Option<&str>,
    incognito: bool,
    url: Option<&str>,
) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    if let Some(p) = profile {
        args.push(format!("--profile-directory={p}"));
    }
    if incognito {
        args.push("--incognito".into());
    }
    if let Some(u) = url.map(str::trim).filter(|u| !u.is_empty()) {
        let lower = u.to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://"))
            || u.chars().any(char::is_whitespace)
        {
            return Err("Chrome can only open web addresses from here.".into());
        }
        args.push(u.to_string());
    } else {
        // No site: a new window in that profile, not just a raised old one.
        args.push("--new-window".into());
    }
    Ok(args)
}

/// Open Chrome in `profile` (a folder name from [`profiles`]; `None` is the
/// one Chrome used last), optionally Incognito, optionally at `url`.
pub fn open(profile: Option<&str>, incognito: bool, url: Option<&str>) -> Result<(), String> {
    let bin = imp::chrome_binary().ok_or("Google Chrome isn't installed.")?;
    let profile = profile.map(str::trim).filter(|p| !p.is_empty());
    if let Some(p) = profile {
        // Only profiles Chrome itself lists, so nothing else lands on the command line.
        let known = profiles().unwrap_or_default().iter().any(|x| x.dir == p);
        if !known {
            return Err("That Chrome profile isn't there any more. Pick another one.".into());
        }
    }
    let args = launch_args(profile, incognito, url)?;
    imp::spawn(&bin, &args).map_err(|e| format!("Couldn't open Chrome: {e}"))
}

#[cfg(not(windows))]
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };

    fn env(k: &str) -> Option<PathBuf> {
        std::env::var_os(k).map(PathBuf::from)
    }

    pub fn user_data_dir() -> Option<PathBuf> {
        Some(
            env("LOCALAPPDATA")?
                .join("Google")
                .join("Chrome")
                .join("User Data"),
        )
    }

    /// The App Paths entry Chrome's installer writes (per-user or per-machine).
    fn app_path(root: HKEY) -> Option<PathBuf> {
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe {
            RegGetValueW(
                root,
                &HSTRING::from(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\chrome.exe"),
                None,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut len),
            )
        };
        if ok.is_err() {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        let s = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        let p = PathBuf::from(s.trim().trim_matches('"'));
        p.is_file().then_some(p)
    }

    pub fn chrome_binary() -> Option<PathBuf> {
        if let Some(p) = app_path(HKEY_CURRENT_USER).or_else(|| app_path(HKEY_LOCAL_MACHINE)) {
            return Some(p);
        }
        ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(|k| env(k))
            .map(|d| d.join(r"Google\Chrome\Application\chrome.exe"))
            .find(|p| p.is_file())
    }

    pub fn spawn(bin: &Path, args: &[String]) -> std::io::Result<()> {
        // Detached, so Chrome doesn't belong to Aru's console or process group.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        std::process::Command::new(bin)
            .args(args)
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    pub fn user_data_dir() -> Option<PathBuf> {
        Some(home()?.join("Library/Application Support/Google/Chrome"))
    }

    pub fn chrome_binary() -> Option<PathBuf> {
        let mut dirs = vec![PathBuf::from("/Applications")];
        if let Some(h) = home() {
            dirs.push(h.join("Applications"));
        }
        dirs.into_iter()
            .map(|d| d.join("Google Chrome.app"))
            .find(|p| p.is_dir())
    }

    /// `open -na` hands the switches to Chrome even when it's already
    /// running (plain `open` would drop them), and Chrome passes them on to
    /// its open window, so no second Chrome stays around.
    pub fn spawn(app: &Path, args: &[String]) -> std::io::Result<()> {
        std::process::Command::new("/usr/bin/open")
            .arg("-na")
            .arg(app)
            .arg("--args")
            .args(args)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;

    pub fn user_data_dir() -> Option<PathBuf> {
        Some(home()?.join(".config/google-chrome"))
    }

    pub fn chrome_binary() -> Option<PathBuf> {
        [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/opt/google/chrome/chrome",
        ]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
    }

    pub fn spawn(bin: &Path, args: &[String]) -> std::io::Result<()> {
        std::process::Command::new(bin)
            .args(args)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL_STATE: &str = r##"{
      "profile": {
        "info_cache": {
          "Profile 3": { "name": "Work", "user_name": "me@company.com", "is_using_default_name": false, "profile_highlight_color": -16742021 },
          "Default": { "name": "Person 1", "is_using_default_name": true, "gaia_given_name": "Aryam", "gaia_name": "Aryam G", "user_name": "aryam@example.com", "default_avatar_fill_color": -2890755 },
          "Profile 1": { "name": "Side projects", "user_name": "", "is_using_default_name": false },
          "Guest Profile": { "name": "Guest" },
          "Profile 9": { "name": "Throwaway", "is_ephemeral": true }
        },
        "profiles_order": ["Default", "Profile 3", "Profile 1"]
      }
    }"##;

    #[test]
    fn reads_profiles_like_chromes_menu() {
        let got = parse_local_state(LOCAL_STATE);
        let names: Vec<_> = got
            .iter()
            .map(|p| (p.dir.as_str(), p.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("Default", "Aryam"),
                ("Profile 3", "Work"),
                ("Profile 1", "Side projects")
            ]
        );
        assert_eq!(got[0].email.as_deref(), Some("aryam@example.com"));
        assert_eq!(got[2].email, None);
        // SkColor ARGB as a signed int -> #rrggbb.
        assert_eq!(
            got[1].color.as_deref(),
            Some(&format!("#{:06x}", (-16742021i64 as u32) & 0xFFFFFF)[..])
        );
        assert_eq!(got[0].color.as_deref(), Some("#d3e3fd"));
    }

    #[test]
    fn folder_order_without_a_saved_order() {
        let got = parse_local_state(
            r#"{"profile":{"info_cache":{"Profile 10":{"name":"Ten"},"Profile 2":{"name":"Two"},"Default":{"name":"Me"}}}}"#,
        );
        let dirs: Vec<_> = got.iter().map(|p| p.dir.as_str()).collect();
        assert_eq!(dirs, ["Default", "Profile 2", "Profile 10"]);
    }

    #[test]
    fn junk_local_state_is_empty() {
        assert!(parse_local_state("not json").is_empty());
        assert!(parse_local_state("{}").is_empty());
    }

    #[test]
    fn launch_switches() {
        assert_eq!(
            launch_args(Some("Profile 1"), false, None).unwrap(),
            ["--profile-directory=Profile 1", "--new-window"]
        );
        assert_eq!(
            launch_args(None, true, Some("https://x.com")).unwrap(),
            ["--incognito", "https://x.com"]
        );
        assert_eq!(
            launch_args(Some("Default"), true, Some(" https://a.b/c?d=1 ")).unwrap(),
            [
                "--profile-directory=Default",
                "--incognito",
                "https://a.b/c?d=1"
            ]
        );
        // Only web addresses; nothing that could pass as a switch or a file.
        assert!(launch_args(None, false, Some("--disable-web-security")).is_err());
        assert!(launch_args(None, false, Some("file:///C:/x")).is_err());
        assert!(launch_args(None, false, Some("https://a.com --remote-debugging-port=1")).is_err());
    }
}
