//! "Show terminal": bring forward the window an agent is running in.
//!
//! Aru's hook knows which program started it, and Copilot writes it down. From
//! there Aru walks up to the terminal or editor that owns it, brings that
//! window forward and, where the terminal has tabs, picks the right one:
//!
//! - Windows: a console tells Aru its window and title, also for Windows
//!   Terminal, whose tab is then picked by that title. Editors and apps are
//!   found by their window.
//! - macOS: the app that owns the process; Terminal and iTerm2 are also asked
//!   to show the tab with the agent's tty.
//! - Linux: X11 windows only. Wayland doesn't let one app raise another.
//!
//! An agent in tmux is shown in the terminal attached to its session.
//!
//! Nothing here reads what is on the terminal, or types into it.

use std::path::Path;

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// The process an agent runs in. `started` tells it apart from a later
/// process that was given the same id.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Host {
    pub pid: u32,
    pub started: u64,
}

const NO_WINDOW: &str = "Couldn't find its window. It may be closed, or running somewhere Aru can't reach.";
const ENDED: &str = "That session has ended.";

/// Shells that only pass a hook along (`cmd /c aru --aru-hook`).
fn is_shell(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    matches!(n.strip_suffix(".exe").unwrap_or(&n), "sh" | "bash" | "dash" | "zsh" | "fish" | "cmd" | "powershell" | "pwsh")
}

fn processes() -> System {
    let mut sys = System::new();
    // Names, parents and start times only: no memory, disk or command lines.
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys
}

/// A process that runs now, by its id.
pub fn running(pid: u32) -> Option<Host> {
    running_of(vec![pid]).pop()
}

/// The processes in `pids` that run now.
pub fn running_of(mut pids: Vec<u32>) -> Vec<Host> {
    // Each only once, as in `ended`.
    pids.sort_unstable();
    pids.dedup();
    let pids: Vec<Pid> = pids.into_iter().map(Pid::from_u32).collect();
    if pids.is_empty() {
        return vec![];
    }
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing());
    pids.iter().filter_map(|&pid| Some(Host { pid: pid.as_u32(), started: sys.process(pid)?.start_time() })).collect()
}

/// When the longest-running program with `name` in its own name started.
/// None when there is none.
pub fn running_since(name: &str) -> Option<i64> {
    processes().processes().values().filter(|p| p.name().to_string_lossy().to_ascii_lowercase().contains(name)).map(|p| p.start_time() as i64).min()
}

/// The ones whose process is gone, or whose id now belongs to a newer one.
pub fn ended<T>(mut hosts: Vec<(T, Host)>) -> Vec<(T, Host)> {
    if hosts.is_empty() {
        return hosts;
    }
    let mut sys = System::new();
    // Each only once: sysinfo takes a process it's asked about twice for dead.
    let mut pids: Vec<Pid> = hosts.iter().map(|(_, h)| Pid::from_u32(h.pid)).collect();
    pids.sort_unstable();
    pids.dedup();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing());
    // Start times can move a little when the clock is set.
    hosts.retain(|(_, h)| sys.process(Pid::from_u32(h.pid)).is_none_or(|p| p.start_time().abs_diff(h.started) > 60));
    hosts
}

/// The agent behind a running hook: the first program above it that isn't
/// just a shell.
pub fn host_of(hook: u32) -> Option<Host> {
    let sys = processes();
    let mut pid = sys.process(Pid::from_u32(hook))?.parent()?;
    for _ in 0..4 {
        let p = sys.process(pid)?;
        if !is_shell(&p.name().to_string_lossy()) {
            return Some(Host { pid: pid.as_u32(), started: p.start_time() });
        }
        pid = p.parent()?;
    }
    None
}

/// The agent's process and everything above it, nearest first. A parent that
/// started after its child is another process that got a reused id.
fn chain(host: Host) -> Option<Vec<u32>> {
    let sys = processes();
    let mut p = sys.process(Pid::from_u32(host.pid)).filter(|p| p.start_time() == host.started)?;
    let mut out = vec![host.pid];
    // Terminal and iTerm2 start each shell through `login`, which belongs to
    // root: only `ps` may say what started that.
    if cfg!(target_os = "macos") {
        let list = std::process::Command::new("/bin/ps").args(["-axo", "pid=,ppid="]).output().ok()?;
        return Some(climb(host.pid, &String::from_utf8_lossy(&list.stdout)));
    }
    while let Some(up) = p.parent().and_then(|id| sys.process(id)) {
        let id = up.pid().as_u32();
        if out.contains(&id) || out.len() > 30 || up.start_time() > p.start_time() {
            break;
        }
        out.push(id);
        p = up;
    }
    Some(out)
}

/// A process and everything above it, from a `pid ppid` list.
fn climb(pid: u32, list: &str) -> Vec<u32> {
    let parents: std::collections::HashMap<u32, u32> =
        list.lines().filter_map(|l| l.trim().split_once(char::is_whitespace).and_then(|(p, up)| Some((p.parse().ok()?, up.trim().parse().ok()?)))).collect();
    let mut out = vec![pid];
    while let Some(up) = parents.get(&out[out.len() - 1]).filter(|up| **up > 1 && !out.contains(up)) {
        out.push(*up);
    }
    out
}

/// Of several windows of one app (an editor with two projects open), the one
/// that names this project; otherwise the front one.
#[cfg(any(windows, target_os = "linux", test))]
fn pick<T: Copy>(windows: &[(T, String)], project: &str) -> Option<T> {
    let project = project.to_lowercase();
    windows.iter().find(|(_, title)| !project.is_empty() && title.to_lowercase().contains(&project)).or(windows.first()).map(|(w, _)| *w)
}

/// A `codex` process: which one, when it started, where, and whether it's the
/// background server rather than the program in a terminal.
struct CodexProcess {
    host: Host,
    here: bool,
    server: bool,
}

fn codex_processes(cwd: &str) -> Vec<CodexProcess> {
    let mut sys = System::new();
    let kind = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_cwd(UpdateKind::Always);
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    sys.processes()
        .values()
        // Linux lists threads too; they share their process's everything.
        .filter(|p| p.thread_kind().is_none())
        .filter(|p| matches!(p.name().to_string_lossy().to_ascii_lowercase().as_str(), "codex" | "codex.exe"))
        .map(|p| CodexProcess {
            host: Host { pid: p.pid().as_u32(), started: p.start_time() },
            here: p.cwd().is_some_and(|d| same_folder(d, Path::new(cwd))),
            server: p.cmd().iter().any(|a| a == "app-server"),
        })
        .collect()
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Codex in a terminal runs its hooks from one background server for every
/// session, so the hook's parent leads nowhere. The session's own `codex` is
/// the one in its folder that started last before the session did.
fn codex_client(all: &[CodexProcess], server: Host, session_started: i64) -> Option<Host> {
    if !all.iter().any(|p| p.host == server && p.server) {
        return None;
    }
    let mut here: Vec<Host> = all.iter().filter(|p| p.here && !p.server).map(|p| p.host).collect();
    here.sort_by_key(|h| h.started);
    let before = here.iter().rev().find(|h| h.started as i64 <= session_started + 1);
    before.or(here.first()).copied()
}

/// `show` for a Codex session, which may have to be found by its folder.
pub fn show_codex(host: Host, project: &str, cwd: &str, session_started: i64) -> Result<(), String> {
    show(codex_client(&codex_processes(cwd), host, session_started).unwrap_or(host), project)
}

/// Bring the agent's window forward. Says why when it can't.
pub fn show(host: Host, project: &str) -> Result<(), String> {
    let own = chain(host).ok_or(ENDED)?;
    // Inside tmux the window belongs to whoever is attached to the session.
    #[cfg(unix)]
    if let Some(client) = tmux::client(&own).and_then(running).and_then(chain) {
        return os::show(&client, project);
    }
    os::show(&own, project)
}

#[cfg(unix)]
mod tmux {
    use super::{processes, Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};

    /// The `tmux` in a terminal that shows this agent's session (the one used
    /// last, if several do), turned to the agent's pane. None outside tmux, or
    /// when nobody is attached.
    pub fn client(chain: &[u32]) -> Option<u32> {
        let mut sys = processes();
        let server = chain.iter().map(|p| Pid::from_u32(*p)).find(|p| sys.process(*p).is_some_and(|p| p.name().to_string_lossy().starts_with("tmux")))?;
        let agent = Pid::from_u32(chain[0]);
        let more = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always).with_environ(UpdateKind::Always);
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[server, agent]), true, more);
        let env: Vec<String> = sys.process(agent)?.environ().iter().map(|v| v.to_string_lossy().into_owned()).collect();
        let (socket, pane) = place(&env)?;
        // The same program as the server: it may not be on Aru's PATH.
        let program = sys.process(server)?.exe()?;
        let ask = |args: &[&str]| {
            #[cfg(target_os = "linux")]
            let mut cmd = crate::system::linux::command(program);
            #[cfg(not(target_os = "linux"))]
            let mut cmd = std::process::Command::new(program);
            let out = cmd.args(["-S", socket]).args(args).output().ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
        };
        let last = last_used(&ask(&["list-clients", "-t", pane, "-F", "#{client_activity} #{client_pid}"])?)?;
        let _ = ask(&["select-window", "-t", pane]);
        let _ = ask(&["select-pane", "-t", pane]);
        Some(last)
    }

    /// The server's socket and the pane, from what tmux tells its programs.
    pub(super) fn place(env: &[String]) -> Option<(&str, &str)> {
        let get = |k: &str| env.iter().find_map(|v| v.strip_prefix(k)?.strip_prefix('=')).filter(|v| !v.is_empty());
        Some((get("TMUX")?.split(',').next()?, get("TMUX_PANE")?))
    }

    pub(super) fn last_used(clients: &str) -> Option<u32> {
        clients.lines().filter_map(|l| l.split_once(' ').and_then(|(at, pid)| Some((at.parse::<u64>().ok()?, pid.trim().parse().ok()?)))).max().map(|(_, pid)| pid)
    }
}

#[cfg(windows)]
pub use os::run_console_helper;

#[cfg(windows)]
mod os {
    use super::{pick, NO_WINDOW};
    use crate::tools::wk::win;
    use serde_json::Value;
    use std::os::windows::process::CommandExt;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleTitleW, GetConsoleWindow, SetConsoleTitleW};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationSelectionItemPattern, TreeScope_Descendants,
        UIA_ControlTypePropertyId, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetAncestor, GetForegroundWindow, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GA_ROOTOWNER, SW_RESTORE,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// `aru --aru-console <pid> [title]`: join that process's console, print
    /// its window and title as JSON, and set the title if one is given. A
    /// process can only be in one console, so this never runs inside Aru.
    pub fn run_console_helper(pid: u32, title: Option<&str>) {
        use std::io::Write;
        unsafe {
            let _ = FreeConsole();
            if AttachConsole(pid).is_err() {
                return;
            }
            let mut buf = [0u16; 1024];
            let n = GetConsoleTitleW(&mut buf) as usize;
            let old = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
            // Windows Terminal owns a hidden window that stands in for the
            // console; a classic console is its own window.
            let window = GetAncestor(GetConsoleWindow(), GA_ROOTOWNER);
            if let Some(t) = title {
                let _ = SetConsoleTitleW(&HSTRING::from(t));
            }
            let _ = write!(std::io::stdout(), "{}", serde_json::json!({ "window": window.0 as isize, "title": old }));
        }
    }

    struct Console {
        window: isize,
        title: String,
    }

    fn console(pid: u32, set_title: Option<&str>) -> Option<Console> {
        let exe = std::env::current_exe().ok()?;
        // The smoke test runs from a test binary, which has no `--aru-console`.
        #[cfg(test)]
        let exe = std::env::var_os("ARU_SMOKE_EXE").map(std::path::PathBuf::from).unwrap_or(exe);
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("--aru-console").arg(pid.to_string());
        if let Some(t) = set_title {
            cmd.arg(t);
        }
        let out = cmd.creation_flags(CREATE_NO_WINDOW).output().ok()?;
        let v: Value = serde_json::from_slice(&out.stdout).ok()?;
        Some(Console { window: v["window"].as_i64()? as isize, title: v["title"].as_str()?.to_string() })
    }

    fn bring(h: isize) -> Result<(), String> {
        unsafe {
            if IsIconic(win::hwnd(h)).as_bool() {
                let _ = ShowWindow(win::hwnd(h), SW_RESTORE);
            }
            let _ = BringWindowToTop(win::hwnd(h));
            let _ = SetForegroundWindow(win::hwnd(h));
            // The switch isn't always finished when the call returns.
            for _ in 0..10 {
                if GetForegroundWindow() == win::hwnd(h) {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        Err("Windows kept that window in the background. Look for it on the taskbar.".into())
    }

    struct Tab {
        name: String,
        item: IUIAutomationSelectionItemPattern,
    }

    /// The tabs of a Windows Terminal window, by the accessibility names it
    /// gives them.
    fn tabs(window: isize) -> Vec<Tab> {
        unsafe {
            let read = || -> windows::core::Result<Vec<Tab>> {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                if let Ok(u2) = uia.cast::<IUIAutomation2>() {
                    let _ = u2.SetConnectionTimeout(1500);
                    let _ = u2.SetTransactionTimeout(1500);
                }
                let root: IUIAutomationElement = uia.ElementFromHandle(win::hwnd(window))?;
                let is_tab = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_TabItemControlTypeId.0.into())?;
                let found = root.FindAll(TreeScope_Descendants, &is_tab)?;
                let mut out = Vec::new();
                for i in 0..found.Length()? {
                    let el = found.GetElement(i)?;
                    if let Ok(item) = el.GetCurrentPatternAs(UIA_SelectionItemPatternId) {
                        out.push(Tab { name: el.CurrentName()?.to_string(), item });
                    }
                }
                Ok(out)
            };
            read().unwrap_or_default()
        }
    }

    /// Show the tab this console is in. Two tabs can carry the same title
    /// (two fresh Claude Code sessions), so then this one is renamed for a
    /// moment to tell them apart.
    fn select_tab(pid: u32, c: &Console) {
        let all = tabs(c.window);
        if all.len() < 2 {
            return;
        }
        let same: Vec<&Tab> = all.iter().filter(|t| t.name == c.title).collect();
        if let [only] = same[..] {
            let _ = unsafe { only.item.Select() };
            return;
        }
        let mark = format!("Aru {pid}");
        if console(pid, Some(&mark)).is_none() {
            return;
        }
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if let Some(t) = tabs(c.window).iter().find(|t| t.name == mark) {
                let _ = unsafe { t.item.Select() };
                break;
            }
        }
        let _ = console(pid, Some(&c.title));
    }

    pub fn show(chain: &[u32], project: &str) -> Result<(), String> {
        // The agent's own console: right for a classic console and for
        // Windows Terminal, however it was started.
        if let Some(c) = console(chain[0], None).filter(|c| win::alive(c.window) && unsafe { IsWindowVisible(win::hwnd(c.window)) }.as_bool()) {
            select_tab(chain[0], &c);
            return bring(c.window);
        }
        // An editor's terminal or a desktop app: the nearest program above
        // the agent that has a window.
        let windows = win::app_windows();
        for pid in chain {
            let own: Vec<(isize, String)> = windows.iter().filter(|h| win::pid_of(**h) == *pid).map(|h| (*h, win::title_of(*h))).collect();
            // Explorer starts programs; its folder windows aren't theirs.
            if win::exe_of_pid(*pid).is_some_and(|p| p.to_ascii_lowercase().ends_with("\\explorer.exe")) {
                break;
            }
            if let Some(h) = pick(&own, project) {
                return bring(h);
            }
        }
        Err(NO_WINDOW.into())
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::NO_WINDOW;
    use crate::system::macos;

    /// The agent's terminal device, such as `/dev/ttys003`.
    fn tty(pid: u32) -> Option<String> {
        let out = std::process::Command::new("/bin/ps").args(["-o", "tty=", "-p", &pid.to_string()]).output().ok()?;
        let t = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (t.starts_with("tty") && t.chars().all(|c| c.is_ascii_alphanumeric())).then(|| format!("/dev/{t}"))
    }

    fn tab_script(bundle: &str, tty: &str) -> Option<String> {
        match bundle {
            "com.apple.Terminal" => Some(format!(
                "tell application \"Terminal\"\nrepeat with w in windows\nrepeat with t in tabs of w\nif tty of t is \"{tty}\" then\nset selected of t to true\nset index of w to 1\nreturn\nend if\nend repeat\nend repeat\nend tell"
            )),
            "com.googlecode.iterm2" => Some(format!(
                "tell application \"iTerm2\"\nrepeat with w in windows\nrepeat with t in tabs of w\nrepeat with s in sessions of t\nif tty of s is \"{tty}\" then\nselect w\nselect t\nselect s\nreturn\nend if\nend repeat\nend repeat\nend repeat\nend tell"
            )),
            _ => None,
        }
    }

    pub fn show(chain: &[u32], _project: &str) -> Result<(), String> {
        let (pid, bundle) = chain.iter().find_map(|p| macos::app_bundle(*p as i32).map(|b| (*p as i32, b))).ok_or(NO_WINDOW)?;
        macos::activate_pid(pid);
        // macOS asks once whether Aru may control the terminal. Without it
        // the app still came forward, just not the exact tab. The script waits
        // for that answer, so Aru doesn't wait for the script.
        if let Some(script) = tty(chain[0]).and_then(|t| tab_script(&bundle, &t)) {
            std::thread::spawn(move || macos::osascript(&script));
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::{pick, NO_WINDOW};
    use crate::system::linux;

    pub(super) fn window_id(environ: &[u8]) -> Option<u32> {
        environ.split(|b| *b == 0).find_map(|v| std::str::from_utf8(v.strip_prefix(b"WINDOWID=")?).ok()?.parse().ok())
    }

    pub fn show(chain: &[u32], project: &str) -> Result<(), String> {
        let windows = linux::windows();
        for pid in chain {
            let own: Vec<(u32, String)> = windows.iter().filter(|w| w.1 == *pid).map(|w| (w.0, w.2.clone())).collect();
            if let Some(w) = pick(&own, project) {
                linux::activate_window(w);
                return Ok(());
            }
        }
        // Some terminals (xterm) don't tag their window with a process id, but
        // tell the programs in them which window it is.
        let told = std::fs::read(format!("/proc/{}/environ", chain[0])).ok().and_then(|env| window_id(&env));
        if let Some(w) = told.and_then(|id| linux::app_window_of(id, |w| windows.iter().any(|x| x.0 == w))) {
            linux::activate_window(w);
            return Ok(());
        }
        Err(if linux::wayland_session() { "On Wayland, Aru can't bring another app's window forward.".into() } else { NO_WINDOW.into() })
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod os {
    pub fn show(_chain: &[u32], _project: &str) -> Result<(), String> {
        Err(super::NO_WINDOW.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sessions_of_one_process_both_live() {
        let me = running(std::process::id()).unwrap();
        assert!(ended(vec![("one", me), ("two", me)]).is_empty());
        assert_eq!(ended(vec![("one", Host { started: 1, ..me }), ("two", me)]).len(), 1, "its id was used again");
    }

    #[test]
    fn shells_are_not_agents() {
        for s in ["sh", "bash", "cmd.exe", "PowerShell.exe", "pwsh"] {
            assert!(is_shell(s), "{s}");
        }
        for s in ["claude.exe", "node", "codex", "shell"] {
            assert!(!is_shell(s), "{s}");
        }
    }

    #[test]
    fn climbs_through_a_process_that_belongs_to_root() {
        let list = "    1     0\n  500     1\n  610   500\n 1200   610\n junk\n 1300  1200\n";
        assert_eq!(climb(1300, list), [1300, 1200, 610, 500]);
        assert_eq!(climb(9, list), [9]);
        assert_eq!(climb(7, "7 8\n8 7\n"), [7, 8]);
    }

    #[cfg(unix)]
    #[test]
    fn finds_the_terminal_around_tmux() {
        let env = ["HOME=/home/a", "TMUX=/tmp/tmux-1000/default,1234,0", "TMUX_PANE=%3"].map(str::to_string);
        assert_eq!(tmux::place(&env), Some(("/tmp/tmux-1000/default", "%3")));
        assert_eq!(tmux::place(&env[..1]), None);
        assert_eq!(tmux::last_used("1766700000 41\n1766700050 42\n"), Some(42));
        assert_eq!(tmux::last_used(""), None);
    }

    #[test]
    fn picks_the_window_that_names_the_project() {
        let w = [(1, "notes - Editor".to_string()), (2, "main.rs - Aru - Editor".to_string())];
        assert_eq!(pick(&w, "aru"), Some(2));
        assert_eq!(pick(&w, "website"), Some(1), "no match: the front one");
        assert_eq!(pick(&w, ""), Some(1));
        assert_eq!(pick::<i32>(&[], "aru"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_the_window_a_terminal_names() {
        assert_eq!(os::window_id(b"HOME=/root\0WINDOWID=20971532\0TERM=xterm\0"), Some(20971532));
        assert_eq!(os::window_id(b"MYWINDOWID=1\0WINDOWID=\0"), None);
    }

    #[test]
    fn finds_codex_behind_its_background_server() {
        let p = |pid, started, here, server| CodexProcess { host: Host { pid, started }, here, server };
        let all = [p(1, 10, true, true), p(2, 100, true, false), p(3, 200, true, false), p(4, 150, false, false)];
        let server = all[0].host;
        assert_eq!(codex_client(&all, server, 205).map(|h| h.pid), Some(3));
        assert_eq!(codex_client(&all, server, 110).map(|h| h.pid), Some(2));
        assert_eq!(codex_client(&all[..1], server, 110), None, "the Codex app: its own server is right");
        assert_eq!(codex_client(&all, all[1].host, 205), None, "the hook came from the terminal itself");
    }

    #[test]
    fn a_reused_process_id_is_not_the_agent() {
        let sys = processes();
        let me = std::process::id();
        let started = sys.process(Pid::from_u32(me)).unwrap().start_time();
        assert_eq!(chain(Host { pid: me, started }).unwrap()[0], me);
        assert!(chain(Host { pid: me, started: started + 100 }).is_none());
        assert_eq!(show(Host { pid: me, started: started + 100 }, ""), Err(ENDED.into()));
    }

    /// Brings one real terminal forward. Needs a desktop, so agents-smoke.yml
    /// runs it, once per terminal it opened: `ARU_SMOKE_PID=<shell's pid>`.
    #[test]
    #[ignore]
    fn shows_a_real_terminal() {
        let pid: u32 = std::env::var("ARU_SMOKE_PID").unwrap().parse().unwrap();
        let started = processes().process(Pid::from_u32(pid)).expect("the shell is running").start_time();
        show(Host { pid, started }, "").unwrap();
        if cfg!(target_os = "macos") {
            // The tab is picked in the background.
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    }

    /// Prints the hook command Codex gets, for agents-smoke.yml.
    #[test]
    #[ignore]
    fn prints_codex_hooks() {
        let mut v = serde_json::json!({});
        crate::agents::install_codex_hooks(v.as_object_mut().unwrap(), &std::env::var("ARU_SMOKE_EXE").unwrap(), cfg!(windows)).unwrap();
        std::fs::write(std::env::var("ARU_SMOKE_OUT").unwrap(), v.to_string()).unwrap();
    }
}
