//! Hosts file editor: parse into entries (address, names, comment, on/off)
//! while keeping every other line exactly as it was, and write it back with
//! administrator rights, keeping a backup of the old file.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Line {
    /// `[#] address name [name...] [# comment]`
    Entry { enabled: bool, address: String, names: Vec<String>, comment: String },
    /// Comments, blank lines, anything else: kept as written.
    Raw { text: String },
}

#[derive(Serialize, Clone, Debug)]
pub struct HostsFile {
    pub path: String,
    pub lines: Vec<Line>,
    /// Fingerprint of what was read, so a save can tell the file changed meanwhile.
    pub stamp: String,
}

pub fn path() -> PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        PathBuf::from(root).join("System32\\drivers\\etc\\hosts")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/etc/hosts")
    }
}

fn parse_entry(body: &str, enabled: bool) -> Option<Line> {
    let (main, comment) = match body.find('#') {
        Some(i) => (&body[..i], body[i + 1..].trim()),
        None => (body, ""),
    };
    let mut parts = main.split_whitespace();
    let address = parts.next()?;
    address.parse::<IpAddr>().ok()?;
    let names: Vec<String> = parts.map(str::to_string).collect();
    if names.is_empty() || !names.iter().all(|n| valid_name(n)) {
        return None;
    }
    Some(Line::Entry { enabled, address: address.to_string(), names, comment: comment.to_string() })
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 253
        && n.split('.').all(|l| !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

pub fn parse(text: &str) -> Vec<Line> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = Vec::new();
    for raw in text.lines() {
        let t = raw.trim();
        let parsed = if let Some(rest) = t.strip_prefix('#') {
            parse_entry(rest.trim_start(), false)
        } else if !t.is_empty() {
            parse_entry(t, true)
        } else {
            None
        };
        out.push(parsed.unwrap_or_else(|| Line::Raw { text: raw.to_string() }));
    }
    // Drop the one empty line `lines()` leaves when the file ends in a newline? It doesn't; nothing to do.
    out
}

pub fn render(lines: &[Line], crlf: bool) -> String {
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut s = String::new();
    for l in lines {
        match l {
            Line::Raw { text } => s.push_str(text),
            Line::Entry { enabled, address, names, comment } => {
                if !enabled {
                    s.push_str("# ");
                }
                s.push_str(address);
                // Line up names like the stock file does.
                let pad = 16usize.saturating_sub(address.len()).max(1);
                s.push_str(&" ".repeat(pad));
                s.push_str(&names.join(" "));
                if !comment.is_empty() {
                    s.push_str(" # ");
                    s.push_str(comment);
                }
            }
        }
        s.push_str(nl);
    }
    s
}

/// Every entry must be a real address and real host names.
pub fn check(lines: &[Line]) -> Result<(), String> {
    for l in lines {
        if let Line::Entry { address, names, comment, .. } = l {
            if address.trim().parse::<IpAddr>().is_err() {
                return Err(format!("\"{address}\" isn't an IP address (for example 127.0.0.1 or ::1)"));
            }
            if names.is_empty() {
                return Err(format!("{address} needs at least one host name"));
            }
            if let Some(bad) = names.iter().find(|n| !valid_name(n)) {
                return Err(format!("\"{bad}\" isn't a valid host name"));
            }
            if comment.contains('\n') || comment.contains('\r') {
                return Err("Comments must be on one line".into());
            }
        }
        if let Line::Raw { text } = l {
            if text.contains('\n') || text.contains('\r') {
                return Err("A line can't contain a line break".into());
            }
        }
    }
    Ok(())
}

pub fn stamp(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(text.as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn read() -> Result<HostsFile, String> {
    let p = path();
    let text = std::fs::read_to_string(&p).map_err(|e| format!("Couldn't read {}: {e}", p.display()))?;
    Ok(HostsFile { path: p.to_string_lossy().into_owned(), lines: parse(&text), stamp: stamp(&text) })
}

/// Save, asking for administrator rights if needed. `backup_dir` gets a copy
/// of the file as it was. Returns the new stamp.
pub fn save(lines: &[Line], expected_stamp: &str, backup_dir: &Path) -> Result<String, String> {
    check(lines)?;
    let p = path();
    let old = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    if stamp(&old) != expected_stamp {
        return Err("The hosts file was changed by something else since you opened it. Reload and try again.".into());
    }
    let crlf = old.contains("\r\n") || (cfg!(windows) && !old.contains('\n'));
    let new = render(lines, crlf);
    if new == old {
        return Ok(stamp(&old));
    }
    std::fs::create_dir_all(backup_dir).map_err(|e| e.to_string())?;
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    std::fs::write(backup_path(backup_dir, &ts), &old).map_err(|e| e.to_string())?;
    prune_backups(backup_dir, 20);

    if std::fs::write(&p, &new).is_err() {
        let tmp = super::temp_path("hosts", "txt");
        std::fs::write(&tmp, &new).map_err(|e| e.to_string())?;
        let r = write_as_admin(&tmp, &p, &new);
        let _ = std::fs::remove_file(&tmp);
        r?;
    } else {
        flush_dns();
    }
    let now = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    if now != new {
        return Err("Saved, but the file doesn't read back the same. Something else may be guarding it (some antivirus apps lock the hosts file).".into());
    }
    Ok(stamp(&now))
}

fn backup_path(dir: &Path, stamp: &str) -> PathBuf {
    let mut path = dir.join(format!("hosts-{stamp}.bak"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("hosts-{stamp}-{n}.bak"));
        n += 1;
    }
    path
}

fn prune_backups(dir: &Path, keep: usize) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().map(|n| n.to_string_lossy().starts_with("hosts-")).unwrap_or(false))
        .collect();
    files.sort();
    while files.len() > keep {
        let _ = std::fs::remove_file(files.remove(0));
    }
}

#[cfg(windows)]
fn write_as_admin(tmp: &Path, dest: &Path, text: &str) -> Result<(), String> {
    let held = elevate::hold(tmp, text.as_bytes())?;
    elevate::run("cmd.exe", &copy_args(&held.path, dest)?)
}

#[cfg(windows)]
fn copy_args(tmp: &Path, dest: &Path) -> Result<String, String> {
    use self::elevate::quote_cmd;
    Ok(format!(
        "/d /c copy /y {} {} >nul && {} /flushdns >nul",
        quote_cmd(&tmp.to_string_lossy())?,
        quote_cmd(&dest.to_string_lossy())?,
        quote_cmd(&elevate::system("ipconfig.exe").to_string_lossy())?
    ))
}

#[cfg(target_os = "macos")]
fn write_as_admin(tmp: &Path, dest: &Path, text: &str) -> Result<(), String> {
    elevate::run_shell(&format!("{} && {{ /usr/bin/dscacheutil -flushcache; /usr/bin/killall -HUP mDNSResponder; true; }}", elevate::copy_script(tmp, dest, text.as_bytes())))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn write_as_admin(tmp: &Path, dest: &Path, text: &str) -> Result<(), String> {
    if std::fs::canonicalize(dest).is_ok_and(|p| p.starts_with("/nix/store")) {
        return Err("NixOS makes this file itself. Change networking.hosts in your configuration instead.".into());
    }
    elevate::run("sh", &["-c", &elevate::copy_script(tmp, dest, text.as_bytes())])
}

fn flush_dns() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("ipconfig").arg("/flushdns").creation_flags(0x0800_0000).output();
    }
}


/// Run one program as administrator (UAC on Windows, the admin password on a
/// Mac and on Linux).
pub mod elevate {
    // Run one program as administrator, for the few file tools that change
    // machine-wide settings (hosts file, system environment variables, .reg
    // import). Windows shows its UAC prompt; a Mac asks for the admin password.
    // Returns Ok(()) only if the program ran and exited with 0.
    //
    // What the program reads must be what Aru wrote, however long the prompt
    // stays open: use `hold` on Windows and `copy_script` elsewhere.

    /// A program of Windows by its whole path, so nothing else of that name runs.
    #[cfg(windows)]
    pub fn system(program: &str) -> std::path::PathBuf {
        use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetWindowsDirectoryW};
        let mut buf = [0u16; 260];
        // Registry Editor is one folder up from the others.
        let n = unsafe { if program == "regedit.exe" { GetWindowsDirectoryW(Some(&mut buf)) } else { GetSystemDirectoryW(Some(&mut buf)) } } as usize;
        std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())])).join(program)
    }

    /// A file nothing can change, replace or move while this is around.
    #[cfg(windows)]
    pub struct Held {
        pub path: std::path::PathBuf,
        _file: std::fs::File,
    }

    /// Hold the file Aru just wrote, once it's sure to have these bytes.
    #[cfg(windows)]
    pub fn hold(path: &std::path::Path, bytes: &[u8]) -> Result<Held, String> {
        use std::io::Read;
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let mut file = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).map_err(|e| e.to_string())?;
        let mut now = Vec::new();
        file.read_to_end(&mut now).map_err(|e| e.to_string())?;
        if now != bytes {
            return Err(CHANGED.into());
        }
        // Past any links on the way, which could be pointed elsewhere.
        let whole = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
        let whole = whole.to_string_lossy();
        // Older programs don't take the \\?\ in front.
        let plain = whole.strip_prefix(r"\\?\UNC\").map(|p| format!(r"\\{p}")).or_else(|| whole.strip_prefix(r"\\?\").map(str::to_string));
        Ok(Held { path: plain.unwrap_or_else(|| whole.to_string()).into(), _file: file })
    }

    const CHANGED: &str = "Something changed the file before it could be saved, so nothing was done. Try again.";

    /// For `sh`, as administrator: put `bytes`, which Aru wrote to `from`,
    /// into `to`. It takes a copy only the administrator can touch, and uses
    /// that only if it's right. Writing into `to` keeps its owner and rights.
    #[cfg(unix)]
    pub fn copy_script(from: &std::path::Path, to: &std::path::Path, bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        let sum: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
        let tool = if cfg!(target_os = "macos") { "/usr/bin/env -i /usr/bin/shasum -a 256" } else { "sha256sum" };
        format!(
            "PATH=/usr/bin:/bin:/usr/sbin:/sbin:/run/current-system/sw/bin; export PATH; umask 077; t=$(mktemp /tmp/.aru-XXXXXXXXXX) || exit 1; trap 'rm -f \"$t\"' EXIT; \
             cat {} > \"$t\" || exit 1; [ \"$({tool} < \"$t\" | cut -c1-64)\" = {sum} ] || {{ echo {} >&2; exit 1; }}; cat \"$t\" > {}",
            quote_sh(&from.to_string_lossy()),
            quote_sh(CHANGED),
            quote_sh(&to.to_string_lossy())
        )
    }

    #[cfg(windows)]
    fn execute(program: &str, args: &str) -> Result<windows::Win32::Foundation::HANDLE, String> {
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::ERROR_CANCELLED;
        use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW};
        use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let prog = wide(&system(program).to_string_lossy());
        let params = wide(args);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(prog.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            if let Err(e) = ShellExecuteExW(&mut info) {
                if e.code() == ERROR_CANCELLED.to_hresult() {
                    return Err("Cancelled: Windows needs your OK to change this".into());
                }
                return Err(format!("Couldn't ask for administrator rights: {}", e.message()));
            }
            if info.hProcess.is_invalid() {
                return Err("Couldn't start the administrator step".into());
            }
            Ok(info.hProcess)
        }
    }

    #[cfg(windows)]
    pub fn run(program: &str, args: &str) -> Result<(), String> {
        use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

        let process = execute(program, args)?;
        unsafe {
            let waited = WaitForSingleObject(process, 60_000);
            let mut code = 1u32;
            let _ = GetExitCodeProcess(process, &mut code);
            let _ = CloseHandle(process);
            if waited != WAIT_OBJECT_0 {
                return Err("The administrator step took too long".into());
            }
            if code != 0 {
                return Err(format!("The administrator step failed (code {code})"));
            }
        }
        Ok(())
    }

    /// Start an elevated program without waiting for it to exit. Used for
    /// programs such as Registry Editor that stay open for the user.
    #[cfg(windows)]
    pub fn spawn(program: &str, args: &str) -> Result<(), String> {
        use windows::Win32::Foundation::CloseHandle;

        let process = execute(program, args)?;
        unsafe {
            let _ = CloseHandle(process);
        }
        Ok(())
    }

    /// Quote one argument for a Windows command line.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn quote_win(arg: &str) -> String {
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            return arg.to_string();
        }
        // A backslash before the closing quote would escape it.
        let tail = arg.len() - arg.trim_end_matches('\\').len();
        format!("\"{}{}\"", arg.replace('"', "\\\""), "\\".repeat(tail))
    }

    /// Quote one path for a cmd.exe command, where & and ( matter unless
    /// quoted and %NAME% is filled in even when it is.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn quote_cmd(path: &str) -> Result<String, String> {
        if path.contains(['"', '\r', '\n']) || path.matches('%').count() > 1 {
            return Err(format!("Windows can't safely use this path as administrator: {path}"));
        }
        Ok(format!("\"{path}\""))
    }

    /// Quote one argument for /bin/sh.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn quote_sh(arg: &str) -> String {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }

    #[cfg(target_os = "macos")]
    pub fn run_shell(script: &str) -> Result<(), String> {
        // AppleScript string: escape backslashes and quotes.
        let esc = script.replace('\\', "\\\\").replace('"', "\\\"");
        let out = std::process::Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(format!("do shell script \"{esc}\" with administrator privileges"))
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr);
        if err.contains("-128") {
            return Err("Cancelled: your Mac needs your password to change this".into());
        }
        Err(err.trim().to_string())
    }

    /// polkit's own password window, which the desktop shows.
    #[cfg(target_os = "linux")]
    pub fn run(program: &str, args: &[&str]) -> Result<(), String> {
        use crate::system::linux::{command, has};
        if !has("pkexec") {
            return Err("Changing this needs pkexec (part of polkit), which isn't installed".into());
        }
        // A whole path, so nothing else of that name is run as root.
        let whole = ["/usr/bin", "/bin", "/run/current-system/sw/bin"].iter().map(|d| std::path::Path::new(d).join(program)).find(|p| p.exists());
        let out = command("pkexec").arg("--disable-internal-agent").arg(whole.ok_or_else(|| format!("{program} isn't installed"))?).args(args).output();
        let out = out.map_err(|e| e.to_string())?;
        let err = String::from_utf8_lossy(&out.stderr);
        match out.status.code() {
            Some(0) => Ok(()),
            Some(126) => Err("Cancelled: this needs your password".into()),
            Some(127) => Err("Your desktop didn't show its password window. Start a polkit agent (such as lxpolkit or polkit-gnome) and try again.".into()),
            _ => Err(err.trim().to_string()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The administrator step, run as yourself.
        #[cfg(unix)]
        #[test]
        fn only_what_aru_wrote_is_copied() {
            use std::os::unix::fs::PermissionsExt;
            let dir = std::env::temp_dir().join(format!("aru it's {:x}", rand::random::<u64>()));
            std::fs::create_dir_all(&dir).unwrap();
            let (from, to) = (dir.join("new"), dir.join("hosts"));
            std::fs::write(&from, "127.0.0.1 a\n").unwrap();
            std::fs::write(&to, "old").unwrap();
            std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o644)).unwrap();
            let script = copy_script(&from, &to, b"127.0.0.1 a\n");
            let run = || std::process::Command::new("/bin/sh").arg("-c").arg(&script).output().unwrap();
            assert!(run().status.success());
            assert_eq!(std::fs::read_to_string(&to).unwrap(), "127.0.0.1 a\n");
            assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o644);
            std::fs::write(&from, "10.0.0.1 a\n").unwrap();
            let out = run();
            assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("nothing was done"));
            assert_eq!(std::fs::read_to_string(&to).unwrap(), "127.0.0.1 a\n");
            std::fs::remove_dir_all(&dir).unwrap();
        }

        #[cfg(windows)]
        #[test]
        fn a_held_file_stays_as_it_is() {
            let dir = std::env::temp_dir().join(format!("aru held {:x}", rand::random::<u64>()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("new.txt");
            std::fs::write(&path, "right").unwrap();
            assert!(hold(&path, b"wrong").is_err());
            let held = hold(&path, b"right").unwrap();
            assert!(std::fs::write(&path, "other").is_err());
            assert!(std::fs::remove_file(&path).is_err());
            assert!(std::fs::rename(&path, dir.join("b.txt")).is_err());
            assert!(std::fs::rename(&dir, dir.with_extension("b")).is_err());
            assert_eq!(std::fs::read_to_string(&held.path).unwrap(), "right");
            drop(held);
            std::fs::remove_dir_all(&dir).unwrap();
            assert!(system("reg.exe").exists() && system("regedit.exe").exists());
        }
        #[test]
        fn quoting() {
            assert_eq!(quote_win("C:\\a.txt"), "C:\\a.txt");
            assert_eq!(quote_win("C:\\a b.txt"), "\"C:\\a b.txt\"");
            assert_eq!(quote_win("C:\\a b\\"), "\"C:\\a b\\\\\"");
            assert_eq!(quote_cmd("C:\\R&D\\a.txt").unwrap(), "\"C:\\R&D\\a.txt\"");
            assert!(quote_cmd("C:\\%PATH%\\a.txt").is_err());
            assert_eq!(quote_sh("it's"), "'it'\\''s'");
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

pub fn call(app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match action {
        "read" => json(read()?),
        "save" => json(save(&arg::<Vec<Line>>(&args, "lines")?, &arg::<String>(&args, "stamp")?, &data_dir(app).join("backups"))?),
        "backups" => {
            let d = data_dir(app).join("backups");
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            crate::picked::ours(&d);
            json(d.to_string_lossy().into_owned())
        }
        _ => Err(super::unknown("hosts-file", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = "# Copyright (c) 1993-2009 Microsoft Corp.\r\n#\r\n#      102.54.94.97     rhino.acme.com          # source server\r\n\r\n127.0.0.1 localhost dev.local\r\n# 10.0.0.5   nas.home   # off for now\r\n::1 localhost\r\n#not an entry here\r\n";

    #[test]
    fn round_trip_keeps_raw_lines() {
        let lines = parse(STOCK);
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0], Line::Raw { text: "# Copyright (c) 1993-2009 Microsoft Corp.".into() });
        assert!(matches!(&lines[4], Line::Entry { enabled: true, names, .. } if names == &vec!["localhost".to_string(), "dev.local".to_string()]));
        assert!(matches!(&lines[5], Line::Entry { enabled: false, address, comment, .. } if address == "10.0.0.5" && comment == "off for now"));
        assert!(matches!(&lines[7], Line::Raw { .. }));
        let out = render(&lines, true);
        assert!(out.contains("\r\n"));
        // Re-parsing the rendered file gives the same lines.
        assert_eq!(parse(&out), lines);
    }

    #[test]
    fn backups_with_the_same_timestamp_get_a_sequence() {
        let dir = std::env::temp_dir().join(format!("aru-hosts-backups-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = backup_path(&dir, "20260101-120000-123");
        std::fs::write(&first, b"x").unwrap();
        let second = backup_path(&dir, "20260101-120000-123");
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with("-1.bak"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn validation() {
        let mut lines = parse("127.0.0.1 a.test\n");
        assert!(check(&lines).is_ok());
        lines.push(Line::Entry { enabled: true, address: "999.1.1.1".into(), names: vec!["x".into()], comment: String::new() });
        assert!(check(&lines).unwrap_err().contains("isn't an IP"));
        lines.pop();
        lines.push(Line::Entry { enabled: true, address: "::1".into(), names: vec!["bad name!".into()], comment: String::new() });
        assert!(check(&lines).is_err());
        assert!(valid_name("my-site.local"));
        assert!(!valid_name("a..b"));
    }

    #[test]
    fn reads_the_real_file() {
        // Every CI machine has one; it must parse without losing a line.
        if let Ok(f) = read() {
            let text = std::fs::read_to_string(path()).unwrap();
            assert_eq!(f.lines.len(), text.strip_prefix('\u{feff}').unwrap_or(&text).lines().count());
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_admin_copy_handles_odd_folder_names() {
        use std::os::windows::process::CommandExt;
        let dir = std::env::temp_dir().join(format!("aru hosts R&D (50%) {}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("new.txt"), dir.join("hosts"));
        std::fs::write(&from, "127.0.0.1 a").unwrap();
        std::fs::write(&to, "old").unwrap();
        let held = elevate::hold(&from, b"127.0.0.1 a").unwrap();
        let ok = std::process::Command::new("cmd.exe").raw_arg(copy_args(&held.path, &to).unwrap()).status().unwrap();
        drop(held);
        assert!(ok.success());
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "127.0.0.1 a");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
