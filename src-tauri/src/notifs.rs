//! Windows notifications on the notch: off until the user turns it on.
//!
//! What is public and documented: asking for access and reading
//! (`UserNotificationListener`), and whether Do not disturb is on
//! (`ToastNotificationManagerForUser.NotificationMode`, newer Windows 11
//! only; without it Aru can't keep quiet when asked to, so the feature isn't
//! offered). What isn't there: the listener's "something arrived" event needs
//! an app package, which Aru's installer isn't. Windows does note each
//! arrival under its notification settings in the registry, so Aru sleeps on
//! that key and then asks the listener. Nothing polls, and what the registry
//! says is never used, only that it changed.
//!
//! Notification text is private: it goes to Aru's own windows and nowhere
//! else. It is never saved and never logged. Only the names of the apps that
//! sent something are kept, for the list of which ones may show.

// The rules are tested on every system, but only Windows has anything to feed them.
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashSet;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{db, AppState};

const ON: &str = "notifs.on";
/// "0": say which app, not what it says.
const TEXT: &str = "notifs.text";
/// The app ids switched off, and the apps seen so far (newest first).
const OFF: &str = "notifs.off";
const APPS: &str = "notifs.apps";
/// Windows' own senders the user asked to see. The rest of them stay hidden.
const SYSTEM_ON: &str = "notifs.system";
const MAX_APPS: usize = 60;
/// Older ones never pop up, whatever made them look new (access given back,
/// Windows rebuilding its list).
const FRESH_SECS: i64 = 60;
const MAX_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sender {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: u32,
    pub app: Sender,
    pub title: String,
    pub body: String,
    /// Unix seconds.
    pub at: i64,
    /// The same moment as exactly as Windows gives it: an app that replaces
    /// its notification (a chat with a second message) can keep the id.
    #[serde(skip)]
    pub made: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Ok,
    /// This system doesn't tell apps when Do not disturb is on.
    Old,
    /// Switched off in Windows' privacy settings.
    Blocked,
}

#[derive(Debug, Serialize)]
pub struct NotifState {
    pub support: Support,
    pub on: bool,
    /// Do not disturb is on: nothing pops up.
    pub quiet: bool,
    pub items: Vec<Item>,
    pub apps: Vec<SenderChoice>,
}

#[derive(Debug, Serialize)]
pub struct SenderChoice {
    pub id: String,
    pub name: String,
    pub shown: bool,
    /// Windows itself, not an app: hidden until asked for.
    pub system: bool,
}

/// Which senders show: every app until it's switched off, and none of
/// Windows' own notices (battery, storage, AutoPlay) until switched on.
#[derive(Debug, Default)]
struct Choices {
    off: Vec<String>,
    system_on: Vec<String>,
}

impl Choices {
    fn load(conn: &Connection) -> Self {
        Self { off: list(conn, OFF), system_on: list(conn, SYSTEM_ON) }
    }

    fn shows(&self, id: &str) -> bool {
        let has = |v: &[String]| v.iter().any(|x| x == id);
        if is_system(id) { has(&self.system_on) } else { !has(&self.off) }
    }

    fn set(&mut self, id: String, shown: bool) {
        let system = is_system(&id);
        let named = if system { &mut self.system_on } else { &mut self.off };
        named.retain(|x| *x != id);
        if shown == system {
            named.push(id);
        }
    }

    fn save(&self, conn: &Connection) -> Result<(), String> {
        for (key, v) in [(OFF, &self.off), (SYSTEM_ON, &self.system_on)] {
            db::set_setting(conn, key, &serde_json::to_string(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ rules

/// Whether an app id is a part of Windows. Its own parts are signed with one
/// publisher (cw5n1h2txyewy) or named Windows.something; the Store and Windows
/// Security are packaged like ordinary Microsoft apps, so they're named.
fn is_system(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    ["windows.", "microsoft.windows.", "microsoft.windowsstore_", "microsoft.sechealthui_"].iter().any(|p| id.starts_with(p)) || id.contains("_cw5n1h2txyewy")
}

/// A notification's lines as a title and one line under it.
fn lines(texts: &[String]) -> (String, String) {
    let mut clean = texts.iter().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
    let title = clean.next().unwrap_or_default();
    let body = clean.collect::<Vec<_>>().join(" · ");
    let cut = |s: String| s.chars().take(MAX_CHARS).collect();
    (cut(title), cut(body))
}

/// The ones that arrived since the last look, oldest first.
#[derive(Default)]
struct Arrivals {
    seen: Option<HashSet<(u32, i64)>>,
}

impl Arrivals {
    /// None: the list is as it was.
    fn step(&mut self, now: &[Item], at: i64) -> Option<Vec<Item>> {
        let ids: HashSet<_> = now.iter().map(|i| (i.id, i.made)).collect();
        if self.seen.as_ref() == Some(&ids) {
            return None;
        }
        // The first look only learns what was already waiting.
        let Some(before) = self.seen.replace(ids) else { return Some(vec![]) };
        let mut new: Vec<Item> = now.iter().filter(|i| !before.contains(&(i.id, i.made)) && at - i.at <= FRESH_SECS).cloned().collect();
        new.sort_by_key(|i| (i.made, i.id));
        Some(new)
    }
}

/// What the pill shows: who it's from and what it says, or only that the app
/// has something if the text is switched off.
fn face(i: &Item, text: bool) -> (String, String) {
    match (text, i.title.as_str(), i.body.as_str()) {
        (false, ..) | (_, "", "") => (i.app.name.clone(), "New notification".into()),
        (_, t, "") => (i.app.name.clone(), t.into()),
        (_, "", b) => (i.app.name.clone(), b.into()),
        (_, t, b) => (t.into(), b.into()),
    }
}

fn list<T: serde::de::DeserializeOwned>(conn: &Connection, key: &str) -> Vec<T> {
    db::get_setting(conn, key).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}

fn is_on(conn: &Connection) -> bool {
    db::get_setting(conn, ON).as_deref() == Some("1")
}

/// `known` with the senders of `items` added, or None if it has them all.
fn with_senders(known: &[Sender], items: &[Item]) -> Option<Vec<Sender>> {
    let mut all = known.to_vec();
    for i in items {
        match all.iter_mut().find(|k| k.id == i.app.id) {
            Some(k) => k.name.clone_from(&i.app.name),
            None => all.insert(0, i.app.clone()),
        }
    }
    all.truncate(MAX_APPS);
    (all != known).then_some(all)
}

fn remember(conn: &Connection, items: &[Item]) {
    if let Some(v) = with_senders(&list(conn, APPS), items).and_then(|a| serde_json::to_string(&a).ok()) {
        let _ = db::set_setting(conn, APPS, &v);
    }
}

// --------------------------------------------------------------- the notch

/// One look at the list: new ones from apps the user lets through go to the
/// notch, unless Do not disturb is on. The notch shows them in turn.
#[cfg(windows)]
fn look(app: &AppHandle, arrivals: &mut Arrivals) {
    let items = match imp::read() {
        Ok(v) => v,
        Err(e) => return crate::life::log(&format!("notifications: can't read them ({:#010x})", e.code().0)),
    };
    let Some(new) = arrivals.step(&items, chrono::Utc::now().timestamp()) else { return };
    let (choices, text) = {
        let st = app.state::<AppState>();
        let conn = st.db.lock().unwrap_or_else(|e| e.into_inner());
        remember(&conn, &items);
        (Choices::load(&conn), db::get_setting(&conn, TEXT).as_deref() != Some("0"))
    };
    let _ = app.emit("notifs:changed", ());
    let new: Vec<_> = new.iter().filter(|i| choices.shows(&i.app.id)).collect();
    if new.is_empty() || imp::quiet() != Some(false) {
        return;
    }
    for i in new {
        let (title, body) = face(i, text);
        crate::notch::alert_from(app, "notif", title, body, crate::launcher::icon(&i.app.id), Some(i.app.name.clone()));
    }
}

pub fn start(app: &AppHandle) {
    let on = {
        let st = app.state::<AppState>();
        let conn = st.db.lock().unwrap_or_else(|e| e.into_inner());
        is_on(&conn)
    };
    if on {
        imp::watch(app);
    }
}

#[cfg(windows)]
pub mod imp {
    use super::*;
    use std::sync::Mutex;
    use windows::core::{w, Result};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::Registry::{RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject, INFINITE};
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access};
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, ToastNotificationManager, ToastNotificationMode, UserNotification};

    /// Aru's own notifications: the notch has already said it.
    const ARU: &str = "dev.aru.app";
    /// The id kept for apps that have none.
    const UNNAMED: &str = "unnamed";
    /// 1601 to 1970, in seconds.
    const EPOCH: i64 = 11_644_473_600;

    /// Whether Do not disturb (or a focus session) is on. None: this Windows
    /// doesn't say.
    pub fn quiet() -> Option<bool> {
        let mode = ToastNotificationManager::GetDefault().and_then(|m| m.NotificationMode()).ok()?;
        Some(mode != ToastNotificationMode::Unrestricted)
    }

    pub fn support() -> Support {
        if quiet().is_none() {
            return Support::Old;
        }
        match UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()) {
            Ok(Access::Denied) | Err(_) => Support::Blocked,
            _ => Support::Ok,
        }
    }

    /// The Store package gets a prompt from Windows here, which has to come
    /// from the main thread. The installed app is answered at once.
    pub fn ask(app: &AppHandle) -> bool {
        let (tx, rx) = std::sync::mpsc::channel();
        let sent = app.run_on_main_thread(move || {
            let _ = tx.send(UserNotificationListener::Current().and_then(|l| l.RequestAccessAsync()));
        });
        sent.is_ok() && rx.recv().is_ok_and(|r| r.and_then(|op| op.get()).is_ok_and(|a| a == Access::Allowed))
    }

    pub fn read() -> Result<Vec<Item>> {
        let all = UserNotificationListener::Current()?.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
        // One that can't be read (its app is gone) doesn't hide the others.
        Ok(all.into_iter().filter_map(|n| item(&n).ok()).filter(|i| i.app.id != ARU).collect())
    }

    fn item(n: &UserNotification) -> Result<Item> {
        let visual = n.Notification()?.Visual()?;
        // Older apps use the older layouts, which hold their text the same way.
        let texts: Vec<String> = visual
            .GetBinding(&KnownNotificationBindings::ToastGeneric()?)
            .or_else(|_| visual.Bindings()?.GetAt(0))
            .and_then(|b| b.GetTextElements())
            .map(|v| v.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect())
            .unwrap_or_default();
        let (title, body) = lines(&texts);
        let made = n.CreationTime()?.UniversalTime;
        Ok(Item { id: n.Id()?, app: sender(n), title, body, at: made / 10_000_000 - EPOCH, made })
    }

    /// Who sent it. An app that never registered itself with Windows (some
    /// tray programs) has no name to give; what it says still counts.
    fn sender(n: &UserNotification) -> Sender {
        let info = n.AppInfo().ok();
        let id = info.as_ref().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default();
        let name = info.and_then(|i| i.DisplayInfo().ok()).and_then(|d| d.DisplayName().ok()).map(|s| s.to_string().trim().to_string());
        Sender { id: if id.is_empty() { UNNAMED.into() } else { id }, name: name.filter(|n| !n.is_empty()).unwrap_or_else(|| "Another app".into()) }
    }

    pub fn dismiss(ids: &[u32]) -> Result<()> {
        let l = UserNotificationListener::Current()?;
        // ClearNotifications needs an app package; one at a time doesn't.
        ids.iter().try_for_each(|id| l.RemoveNotification(*id))
    }

    /// Tells the watching thread to end. The thread owns the handle and only
    /// closes it once this has been set, so it is valid while it is in here.
    struct Stop(HANDLE);
    // SAFETY: an event handle may be used from any thread.
    unsafe impl Send for Stop {}
    static WATCH: Mutex<Option<Stop>> = Mutex::new(None);

    pub fn watch(app: &AppHandle) {
        let mut running = WATCH.lock().unwrap_or_else(|e| e.into_inner());
        if running.is_some() {
            return;
        }
        // SAFETY: plain event creation, no pointers kept.
        let Ok(stop) = (unsafe { CreateEventW(None, true, false, None) }) else { return };
        let (theirs, app) = (Stop(stop), app.clone());
        let thread = std::thread::Builder::new().name("aru-notifications".into()).spawn(move || {
            let stop = theirs;
            follow(&app, stop.0);
            // SAFETY: `follow` only returns after `unwatch` has set the event
            // and forgotten it.
            unsafe {
                let _ = CloseHandle(stop.0);
            }
        });
        match thread {
            Ok(_) => *running = Some(Stop(stop)),
            Err(e) => crate::life::log(&format!("notifications: {e}")),
        }
    }

    pub fn unwatch() {
        if let Some(stop) = WATCH.lock().unwrap_or_else(|e| e.into_inner()).take() {
            // SAFETY: see `Stop`.
            unsafe {
                let _ = SetEvent(stop.0);
            }
        }
    }

    fn stopped(stop: HANDLE, within_ms: u32) -> bool {
        // SAFETY: the caller's handle is open (see `Stop`).
        unsafe { WaitForSingleObject(stop, within_ms) == WAIT_OBJECT_0 }
    }

    /// Asleep until Windows notes an arrival, or `stop` is set.
    fn follow(app: &AppHandle, stop: HANDLE) {
        let mut arrivals = Arrivals::default();
        // SAFETY: COM on this thread's own apartment; the key and the event
        // are opened, used and closed here.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(changed) = CreateEventW(None, false, false, None) else {
                stopped(stop, INFINITE);
                return;
            };
            loop {
                let mut key = HKEY::default();
                let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings");
                let mut state = RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key);
                if state.is_ok() {
                    // Asked to be told first, looked second: one that comes in
                    // between is seen either way.
                    'told: loop {
                        state = RegNotifyChangeKeyValue(key, true, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, Some(changed), true);
                        if state.is_err() {
                            break;
                        }
                        // The note can be a moment ahead of the list, longer on
                        // a busy computer, so two more looks before sleeping.
                        for wait in [400, 1600, INFINITE] {
                            crate::life::guarded(|| look(app, &mut arrivals));
                            let woke = WaitForMultipleObjects(&[stop, changed], false, wait);
                            if woke == WAIT_OBJECT_0 {
                                let _ = RegCloseKey(key);
                                let _ = CloseHandle(changed);
                                return;
                            }
                            if woke != WAIT_TIMEOUT {
                                continue 'told;
                            }
                        }
                    }
                    let _ = RegCloseKey(key);
                }
                crate::life::log(&format!("notifications: can't tell when they arrive ({}), trying again in 5 minutes", state.0));
                if stopped(stop, 300_000) {
                    let _ = CloseHandle(changed);
                    return;
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub mod imp {
    use super::*;
    pub fn quiet() -> Option<bool> {
        None
    }
    pub fn support() -> Support {
        Support::Old
    }
    pub fn ask(_app: &AppHandle) -> bool {
        false
    }
    pub fn read() -> Result<Vec<Item>, String> {
        Ok(vec![])
    }
    pub fn dismiss(_ids: &[u32]) -> Result<(), String> {
        Ok(())
    }
    pub fn watch(_app: &AppHandle) {}
    pub fn unwatch() {}
}

// ---------------------------------------------------------------- commands

type R<T> = Result<T, String>;

/// Windows is asked on a thread that may wait.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|_| "Windows didn't answer. Try again.".to_string())
}

fn snapshot(app: &AppHandle) -> R<NotifState> {
    let st = app.state::<AppState>();
    let support = imp::support();
    let on = is_on(&*st.db.lock().map_err(|_| "database busy")?);
    let mut items = if on && support == Support::Ok { imp::read().map_err(|_| "Couldn't get your notifications from Windows. Try again.")? } else { vec![] };
    let conn = st.db.lock().map_err(|_| "database busy")?;
    remember(&conn, &items);
    let choices = Choices::load(&conn);
    items.retain(|i| choices.shows(&i.app.id));
    items.sort_by_key(|i| std::cmp::Reverse((i.made, i.id)));
    let mut apps: Vec<SenderChoice> = list::<Sender>(&conn, APPS).into_iter().map(|a| SenderChoice { shown: choices.shows(&a.id), system: is_system(&a.id), id: a.id, name: a.name }).collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(NotifState { support, on, quiet: imp::quiet() == Some(true), items, apps })
}

#[tauri::command]
pub async fn notifs_state(app: AppHandle) -> R<NotifState> {
    blocking(move || snapshot(&app)).await?
}

#[tauri::command]
pub async fn notifs_set_on(app: AppHandle, on: bool) -> R<NotifState> {
    blocking(move || {
        // Not allowed: it stays off, and the state says why.
        let on = on && imp::support() != Support::Old && imp::ask(&app);
        {
            let st = app.state::<AppState>();
            let conn = st.db.lock().map_err(|_| "database busy")?;
            db::set_setting(&conn, ON, if on { "1" } else { "0" }).map_err(|e| e.to_string())?;
        }
        if on {
            imp::watch(&app);
        } else {
            imp::unwatch();
        }
        let _ = app.emit("notifs:changed", ());
        snapshot(&app)
    })
    .await?
}

/// Let an app's notifications show, or not.
#[tauri::command]
pub async fn notifs_set_app(app: AppHandle, id: String, shown: bool) -> R<NotifState> {
    blocking(move || {
        {
            let st = app.state::<AppState>();
            let conn = st.db.lock().map_err(|_| "database busy")?;
            let mut choices = Choices::load(&conn);
            choices.set(id, shown);
            choices.save(&conn)?;
        }
        let _ = app.emit("notifs:changed", ());
        snapshot(&app)
    })
    .await?
}

/// Take these out of Windows' own list too.
#[tauri::command]
pub async fn notifs_dismiss(app: AppHandle, ids: Vec<u32>) -> R<NotifState> {
    blocking(move || {
        imp::dismiss(&ids).map_err(|_| "Couldn't clear that. Try again.")?;
        snapshot(&app)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32, app: &str, at: i64) -> Item {
        Item { id, app: Sender { id: app.into(), name: app.to_uppercase() }, title: "Maya".into(), body: "See you at 8".into(), at, made: at * 10_000_000 }
    }

    #[test]
    fn only_new_and_recent_ones_pop_up() {
        let mut a = Arrivals::default();
        let old = note(1, "chat", 1000);
        assert_eq!(a.step(std::slice::from_ref(&old), 1000), Some(vec![]), "already there when Aru started");
        let (b, c) = (note(3, "chat", 1005), note(2, "mail", 1004));
        assert_eq!(a.step(&[old.clone(), b.clone(), c.clone()], 1005), Some(vec![c, b.clone()]), "all of them, oldest first");
        assert_eq!(a.step(&[old.clone(), b.clone()], 1006), Some(vec![]), "one was dismissed: nothing new");
        assert_eq!(a.step(&[b.clone(), old.clone()], 1006), None, "nothing changed");
        let again = Item { made: b.made + 1, ..b.clone() };
        assert_eq!(a.step(&[old.clone(), again.clone()], 1006), Some(vec![again]), "a second message in the first one's place");
        // Access taken away reads as an empty list; given back, all "arrive".
        assert_eq!(a.step(&[], 1200), Some(vec![]));
        assert_eq!(a.step(&[old, b], 1201), Some(vec![]), "too old to pop up");
    }

    #[test]
    fn windows_own_notices_stay_hidden_until_asked_for() {
        for id in ["Windows.SystemToast.BackgroundAccess", "Windows.Defender.SecurityCenter", "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "MicrosoftWindows.Client.CBS_cw5n1h2txyewy!App", "Microsoft.WindowsStore_8wekyb3d8bbwe!App"] {
            assert!(is_system(id), "{id}");
        }
        for id in ["Chrome", "Microsoft.WindowsAlarms_8wekyb3d8bbwe!App", "Microsoft.ScreenSketch_8wekyb3d8bbwe!App", "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", "MSTeams_8wekyb3d8bbwe!MSTeams", "unnamed"] {
            assert!(!is_system(id), "{id}");
        }
        let (app, sys) = ("Chrome", "Windows.SystemToast.LowDisk");
        let mut c = Choices::default();
        assert!(c.shows(app) && !c.shows(sys));
        c.set(app.into(), false);
        c.set(sys.into(), true);
        assert!(!c.shows(app) && c.shows(sys));
        c.set(app.into(), true);
        c.set(sys.into(), false);
        assert!(c.shows(app) && !c.shows(sys) && c.off.is_empty() && c.system_on.is_empty());
    }

    #[test]
    fn text_is_tidied_and_can_be_kept_off_the_pill() {
        let t = |v: &[&str]| lines(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(t(&["Maya", "See you\n at 8", ""]), ("Maya".into(), "See you at 8".into()));
        assert_eq!(t(&["Done", "a", "b"]), ("Done".into(), "a · b".into()));
        assert_eq!(t(&[]), (String::new(), String::new()));
        assert_eq!(t(&[&"é".repeat(900)]).0.chars().count(), MAX_CHARS);

        let n = note(1, "chat", 0);
        assert_eq!(face(&n, true), ("Maya".into(), "See you at 8".into()));
        assert_eq!(face(&n, false), ("CHAT".into(), "New notification".into()));
        assert_eq!(face(&Item { body: String::new(), ..n.clone() }, true).1, "Maya");
        assert_eq!(face(&Item { title: String::new(), body: String::new(), ..n }, true).1, "New notification");
    }

    #[test]
    fn remembers_who_sent_something_and_never_what() {
        let dir = std::env::temp_dir().join(format!("aru-notifs-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("aru.db");
        let _ = std::fs::remove_file(&path);
        let conn = db::open(&path).unwrap();
        assert!(!is_on(&conn), "off on a fresh install");
        remember(&conn, &[note(1, "chat", 0), note(2, "mail", 0), note(3, "chat", 0)]);
        let saved = db::get_setting(&conn, APPS).unwrap();
        assert_eq!(list::<Sender>(&conn, APPS).len(), 2);
        assert!(!saved.contains("Maya") && !saved.contains("See you"), "{saved}");
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);

        let known: Vec<Sender> = (0..MAX_APPS).map(|i| Sender { id: i.to_string(), name: i.to_string() }).collect();
        assert_eq!(with_senders(&known, &[]), None, "nothing to write");
        let more = with_senders(&known, &[note(1, "chat", 0)]).unwrap();
        assert_eq!((more.len(), more[0].id.as_str()), (MAX_APPS, "chat"));
    }
}
