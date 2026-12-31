//! Environment variables editor. On Windows your variables (HKCU\Environment)
//! change straight away; system variables go through a small .reg file
//! imported as administrator. Every change is announced to running apps
//! (WM_SETTINGCHANGE). On Linux and macOS the variables made here live in a
//! file of their own that your shells read (see `unix`). Every change is
//! logged with its old value so it can be put back.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const USER_KEY: &str = "HKEY_CURRENT_USER\\Environment";
pub const SYSTEM_KEY: &str = "HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";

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
    v.split(';').filter(|s| !s.trim().is_empty()).map(str::to_string).collect()
}

pub fn should_expand(value: &str, was: Option<bool>) -> bool {
    was.unwrap_or(false) || value.matches('%').count() >= 2
}

fn log_change(dir: &Path, c: &Change) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        crate::private_data_folder(dir);
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    if let Ok(mut f) = options.open(dir.join("env-changes.jsonl")) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(e) = f.set_permissions(std::fs::Permissions::from_mode(0o600)) {
                eprintln!("Environment log permissions: {e}");
            }
        }
        let _ = writeln!(f, "{}", serde_json::to_string(c).unwrap_or_default());
    }
}

/// Last changes, newest first.
pub fn history(dir: &Path, limit: usize) -> Vec<Change> {
    let text = std::fs::read_to_string(dir.join("env-changes.jsonl")).unwrap_or_default();
    let mut v: Vec<Change> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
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
            .map(|(name, k, d)| Var { name, value: super::registry_viewer::utf16_text(&d).trim_end_matches('\0').to_string(), expand: k == REG_EXPAND_SZ })
            .collect();
        v.sort_by_key(|x| x.name.to_lowercase());
        v
    };
    Ok(Vars { user: read(USER_KEY), system: read(SYSTEM_KEY), supported: true })
}

#[cfg(not(windows))]
pub fn list() -> Result<Vars, String> {
    let user = unix::read(&unix::Place::here()?)?;
    Ok(Vars { user, system: Vec::new(), supported: true })
}

/// Set (Some) or remove (None) one variable. `old_name` renames.
#[cfg(windows)]
pub fn set(scope: &str, old_name: Option<&str>, var: Option<Var>, log_dir: &Path) -> Result<(), String> {
    let all = list()?;
    let current = if scope == "system" { &all.system } else { &all.user };
    let find = |n: &str| current.iter().find(|v| v.name.eq_ignore_ascii_case(n)).cloned();
    if let Some(v) = &var {
        valid_name(&v.name)?;
        if v.value.len() > 32_000 {
            return Err("That value is too long (Windows allows 32,767 characters)".into());
        }
        let renaming = old_name.map(|o| !o.eq_ignore_ascii_case(&v.name)).unwrap_or(true);
        if renaming && find(&v.name).is_some() && old_name.is_some() {
            return Err(format!("There's already a variable called {}", v.name));
        }
    }
    // These end up in a .reg file imported as administrator.
    if old_name.is_some_and(|o| o.chars().any(char::is_control)) || var.as_ref().is_some_and(|v| v.value.contains('\0')) {
        return Err("That contains characters Windows can't store".into());
    }
    let mut lines = Vec::new();
    let mut changes = Vec::new();
    if let Some(o) = old_name {
        let renamed = var.as_ref().map(|v| !v.name.eq_ignore_ascii_case(o)).unwrap_or(true);
        if renamed {
            lines.push(super::registry_viewer::value_line(o, None, false));
            changes.push(Change { at: chrono::Utc::now().timestamp_millis(), scope: scope.into(), name: o.into(), old: find(o), new: None });
        }
    }
    if let Some(v) = &var {
        lines.push(super::registry_viewer::value_line(&v.name, Some(&v.value), v.expand));
        changes.push(Change { at: chrono::Utc::now().timestamp_millis(), scope: scope.into(), name: v.name.clone(), old: find(&v.name), new: Some(v.clone()) });
    }
    if lines.is_empty() {
        return Ok(());
    }
    if scope == "system" {
        super::registry_viewer::import(&super::registry_viewer::file(SYSTEM_KEY, &lines), true)?;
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
pub fn set(_scope: &str, old_name: Option<&str>, var: Option<Var>, log_dir: &Path) -> Result<(), String> {
    unix::set(&unix::Place::here()?, old_name, var, log_dir)
}

/// Linux and macOS have no list of variables to edit: each shell makes them
/// from its own files. Aru keeps the ones made here in ~/.config/aru/env.sh
/// (and env.fish), and adds a short marked block that reads it to the files
/// of bash, zsh and fish. Lines people wrote themselves are never touched,
/// and with the last variable gone the block and the files go too.
#[cfg(not(windows))]
pub mod unix {
    use super::{log_change, Change, Var};
    use crate::tools::command_helper::update_marked;
    use std::path::{Path, PathBuf};

    const MARKS: (&str, &str) = ("# >>> Aru variables >>>", "# <<< Aru variables <<<");

    /// In the block of a file that wasn't there before Aru.
    const MADE: &str = "# Aru made this file, and removes it when it's empty.";

    pub struct Place {
        pub home: PathBuf,
        /// ~/.config
        pub config: PathBuf,
        /// Where zsh keeps its files.
        pub zsh: PathBuf,
        pub has: fn(&str) -> bool,
    }

    impl Place {
        pub fn here() -> Result<Place, String> {
            let home = PathBuf::from(std::env::var_os("HOME").ok_or("no home folder")?);
            let dir = |var: &str| std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
            Ok(Place {
                config: dir("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
                zsh: dir("ZDOTDIR").unwrap_or_else(|| home.clone()),
                home,
                has,
            })
        }
        fn sh(&self) -> PathBuf {
            self.config.join("aru/env.sh")
        }
        fn fish(&self) -> PathBuf {
            self.config.join("aru/env.fish")
        }
        /// The files that read ours, with whether to make one that isn't there.
        /// `every`: also those of a shell that isn't here (any more).
        fn readers(&self, every: bool) -> Vec<(PathBuf, bool, String)> {
            let sh = block(&format!("[ -r {0} ] && . {0}", quoted(&self.sh())));
            let mut out = Vec::new();
            // bash at sign-in reads only the first of these that exists, and
            // most desktops read ~/.profile then too.
            let login = [".bash_profile", ".bash_login"].iter().map(|f| self.home.join(f)).filter(|p| p.exists());
            out.extend(login.take(if every { 2 } else { 1 }).map(|p| (p, true, sh.clone())));
            out.push((self.home.join(".profile"), true, sh.clone()));
            out.push((self.home.join(".bashrc"), (self.has)("bash") && cfg!(target_os = "linux"), sh.clone()));
            if every || (self.has)("zsh") {
                // Not .zshenv: macOS puts its own folders in front of PATH after it.
                out.push((self.zsh.join(".zprofile"), true, sh.clone()));
                out.push((self.zsh.join(".zshrc"), true, sh));
            }
            if every || (self.has)("fish") {
                out.push((self.config.join("fish/config.fish"), true, block(&format!("test -r {0}; and source {0}", quoted(&self.fish())))));
            }
            out
        }
    }

    fn has(cmd: &str) -> bool {
        // A Mac app isn't given Homebrew's folders.
        let brew = ["/opt/homebrew/bin", "/usr/local/bin"].iter().any(|d| Path::new(d).join(cmd).is_file());
        brew || std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
    }

    fn block(line: &str) -> String {
        format!("{}\n# Added by Aru (Tools > Environment variables).\n{line}\n{}", MARKS.0, MARKS.1)
    }

    fn quoted(p: &Path) -> String {
        format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
    }

    /// Aru's own note that a terminal has them all (see `files`).
    const STAMP: &str = "ARU_ENV";

    /// Bash sets these itself and lets nobody change them.
    const FIXED: [&str; 6] = ["BASHOPTS", "BASH_VERSINFO", "EUID", "PPID", "SHELLOPTS", "UID"];

    pub fn valid(v: &Var) -> Result<(), String> {
        if FIXED.contains(&v.name.as_str()) {
            return Err(format!("The terminal sets {} itself, and it can't be changed. Pick another name", v.name));
        }
        if v.name == STAMP {
            return Err(format!("Aru uses {STAMP} itself. Pick another name"));
        }
        let mut c = v.name.chars();
        if !c.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') || !c.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err("Use letters, numbers and _ in the name, starting with a letter".into());
        }
        if v.value.chars().any(char::is_control) {
            return Err("The value must be on one line".into());
        }
        if v.name == "PATH" && !v.value.split(':').any(|p| p == "$PATH" || p == "${PATH}") {
            return Err("Keep $PATH as an entry of its own in the list, or your terminals won't find their commands".into());
        }
        Ok(())
    }

    /// A `$NAME` or `${NAME}` at the start of `s`: the name and what's after.
    fn reference(s: &str) -> Option<(&str, &str)> {
        let rest = s.strip_prefix('$')?;
        let (rest, braces) = rest.strip_prefix('{').map_or((rest, false), |r| (r, true));
        let n = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(rest.len());
        let (name, after) = rest.split_at(n);
        if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        Some((name, if braces { after.strip_prefix('}')? } else { after }))
    }

    /// Whether an entry starts with ~, the home folder.
    fn at_home(s: &str) -> bool {
        s.strip_prefix('~').is_some_and(|r| r.is_empty() || r.starts_with(['/', ':']))
    }

    fn refers(value: &str) -> Vec<String> {
        let named = value.match_indices('$').filter_map(|(i, _)| Some(reference(&value[i..])?.0.to_string()));
        named.chain(value.split(':').any(at_home).then(|| "HOME".into())).collect()
    }

    /// The value between double quotes. Only `$NAME` means something in it.
    pub fn escaped(value: &str, fish: bool) -> String {
        let mut out = String::new();
        let mut rest = value;
        let mut start = true;
        while let Some(c) = rest.chars().next() {
            // Quotes stop ~ from being the home folder.
            if start && at_home(rest) {
                out.push_str(if fish { "$HOME" } else { "${HOME-}" });
                rest = &rest[1..];
                start = false;
                continue;
            }
            if let Some((name, after)) = reference(rest) {
                // Quotes that end and start again part it from what follows. The
                // dash: one that isn't set is empty, also for a shell that stops at those.
                out.push_str(&if fish { format!("${name}\"\"") } else { format!("${{{name}-}}") });
                rest = after;
                start = false;
                continue;
            }
            if matches!(c, '"' | '\\' | '$') || (c == '`' && !fish) {
                out.push('\\');
            }
            out.push(c);
            start = c == ':';
            rest = &rest[c.len_utf8()..];
        }
        out
    }

    /// The names, if some use each other in a circle ("A uses B, B uses A"):
    /// none of them could come first. Using itself is fine, as PATH does.
    fn circle(vars: &[Var]) -> Option<Vec<String>> {
        let uses = |name: &str| -> Vec<String> {
            let found = vars.iter().find(|v| v.name == name).map(|v| refers(&v.value)).unwrap_or_default();
            found.into_iter().filter(|n| n != name && vars.iter().any(|v| v.name == *n)).collect()
        };
        fn follow(at: &str, path: &mut Vec<String>, done: &mut Vec<String>, uses: &dyn Fn(&str) -> Vec<String>) -> bool {
            if let Some(i) = path.iter().position(|p| p == at) {
                path.drain(..i);
                return true;
            }
            if done.iter().any(|d| d == at) {
                return false;
            }
            path.push(at.to_string());
            if uses(at).iter().any(|n| follow(n, path, done, uses)) {
                return true;
            }
            done.extend(path.pop());
            false
        }
        let (mut path, mut done) = (Vec::new(), Vec::new());
        vars.iter().any(|v| follow(&v.name, &mut path, &mut done, &uses)).then_some(path)
    }

    /// One that uses another comes after it.
    fn in_order(vars: &[Var]) -> Vec<Var> {
        let mut left: Vec<Var> = vars.to_vec();
        let mut out = Vec::new();
        while !left.is_empty() {
            let ready = left.iter().position(|v| !refers(&v.value).iter().any(|n| *n != v.name && left.iter().any(|o| o.name == *n)));
            // (Two that use each other, from before `circle`: as they come.)
            out.push(left.remove(ready.unwrap_or(0)));
        }
        out
    }

    /// What Aru reads back: the value as typed, kept in a comment so nothing
    /// is lost in the quoting.
    const KEPT: &str = "#= ";

    pub fn files(vars: &[Var]) -> (String, String) {
        let vars = in_order(vars);
        let kept: String = vars.iter().map(|v| format!("{KEPT}{}={}\n", v.name, v.value)).collect();
        // A terminal inside a terminal has them already: adding to PATH twice
        // would make it longer each time.
        let id = crate::tools::hosts_file::stamp(&kept);
        let top = "# Made by Aru (Tools > Environment variables). Change them there: this file is written again.\n";
        let mut sh = format!("{top}{kept}[ \"${{ARU_ENV-}}\" = {id} ] && return 0\nexport ARU_ENV={id}\n");
        let mut fish = format!("{top}{kept}test \"$ARU_ENV\" = {id}; and return 0\nset -gx ARU_ENV {id}\n");
        for v in &vars {
            sh.push_str(&format!("export {}=\"{}\"\n", v.name, escaped(&v.value, false)));
            fish.push_str(&format!("set -gx {} \"{}\"\n", v.name, escaped(&v.value, true)));
        }
        (sh, fish)
    }

    pub fn read(at: &Place) -> Result<Vec<Var>, String> {
        let text = match std::fs::read_to_string(at.sh()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.to_string()),
        };
        let mut vars: Vec<Var> = text
            .lines()
            .filter_map(|l| l.strip_prefix(KEPT)?.split_once('='))
            .map(|(name, value)| Var { name: name.into(), value: value.into(), expand: false })
            .collect();
        vars.sort_by_key(|v| v.name.to_lowercase());
        Ok(vars)
    }

    /// Whole or not at all: a terminal may open right now. Only for you, as
    /// people keep keys in variables. The new one starts under a name nothing
    /// else has.
    fn replace(path: &Path, text: &str) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let new = path.with_file_name(format!(".aru-{:016x}.new", rand::random::<u64>()));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?;
        let done = f.write_all(text.as_bytes()).and_then(|_| std::fs::rename(&new, path));
        if done.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        done
    }

    /// All of it, or (as far as the disk allows) the variables there were.
    pub fn write(at: &Place, vars: &[Var]) -> Result<(), String> {
        let was = [at.fish(), at.sh()].map(|p| (std::fs::read_to_string(&p).ok(), p));
        let done = write_all(at, vars);
        if done.is_err() {
            for (text, path) in &was {
                let _ = match text {
                    Some(t) => replace(path, t),
                    None => std::fs::remove_file(path),
                };
            }
        }
        done
    }

    fn write_all(at: &Place, vars: &[Var]) -> Result<(), String> {
        let (sh, fish) = files(vars);
        let on = !vars.is_empty();
        if on {
            std::fs::create_dir_all(at.config.join("aru")).map_err(|e| e.to_string())?;
            // (The one Aru reads back comes last.)
            for (path, text) in [(at.fish(), fish), (at.sh(), sh)] {
                replace(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        for (path, make, block) in at.readers(!on) {
            if on && !make && !path.exists() {
                continue;
            }
            // An empty file can be somebody's own (an empty .bash_profile keeps
            // bash from reading .profile), so Aru notes in its block which it made.
            let made = match std::fs::read(&path) {
                Ok(text) => text.windows(MADE.len()).any(|w| w == MADE.as_bytes()),
                Err(_) => std::fs::symlink_metadata(&path).is_err(),
            };
            let block = if made { block.replacen('\n', &format!("\n{MADE}\n"), 1) } else { block };
            update_marked(&path, on, &block, MARKS).map_err(|e| format!("{}: {e}", path.display()))?;
            if !on && made && std::fs::metadata(&path).is_ok_and(|m| m.len() == 0) {
                let _ = std::fs::remove_file(&path);
            }
        }
        if !on {
            let _ = std::fs::remove_file(at.sh());
            let _ = std::fs::remove_file(at.fish());
            let _ = std::fs::remove_dir(at.config.join("aru"));
        }
        Ok(())
    }

    pub fn set(at: &Place, old_name: Option<&str>, var: Option<Var>, log_dir: &Path) -> Result<(), String> {
        let was = read(at)?;
        let find = |n: &str| was.iter().find(|v| v.name == n).cloned();
        let mut now = was.clone();
        let mut changes = Vec::new();
        let at_time = chrono::Utc::now().timestamp_millis();
        let mut log = |name: &str, old: Option<Var>, new: Option<Var>| changes.push(Change { at: at_time, scope: "user".into(), name: name.into(), old, new });
        if let Some(v) = &var {
            valid(v)?;
            if old_name.is_some_and(|o| o != v.name) && find(&v.name).is_some() {
                return Err(format!("There's already a variable called {}", v.name));
            }
        }
        if let Some(o) = old_name.filter(|o| var.as_ref().is_none_or(|v| v.name != **o)) {
            now.retain(|v| v.name != o);
            log(o, find(o), None);
        }
        if let Some(v) = var {
            now.retain(|x| x.name != v.name);
            now.push(Var { expand: false, ..v.clone() });
            log(&v.name.clone(), find(&v.name), Some(v));
        }
        // (Older ones that go round already can still be changed one by one.)
        if let Some(names) = circle(&now).filter(|_| circle(&was).is_none()) {
            return Err(format!("{} use each other, so none of them would get a value", names.join(" and ")));
        }
        write(at, &now)?;
        for c in &changes {
            log_change(log_dir, c);
        }
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use super::Var;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WPARAM};
    use windows::Win32::System::Registry::*;
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn write_user(old_name: Option<&str>, var: Option<&Var>) -> Result<(), String> {
        let mut key = HKEY::default();
        unsafe {
            let r = RegOpenKeyExW(HKEY_CURRENT_USER, w!("Environment"), Some(0), KEY_SET_VALUE, &mut key);
            if r != ERROR_SUCCESS {
                return Err(format!("Couldn't open your environment settings ({})", r.0));
            }
            let result = (|| {
                if let Some(v) = var {
                    let n = wide(&v.name);
                    let data: Vec<u8> = wide(&v.value).iter().flat_map(|w| w.to_le_bytes()).collect();
                    let kind = if v.expand { REG_EXPAND_SZ } else { REG_SZ };
                    let r = RegSetValueExW(key, PCWSTR(n.as_ptr()), Some(0), kind, Some(&data));
                    if r != ERROR_SUCCESS {
                        return Err(format!("Couldn't save {} ({})", v.name, r.0));
                    }
                }
                // After the new name is saved, so a failed rename loses nothing.
                if let Some(o) = old_name {
                    if var.map(|v| !v.name.eq_ignore_ascii_case(o)).unwrap_or(true) {
                        let n = wide(o);
                        let r = RegDeleteValueW(key, PCWSTR(n.as_ptr()));
                        if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
                            return Err(format!("Couldn't remove {o} ({})", r.0));
                        }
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
            let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(env.as_ptr() as isize), SMTO_ABORTIFHUNG, 2000, None);
        }
    }
}

// ------------------------------------------------------------------ UI calls

fn arg<T: serde::de::DeserializeOwned>(args: &serde_json::Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(serde_json::Value::Null)).map_err(|e| format!("{key}: {e}"))
}

fn json<T: serde::Serialize>(v: T) -> Result<serde_json::Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

#[allow(dead_code)]
fn data_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    use tauri::Manager;
    app.state::<crate::AppState>().data_dir.clone()
}

fn same_name(a: &str, b: &str) -> bool {
    if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b }
}

fn may_change(app: &tauri::AppHandle, changes: &[crate::picked::Change]) -> Result<(), String> {
    let now = list()?.user;
    let was = changes.iter().map(|(n, _)| (n.clone(), now.iter().find(|v| same_name(&v.name, n)).map(|v| v.value.clone()))).collect();
    crate::picked::may_change_env(app, changes, was)
}

pub fn call(app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    let log = data_dir(app).join("backups");
    match action {
        "list" => json(list()?),
        "set" => {
            let scope: String = arg(&args, "scope")?;
            if scope != "user" && scope != "system" {
                return Err("unknown scope".into());
            }
            let (old, var) = (arg::<Option<String>>(&args, "old_name")?, arg::<Option<Var>>(&args, "var")?);
            // Windows asks by itself for the system's.
            if scope == "user" {
                let mut changes: Vec<crate::picked::Change> = old.iter().filter(|o| var.as_ref().is_none_or(|v| !same_name(&v.name, o))).map(|o| (o.clone(), None)).collect();
                changes.extend(var.iter().map(|v| (v.name.clone(), Some(v.value.clone()))));
                may_change(app, &changes)?;
            }
            json(set(&scope, old.as_deref(), var, &log)?)
        }
        // A profile changes several, one by one: ask once, for all of them.
        "ask" => json(may_change(app, &arg::<Vec<crate::picked::Change>>(&args, "changes")?)?),
        "history" => json(history(&log, 30)),
        _ => Err(super::unknown("env-vars", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn private_data_and_backups() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let parent = std::env::temp_dir().join(format!("aru-modes-{:016x}", rand::random::<u64>()));
        let data = parent.join("aru");
        let backups = data.join("backups");
        let log = backups.join("env-changes.jsonl");
        let change = Change { at: 0, scope: "user".into(), name: "ARU_TEST".into(), old: None, new: None };
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        fs::create_dir(&parent).unwrap();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir(&data).unwrap();
        for existing in [false, true] {
            if existing {
                for dir in [&data, &backups] {
                    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
                }
                fs::set_permissions(&log, fs::Permissions::from_mode(0o644)).unwrap();
            }
            crate::private_data_folder(&data);
            log_change(&backups, &change);
            assert_eq!((mode(&parent), mode(&data), mode(&backups), mode(&log)), (0o755, 0o700, 0o700, 0o600));
        }
        assert_eq!(fs::read_to_string(log).unwrap().lines().count(), 2);
        fs::remove_dir_all(parent).unwrap();
    }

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

    /// Writes them to a home of its own, then asks each shell that's here,
    /// as a terminal would open it, what it got.
    #[cfg(not(windows))]
    #[test]
    fn real_shells_get_the_variables() {
        use super::unix::*;
        fn has(cmd: &str) -> bool {
            std::process::Command::new(cmd).args(["-c", "exit 0"]).output().is_ok()
        }
        let home = std::env::temp_dir().join(format!("aru env's test {}", rand::random::<u32>()));
        std::fs::create_dir_all(&home).unwrap();
        let mine = "alias ll='ls -l'\n";
        for f in [".bashrc", ".zshrc"] {
            std::fs::write(home.join(f), mine).unwrap();
        }
        let at = Place { home: home.clone(), config: home.join(".config"), zsh: home.clone(), has };
        let var = |n: &str, v: &str| Some(Var { name: n.into(), value: v.into(), expand: false });
        let log = home.join("log");
        let odd = r#"5$ "a" `date` $(date) \n 'b' %x% $9 é"#;
        set(&at, None, var("ARU_ODD", odd), &log).unwrap();
        set(&at, None, var("ARU_BIN", "$ARU_ROOT/bin"), &log).unwrap();
        set(&at, None, var("ARU_ROOT", "~/tools"), &log).unwrap();
        set(&at, None, var("PATH", "${ARU_BIN}:$PATH:~/last"), &log).unwrap();
        assert!(set(&at, None, var("PATH", "/usr/bin"), &log).is_err());
        assert!(set(&at, None, var("A-B", "1"), &log).is_err());
        assert!(set(&at, None, var("ARU_ENV", "mine"), &log).is_err(), "Aru's own");
        assert!(set(&at, None, var("ARU_LOOP", "$ARU_LOOP:x"), &log).is_ok_and(|_| set(&at, Some("ARU_LOOP"), None, &log).is_ok()), "itself is fine");
        assert_eq!(set(&at, Some("ARU_ROOT"), var("ARU_ROOT", "$ARU_BIN/up"), &log), Err("ARU_BIN and ARU_ROOT use each other, so none of them would get a value".into()));
        assert_eq!(read(&at).unwrap().iter().find(|v| v.name == "ARU_ODD").unwrap().value, odd);

        let h = home.to_string_lossy().into_owned();
        let ask = r#"printf '%s\n' "$ARU_ODD" "$ARU_BIN" "$PATH""#;
        let mut asked = 0;
        for (shell, how) in [("bash", "-ic"), ("bash", "-lc"), ("zsh", "-ic"), ("zsh", "-lc"), ("fish", "-c"), ("dash", ". ~/.profile; ")] {
            if !has(shell) {
                continue;
            }
            // The second time inside the first: the same again, not added twice.
            for nested in [false, true] {
                let mut c = std::process::Command::new(shell);
                let script = if nested { format!("export ARU_ASK='{}'; exec {shell} {how} \"$ARU_ASK\"", ask.replace('\'', "'\\''")) } else { ask.into() };
                if how.starts_with('-') {
                    if nested && shell == "fish" {
                        continue;
                    }
                    c.args([how, &script]);
                } else if nested {
                    continue;
                } else {
                    c.args(["-c", &format!("{how}{ask}")]);
                }
                let out = c.env("HOME", &home).env_remove("ZDOTDIR").env_remove("XDG_CONFIG_HOME").env_remove("ARU_ENV").output().unwrap();
                let text = String::from_utf8_lossy(&out.stdout).into_owned();
                let got: Vec<&str> = text.lines().rev().take(3).collect();
                let note = format!("{shell} {how} nested {nested}: {text} {}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(got.len(), 3, "{note}");
                assert_eq!(got[2], odd, "{note}");
                assert_eq!(got[1], format!("{h}/tools/bin"), "{note}");
                assert_eq!(got[0].matches(&format!("{h}/tools/bin")).count(), 1, "{note}");
                assert!(got[0].contains(&format!(":{h}/last")), "{note}");
                asked += 1;
            }
        }
        assert!(asked >= 2, "no shell here to ask");

        // With the last one gone, everything is as it was.
        for v in read(&at).unwrap() {
            set(&at, Some(&v.name), None, &log).unwrap();
        }
        assert_eq!(std::fs::read_to_string(home.join(".bashrc")).unwrap(), mine);
        assert!(!home.join(".profile").exists() && !home.join(".config/aru").exists());
        assert_eq!(history(&log, 50).len(), 10);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(not(windows))]
    #[test]
    fn files_aru_did_not_make_stay() {
        use super::unix::*;
        let home = std::env::temp_dir().join(format!("aru-env-files-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(home.join(".config/aru")).unwrap();
        let at = Place { home: home.clone(), config: home.join(".config"), zsh: home.clone(), has: |c| c == "zsh" };
        let var = |v: &str| Some(Var { name: "ARU_X".into(), value: v.into(), expand: false });
        let log = home.join("log");
        // One was empty before Aru, one becomes that in the meantime.
        std::fs::write(home.join(".zshrc"), "").unwrap();
        std::fs::write(home.join(".config/aru/env.new"), "mine").unwrap();
        set(&at, None, var("1"), &log).unwrap();
        set(&at, Some("ARU_X"), var("2"), &log).unwrap();
        std::fs::write(home.join(".bash_profile"), "").unwrap();
        assert!(home.join(".profile").exists() && home.join(".zprofile").exists());
        set(&at, Some("ARU_X"), None, &log).unwrap();
        for f in [".zshrc", ".bash_profile"] {
            assert_eq!(std::fs::read_to_string(home.join(f)).as_deref().ok(), Some(""), "{f}");
        }
        assert!(!home.join(".profile").exists() && !home.join(".zprofile").exists(), "Aru's own go");
        let left: Vec<_> = std::fs::read_dir(home.join(".config/aru")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["env.new"]);
        assert_eq!(std::fs::read_to_string(home.join(".config/aru/env.new")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(not(windows))]
    #[test]
    fn failed_saves_strict_shells_and_shells_that_left() {
        use super::unix::*;
        let home = std::env::temp_dir().join(format!("aru-env-more-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&home).unwrap();
        let mut at = Place { home: home.clone(), config: home.join(".config"), zsh: home.clone(), has: |_| true };
        let var = |n: &str, v: &str| Some(Var { name: n.into(), value: v.into(), expand: false });
        let log = home.join("log");
        assert!(set(&at, None, var("UID", "123"), &log).unwrap_err().contains("itself"));
        // The first folder of PATH must stay whole.
        for bad in ["/extra$PATH", "${PATH}extra:/x", "$PATH2:/x"] {
            assert!(set(&at, None, var("PATH", bad), &log).is_err(), "{bad}");
        }
        set(&at, None, var("ARU_DIR", "~/bin"), &log).unwrap();
        set(&at, None, var("HOME", "/changed"), &log).unwrap();
        set(&at, None, var("ARU_OPT", "$ARU_MISSING/foo"), &log).unwrap();
        // ~ is the new home, and a name that isn't set doesn't stop a strict shell.
        let script = format!(". '{}'; echo \"$ARU_DIR $ARU_OPT\"", home.join(".config/aru/env.sh").display());
        let out = std::process::Command::new("bash").args(["--noprofile", "--norc", "-euc", &script]).env_remove("ARU_ENV").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "/changed/bin /foo\n", "{}", String::from_utf8_lossy(&out.stderr));

        // A save that fails anywhere leaves both files as they were.
        let both = || ["env.sh", "env.fish"].map(|f| std::fs::read_to_string(home.join(".config/aru").join(f)).unwrap());
        let before = both();
        let zshrc = std::fs::read(home.join(".zshrc")).unwrap();
        std::fs::remove_file(home.join(".zshrc")).unwrap();
        std::fs::create_dir(home.join(".zshrc")).unwrap();
        assert!(set(&at, None, var("ARU_NEW", "1"), &log).is_err());
        assert_eq!(both(), before);
        std::fs::remove_dir(home.join(".zshrc")).unwrap();
        std::fs::write(home.join(".zshrc"), zshrc).unwrap();

        // Off cleans up after a shell that isn't found any more, too.
        at.has = |_| false;
        for v in read(&at).unwrap() {
            set(&at, Some(&v.name), None, &log).unwrap();
        }
        for f in [".zshrc", ".zprofile", ".profile", ".config/fish/config.fish", ".config/aru"] {
            assert!(!home.join(f).exists(), "{f}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(windows)]
    #[test]
    fn user_variable_round_trip() {
        let dir = std::env::temp_dir().join("aru-env-test");
        let name = format!("ARU_TEST_{}", std::process::id());
        set("user", None, Some(Var { name: name.clone(), value: "%TEMP%\\x;C:\\y".into(), expand: true }), &dir).unwrap();
        let v = list().unwrap();
        let got = v.user.iter().find(|x| x.name == name).expect("written");
        assert!(got.expand);
        assert_eq!(got.value, "%TEMP%\\x;C:\\y");
        let renamed = format!("{name}_B");
        set("user", Some(&name), Some(Var { name: renamed.clone(), value: "1".into(), expand: false }), &dir).unwrap();
        let v = list().unwrap();
        assert!(v.user.iter().all(|x| x.name != name));
        assert!(v.user.iter().any(|x| x.name == renamed && !x.expand));
        set("user", Some(&renamed), None, &dir).unwrap();
        assert!(list().unwrap().user.iter().all(|x| x.name != renamed));
        assert!(history(&dir, 10).len() >= 3);
        assert!(!list().unwrap().system.is_empty(), "system variables readable");
    }
}
