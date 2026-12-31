//! Restart a program properly: ask it to close as its own X button would, end
//! whatever is left of it, clear the page cache it keeps on disk (web-based
//! apps only), and start it again as it was started before.
//!
//! Nothing that may have unsaved work is ended without a yes. A program that
//! stays open after being asked to close has a question of its own up, or is
//! stuck, so the notch asks too, and waits.
//!
//! The page names a program from the list (its key). Which processes that is,
//! and how to start it again, is read from the system here, before anything is
//! ended. Command lines can hold secrets: they're never sent to the page or logged.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, Signal, System, UpdateKind};
use tauri::{AppHandle, Emitter};

use super::procs::{self, Info};

/// Where a restart is (event `procs:restart`; null when there is none).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Restart {
    pub id: u64,
    pub key: String,
    pub name: String,
    pub stage: Stage,
    /// Why it asks (`sure`, `asking`), or how it went (`done`, `failed`).
    pub why: String,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// It can't ask about unsaved work itself, so Aru does first.
    Sure,
    Closing,
    /// Still open after being asked to close.
    Asking,
    /// The person is saving; it restarts once it closes.
    Waiting,
    Starting,
    Done,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Answer {
    Yes,
    Wait,
    Stop,
}

struct Job {
    at: Restart,
    answer: Option<Answer>,
    over: Option<Instant>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);

/// How long a program that closed its windows gets to finish by itself.
const QUIET: Duration = Duration::from_millis(1500);
const FINISH: Duration = Duration::from_secs(15);
/// When a program that is still open counts as asking something.
const SLOW: Duration = Duration::from_secs(3);
/// Then it's left alone: closing it an hour later shouldn't bring it back.
const PATIENCE: Duration = Duration::from_secs(180);
/// How long the panel says how it went.
const SAID: Duration = Duration::from_secs(12);

fn job<T>(f: impl FnOnce(&mut Option<Job>) -> T) -> T {
    f(&mut JOB.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn now() -> Option<Restart> {
    job(|j| {
        if j.as_ref().is_some_and(|j| j.over.is_some_and(|t| t.elapsed() > SAID)) {
            *j = None;
        }
        j.as_ref().map(|j| j.at.clone())
    })
}

/// Begin restarting the program with this key. Returns at once; the rest is told by event.
pub fn begin(app: &AppHandle, key: String) -> Result<(), String> {
    let app = app.clone();
    let id = job(|j| {
        if let Some(j) = j.as_ref().filter(|j| j.over.is_none()) {
            return Err(format!("Aru is still restarting {}.", j.at.name));
        }
        let id = rand::random::<u32>() as u64;
        let name = procs::plain_name(&key, key.rsplit(['/', '\\']).next().unwrap_or(&key));
        *j = Some(Job { at: Restart { id, key: key.clone(), name, stage: Stage::Closing, why: String::new() }, answer: None, over: None });
        Ok(id)
    })?;
    std::thread::spawn(move || {
        let say = |f: &dyn Fn(&mut Restart)| {
            let now = job(|j| j.as_mut().filter(|j| j.at.id == id).map(|j| {
                f(&mut j.at);
                j.at.clone()
            }));
            let _ = app.emit("procs:restart", now);
        };
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| restart(&key, &say, &|| job(|j| j.as_mut().filter(|j| j.at.id == id).and_then(|j| j.answer.take())))));
        let end = run.unwrap_or_else(|_| Err("Something went wrong in Aru. Check that the app is open.".into()));
        // `None`: called off, so there's nothing to say.
        match end {
            Ok(Some(why)) => say(&|r| (r.stage, r.why) = (Stage::Done, why.clone())),
            Ok(None) => {
                job(|j| *j = None);
                let _ = app.emit("procs:restart", Option::<Restart>::None);
                return;
            }
            Err(why) => say(&|r| (r.stage, r.why) = (Stage::Failed, why.clone())),
        }
        job(|j| {
            if let Some(j) = j.as_mut().filter(|j| j.at.id == id) {
                j.over = Some(Instant::now());
            }
        });
    });
    Ok(())
}

/// The person's answer to the question that's up: "yes", "wait" or "stop".
pub fn answer(id: u64, say: &str) -> Result<(), String> {
    let a = match say {
        "yes" => Answer::Yes,
        "wait" => Answer::Wait,
        "stop" => Answer::Stop,
        _ => return Err("unknown answer".into()),
    };
    job(|j| match j.as_mut().filter(|j| j.at.id == id && j.over.is_none()) {
        Some(j) => {
            j.answer = Some(a);
            Ok(())
        }
        None => Err("That restart is already over.".into()),
    })
}

// ------------------------------------------------------------- the programs

/// One process as it was before anything was ended. Numbers are given out
/// again, so it's only the same one with the same start and program.
#[derive(Clone, Debug)]
struct Proc {
    pid: u32,
    start: u64,
    exe: Option<PathBuf>,
    cmd: Vec<String>,
    cwd: Option<PathBuf>,
}

fn look() -> System {
    let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always).with_cmd(UpdateKind::Always).with_cwd(UpdateKind::Always).with_user(UpdateKind::Always);
    System::new_with_specifics(RefreshKind::nothing().with_processes(kind))
}

fn proc_of(sys: &System, pid: u32) -> Option<Proc> {
    let p = sys.process(Pid::from_u32(pid))?;
    // One word it can't read is reason enough not to guess at the rest.
    let cmd = p.cmd().iter().map(|a| a.to_str().map(str::to_string)).collect::<Option<Vec<_>>>().unwrap_or_default();
    Some(Proc { pid, start: p.start_time(), exe: p.exe().map(Path::to_path_buf), cmd, cwd: p.cwd().map(Path::to_path_buf) })
}

fn same(sys: &System, p: &Proc) -> bool {
    sys.process(Pid::from_u32(p.pid)).is_some_and(|now| now.start_time() == p.start && !matches!(now.status(), sysinfo::ProcessStatus::Zombie | sysinfo::ProcessStatus::Dead) && (now.exe().is_none() || p.exe.is_none() || now.exe() == p.exe.as_deref()))
}

/// A program's own processes, and the helpers it started from its own folder
/// that have no window (Steam's web pages; not a game started from Steam).
fn members(all: &Info, key: &str, windowed: &HashSet<u32>) -> HashSet<u32> {
    let own: HashSet<u32> = all.keys().copied().filter(|pid| procs::key_in(all, *pid) == key).collect();
    let folder = own.iter().find_map(|pid| all[pid].1.as_deref()).and_then(own_folder);
    let mut set = own;
    let Some(folder) = folder else { return set };
    loop {
        let more: Vec<u32> = all
            .iter()
            .filter(|(pid, (name, exe, parent))| {
                !set.contains(pid) && !windowed.contains(pid) && parent.is_some_and(|p| set.contains(&p)) && !procs::is_critical(name) && exe.as_deref().is_some_and(|e| inside(e, &folder))
            })
            .map(|(pid, _)| *pid)
            .collect();
        if more.is_empty() {
            return set;
        }
        set.extend(more);
    }
}

/// The folder that belongs to one program, or none where many share it.
fn own_folder(exe: &str) -> Option<String> {
    let at = exe.rfind(['/', '\\'])?;
    let dir = &exe[..at];
    let last = dir.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    let shared = ["bin", "sbin", "libexec", "windows", "system32", "syswow64", "scripts", "downloads", "desktop", "local", "roaming", "program files", "program files (x86)", "macos"];
    (dir.len() > 3 && !shared.contains(&last.as_str())).then(|| dir.to_string())
}

fn inside(exe: &str, folder: &str) -> bool {
    let (e, f) = if cfg!(target_os = "linux") { (exe.to_string(), folder.to_string()) } else { (exe.to_lowercase(), folder.to_lowercase()) };
    e.strip_prefix(&f).is_some_and(|rest| rest.starts_with(['/', '\\']))
}

/// Shells and terminals: what runs inside them ends with them.
fn holds_others(file: &str) -> bool {
    let f = file.to_lowercase();
    let f = f.strip_suffix(".exe").unwrap_or(&f);
    matches!(
        f,
        "windowsterminal" | "cmd" | "powershell" | "pwsh" | "wsl" | "bash" | "mintty" | "conhost" | "openconsole" | "alacritty" | "wezterm-gui" | "wezterm" | "kitty" | "ghostty" | "warp" | "hyper" | "tabby" | "conemu64" | "conemu" | "putty" | "terminal" | "iterm" | "iterm2" | "gnome-terminal-server" | "konsole" | "xterm" | "xfce4-terminal" | "tilix" | "foot" | "ptyxis" | "kgx" | "mate-terminal"
    )
}

/// Programs that run other programs, so several may be listed as one.
fn runs_scripts(file: &str) -> bool {
    let f = file.to_lowercase();
    let f = f.strip_suffix(".exe").unwrap_or(&f).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    matches!(f, "python" | "pythonw" | "java" | "javaw" | "node" | "bun" | "deno" | "ruby" | "perl" | "electron" | "dotnet" | "mono" | "mono-sgen" | "wscript" | "autohotkey" | "gjs-console")
}

fn file_name(exe: &str) -> &str {
    exe.rsplit(['/', '\\']).next().unwrap_or(exe)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Browser {
    Chromium,
    Firefox,
}

fn browser(file: &str) -> Option<Browser> {
    let f = file.to_lowercase();
    match f.strip_suffix(".exe").unwrap_or(&f) {
        "chrome" | "msedge" | "brave" | "vivaldi" | "opera" | "chromium" | "google chrome" | "microsoft edge" | "brave browser" | "chromium-browser" | "microsoft-edge" => Some(Browser::Chromium),
        "firefox" | "firefox-bin" | "firefox-esr" | "librewolf" | "waterfox" | "zen" => Some(Browser::Firefox),
        _ => None,
    }
}

/// Whether the list offers a restart: not for the system's own background
/// programs, which it starts itself and in its own way.
pub fn offered(g: &procs::Group) -> bool {
    let Some(exe) = g.exe.as_deref().filter(|_| !g.critical) else { return false };
    let file = file_name(exe).to_lowercase();
    // Settings lives in Windows' folder, but it's an app like any other.
    if file == "explorer.exe" || file == "systemsettings.exe" {
        return true;
    }
    // It draws the frames of every Store app; the apps themselves are listed too.
    if file == "applicationframehost.exe" || procs::is_helper(&file) {
        return false;
    }
    g.app || !of_the_system(exe)
}

fn of_the_system(exe: &str) -> bool {
    #[cfg(windows)]
    return inside(exe, &std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()));
    #[cfg(not(windows))]
    ["/System/", "/usr/libexec/", "/usr/lib/systemd/", "/usr/sbin/", "/sbin/"].iter().any(|d| exe.starts_with(d))
}

// --------------------------------------------------------- starting it again

/// How to start it as it was started. Read before anything is ended.
#[derive(Debug, Clone, PartialEq)]
enum Start {
    /// A Store app, by its id.
    #[cfg(windows)]
    Store(String),
    /// A Mac app, by its bundle.
    #[cfg(target_os = "macos")]
    Bundle(String, Vec<String>),
    Program { exe: PathBuf, args: Vec<String>, dir: Option<PathBuf> },
}

/// "https://…", "slack://…", "msteams:…": something it was once asked to do,
/// not how it's started. ("C:\…" is a file, and so is "file:…".)
fn is_link(arg: &str) -> bool {
    let Some((scheme, _)) = arg.split_once(':') else { return false };
    scheme.len() > 1 && scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !scheme.eq_ignore_ascii_case("file")
}

/// Words that start a program out of sight, as when signing in.
fn hides(arg: &str) -> bool {
    let a = arg.to_lowercase();
    let word = a.trim_start_matches(['-', '/']);
    word.len() < a.len()
        && matches!(
            word,
            "background" | "hidden" | "hide" | "minimized" | "minimised" | "start-minimized" | "startminimized" | "start-in-tray" | "tray" | "systray" | "silent" | "autostart" | "auto-start" | "autorun" | "startup" | "min" | "no-startup-window" | "launched-at-login" | "opened-at-login" | "was-opened-at-login"
        )
}

/// The arguments worth giving again. `seen`: it had a window, so it should
/// come back with one.
fn again(args: &[String], seen: bool, kind: Option<Browser>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in args {
        if is_link(a) {
            // "--open-url https://…" goes as a whole.
            out.pop_if(|last| last.starts_with('-') && !last.contains('='));
            continue;
        }
        // A browser's other words are pages it was given; Firefox's profile isn't one.
        let profile = kind == Some(Browser::Firefox) && out.last().is_some_and(|l| matches!(l.trim_start_matches('-').to_lowercase().as_str(), "p" | "profile"));
        let page = kind.is_some() && !a.starts_with('-') && !profile;
        if !(seen && hides(a)) && !page && a != "--single-argument" {
            out.push(a.clone());
        }
    }
    if kind == Some(Browser::Chromium) && !out.iter().any(|a| a == "--restore-last-session") {
        out.push("--restore-last-session".into());
    }
    // How Windows starts it after an update: then it opens the pages it had.
    if cfg!(windows) && kind == Some(Browser::Firefox) && !out.iter().any(|a| a == "-os-restarted") {
        out.push("-os-restarted".into());
    }
    out
}

/// What to start, once for each copy that was started differently.
fn starts(key: &str, procs: &[Proc], own: &HashSet<u32>, parents: &HashMap<u32, Option<u32>>, seen: bool) -> Result<Vec<Start>, String> {
    let unread = || Err("Aru can't see how it was started, so it left it alone. It may be running as administrator.".to_string());
    let mut out: Vec<Start> = Vec::new();
    #[cfg(target_os = "macos")]
    if key.ends_with(".app") {
        let args = if browser(file_name(key.trim_end_matches(".app"))) == Some(Browser::Chromium) { vec!["--restore-last-session".to_string()] } else { Vec::new() };
        return Ok(vec![Start::Bundle(key.to_string(), args)]);
    }
    let _ = key;
    let roots = procs.iter().filter(|p| own.contains(&p.pid) && !parents[&p.pid].is_some_and(|x| own.contains(&x)) && !p.cmd.iter().any(|a| a.starts_with("--type=")));
    for p in roots {
        #[cfg(windows)]
        if let Some(id) = imp::store_id(p.pid) {
            out.push(Start::Store(id));
            continue;
        }
        #[cfg(target_os = "linux")]
        if let Some(s) = imp::packaged(p) {
            out.push(s);
            continue;
        }
        let Some(exe) = p.exe.clone() else { return unread() };
        let Some((_, args)) = p.cmd.split_first() else { return unread() };
        if !exe.is_file() {
            return Err("Its file has moved, probably in an update. Close it and open it again yourself this time.".into());
        }
        let args = again(args, seen, browser(&exe.file_name().unwrap_or_default().to_string_lossy()));
        out.push(Start::Program { exe, args, dir: p.cwd.clone().filter(|d| d.is_dir()) });
    }
    let mut had: Vec<Start> = Vec::new();
    out.retain(|s| {
        let new = !had.contains(s);
        if new {
            had.push(s.clone());
        }
        new
    });
    if out.is_empty() {
        return unread();
    }
    Ok(out)
}

// ------------------------------------------------------------ the page cache

/// Folders a web-based app only keeps copies in and makes again. Not where
/// sites keep sign-ins, settings or offline work.
const CACHES: &[&str] = &["Cache", "Code Cache", "GPUCache", "ShaderCache", "GrShaderCache", "GraphiteDawnCache", "DawnCache", "DawnGraphiteCache", "DawnWebGPUCache"];

/// Where it keeps its pages' data, as its own processes say.
fn data_folders(cmds: impl IntoIterator<Item = impl AsRef<str>>) -> HashSet<PathBuf> {
    cmds.into_iter().filter_map(|a| a.as_ref().strip_prefix("--user-data-dir=").map(|d| PathBuf::from(d.trim_matches('"')))).filter(|d| d.is_absolute()).collect()
}

fn real_dir(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// Clear the caches in one data folder; how many bytes went.
fn clear(data: &Path) -> u64 {
    // Only where Chromium's own files say what this folder is.
    if !data.join("Local State").is_file() && !data.join("Preferences").is_file() {
        return 0;
    }
    let mut places = vec![data.to_path_buf()];
    for (dir, any) in [(data.to_path_buf(), false), (data.join("Partitions"), true)] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if (any || name == "Default" || name.starts_with("Profile ")) && real_dir(&e.path()) {
                places.push(e.path());
            }
        }
    }
    let mut freed = 0;
    for dir in places.iter().flat_map(|p| CACHES.iter().map(move |c| p.join(c))).filter(|d| real_dir(d)) {
        let size: u64 = walkdir::WalkDir::new(&dir).into_iter().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
        if std::fs::remove_dir_all(&dir).is_ok() {
            freed += size;
        }
    }
    freed
}

fn cleared(bytes: u64) -> String {
    match bytes / 1_000_000 {
        0 => String::new(),
        mb if mb >= 1000 => format!(" and cleared {:.1} GB of its cache", mb as f64 / 1000.0),
        mb => format!(" and cleared {mb} MB of its cache"),
    }
}

// ------------------------------------------------------------------- the job

type Say<'a> = &'a dyn Fn(&dyn Fn(&mut Restart));

/// `Ok(None)`: called off by the person.
fn restart(key: &str, say: Say, answered: &dyn Fn() -> Option<Answer>) -> Result<Option<String>, String> {
    let sys = look();
    let all = procs::info(&sys);
    let windowed = procs::windowed();
    let own: HashSet<u32> = all.keys().copied().filter(|pid| procs::key_in(&all, *pid) == key).collect();
    let set = members(&all, key, &windowed);
    let mut list: Vec<Proc> = set.iter().filter_map(|pid| proc_of(&sys, *pid)).collect();
    if own.is_empty() || list.is_empty() {
        return Err("It isn't running any more.".into());
    }
    let (first, exe, _) = &all[own.iter().min().unwrap_or(&0)];
    let file = exe.as_deref().map(file_name).unwrap_or(first).to_string();
    let name = procs::shown_name(key, first, exe.as_deref());
    say(&|r| r.name = name.clone());
    for p in &list {
        let (n, e, _) = &all[&p.pid];
        if p.pid == std::process::id() || p.pid <= 4 || procs::protected(n, e.as_deref()) {
            return Err(format!("{name} is part of the system, so Aru won't restart it."));
        }
    }
    if file.eq_ignore_ascii_case("explorer.exe") {
        // Closing the desktop's own window asks to shut the PC down.
        procs::end(&own.iter().copied().collect::<Vec<_>>(), Some(&file))?;
        return Ok(Some(format!("Restarted {name}.")));
    }
    if list.iter().any(|p| !allowed(&sys, p.pid)) {
        return Err(format!("{name} is running as administrator or for someone else, so Aru can't restart it."));
    }
    let seen = list.iter().any(|p| windowed.contains(&p.pid)) || imp::open(&set).any;
    let parents = all.iter().map(|(pid, i)| (*pid, i.2)).collect();
    let starts = starts(key, &list, &own, &parents, seen)?;

    // Closed all at once, a browser remembers its pages but doesn't let them ask.
    let at_once = seen && browser(&file).is_some_and(|b| imp::all_at_once(&set, b));
    // Where it couldn't ask about losing something, ask first.
    let why = if holds_others(&file) {
        Some(format!("Everything running inside {name} stops, and it can't come back on its own."))
    } else if starts.len() > 1 && runs_scripts(&file) {
        Some(format!("{} programs run in {name}, and they all restart. Anything they haven't saved is lost.", starts.len()))
    } else if at_once {
        Some(format!("{name}'s pages open again, but they can't ask you to save. Anything typed on one and not sent or saved may be lost."))
    } else {
        (!seen).then(|| format!("{name} is working in the background and can't ask you to save. Anything it hasn't saved is lost."))
    };
    if let Some(why) = why {
        say(&|r| (r.stage, r.why) = (Stage::Sure, why.clone()));
        let since = Instant::now();
        loop {
            match answered() {
                Some(Answer::Yes) => break,
                None if since.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(100)),
                _ => return Ok(None),
            }
        }
        say(&|r| (r.stage, r.why) = (Stage::Closing, String::new()));
    }

    let data = data_folders(list.iter().flat_map(|p| p.cmd.iter()));
    if !close(&name, at_once, &set, &list, say, answered)? {
        return Ok(None);
    }
    say(&|r| (r.stage, r.why) = (Stage::Starting, String::new()));
    // What it started meanwhile belongs to it too.
    let sys = look();
    let all = procs::info(&sys);
    for pid in members(&all, key, &procs::windowed()) {
        if !list.iter().any(|p| p.pid == pid) && allowed(&sys, pid) {
            list.extend(proc_of(&sys, pid));
        }
    }
    finish(&name, &list)?;

    let sys = look();
    let in_use = data_folders(sys.processes().values().flat_map(|p| p.cmd().iter().map(|a| a.to_string_lossy())));
    let freed = data.iter().filter(|d| !in_use.contains(*d)).map(|d| clear(d)).sum();
    // Some bring themselves back.
    if !runs(key) {
        for s in &starts {
            imp::start(s).map_err(|e| {
                crate::life::log(&format!("restart: {file} closed but didn't start: {e}"));
                format!("{name} closed, but Aru couldn't open it again. Open it yourself.")
            })?;
        }
        let since = Instant::now();
        while !runs(key) {
            if since.elapsed() > Duration::from_secs(20) {
                return Err(format!("{name} closed, but it hasn't opened again. Open it yourself."));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    Ok(Some(format!("Restarted {name}{}.", cleared(freed))))
}

fn runs(key: &str) -> bool {
    let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing().with_exe(UpdateKind::Always)));
    let all = procs::info(&sys);
    all.keys().any(|pid| procs::key_in(&all, *pid) == key && sys.process(Pid::from_u32(*pid)).is_some_and(|p| p.status() != sysinfo::ProcessStatus::Zombie))
}

/// The person's own, and not running with more rights than Aru gives it back.
fn allowed(sys: &System, pid: u32) -> bool {
    #[cfg(windows)]
    {
        let _ = sys;
        imp::ours(pid)
    }
    #[cfg(not(windows))]
    {
        let user = |pid| sys.process(Pid::from_u32(pid)).and_then(|p| p.effective_user_id().or(p.user_id()).cloned());
        user(pid).is_some() && user(pid) == user(std::process::id())
    }
}

/// Ask it to close and wait until it has, or until the person says to end it
/// anyway. False: the person called it off, or it stayed open.
fn close(name: &str, at_once: bool, set: &HashSet<u32>, list: &[Proc], say: Say, answered: &dyn Fn() -> Option<Answer>) -> Result<bool, String> {
    imp::ask_to_close(set, at_once);
    let mut sys = System::new();
    let pids: Vec<Pid> = list.iter().map(|p| Pid::from_u32(p.pid)).collect();
    let began = Instant::now();
    let (mut stage, mut shut, mut busy) = (Stage::Closing, None::<Instant>, Instant::now());
    let _ = answered();
    loop {
        std::thread::sleep(Duration::from_millis(150));
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing().with_disk_usage().with_exe(UpdateKind::OnlyIfNotSet));
        let alive: Vec<&Proc> = list.iter().filter(|p| same(&sys, p)).collect();
        if alive.is_empty() {
            return Ok(true);
        }
        let open = imp::open(set);
        if !open.any {
            // Its windows are gone; it may still be writing things down.
            let shut = *shut.get_or_insert_with(Instant::now);
            if alive.iter().any(|p| sys.process(Pid::from_u32(p.pid)).is_some_and(|p| p.disk_usage().written_bytes > 0)) {
                busy = Instant::now();
            }
            if (shut.elapsed() > QUIET && busy.elapsed() > QUIET) || shut.elapsed() > FINISH {
                return Ok(true);
            }
            continue;
        }
        shut = None;
        match answered() {
            Some(Answer::Yes) => return Ok(true),
            Some(Answer::Stop) => return Ok(false),
            Some(Answer::Wait) if stage == Stage::Asking => {
                stage = Stage::Waiting;
                imp::front(set);
                say(&|r| (r.stage, r.why) = (Stage::Waiting, format!("{name} restarts once you've saved and it closes.")));
            }
            _ => {}
        }
        if stage == Stage::Closing && (began.elapsed() > SLOW || (open.asks && began.elapsed() > Duration::from_millis(600))) {
            stage = Stage::Asking;
            let why = if open.stuck {
                format!("{name} isn't answering. If you restart it now, anything you haven't saved in it is lost.")
            } else {
                format!("{name} is still open, probably because it has unsaved work. If you restart it now, that work is lost.")
            };
            say(&|r| (r.stage, r.why) = (Stage::Asking, why.clone()));
        }
        if began.elapsed() > PATIENCE {
            return Err(format!("{name} stayed open, so Aru left it alone."));
        }
    }
}

/// End what's left, the ones that start others first.
fn finish(name: &str, list: &[Proc]) -> Result<(), String> {
    let mut sys = System::new();
    let pids: Vec<Pid> = list.iter().map(|p| Pid::from_u32(p.pid)).collect();
    let left = |sys: &mut System| {
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet));
        let mut l: Vec<&Proc> = list.iter().filter(|p| same(sys, p)).collect();
        l.sort_by_key(|p| p.start);
        l
    };
    // Where there's a gentler way (not on Windows), that first.
    for gentle in [true, false] {
        for p in left(&mut sys) {
            if let Some(p) = sys.process(Pid::from_u32(p.pid)) {
                if gentle {
                    p.kill_with(Signal::Term);
                } else {
                    p.kill();
                }
            }
        }
        if gentle && cfg!(windows) {
            continue;
        }
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(4) {
            if left(&mut sys).is_empty() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Err(format!("{name} wouldn't end, so Aru didn't start it again."))
}

/// What a program has on screen.
#[derive(Default, Debug)]
struct Open {
    any: bool,
    /// One of its windows waits for an answer in another.
    asks: bool,
    stuck: bool,
}

#[cfg(windows)]
#[path = "restart_win.rs"]
mod imp;

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

    fn each(set: &HashSet<u32>, f: impl Fn(&NSRunningApplication)) {
        let apps = crate::system::macos::regular_app_pids();
        autoreleasepool(|_| set.intersection(&apps).filter_map(|p| NSRunningApplication::runningApplicationWithProcessIdentifier(*p as i32)).for_each(|a| f(&a)));
    }

    /// Quitting a browser keeps every window, and its pages can still ask.
    pub fn all_at_once(_: &HashSet<u32>, _: Browser) -> bool {
        false
    }

    /// Quit, as from its menu: it asks about unsaved work itself.
    pub fn ask_to_close(set: &HashSet<u32>, _: bool) {
        each(set, |a| {
            a.terminate();
        });
    }

    pub fn open(set: &HashSet<u32>) -> Open {
        Open { any: !set.is_disjoint(&crate::system::macos::regular_app_pids()), ..Open::default() }
    }

    pub fn front(set: &HashSet<u32>) {
        each(set, |a| {
            a.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
        });
    }

    pub fn start(s: &Start) -> Result<(), String> {
        let mut c = match s {
            Start::Bundle(path, args) => {
                let mut c = std::process::Command::new("/usr/bin/open");
                c.arg(path);
                if !args.is_empty() {
                    c.arg("--args").args(args);
                }
                c
            }
            Start::Program { exe, args, dir } => {
                let mut c = std::process::Command::new(exe);
                c.args(args).stdin(std::process::Stdio::null());
                dir.iter().for_each(|d| {
                    c.current_dir(d);
                });
                c
            }
        };
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::system::linux;

    fn windows(set: &HashSet<u32>) -> Vec<u32> {
        linux::windows().into_iter().filter(|(_, pid, _)| set.contains(pid)).map(|(w, _, _)| w).collect()
    }

    /// A browser closed window by window only remembers the last one; told to
    /// end, it keeps them all.
    pub fn all_at_once(_: &HashSet<u32>, kind: Browser) -> bool {
        kind == Browser::Chromium
    }

    pub fn ask_to_close(set: &HashSet<u32>, at_once: bool) {
        if at_once {
            let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
            for p in set.iter().filter_map(|p| sys.process(Pid::from_u32(*p))).filter(|p| !p.parent().is_some_and(|x| set.contains(&x.as_u32()))) {
                p.kill_with(Signal::Term);
            }
            return;
        }
        windows(set).into_iter().for_each(linux::close_window);
    }

    pub fn open(set: &HashSet<u32>) -> Open {
        Open { any: !windows(set).is_empty(), ..Open::default() }
    }

    pub fn front(set: &HashSet<u32>) {
        if let Some(w) = windows(set).first() {
            linux::activate_window(*w);
        }
    }

    /// Flatpak, Snap and AppImage programs run from somewhere they can't be started from.
    pub fn packaged(p: &Proc) -> Option<Start> {
        let run = |exe: &str, args: Vec<String>| Some(Start::Program { exe: exe.into(), args, dir: None });
        if let Ok(info) = std::fs::read_to_string(format!("/proc/{}/root/.flatpak-info", p.pid)) {
            let id = info.lines().find_map(|l| l.strip_prefix("name="))?.to_string();
            return run("flatpak", vec!["run".into(), id]);
        }
        let exe = p.exe.as_ref()?.to_string_lossy().into_owned();
        if let Some(name) = exe.strip_prefix("/snap/").and_then(|r| r.split('/').next()) {
            return run("snap", vec!["run".into(), name.into()]);
        }
        if exe.starts_with("/tmp/.mount_") {
            let env = std::fs::read(format!("/proc/{}/environ", p.pid)).ok()?;
            let image = env.split(|b| *b == 0).find_map(|v| std::str::from_utf8(v).ok()?.strip_prefix("APPIMAGE="))?;
            return run(image, Vec::new());
        }
        None
    }

    pub fn start(s: &Start) -> Result<(), String> {
        let Start::Program { exe, args, dir } = s;
        let mut c = linux::command(exe);
        c.args(args);
        if let Some(d) = dir {
            c.current_dir(d);
        }
        linux::start(&mut c).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn comes_back_as_it_was_started() {
        // A document stays, and so do ordinary options.
        assert_eq!(again(&v(&[r"C:\Work\plan.txt", "--config", "a.ini"]), true, None), v(&[r"C:\Work\plan.txt", "--config", "a.ini"]));
        // What it was asked to do once isn't done again.
        assert_eq!(again(&v(&["--protocol-launcher", "slack://magic-login/x"]), true, None), v(&[]));
        assert_eq!(again(&v(&["msteams:system-initiated"]), true, None), v(&[]));
        // One with a window comes back with a window; a tray one stays in the tray.
        assert_eq!(again(&v(&["--start-minimized", "/background"]), true, None), v(&[]));
        assert_eq!(again(&v(&["--start-minimized"]), false, None), v(&["--start-minimized"]));
        // Firefox opens its pages again when started as Windows does after an update.
        let mut fox = v(&["-profile", "/my profile", "-P", "Work"]);
        fox.extend(cfg!(windows).then(|| "-os-restarted".to_string()));
        assert_eq!(again(&v(&["-profile", "/my profile", "-P", "Work", "/page.html", "-new-window", "https://example.com/"]), true, Some(Browser::Firefox)), fox);
        // Browsers bring their tabs back themselves.
        assert_eq!(again(&v(&["--profile-directory=Work", "--single-argument", "https://example.com/"]), true, Some(Browser::Chromium)), v(&["--profile-directory=Work", "--restore-last-session"]));
        assert!(!is_link(r"C:\a") && !is_link("--x=http://a") && !is_link("file:///a") && is_link("mailto:sam@example.com"));
    }

    #[test]
    fn takes_only_what_belongs_to_it() {
        let dir = |f: &str| if cfg!(windows) { format!(r"C:\Games\Shop\{f}") } else { format!("/games/shop/{f}") };
        let p = |name: &str, exe: String, parent| (name.to_string(), Some(exe), Some(parent));
        let all: Info = [
            (10, p("shop", dir("shop"), 1)),
            (11, p("web", dir("web"), 10)),
            (12, p("web", dir("web"), 11)),
            (13, p("game", dir("game"), 10)),
            (14, p("other", if cfg!(windows) { r"C:\Other\other".into() } else { "/other/other".into() }, 10)),
            (15, p("web", dir("web"), 1)),
        ]
        .into();
        let key = procs::key_in(&all, 10);
        let mut got: Vec<u32> = members(&all, &key, &HashSet::from([10, 13])).into_iter().collect();
        got.sort_unstable();
        assert_eq!(got, [10, 11, 12], "not a game with its own window, another program, or another's helper");
        assert_eq!(own_folder("/usr/bin/edit"), None);
        assert_eq!(own_folder(r"C:\Windows\System32\notepad.exe"), None);
    }

    #[test]
    fn clears_only_copies() {
        let d = std::env::temp_dir().join(format!("aru-cache-{:x}", rand::random::<u64>()));
        let write = |f: &str| {
            let f = d.join(f);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, [0u8; 1000]).unwrap();
        };
        let keep = ["Network/Cookies", "Local Storage/leveldb/1.log", "Service Worker/CacheStorage/x", "Default/IndexedDB/x", "Default/Login Data", "Work/Cache/mine"];
        keep.iter().for_each(|f| write(f));
        ["Cache/Cache_Data/f_1", "Code Cache/js/a", "Default/GPUCache/x", "Partitions/a/Cache/b"].iter().for_each(|f| write(f));
        assert_eq!(clear(&d), 0, "not a web app's folder, as far as Aru can tell");
        write("Local State");
        assert_eq!(clear(&d), 4000);
        assert!(keep.iter().all(|f| d.join(f).is_file()) && !d.join("Cache").exists() && !d.join("Default/GPUCache").exists());
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(cleared(340_000_000), " and cleared 340 MB of its cache");
        assert_eq!(cleared(20), "");
    }

    #[test]
    fn a_reused_number_is_another_process() {
        let sys = look();
        let me = proc_of(&sys, std::process::id()).unwrap();
        assert!(same(&sys, &me));
        assert!(!same(&sys, &Proc { start: me.start + 1, ..me.clone() }));
        assert!(allowed(&sys, me.pid) || cfg!(windows));
    }

    /// The whole of it, with a program made of nothing but waiting.
    #[cfg(target_os = "linux")]
    #[test]
    fn restarts_a_program_in_the_background() {
        let dir = std::env::temp_dir().join(format!("aru-restart-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("waiter");
        std::fs::copy("/bin/sleep", &exe).unwrap();
        let mut child = std::process::Command::new(&exe).arg("321").spawn().unwrap();
        let old = child.id();
        std::thread::spawn(move || child.wait());
        std::thread::sleep(Duration::from_millis(300));
        let key = exe.to_string_lossy().into_owned();
        let stages = std::cell::RefCell::new(vec![]);
        let say: Say = &|f| {
            let mut r = Restart { id: 1, key: String::new(), name: String::new(), stage: Stage::Closing, why: String::new() };
            f(&mut r);
            stages.borrow_mut().push(r.stage);
        };
        assert_eq!(restart(&key, say, &|| Some(Answer::Stop)), Ok(None), "no is no");
        assert!(runs(&key));
        assert_eq!(restart(&key, say, &|| Some(Answer::Yes)), Ok(Some("Restarted waiter.".into())));
        assert!(stages.borrow().contains(&Stage::Sure));
        let sys = look();
        let new: Vec<_> = sys.processes().values().filter(|p| p.exe() == Some(&exe) && p.thread_kind().is_none()).collect();
        assert_eq!(new.len(), 1);
        assert!(new[0].pid().as_u32() != old && new[0].cmd()[1] == "321");
        new[0].kill();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An app of its own that won't quit while a file says it has unsaved work.
    /// Run by tools-smoke.yml.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "opens an app on the desktop"]
    fn restarts_a_real_mac_app() {
        if let Ok(key) = std::env::var("ARU_TEST_RESTART") {
            let stages = std::cell::RefCell::new(vec![]);
            let say: Say = &|f| {
                let mut r = Restart { id: 1, key: String::new(), name: String::new(), stage: Stage::Closing, why: String::new() };
                f(&mut r);
                stages.borrow_mut().push(r.stage);
            };
            let answer = match std::env::var("ARU_TEST_ANSWER").as_deref() {
                Ok("yes") => Some(Answer::Yes),
                Ok("stop") => Some(Answer::Stop),
                _ => None,
            };
            let end = restart(&key, say, &|| answer.filter(|_| stages.borrow().contains(&Stage::Asking)));
            println!("\nRESTART {end:?} {:?}", stages.borrow());
            return;
        }
        const APP: &str = r#"import AppKit
let dirty = Bundle.main.bundlePath + "/../dirty"
class D: NSObject, NSApplicationDelegate {
  func applicationShouldTerminate(_ a: NSApplication) -> NSApplication.TerminateReply { FileManager.default.fileExists(atPath: dirty) ? .terminateCancel : .terminateNow }
}
let d = D(); let app = NSApplication.shared; app.delegate = d; app.setActivationPolicy(.regular)
let w = NSWindow(contentRect: NSRect(x: 100, y: 100, width: 300, height: 200), styleMask: [.titled, .closable], backing: .buffered, defer: false)
w.title = "Pad"; w.makeKeyAndOrderFront(nil); app.run()"#;
        let dir = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("aru-restart-{:x}", rand::random::<u64>()));
        let inside = dir.join("Pad.app/Contents/MacOS");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(dir.join("main.swift"), APP).unwrap();
        std::fs::write(inside.join("../Info.plist"), r#"<plist version="1.0"><dict><key>CFBundleExecutable</key><string>Pad</string><key>CFBundleIdentifier</key><string>dev.aru.test.restart</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>"#).unwrap();
        assert!(std::process::Command::new("swiftc").arg(dir.join("main.swift")).arg("-o").arg(inside.join("Pad")).status().unwrap().success());
        let key = dir.join("Pad.app").to_string_lossy().into_owned();
        // Aru's main thread hears which apps come and go; a test has none that
        // does. So each restart here is a process of its own, which has just looked.
        let restarts = |answer: &str| {
            let me = std::env::current_exe().unwrap();
            let out = std::process::Command::new(me).args(["restarts_a_real_mac_app", "--ignored", "--nocapture"]).env("ARU_TEST_RESTART", &key).env("ARU_TEST_ANSWER", answer).output().unwrap();
            String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.split_once("RESTART ").map(|(_, l)| l.to_string())).unwrap_or_else(|| panic!("{out:?}"))
        };
        let pid = || {
            let out = std::process::Command::new("pgrep").arg("-f").arg(format!("{key}/Contents/MacOS/Pad")).output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let pause = || std::thread::sleep(Duration::from_secs(3));
        assert!(std::process::Command::new("open").arg(&key).status().unwrap().success());
        pause();
        let first = pid();
        assert_eq!(restarts("none"), r#"Ok(Some("Restarted Pad.")) [Closing, Starting]"#);
        pause();
        let second = pid();
        assert!(!first.is_empty() && !second.is_empty() && first != second, "{first} -> {second}");
        // Work to lose: it asks, and no is no.
        std::fs::write(dir.join("dirty"), "").unwrap();
        assert_eq!(restarts("stop"), "Ok(None) [Closing, Asking]");
        assert_eq!(pid(), second);
        assert_eq!(restarts("yes"), r#"Ok(Some("Restarted Pad.")) [Closing, Asking, Starting]"#);
        pause();
        assert!(!pid().is_empty() && pid() != second);
        let _ = std::process::Command::new("pkill").arg("-f").arg(&key).status();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
