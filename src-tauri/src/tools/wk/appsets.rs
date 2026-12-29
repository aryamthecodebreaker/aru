//! App sets: save the apps you have open and where their windows sit, then
//! bring the whole set back in one click. Apps that are already running are
//! moved into place; the rest are started and placed as their windows appear.

use serde::{Deserialize, Serialize};

use super::geom::Rect;

/// One window of a saved set.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AppWin {
    /// What people call it: "chrome", "Code", "Safari".
    pub name: String,
    /// Program path (.exe on Windows, .app bundle on a Mac, the menu entry or
    /// the program on Linux).
    pub path: String,
    /// Windows Store / web app id, launched through the Apps folder.
    #[serde(default)]
    pub aumid: Option<String>,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub title: String,
    pub rect: Rect,
    /// "normal", "max" or "min".
    #[serde(default = "normal")]
    pub state: String,
}

fn normal() -> String {
    "normal".into()
}

#[derive(Serialize, Default, Debug)]
pub struct Report {
    pub moved: usize,
    pub started: usize,
    /// Apps that didn't start or never showed a window, with why.
    pub failed: Vec<String>,
}

/// Programs not worth saving in a set: Aru, shells of the desktop, setup.
pub fn skip_program(path: &str) -> bool {
    let p = path.to_lowercase().replace('/', "\\");
    let name = p.rsplit('\\').next().unwrap_or(&p).to_string();
    // The trailing underscore is deliberate: Store apps run inside
    // ApplicationFrameHost, and store_app() below needs their windows to reach
    // it so it can read their AUMID.
    let skip = [
        "aru.exe", "explorer.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "textinputhost.exe",
        "lockapp.exe", "systemsettingsbroker.exe", "applicationframehost.exe_", "dwm.exe", "widgets.exe", "peopleapp.exe",
    ];
    skip.contains(&name.as_str()) || p.ends_with("/aru.app") || p.ends_with("\\aru.app") || p.contains("\\windows\\systemapps\\")
}

/// Split saved launch arguments on whitespace, keeping quoted groups intact.
#[cfg_attr(not(windows), allow(dead_code))]
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut arg = String::new();
    let mut quoted = false;
    let mut any = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '\\' if quoted && chars.peek() == Some(&'"') => {
                arg.push('"');
                chars.next();
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut arg));
                    any = false;
                }
            }
            c => {
                arg.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(arg);
    }
    out
}

/// Which saved entry a running window should fill: the first entry not yet
/// placed whose program matches. Matching is by Store id when the entry has
/// one, else by program path.
pub fn matches(entry: &AppWin, path: &str, aumid: Option<&str>) -> bool {
    match (&entry.aumid, aumid) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (Some(_), None) => false,
        (None, _) => !entry.path.is_empty() && same_path(&entry.path, path),
    }
}

/// One program's path, written two ways? Windows doesn't mind the case.
/// Elsewhere the disk decides: some hold both "Foo" and "foo".
pub fn same_path(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_end_matches('/'), b.trim_end_matches('/'));
    let same_file = || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b);
    a == b || (a.to_lowercase() == b.to_lowercase() && (a.contains('\\') || same_file()))
}

/// What to say of an app that didn't get all its windows in place. `there`
/// is how many it has.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn left_over(name: &str, wanted: usize, there: usize, placed: usize, problem: Option<String>) -> Option<String> {
    if placed >= wanted {
        return None;
    }
    let windows = |n: usize| if n == 1 { "1 window".to_string() } else { format!("{n} windows") };
    Some(match problem {
        Some(p) => format!("{name}: {p}"),
        None if there == 0 => format!("{name}: it has no window open"),
        None if placed < wanted.min(there) => format!("{name}: {} wouldn't move", windows(wanted.min(there) - placed)),
        None => format!("{name}: {} not open", windows(wanted - there)),
    })
}

/// Clean a set from the UI: drop entries with nothing to launch, cap at 30.
pub fn clean(list: Vec<AppWin>) -> Vec<AppWin> {
    list.into_iter().filter(|a| !a.path.is_empty() || a.aumid.is_some()).filter(|a| a.rect.w > 0 && a.rect.h > 0).take(30).collect()
}

pub fn capture() -> Vec<AppWin> {
    imp::capture()
}

pub fn launch(list: Vec<AppWin>) -> Report {
    imp::launch(clean(list))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::tools::wk::{geom, win};
    use std::collections::HashSet;
    use std::time::{Duration, Instant};
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MAXIMIZE, SW_MINIMIZE};

    struct Running {
        h: isize,
        path: String,
        aumid: Option<String>,
    }

    fn running() -> Vec<Running> {
        win::app_windows()
            .into_iter()
            .filter_map(|h| {
                let path = win::exe_of_pid(win::pid_of(h))?;
                let aumid = store_app(&path).then(|| win::aumid_of(h)).flatten();
                Some(Running { h, path, aumid })
            })
            .collect()
    }

    /// Store apps run inside ApplicationFrameHost or from WindowsApps; they
    /// start through their app id, not their exe.
    fn store_app(path: &str) -> bool {
        let p = path.to_lowercase();
        p.ends_with("\\applicationframehost.exe") || p.contains("\\windowsapps\\")
    }

    pub fn capture() -> Vec<AppWin> {
        running()
            .into_iter()
            .filter(|r| !skip_program(&r.path) || r.aumid.is_some())
            .filter(|r| !(r.path.to_lowercase().ends_with("\\applicationframehost.exe") && r.aumid.is_none()))
            .filter_map(|r| {
                let rect = win::normal_rect(r.h)?;
                let title = win::title_of(r.h);
                let name = match &r.aumid {
                    Some(_) => title.rsplit(" - ").next().unwrap_or(&title).to_string(),
                    None => {
                        let n = win::exe_name(&r.path);
                        n.strip_suffix(".exe").unwrap_or(&n).to_string()
                    }
                };
                Some(AppWin { name, path: r.path, aumid: r.aumid, args: String::new(), title, rect, state: win::state_of(r.h).to_string() })
            })
            .collect()
    }

    fn start(a: &AppWin) -> Result<(), String> {
        let mut cmd = match &a.aumid {
            Some(id) => {
                let mut c = std::process::Command::new("explorer.exe");
                c.arg(format!("shell:AppsFolder\\{id}"));
                c
            }
            None => {
                let mut c = std::process::Command::new(&a.path);
                if let Some(dir) = std::path::Path::new(&a.path).parent() {
                    c.current_dir(dir);
                }
                for part in split_args(&a.args) {
                    c.arg(part);
                }
                c
            }
        };
        cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    fn place(h: isize, a: &AppWin, screens: &[Rect]) {
        let r = geom::fit_rect(&a.rect, screens);
        win::move_to(h, &r);
        unsafe {
            match a.state.as_str() {
                "max" => {
                    let _ = ShowWindow(win::hwnd(h), SW_MAXIMIZE);
                }
                "min" => {
                    let _ = ShowWindow(win::hwnd(h), SW_MINIMIZE);
                }
                _ => {}
            }
        }
    }

    pub fn launch(list: Vec<AppWin>) -> Report {
        let mut report = Report::default();
        let screens = win::screens();
        let before = running();
        let known: HashSet<isize> = before.iter().map(|r| r.h).collect();
        let mut used: HashSet<isize> = HashSet::new();
        let mut waiting: Vec<&AppWin> = Vec::new();
        let mut asked: HashSet<String> = HashSet::new();

        for a in &list {
            if let Some(r) = before.iter().find(|r| !used.contains(&r.h) && matches(a, &r.path, r.aumid.as_deref())) {
                used.insert(r.h);
                place(r.h, a, &screens);
                report.moved += 1;
                continue;
            }
            match start(a) {
                Ok(()) => {
                    report.started += 1;
                    asked.insert(a.path.to_lowercase());
                    waiting.push(a);
                }
                Err(e) => report.failed.push(format!("{}: {e}", a.name)),
            }
        }

        // New windows: wait up to 20 s for each started app to show one.
        let deadline = Instant::now() + Duration::from_secs(20);
        while !waiting.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(300));
            let now = running();
            waiting.retain(|a| {
                let fresh = now.iter().find(|r| !known.contains(&r.h) && !used.contains(&r.h) && matches(a, &r.path, r.aumid.as_deref()));
                match fresh {
                    Some(r) => {
                        // A just-opened window can still be laying itself out.
                        std::thread::sleep(Duration::from_millis(250));
                        used.insert(r.h);
                        place(r.h, a, &screens);
                        false
                    }
                    None => true,
                }
            });
        }
        for a in waiting {
            report.failed.push(format!("{}: no window showed up within 20 seconds", a.name));
        }
        report
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::tools::wk::{geom, mac};
    use std::time::{Duration, Instant};

    pub fn capture() -> Vec<AppWin> {
        mac::app_windows()
            .into_iter()
            .filter(|w| !skip_program(&w.path))
            .map(|w| AppWin { name: w.name, path: w.path, aumid: None, args: String::new(), title: w.title, rect: w.rect, state: "normal".into() })
            .collect()
    }

    pub fn launch(list: Vec<AppWin>) -> Report {
        let mut report = Report::default();
        let screens = mac::screens();
        // Group by app: a Mac app owns all its windows.
        let mut apps: Vec<Vec<&AppWin>> = Vec::new();
        for a in &list {
            match apps.iter_mut().find(|wins| same_path(&wins[0].path, &a.path)) {
                Some(wins) => wins.push(a),
                None => apps.push(vec![a]),
            }
        }
        // Without access no window can be seen or moved: open the apps, and
        // say so once instead of waiting 20 seconds for each.
        if let Some(why) = mac::move_problem() {
            for first in apps.iter().map(|wins| wins[0]).filter(|a| mac::pid_for_bundle_path(&a.path).is_none()) {
                match mac::open_app(&first.path) {
                    Ok(_) => report.started += 1,
                    Err(e) => report.failed.push(format!("{}: {e}", first.name)),
                }
            }
            report.failed.push(why);
            return report;
        }
        for wins in apps {
            let first = wins[0];
            let running = mac::pid_for_bundle_path(&first.path);
            let pid = match running {
                Some(pid) => pid,
                None => {
                    if let Err(e) = mac::open_app(&first.path) {
                        report.failed.push(format!("{}: {e}", first.name));
                        continue;
                    }
                    let deadline = Instant::now() + Duration::from_secs(20);
                    let mut got = None;
                    while Instant::now() < deadline {
                        std::thread::sleep(Duration::from_millis(400));
                        if let Some(pid) = mac::pid_for_bundle_path(&first.path) {
                            if mac::window_count(pid) > 0 {
                                got = Some(pid);
                                break;
                            }
                        }
                    }
                    match got {
                        Some(p) => p,
                        None => {
                            report.failed.push(format!("{}: no window showed up within 20 seconds", first.name));
                            continue;
                        }
                    }
                }
            };
            let rects: Vec<Rect> = wins.iter().map(|w| geom::fit_rect(&w.rect, &screens)).collect();
            let (there, placed) = (mac::window_count(pid), mac::place_windows(pid, &rects));
            if running.is_some() {
                report.moved += placed;
            } else {
                // It did start, wherever its windows are.
                report.started += placed.max(1);
            }
            report.failed.extend(left_over(&first.name, wins.len(), there, placed, mac::move_problem()));
        }
        report
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::system::linux::desktop_entries;
    use crate::tools::wk::{geom, linux};
    use std::collections::HashSet;
    use std::path::Path;
    use std::time::{Duration, Instant};

    pub fn capture() -> Vec<AppWin> {
        let entries = desktop_entries();
        linux::app_windows()
            .into_iter()
            .filter_map(|w| {
                let (name, path) = linux::starts_with(&w, &entries)?;
                let rect = linux::frame(w.id)?;
                let state = if w.min { "min" } else if w.max { "max" } else { "normal" };
                Some(AppWin { name, path: path.to_string_lossy().into_owned(), aumid: None, args: String::new(), title: w.title, rect, state: state.into() })
            })
            .collect()
    }

    /// None: it's where it belongs. Else what to say.
    fn place(id: u32, a: &AppWin, screens: &[Rect]) -> Option<String> {
        let moved = linux::move_to(id, &geom::fit_rect(&a.rect, screens));
        match a.state.as_str() {
            "max" => linux::maximise(id, true),
            "min" => linux::minimise(id),
            _ => {}
        }
        (!moved).then(|| format!("{}: its window wouldn't move", if a.title.is_empty() { &a.name } else { &a.title }))
    }

    pub fn launch(list: Vec<AppWin>) -> Report {
        let mut report = Report::default();
        let screens = linux::screens();
        let entries = desktop_entries();
        let running = || -> Vec<(u32, String)> { linux::app_windows().iter().filter_map(|w| Some((w.id, linux::starts_with(w, &entries)?.1.to_string_lossy().into_owned()))).collect() };
        let before = running();
        let mut used: HashSet<u32> = HashSet::new();
        let mut waiting: Vec<&AppWin> = Vec::new();
        for a in &list {
            if let Some((id, _)) = before.iter().find(|(id, path)| !used.contains(id) && matches(a, path, None)) {
                used.insert(*id);
                match place(*id, a, &screens) {
                    None => report.moved += 1,
                    Some(why) => report.failed.push(why),
                }
                continue;
            }
            match linux::launch(Path::new(&a.path)) {
                Ok(()) => {
                    report.started += 1;
                    waiting.push(a);
                }
                Err(e) => report.failed.push(format!("{}: {e}", a.name)),
            }
        }
        // New windows: up to 20 s for each app that was started to show one.
        used.extend(before.iter().map(|(id, _)| *id));
        let deadline = Instant::now() + Duration::from_secs(20);
        while !waiting.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(300));
            let now = running();
            waiting.retain(|a| {
                let Some((id, _)) = now.iter().find(|(id, path)| !used.contains(id) && matches(a, path, None)) else { return true };
                // It can still be laying itself out.
                std::thread::sleep(Duration::from_millis(250));
                used.insert(*id);
                report.failed.extend(place(*id, a, &screens));
                false
            });
        }
        for a in waiting {
            report.failed.push(format!("{}: no window showed up within 20 seconds", a.name));
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(path: &str, aumid: Option<&str>) -> AppWin {
        AppWin {
            name: "x".into(),
            path: path.into(),
            aumid: aumid.map(String::from),
            args: String::new(),
            title: String::new(),
            rect: Rect { x: 0, y: 0, w: 100, h: 100 },
            state: "normal".into(),
        }
    }

    #[test]
    fn matches_by_path_or_store_id() {
        let chrome = w(r"C:\Program Files\Google\Chrome\Application\chrome.exe", None);
        assert!(matches(&chrome, r"c:\program files\google\chrome\application\CHROME.EXE", None));
        assert!(!matches(&chrome, r"C:\Windows\notepad.exe", None));
        let calc = w(r"C:\Windows\System32\ApplicationFrameHost.exe", Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        assert!(matches(&calc, "whatever", Some("microsoft.windowscalculator_8wekyb3d8bbwe!app")));
        assert!(!matches(&calc, r"C:\Windows\System32\ApplicationFrameHost.exe", None));
    }

    #[test]
    fn two_programs_that_differ_in_case_are_two() {
        let d = std::env::temp_dir().join(format!("aru-same-path-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (big, small) = (d.join("Foo"), d.join("foo"));
        std::fs::write(&big, "1").unwrap();
        let one_file = small.exists();
        std::fs::write(&small, "2").unwrap();
        let (big, small) = (big.to_str().unwrap(), small.to_str().unwrap());
        assert_eq!(same_path(big, small), one_file || cfg!(windows));
        assert!(same_path("/Applications/A.app/", "/Applications/A.app"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn windows_that_didnt_move_are_told() {
        assert_eq!(left_over("Foo", 2, 3, 2, None), None);
        assert_eq!(left_over("Foo", 2, 2, 0, Some("Allow Aru".into())).as_deref(), Some("Foo: Allow Aru"));
        assert_eq!(left_over("Foo", 2, 0, 0, None).as_deref(), Some("Foo: it has no window open"));
        assert_eq!(left_over("Foo", 2, 2, 1, None).as_deref(), Some("Foo: 1 window wouldn't move"));
        assert_eq!(left_over("Foo", 3, 1, 1, None).as_deref(), Some("Foo: 2 windows not open"));
    }

    #[test]
    fn skips_the_desktop_itself() {
        assert!(skip_program(r"C:\Windows\explorer.exe"));
        assert!(skip_program(r"C:\Program Files\Aru\aru.exe"));
        assert!(skip_program("/Applications/Aru.app"));
        assert!(!skip_program(r"C:\Windows\System32\notepad.exe"));
        assert!(!skip_program("/Applications/Safari.app"));
    }

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(
            split_args(r#"--profile "C:\Users\Me\My Profile" --flag"#),
            vec!["--profile", r"C:\Users\Me\My Profile", "--flag"]
        );
        assert_eq!(split_args(r#"""quoted"""#), vec!["quoted"]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn cleans_sets() {
        let mut bad = w("", None);
        bad.rect.w = 0;
        let list = clean(vec![w("a.exe", None), bad, w("", Some("id"))]);
        assert_eq!(list.len(), 2);
        let set: Vec<AppWin> = serde_json::from_str(r#"[{"name":"n","path":"p.exe","rect":{"x":1,"y":2,"w":3,"h":4}}]"#).unwrap();
        assert_eq!(set[0].state, "normal");
        assert_eq!(set[0].aumid, None);
    }
}
