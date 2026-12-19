//! Environment variables editor (Windows): your variables (HKCU\Environment)
//! change straight away; system variables go through a small .reg file
//! imported as administrator. Every change is announced to running apps
//! (WM_SETTINGCHANGE) and logged with its old value so it can be put back.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const USER_KEY: &str = "HKEY_CURRENT_USER\\Environment";
pub const SYSTEM_KEY: &str =
    "HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    pub value: String,
    /// REG_EXPAND_SZ: %OTHER% references are expanded.
    pub expand: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Vars {
    pub user: Vec<Var>,
    pub system: Vec<Var>,
    pub supported: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Change {
    pub at: i64,
    pub scope: String,
    pub name: String,
    pub old: Option<Var>,
    pub new: Option<Var>,
}

pub fn valid_name(n: &str) -> Result<(), String> {
    if n.trim().is_empty() {
        return Err("Give the variable a name".into());
    }
    if n.contains('=') || n.chars().any(|c| (c as u32) < 32) {
        return Err("Names can't contain = or control characters".into());
    }
    if n.len() > 255 {
        return Err("That name is too long".into());
    }
    Ok(())
}

/// Path-like values are shown as a list in the editor.
pub fn split_list(v: &str) -> Vec<String> {
    v.split(';')
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .collect()
}

pub fn should_expand(value: &str, was: Option<bool>) -> bool {
    was.unwrap_or(false) || value.matches('%').count() >= 2
}

#[cfg_attr(not(windows), allow(dead_code))]
fn log_change(dir: &Path, c: &Change) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("env-changes.jsonl"))
    {
        let _ = writeln!(f, "{}", serde_json::to_string(c).unwrap_or_default());
    }
}

/// Last changes, newest first.
pub fn history(dir: &Path, limit: usize) -> Vec<Change> {
    let text = std::fs::read_to_string(dir.join("env-changes.jsonl")).unwrap_or_default();
    let mut v: Vec<Change> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    v.reverse();
    v.truncate(limit);
    v
}

#[cfg(windows)]
pub fn list() -> Result<Vars, String> {
    use super::registry_viewer::win::read_raw;
    use windows::Win32::System::Registry::{REG_EXPAND_SZ, REG_SZ};
    let read = |key: &str| -> Vec<Var> {
        let mut v: Vec<Var> = read_raw(key)
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, k, _)| *k == REG_SZ || *k == REG_EXPAND_SZ)
            .map(|(name, k, d)| Var {
                name,
                value: super::registry_viewer::utf16_text(&d)
                    .trim_end_matches('\0')
                    .to_string(),
                expand: k == REG_EXPAND_SZ,
            })
            .collect();
        v.sort_by_key(|x| x.name.to_lowercase());
        v
    };
    Ok(Vars {
        user: read(USER_KEY),
        system: read(SYSTEM_KEY),
        supported: true,
    })
}

#[cfg(not(windows))]
pub fn list() -> Result<Vars, String> {
    Ok(Vars {
        supported: false,
        ..Default::default()
    })
}

/// Set (Some) or remove (None) one variable. `old_name` renames.
#[cfg(windows)]
pub fn set(
    scope: &str,
    old_name: Option<&str>,
    var: Option<Var>,
    log_dir: &Path,
) -> Result<(), String> {
    let all = list()?;
    let current = if scope == "system" {
        &all.system
    } else {
        &all.user
    };
    let find = |n: &str| {
        current
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(n))
            .cloned()
    };
    if let Some(v) = &var {
        valid_name(&v.name)?;
        if v.value.len() > 32_000 {
            return Err("That value is too long (Windows allows 32,767 characters)".into());
        }
        let renaming = old_name
            .map(|o| !o.eq_ignore_ascii_case(&v.name))
            .unwrap_or(true);
        if renaming && find(&v.name).is_some() && old_name.is_some() {
            return Err(format!("There's already a variable called {}", v.name));
        }
    }
    let mut lines = Vec::new();
    let mut changes = Vec::new();
    if let Some(o) = old_name {
        let renamed = var
            .as_ref()
            .map(|v| !v.name.eq_ignore_ascii_case(o))
            .unwrap_or(true);
        if renamed {
            lines.push(super::registry_viewer::value_line(o, None, false));
            changes.push(Change {
                at: chrono::Utc::now().timestamp_millis(),
                scope: scope.into(),
                name: o.into(),
                old: find(o),
                new: None,
            });
        }
    }
    if let Some(v) = &var {
        lines.push(super::registry_viewer::value_line(
            &v.name,
            Some(&v.value),
            v.expand,
        ));
        changes.push(Change {
            at: chrono::Utc::now().timestamp_millis(),
            scope: scope.into(),
            name: v.name.clone(),
            old: find(&v.name),
            new: Some(v.clone()),
        });
    }
    if lines.is_empty() {
        return Ok(());
    }
    if scope == "system" {
        let tmp = std::env::temp_dir().join(format!("aru-env-{}.reg", std::process::id()));
        // reg.exe reads .reg files as UTF-16 with a BOM most reliably.
        let text = super::registry_viewer::file(SYSTEM_KEY, &lines);
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(|w| w.to_le_bytes()));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        let r = super::registry_viewer::import(&tmp.to_string_lossy(), true);
        let _ = std::fs::remove_file(&tmp);
        r?;
    } else {
        win::write_user(old_name, var.as_ref())?;
    }
    for c in &changes {
        log_change(log_dir, c);
    }
    win::broadcast();
    Ok(())
}

#[cfg(not(windows))]
pub fn set(
    _scope: &str,
    _old_name: Option<&str>,
    _var: Option<Var>,
    _log_dir: &Path,
) -> Result<(), String> {
    Err("Environment variables are edited on Windows only".into())
}

#[cfg(windows)]
mod win {
    use super::Var;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WPARAM};
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn write_user(old_name: Option<&str>, var: Option<&Var>) -> Result<(), String> {
        let mut key = HKEY::default();
        unsafe {
            let r = RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!("Environment"),
                Some(0),
                KEY_SET_VALUE,
                &mut key,
            );
            if r != ERROR_SUCCESS {
                return Err(format!("Couldn't open your environment settings ({})", r.0));
            }
            let result = (|| {
                if let Some(o) = old_name {
                    if var.map(|v| !v.name.eq_ignore_ascii_case(o)).unwrap_or(true) {
                        let n = wide(o);
                        let r = RegDeleteValueW(key, PCWSTR(n.as_ptr()));
                        if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
                            return Err(format!("Couldn't remove {o} ({})", r.0));
                        }
                    }
                }
                if let Some(v) = var {
                    let n = wide(&v.name);
                    let data: Vec<u8> = wide(&v.value)
                        .iter()
                        .flat_map(|w| w.to_le_bytes())
                        .collect();
                    let kind = if v.expand { REG_EXPAND_SZ } else { REG_SZ };
                    let r = RegSetValueExW(key, PCWSTR(n.as_ptr()), Some(0), kind, Some(&data));
                    if r != ERROR_SUCCESS {
                        return Err(format!("Couldn't save {} ({})", v.name, r.0));
                    }
                }
                Ok(())
            })();
            let _ = RegCloseKey(key);
            result
        }
    }

    /// Tell Explorer and other apps to reload the environment.
    pub fn broadcast() {
        let env = wide("Environment");
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(env.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                2000,
                None,
            );
        }
    }
}

// ------------------------------------------------------------------ UI calls

fn arg<T: serde::de::DeserializeOwned>(args: &serde_json::Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(serde_json::Value::Null))
        .map_err(|e| format!("{key}: {e}"))
}

fn json<T: serde::Serialize>(v: T) -> Result<serde_json::Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

#[allow(dead_code)]
fn data_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    use tauri::Manager;
    app.state::<crate::AppState>().data_dir.clone()
}

pub fn call(
    app: &tauri::AppHandle,
    action: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let log = data_dir(app).join("backups");
    match action {
        "list" => json(list()?),
        "set" => {
            let scope: String = arg(&args, "scope")?;
            if scope != "user" && scope != "system" {
                return Err("unknown scope".into());
            }
            json(set(
                &scope,
                arg::<Option<String>>(&args, "old_name")?.as_deref(),
                arg::<Option<Var>>(&args, "var")?,
                &log,
            )?)
        }
        "history" => json(history(&log, 30)),
        _ => Err(super::unknown("env-vars", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_lists() {
        assert!(valid_name("JAVA_HOME").is_ok());
        assert!(valid_name("A=B").is_err());
        assert!(valid_name(" ").is_err());
        assert_eq!(split_list("C:\\a;;C:\\b;"), vec!["C:\\a", "C:\\b"]);
        assert!(should_expand("%USERPROFILE%\\bin", None));
        assert!(!should_expand("50%", None));
        assert!(should_expand("plain", Some(true)));
    }

    #[cfg(windows)]
    #[test]
    fn user_variable_round_trip() {
        let dir = std::env::temp_dir().join("aru-env-test");
        let name = format!("ARU_TEST_{}", std::process::id());
        set(
            "user",
            None,
            Some(Var {
                name: name.clone(),
                value: "%TEMP%\\x;C:\\y".into(),
                expand: true,
            }),
            &dir,
        )
        .unwrap();
        let v = list().unwrap();
        let got = v.user.iter().find(|x| x.name == name).expect("written");
        assert!(got.expand);
        assert_eq!(got.value, "%TEMP%\\x;C:\\y");
        let renamed = format!("{name}_B");
        set(
            "user",
            Some(&name),
            Some(Var {
                name: renamed.clone(),
                value: "1".into(),
                expand: false,
            }),
            &dir,
        )
        .unwrap();
        let v = list().unwrap();
        assert!(v.user.iter().all(|x| x.name != name));
        assert!(v.user.iter().any(|x| x.name == renamed && !x.expand));
        set("user", Some(&renamed), None, &dir).unwrap();
        assert!(list().unwrap().user.iter().all(|x| x.name != renamed));
        assert!(history(&dir, 10).len() >= 3);
        assert!(
            !list().unwrap().system.is_empty(),
            "system variables readable"
        );
    }
}
