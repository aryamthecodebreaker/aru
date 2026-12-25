//! Chrome side tabs: move each Chrome profile's tabs between the top and the
//! side, from Aru. Windows only.
//!
//! It is Chrome's own "Show tabs vertically", the one in the menu you get by
//! right-clicking the tab strip. On Windows that menu is the window's system
//! menu, which other programs may read and choose from, so Aru picks the item
//! there: no mouse, no focus, no restart, and Chrome changes every open
//! window of that profile at once. Aru only reads Chrome's files, never
//! writes them.
//!
//! A profile with no open window has nothing to ask, so what you wanted waits
//! in `tool.chrome-tabs.pending` and happens when you next open it.
//!
//! Actions: `list` and `set` ({dirs, on}); both answer with the list.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::{chrome, db, AppState};

const PENDING: &str = "tool.chrome-tabs.pending";
const OLD: &str = "This Chrome can't put tabs on the side yet. Update Chrome, then try again.";

/// Profile folder -> whether its tabs should be on the side once it opens.
pub type Pending = BTreeMap<String, bool>;

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    #[serde(flatten)]
    profile: chrome::Profile,
    gmail: bool,
    /// Tabs on the side: now, or as soon as it opens when `pending`.
    side: bool,
    open: bool,
    pending: bool,
    /// It's open, but this Chrome has no side tabs.
    old: bool,
}

/// One at a time: the waiting thread and the switch must not both toggle.
static ONE: Mutex<()> = Mutex::new(());
static WAITING: AtomicBool = AtomicBool::new(false);

fn load(app: &AppHandle) -> Pending {
    let st = app.state::<AppState>();
    let Ok(db) = st.db.lock() else { return Pending::new() };
    db::get_setting(&db, PENDING).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(app: &AppHandle, p: &Pending) -> Result<(), String> {
    let st = app.state::<AppState>();
    let db = st.db.lock().map_err(|e| e.to_string())?;
    db::set_setting(&db, PENDING, &json!(p).to_string()).map_err(|e| e.to_string())
}

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "list" => Ok(json!(list(&load(app)))),
        "set" => {
            let dirs: Vec<String> = serde_json::from_value(args["dirs"].clone()).map_err(|_| "Which profile?")?;
            let on = args["on"].as_bool().ok_or("On or off?")?;
            let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
            let mut pending = load(app);
            let done = set(&dirs, on, &mut pending);
            save(app, &pending)?;
            if !pending.is_empty() {
                wait_for_windows(app);
            }
            done?;
            Ok(json!(list(&pending)))
        }
        _ => Err(super::unknown("chrome-tabs", action)),
    }
}

pub fn start(app: &AppHandle) {
    if cfg!(windows) && !load(app).is_empty() {
        wait_for_windows(app);
    }
}

/// Looks for the windows of waiting profiles, and ends when none is waiting.
fn wait_for_windows(app: &AppHandle) {
    if WAITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("aru-chrome-tabs".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(2));
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut left = Pending::new();
        crate::life::guarded(|| {
            let mut pending = load(&app);
            if settle(&mut pending) {
                if let Err(e) = save(&app, &pending) {
                    crate::life::log(&format!("chrome side tabs: {e}"));
                }
            }
            left = pending;
        });
        if left.is_empty() {
            // Still holding ONE, so a `set` can't slip in between.
            WAITING.store(false, Ordering::SeqCst);
            return;
        }
    });
    if spawned.is_err() {
        WAITING.store(false, Ordering::SeqCst);
    }
}

/// Every profile and where its tabs are. `None` when Chrome isn't installed.
pub fn list(pending: &Pending) -> Option<Vec<Row>> {
    let profiles = chrome::profiles()?;
    let mut windows = imp::windows();
    let rows = profiles.into_iter().map(|p| {
        let open = windows.remove(&p.dir).unwrap_or_default();
        let sides: Vec<Option<bool>> = open.iter().filter_map(|&w| imp::item(w)).map(|i| side_of(&i.text)).collect();
        let old = !open.is_empty() && sides.is_empty();
        let waits = pending.get(&p.dir).copied();
        Row {
            gmail: is_gmail(p.email.as_deref()),
            side: waits.unwrap_or_else(|| agreed(&sides).unwrap_or_else(|| saved(&p.dir))),
            open: !open.is_empty(),
            pending: waits.is_some(),
            old,
            profile: p,
        }
    });
    Some(rows.collect())
}

/// Moves the tabs of `dirs`: now where a window is open, else once one opens.
/// Goes through all of them even when one fails, then says what went wrong.
fn set(dirs: &[String], on: bool, pending: &mut Pending) -> Result<(), String> {
    let known = chrome::profiles().ok_or("Google Chrome isn't installed.")?;
    let windows = imp::windows();
    let mut wrong = None;
    for dir in dirs {
        if !known.iter().any(|p| &p.dir == dir) {
            wrong = Some("That Chrome profile isn't there any more.".to_string());
            continue;
        }
        pending.remove(dir);
        match windows.get(dir) {
            Some(open) => {
                if let Err(e) = turn(dir, open, on) {
                    wrong = Some(e);
                }
            }
            None if saved(dir) != on => {
                pending.insert(dir.clone(), on);
            }
            None => {}
        }
    }
    wrong.map_or(Ok(()), Err)
}

/// Does what was waiting for profiles that are open now. True if any was done.
pub fn settle(pending: &mut Pending) -> bool {
    let before = pending.len();
    // This runs every two seconds, for days if need be, so it asks for the
    // profile's folder rather than reading the whole list and its pictures.
    pending.retain(|dir, _| chrome::profile_dir(dir).is_none_or(|d| d.is_dir()));
    let windows = imp::windows();
    // One that can't yet (still starting, or a Chrome from before side tabs) keeps waiting.
    pending.retain(|dir, on| !windows.get(dir).is_some_and(|open| turn(dir, open, *on).is_ok()));
    pending.len() != before
}

/// Asks each window that isn't as wanted. Normal windows follow the first
/// one; Incognito ones keep their own, so they are asked too.
fn turn(dir: &str, open: &[isize], on: bool) -> Result<(), String> {
    let mut any = false;
    for &w in open {
        // Pop-ups and the like have no tab strip, so no such item.
        let Some(item) = imp::item(w) else { continue };
        let now = match side_of(&item.text) {
            Some(side) => side,
            // Chrome in a language Aru can't read: go by its saved setting,
            // which can only stand for the first window asked.
            None if any => continue,
            None => saved(dir),
        };
        any = true;
        if now != on && !imp::choose(w, &item) {
            return Err("Chrome didn't answer. Try again in a moment.".into());
        }
    }
    any.then_some(()).ok_or_else(|| OLD.into())
}

fn is_gmail(email: Option<&str>) -> bool {
    email.map(str::to_ascii_lowercase).is_some_and(|e| e.ends_with("@gmail.com") || e.ends_with("@googlemail.com"))
}

/// Where the tabs are, from the item that would move them.
fn side_of(text: &str) -> Option<bool> {
    let t = text.to_lowercase();
    match (t.contains("horizontal"), t.contains("vertical")) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// What all windows say; `None` when they differ or can't be read.
fn agreed(sides: &[Option<bool>]) -> Option<bool> {
    let first = (*sides.first()?)?;
    sides.iter().all(|s| *s == Some(first)).then_some(first)
}

/// Chrome's saved setting, as of the last time it wrote its file (up to ten
/// seconds behind while it runs). The file can be megabytes, so it's only
/// read again once it changes.
fn saved(dir: &str) -> bool {
    static SEEN: Mutex<Option<HashMap<String, (SystemTime, bool)>>> = Mutex::new(None);
    let Some(path) = chrome::profile_dir(dir).map(|d| d.join("Preferences")) else { return false };
    let Ok(at) = std::fs::metadata(&path).and_then(|m| m.modified()) else { return false };
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    if let Some((_, side)) = seen.get(dir).filter(|(t, _)| *t == at) {
        return *side;
    }
    let side = std::fs::read_to_string(&path).is_ok_and(|s| saved_side(&s));
    seen.insert(dir.into(), (at, side));
    side
}

/// Side tabs in a profile's `Preferences`. Off when it was never touched.
fn saved_side(json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return false };
    // Settings that came with the Google account win over this computer's.
    ["/account_values/vertical_tabs/enabled", "/vertical_tabs/enabled"].iter().find_map(|p| v.pointer(p).and_then(Value::as_bool)).unwrap_or(false)
}

/// The profile folder in the command that starts a Chrome window again.
/// `None` for web apps, other browsers and other copies of Chrome.
#[cfg_attr(not(windows), allow(dead_code))]
fn profile_in(relaunch: &str, chrome: &Path) -> Option<String> {
    let exe = chrome.to_string_lossy().to_lowercase();
    let rest = relaunch.trim_start().trim_start_matches('"');
    if !rest.to_lowercase().starts_with(&exe) || relaunch.contains("--app") {
        return None;
    }
    let after = relaunch.split_once("--profile-directory=")?.1;
    // Quoted around the name, or around the whole switch.
    let dir = match after.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => after.split(['"']).next()?.split(" --").next()?,
    };
    Some(dir.trim().to_string()).filter(|d| !d.is_empty())
}

/// The "Show tabs vertically / horizontally" item of a window's menu.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Item {
    id: u32,
    text: String,
}

#[cfg(windows)]
pub mod imp {
    use super::*;
    use crate::tools::wk::win;
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetMenuItemCount, GetMenuItemInfoW, GetSystemMenu, IsWindowVisible, SendMessageTimeoutW, MENUITEMINFOW, MIIM_ID, MIIM_STRING,
        SMTO_ABORTIFHUNG, WM_INITMENUPOPUP, WM_SYSCOMMAND,
    };

    /// Chrome's own number for the item (IDC_TOGGLE_VERTICAL_TABS), for when
    /// its text is in another language.
    const TOGGLE: u32 = 34058;

    /// Chrome's visible windows by profile folder, front to back.
    pub fn windows() -> HashMap<String, Vec<isize>> {
        unsafe extern "system" fn each(w: HWND, l: LPARAM) -> BOOL {
            let mut name = [0u16; 32];
            let n = GetClassNameW(w, &mut name).max(0) as usize;
            if IsWindowVisible(w).as_bool() && String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1" {
                (*(l.0 as *mut Vec<isize>)).push(w.0 as isize);
            }
            BOOL(1)
        }
        let mut found: Vec<isize> = Vec::new();
        let mut out: HashMap<String, Vec<isize>> = HashMap::new();
        let Some(exe) = chrome::binary() else { return out };
        let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
        for w in found {
            if let Some(dir) = win::relaunch_of(w).and_then(|r| profile_in(&r, &exe)) {
                out.entry(dir).or_default().push(w);
            }
        }
        out
    }

    fn send(w: isize, msg: u32, wp: usize, lp: isize) -> bool {
        unsafe { SendMessageTimeoutW(win::hwnd(w), msg, WPARAM(wp), LPARAM(lp), SMTO_ABORTIFHUNG, 1500, None) }.0 != 0
    }

    pub fn item(w: isize) -> Option<Item> {
        let menu = unsafe { GetSystemMenu(win::hwnd(w), false) };
        // Chrome fills its menu in when it's about to show. The high word says
        // it's the window's own menu.
        if menu.is_invalid() || !send(w, WM_INITMENUPOPUP, menu.0 as usize, 1 << 16) {
            return None;
        }
        let mut by_id = None;
        for i in 0..unsafe { GetMenuItemCount(Some(menu)) }.max(0) as u32 {
            let mut buf = [0u16; 256];
            let mut info = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_ID | MIIM_STRING,
                dwTypeData: PWSTR(buf.as_mut_ptr()),
                cch: buf.len() as u32,
                ..Default::default()
            };
            if unsafe { GetMenuItemInfoW(menu, i, true, &mut info) }.is_err() {
                continue;
            }
            let it = Item { id: info.wID, text: String::from_utf16_lossy(&buf[..(info.cch as usize).min(buf.len())]) };
            if side_of(&it.text).is_some() {
                return Some(it);
            }
            if it.id == TOGGLE {
                by_id = Some(it);
            }
        }
        by_id
    }

    /// Picks the item, and waits until it offers the way back.
    pub fn choose(w: isize, was: &Item) -> bool {
        if !send(w, WM_SYSCOMMAND, was.id as usize, 0) {
            return false;
        }
        (0..30).any(|n| {
            std::thread::sleep(Duration::from_millis(if n == 0 { 0 } else { 50 }));
            item(w).is_some_and(|now| now.text != was.text)
        })
    }
}

#[cfg(not(windows))]
pub mod imp {
    use super::*;
    pub fn windows() -> HashMap<String, Vec<isize>> {
        HashMap::new()
    }
    pub fn item(_w: isize) -> Option<Item> {
        None
    }
    pub fn choose(_w: isize, _was: &Item) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_window_it_is() {
        let exe = Path::new(r"C:\Program Files\Google\Chrome\Application\chrome.exe");
        let of = |rest: &str| profile_in(&format!(r#""C:\Program Files\Google\Chrome\Application\chrome.exe" {rest}"#), exe);
        assert_eq!(of("--profile-directory=Default").as_deref(), Some("Default"));
        assert_eq!(of(r#"--profile-directory="Profile 1""#).as_deref(), Some("Profile 1"));
        assert_eq!(of(r#""--profile-directory=Profile 12" --x"#).as_deref(), Some("Profile 12"));
        assert_eq!(of("--profile-directory=Profile 3 --x").as_deref(), Some("Profile 3"));
        // A web app's window, another browser, no profile.
        assert_eq!(of("--profile-directory=Default --app-id=abc"), None);
        assert_eq!(profile_in(r#""C:\Edge\msedge.exe" --profile-directory=Default"#, exe), None);
        assert_eq!(of(""), None);
    }

    #[test]
    fn where_the_tabs_are() {
        assert_eq!(side_of("Show tabs vertically"), Some(false));
        assert_eq!(side_of("Show tabs horizontally"), Some(true));
        assert_eq!(side_of("New &tab\tCtrl+T"), None);
        assert_eq!(agreed(&[Some(true), Some(true)]), Some(true));
        assert_eq!(agreed(&[Some(true), Some(false)]), None);
        assert_eq!(agreed(&[None]), None);
        assert_eq!(agreed(&[]), None);
    }

    #[test]
    fn chromes_saved_setting() {
        assert!(!saved_side("{}"));
        assert!(!saved_side(r#"{"vertical_tabs":{"collapsed_state":false}}"#));
        assert!(saved_side(r#"{"vertical_tabs":{"enabled":true}}"#));
        assert!(!saved_side(r#"{"vertical_tabs":{"enabled":true},"account_values":{"vertical_tabs":{"enabled":false}}}"#));
    }

    #[test]
    fn gmails_and_the_rest() {
        assert!(is_gmail(Some("Alex@Gmail.com")));
        assert!(!is_gmail(Some("alex@example.com")));
        assert!(!is_gmail(None));
    }

    /// Moves real tabs in the Chrome that's installed. It opens and closes
    /// Chrome windows, so it only runs when asked (tools-smoke.yml):
    /// cargo test --lib chrome_tabs::tests::real -- --ignored --nocapture
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_chrome() {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, ShowWindow, SW_MINIMIZE, WM_CLOSE};
        let hwnd = crate::tools::wk::win::hwnd;
        let open = |dir: &str, more: &[&str]| {
            let had = imp::windows().get(dir).map_or(0, Vec::len);
            let args = [format!("--profile-directory={dir}"), "--no-first-run".into(), "--no-default-browser-check".into()];
            // Chrome keeps running by itself; there is nothing to wait for.
            std::process::Command::new(chrome::binary().expect("Chrome")).args(args).args(more).arg("about:blank").spawn().map(drop).unwrap();
            until("a window", || imp::windows().get(dir).is_some_and(|w| w.len() > had));
        };
        let sides = |dir: &str| -> Vec<Option<bool>> { imp::windows().get(dir).into_iter().flatten().filter_map(|&w| imp::item(w)).map(|i| side_of(&i.text)).collect() };
        let row = |dir: &str, p: &Pending| list(p).unwrap().into_iter().find(|r| r.profile.dir == dir).unwrap();
        let (a, b) = ("Default".to_string(), "Profile 1".to_string());
        let mut waiting = Pending::new();

        open(&a, &["--new-window"]);
        open(&a, &["--new-window"]);
        open(&a, &["--incognito"]);
        open(&b, &["--new-window"]);
        until("both profiles listed", || chrome::profiles().unwrap().len() >= 2);
        assert_eq!(sides(&a), [Some(false); 3]);
        println!("start: {:?}", list(&waiting));

        // One profile, and only that one, with a window minimised.
        let _ = unsafe { ShowWindow(hwnd(imp::windows()[&a][0]), SW_MINIMIZE) };
        set(std::slice::from_ref(&a), true, &mut waiting).unwrap();
        assert_eq!(sides(&a), [Some(true); 3], "every window of the profile, Incognito too");
        assert_eq!(sides(&b), [Some(false)], "the other profile stays");
        assert!(row(&a, &waiting).side && !row(&b, &waiting).side);

        // Both at once; asking twice changes nothing.
        for _ in 0..2 {
            set(&[a.clone(), b.clone()], true, &mut waiting).unwrap();
            assert_eq!((sides(&a), sides(&b)), (vec![Some(true); 3], vec![Some(true)]));
        }
        until("Chrome to save it", || saved(&a) && saved(&b));
        set(&[a.clone(), b.clone()], false, &mut waiting).unwrap();
        assert_eq!((sides(&a), sides(&b)), (vec![Some(false); 3], vec![Some(false)]));
        until("Chrome to save it", || !saved(&a) && !saved(&b));

        // Closed: it waits, shows as wanted, and happens on opening.
        for w in imp::windows()[&b].clone() {
            unsafe { PostMessageW(Some(hwnd(w)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        }
        until("it to close", || !imp::windows().contains_key(&b));
        set(std::slice::from_ref(&b), true, &mut waiting).unwrap();
        let r = row(&b, &waiting);
        assert!(r.pending && r.side && !r.open, "{r:?}");
        assert!(!settle(&mut waiting), "nothing to do while it's closed");
        open(&b, &["--new-window"]);
        until("the waiting change", || settle(&mut waiting));
        assert_eq!(sides(&b), [Some(true)]);
        assert!(waiting.is_empty() && !row(&b, &waiting).pending);
        println!("end: {:?}", list(&waiting));
        for w in imp::windows().into_values().flatten() {
            let _ = unsafe { PostMessageW(Some(hwnd(w)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    #[cfg(windows)]
    fn until(what: &str, mut ok: impl FnMut() -> bool) {
        for _ in 0..150 {
            if ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        panic!("waited 30 s for {what}");
    }
}
