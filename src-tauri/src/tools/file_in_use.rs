//! "What's using this file?": the apps holding a file or anything inside a
//! folder open, so you can close them (or end them) before deleting, moving
//! or renaming. Windows asks the Restart Manager, the same service installers
//! use; a Mac asks `lsof`.

use std::path::Path;

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Holder {
    pub pid: u32,
    pub name: String,
    /// Path of the program, when known.
    pub exe: Option<String>,
    /// Which of the given files it holds (first few).
    pub files: Vec<String>,
    /// Windows services and critical system processes can't be ended from here.
    pub can_end: bool,
}

/// Every file to check: the paths themselves plus, for folders, the files
/// inside. At most `cap`, and whether there were more.
pub fn targets(paths: &[String], cap: usize) -> (Vec<String>, bool) {
    let inside = |p: &String| -> Box<dyn Iterator<Item = String>> {
        if Path::new(p).is_dir() {
            let files = walkdir::WalkDir::new(p).follow_links(false).into_iter().flatten().filter(|e| e.file_type().is_file());
            Box::new(files.map(|e| e.path().to_string_lossy().into_owned()))
        } else {
            Box::new(std::iter::once(p.clone()))
        }
    };
    let mut all = paths.iter().flat_map(inside);
    let out: Vec<String> = all.by_ref().take(cap).collect();
    (out, all.next().is_some())
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub holders: Vec<Holder>,
    pub checked: usize,
    /// There are more files than `checked`, which only counts so far.
    pub truncated: bool,
    /// Those weren't checked: Windows is asked file by file, while a Mac and
    /// Linux look at the whole folder.
    pub cut: bool,
    /// Why some of it may be missing.
    pub partial: Option<String>,
}

pub fn find(paths: &[String]) -> Result<Report, String> {
    if paths.is_empty() {
        return Ok(Report::default());
    }
    for p in paths {
        if !Path::new(p).exists() {
            return Err(format!("{p} isn't there any more"));
        }
    }
    let (files, truncated) = targets(paths, 5000);
    let (mut holders, partial) = imp::holders(paths, &files)?;
    let me = std::process::id();
    holders.retain(|h| h.pid != me && h.pid != 0);
    holders.sort_by_key(|h| h.name.to_lowercase());
    Ok(Report { holders, checked: files.len(), truncated, cut: truncated && cfg!(windows), partial })
}

/// Parse `lsof -F pcn` output into holders.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_lsof(out: &str) -> Vec<Holder> {
    let mut v: Vec<Holder> = Vec::new();
    for line in out.lines() {
        let (tag, rest) = match line.chars().next() {
            Some(c) => (c, &line[c.len_utf8()..]),
            None => continue,
        };
        match tag {
            'p' => {
                if let Ok(pid) = rest.parse() {
                    if let Some(i) = v.iter().position(|h| h.pid == pid) {
                        // Already seen: move it last so later 'n' lines land on it.
                        let h = v.remove(i);
                        v.push(h);
                    } else {
                        v.push(Holder { pid, name: String::new(), exe: None, files: vec![], can_end: true });
                    }
                }
            }
            'c' => {
                if let Some(h) = v.last_mut() {
                    h.name = rest.to_string();
                }
            }
            'n' => {
                if let Some(h) = v.last_mut() {
                    if h.files.len() < 20 && !h.files.iter().any(|f| f == rest) {
                        h.files.push(rest.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    v
}

/// What `lsof` found, and why some of it may be missing. It ends with 1 both
/// when nothing has the files open and when it couldn't look, so what it
/// complains about tells the two apart.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn lsof_found(code: Option<i32>, out: &str, err: &str) -> Result<(Vec<Holder>, Option<String>), String> {
    let found = parse_lsof(out);
    let why = err.lines().map(str::trim).find(|l| !l.is_empty() && !l.contains("WARNING")).map(|l| l.trim_start_matches("lsof: ").to_string());
    match (code, why) {
        (Some(0), _) | (Some(1), None) => Ok((found, None)),
        (_, why) => {
            let why = why.unwrap_or_else(|| "it stopped early".into());
            if found.is_empty() { Err(format!("Your Mac couldn't check this: {why}")) } else { Ok((found, Some(why))) }
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::Holder;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR};
    use windows::Win32::System::RestartManager::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn holders_of(files: &[String]) -> Result<Vec<(u32, String, bool)>, String> {
        unsafe {
            let mut session = 0u32;
            let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
            let r = RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr()));
            if r != ERROR_SUCCESS {
                return Err(format!("Windows couldn't check this file ({})", r.0));
            }
            let result = (|| {
                let wides: Vec<Vec<u16>> = files.iter().map(|f| wide(f)).collect();
                let ptrs: Vec<PCWSTR> = wides.iter().map(|w| PCWSTR(w.as_ptr())).collect();
                let r = RmRegisterResources(session, Some(&ptrs), None, None);
                if r != ERROR_SUCCESS {
                    return Err(format!("Windows couldn't check these files ({})", r.0));
                }
                let mut infos: Vec<RM_PROCESS_INFO> = vec![RM_PROCESS_INFO::default(); 16];
                for _ in 0..4 {
                    let mut needed = 0u32;
                    let mut count = infos.len() as u32;
                    let mut reasons = 0u32;
                    let r: WIN32_ERROR = RmGetList(session, &mut needed, &mut count, Some(infos.as_mut_ptr()), &mut reasons);
                    if r == ERROR_MORE_DATA {
                        infos = vec![RM_PROCESS_INFO::default(); needed as usize + 8];
                        continue;
                    }
                    if r != ERROR_SUCCESS {
                        return Err(format!("Windows couldn't list who has it open ({})", r.0));
                    }
                    return Ok(infos[..count as usize]
                        .iter()
                        .map(|i| {
                            let n = &i.strAppName;
                            let len = n.iter().position(|&c| c == 0).unwrap_or(n.len());
                            let service = i.ApplicationType == RmService || i.ApplicationType == RmCritical;
                            (i.Process.dwProcessId, String::from_utf16_lossy(&n[..len]), !service)
                        })
                        .collect());
                }
                Err("The list of apps kept changing; try again".into())
            })();
            let _ = RmEndSession(session);
            result
        }
    }

    pub fn holders(_given: &[String], files: &[String]) -> Result<(Vec<Holder>, Option<String>), String> {
        let mut out: Vec<Holder> = Vec::new();
        // One query for everything first; then, when it's a small set, ask
        // per file so each app shows which file it holds.
        for chunk in files.chunks(500) {
            for (pid, name, can_end) in holders_of(chunk)? {
                if !out.iter().any(|h| h.pid == pid) {
                    out.push(Holder { pid, name, exe: None, files: vec![], can_end });
                }
            }
        }
        if !out.is_empty() && files.len() <= 200 {
            for f in files {
                if let Ok(list) = holders_of(std::slice::from_ref(f)) {
                    for (pid, _, _) in list {
                        if let Some(h) = out.iter_mut().find(|h| h.pid == pid) {
                            if h.files.len() < 20 {
                                h.files.push(f.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        for h in &mut out {
            if let Some(p) = sys.process(sysinfo::Pid::from_u32(h.pid)) {
                h.exe = p.exe().map(|e| e.to_string_lossy().into_owned());
                if h.name.is_empty() {
                    h.name = p.name().to_string_lossy().into_owned();
                }
            }
        }
        Ok((out, None))
    }
}

/// Linux keeps the list itself, so this works without lsof, which many
/// systems don't come with.
#[cfg(target_os = "linux")]
mod imp {
    use super::Holder;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    struct Wanted {
        path: PathBuf,
        /// Which file it is on the disk, unless it's a folder: a file can
        /// have several names, and be open under another.
        file: Option<(u64, u64)>,
    }

    pub fn holders(given: &[String], _files: &[String]) -> Result<(Vec<Holder>, Option<String>), String> {
        let wanted: Vec<Wanted> = given
            .iter()
            .map(|g| {
                let path = std::fs::canonicalize(g).unwrap_or_else(|_| g.into());
                Wanted { file: std::fs::metadata(&path).ok().filter(|m| !m.is_dir()).map(|m| (m.dev(), m.ino())), path }
            })
            .collect();
        let proc = std::fs::read_dir("/proc").map_err(|e| e.to_string())?;
        Ok((proc.flatten().filter_map(|e| holder(e.file_name().to_str()?.parse().ok()?, &e.path(), &wanted)).collect(), None))
    }

    /// Other people's programs can't be looked into, and are left out.
    fn holder(pid: u32, proc: &Path, wanted: &[Wanted]) -> Option<Holder> {
        let mut files: Vec<String> = Vec::new();
        let mut see = |p: &Path, open: &Path, number: Option<u64>| {
            // A folder is in use when anything inside it is.
            let named = || wanted.iter().any(|w| p.starts_with(&w.path));
            // Asked of the disk only for a file, and not again for its own number.
            let linked = || {
                let mut maybe = wanted.iter().filter_map(|w| w.file).filter(|f| number.is_none_or(|n| n == f.1)).peekable();
                maybe.peek().is_some() && std::fs::metadata(open).is_ok_and(|m| maybe.any(|f| f == (m.dev(), m.ino())))
            };
            if files.len() < 20 && (named() || linked()) {
                let p = p.to_string_lossy().into_owned();
                if !files.contains(&p) {
                    files.push(p);
                }
            }
        };
        for link in std::fs::read_dir(proc.join("fd")).ok()?.flatten().map(|f| f.path()).chain([proc.join("cwd"), proc.join("exe")]) {
            if let Ok(p) = std::fs::read_link(&link) {
                // (Not a pipe or a socket.)
                if p.is_absolute() {
                    see(&p, &link, None);
                }
            }
        }
        // Files read straight from memory, such as libraries.
        for line in std::fs::read_to_string(proc.join("maps")).unwrap_or_default().lines() {
            if let Some(i) = line.find('/') {
                let p = Path::new(&line[i..]);
                see(p, p, line.split_whitespace().nth(4).and_then(|n| n.parse().ok()));
            }
        }
        if files.is_empty() {
            return None;
        }
        let name = crate::system::linux::process_name(pid)?;
        let can_end = pid > 1 && !crate::system::procs::is_critical(&name);
        let exe = std::fs::read_link(proc.join("exe")).ok().map(|e| e.to_string_lossy().into_owned());
        Some(Holder { pid, name, exe, files, can_end })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Holder;
    use std::path::Path;

    pub fn holders(given: &[String], files: &[String]) -> Result<(Vec<Holder>, Option<String>), String> {
        let lsof = if Path::new("/usr/sbin/lsof").exists() { "/usr/sbin/lsof" } else { "lsof" };
        let mut cmd = std::process::Command::new(lsof);
        cmd.arg("-w").arg("-F").arg("pcn");
        // Folders: +D walks them (and catches processes whose working
        // directory is inside). Plain files are passed as they are.
        let mut plain = Vec::new();
        for g in given {
            if Path::new(g).is_dir() {
                cmd.arg("+D").arg(g);
            } else {
                plain.push(g.clone());
            }
        }
        if !plain.is_empty() {
            cmd.arg("--").args(&plain);
        }
        let _ = files;
        let out = cmd.output().map_err(|e| format!("Couldn't run lsof: {e}"))?;
        let (mut v, partial) = super::lsof_found(out.status.code(), &String::from_utf8_lossy(&out.stdout), &String::from_utf8_lossy(&out.stderr))?;
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        for h in &mut v {
            let mut name = h.name.clone();
            if let Some(p) = sys.process(sysinfo::Pid::from_u32(h.pid)) {
                h.exe = p.exe().map(|e| e.to_string_lossy().into_owned());
                if name.is_empty() {
                    name = p.name().to_string_lossy().into_owned();
                    h.name = name.clone();
                }
            }
            // lsof truncates command names; use the executable's file name
            // when it is available.
            let critical = h
                .exe
                .as_deref()
                .and_then(|e| Path::new(e).file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(name);
            h.can_end = h.pid > 1 && !critical.is_empty() && !crate::system::procs::is_critical(&critical);
        }
        Ok((v, partial))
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

pub fn call(_app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match action {
        "find" => json(find(&arg::<Vec<String>>(&args, "paths")?)?),
        // Same rules as the task manager: critical processes and Aru itself are refused.
        "end" => json(crate::system::procs::end(&arg::<Vec<u32>>(&args, "pids")?, None)?),
        _ => Err(super::unknown("file-in-use", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsof_output() {
        let out = "p123\ncPreview\nn/Users/a/x.pdf\np456\ncvim\nn/Users/a/x.pdf\nn/Users/a/y.txt\n";
        let v = parse_lsof(out);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "Preview");
        assert_eq!(v[1].files, vec!["/Users/a/x.pdf", "/Users/a/y.txt"]);
    }

    #[test]
    fn a_failed_lsof_is_not_nothing_found() {
        let (ok, held) = (Ok((vec![], None)), "p123\ncPreview\nn/a\n");
        assert_eq!(lsof_found(Some(1), "", ""), ok);
        assert_eq!(lsof_found(Some(1), "", "lsof: WARNING: can't stat() x\n"), ok);
        assert!(lsof_found(Some(1), "", "lsof: status error on /a: Permission denied\n").unwrap_err().ends_with("this: status error on /a: Permission denied"));
        assert!(lsof_found(None, "", "").is_err());
        let (found, partial) = lsof_found(Some(1), held, "lsof: can't read /b").unwrap();
        assert_eq!((found.len(), partial.as_deref()), (1, Some("can't read /b")));
        assert_eq!(lsof_found(Some(0), held, "").unwrap().1, None);
    }

    #[test]
    fn exactly_the_most_files_is_all_of_them() {
        let dir = std::env::temp_dir().join(format!("aru-locks-cap-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a", "b"] {
            std::fs::write(dir.join(n), "").unwrap();
        }
        let given = [dir.to_string_lossy().into_owned()];
        let of = |cap| (targets(&given, cap).0.len(), targets(&given, cap).1);
        assert_eq!((of(1), of(2), of(3)), ((1, true), (2, false), (2, false)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_open_under_its_other_name_is_in_use() {
        let dir = std::env::temp_dir().join(format!("aru-locks-link-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a"), "").unwrap();
        std::fs::hard_link(dir.join("a"), dir.join("b")).unwrap();
        std::fs::write(dir.join("c"), "").unwrap();
        let mut child = std::process::Command::new("sleep").arg("20").stdin(std::fs::File::open(dir.join("a")).unwrap()).spawn().unwrap();
        let holds = |f: &str| find(&[dir.join(f).to_string_lossy().into_owned()]).unwrap().holders.iter().any(|h| h.pid == child.id());
        let seen = (holds("a"), holds("b"), holds("c"));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(seen, (true, true, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_this_test_holding_a_file() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("aru-locks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("held.txt");
        let mut h = std::fs::File::create(&f).unwrap();
        h.write_all(b"x").unwrap();
        // The test's own pid is filtered out of the report (it's "Aru"), so
        // a child process holds it instead where we can start one.
        #[cfg(any(windows, target_os = "macos"))]
        {
            let r = find(&[dir.to_string_lossy().into_owned()]).unwrap();
            assert_eq!(r.checked, 1);
            assert!(r.holders.iter().all(|x| x.pid != std::process::id()));
        }
        assert_eq!(targets(&[dir.to_string_lossy().into_owned()], 10).0.len(), 1);
        drop(h);
        assert!(find(&[dir.join("nope").to_string_lossy().into_owned()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn sees_another_process_holding_a_file() {
        use std::io::BufRead;
        // PowerShell opens the file without sharing, says so, and waits.
        // Its start can take long on a busy machine, so wait for its word
        // rather than a set time. It gives up after 20 s of failed tries.
        let f = std::env::temp_dir().join(format!("aru-locked-{}.txt", std::process::id()));
        std::fs::write(&f, "x").unwrap();
        let script = format!(
            "foreach ($n in 1..100) {{ try {{ $s=[IO.File]::Open('{}','Open','ReadWrite','None'); break }} catch {{ Start-Sleep -Milliseconds 200 }} }}; if ($s) {{ [Console]::Out.WriteLine('held'); Start-Sleep 60 }}",
            f.display()
        );
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        std::io::BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut said).unwrap();
        let r = find(&[f.to_string_lossy().into_owned()]).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(said.trim(), "held", "PowerShell never opened the file");
        assert!(r.holders.iter().any(|h| h.pid == child.id()), "{:?}", r.holders);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn sees_another_process_holding_a_file() {
        let f = std::env::temp_dir().join(format!("aru-locked-{}.txt", std::process::id()));
        std::fs::write(&f, "x").unwrap();
        let mut child = std::process::Command::new("/bin/sh").arg("-c").arg(format!("exec 3<'{}'; sleep 15", f.display())).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let r = find(&[f.to_string_lossy().into_owned()]).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert!(r.holders.iter().any(|h| h.pid == child.id()), "{:?}", r.holders);
    }
}
