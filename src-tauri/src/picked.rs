//! What the person has chosen: the files and folders they picked, dropped on
//! the notch or keep on the Shelf, and the system's own questions before Aru
//! starts a program or changes the system. The pages ask for things by path
//! or by name; whether that's all right is decided here, not by a page.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::{db, AppState};

#[derive(Default)]
struct Picked {
    /// Chosen one by one by the person.
    files: HashSet<PathBuf>,
    /// Shown by Aru or inside a folder they chose.
    folders: HashSet<PathBuf>,
}

static PICKED: Mutex<Option<Picked>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Picked) -> T) -> T {
    f(PICKED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Picked::default))
}

/// Picked in a file window or dropped on the notch.
pub fn chosen<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>) {
    with(|p| p.files.extend(paths.into_iter().map(|x| x.as_ref().to_path_buf())))
}

/// A folder (or file) of Aru's own, or one Aru made for them.
pub fn ours(path: impl Into<PathBuf>) {
    with(|p| p.folders.insert(path.into()));
}

fn is_chosen(path: &Path) -> bool {
    with(|p| p.files.contains(path))
}

/// Chosen, or somewhere inside a folder that was, or in one of the usual
/// folders (Pictures, Downloads, Documents, Desktop).
pub fn is_known(path: &Path) -> bool {
    if path.components().any(|c| c == Component::ParentDir) {
        return false;
    }
    with(|p| path.ancestors().any(|a| p.files.contains(a) || p.folders.contains(a)))
        || ["Pictures", "Downloads", "Documents", "Desktop"].iter().filter_map(|n| crate::system::controls::user_folder(n)).any(|d| path.starts_with(d))
}

/// For what reads a file or lists a folder.
pub fn check(path: &str) -> Result<(), String> {
    if is_known(Path::new(path)) {
        return Ok(());
    }
    Err("Pick this file or folder first, or drop it on the notch.".into())
}

// ----------------------------------------------------------------- settings

pub const VAULTS: [&str; 2] = ["vault.roots", "vault.root"];
const SHELF: &str = "shelf.items";
const FOLDER: &str = "tool.file-previews.folder";
const SETS: &str = "tool.app-sets.items";
const APPS: &str = "tool.app-sets.known";

fn shelf_files(json: &str) -> Option<Vec<PathBuf>> {
    #[derive(Deserialize)]
    struct Item {
        kind: String,
        value: String,
    }
    let items: Vec<Item> = serde_json::from_str(json).ok()?;
    Some(items.into_iter().filter(|i| i.kind == "file").map(|i| i.value.into()).collect())
}

/// What was chosen before this start is still chosen. Called before any page opens.
pub fn remember(conn: &rusqlite::Connection) {
    let get = |k| db::get_setting(conn, k);
    chosen(get(SHELF).and_then(|j| shelf_files(&j)).unwrap_or_default());
    if let Some(f) = get(FOLDER).and_then(|j| serde_json::from_str::<String>(&j).ok()).filter(|f| !f.is_empty()) {
        ours(f);
    }
    // App sets saved before Aru kept this list.
    if get(APPS).is_none() {
        let sets: serde_json::Value = get(SETS).and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        let apps: Vec<App> = sets.as_array().into_iter().flatten().filter_map(|s| serde_json::from_value::<Vec<App>>(s["apps"].clone()).ok()).flatten().collect();
        let _ = db::set_setting(conn, APPS, &serde_json::to_string(&apps.iter().map(App::key).collect::<Vec<_>>()).unwrap_or_default());
    }
}

/// Settings a page may not write, or only with what the person chose.
pub fn check_setting(key: &str, value: &str) -> Result<(), String> {
    if key == APPS || VAULTS.contains(&key) {
        return Err("Aru keeps this setting itself".into());
    }
    if key == SHELF && !value.is_empty() && !shelf_files(value).is_some_and(|f| f.iter().all(|p| is_chosen(p))) {
        return Err("Add files with the button, or drop them on the notch.".into());
    }
    if key == FOLDER && !value.is_empty() {
        let folder: String = serde_json::from_str(value).map_err(|e| e.to_string())?;
        if !folder.is_empty() {
            return check(&folder);
        }
    }
    Ok(())
}

// ------------------------------------------------------------ file windows

#[derive(Deserialize)]
pub struct Filter {
    name: String,
    extensions: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Pick {
    title: Option<String>,
    multiple: bool,
    directory: bool,
    filters: Vec<Filter>,
}

/// The system's own file window. What's picked there counts as chosen. Waits
/// for the person, so never call it on the main thread.
pub fn pick(window: &tauri::WebviewWindow, o: Pick) -> Vec<String> {
    use tauri_plugin_dialog::DialogExt;
    let mut d = window.dialog().file();
    #[cfg(any(windows, target_os = "macos"))]
    {
        d = d.set_parent(window);
    }
    if let Some(t) = o.title {
        d = d.set_title(t);
    }
    for f in &o.filters {
        d = d.add_filter(&f.name, &f.extensions.iter().map(String::as_str).collect::<Vec<_>>());
    }
    let got = crate::secrets::patiently(|| match (o.directory, o.multiple) {
        (true, true) => d.blocking_pick_folders(),
        (true, false) => d.blocking_pick_folder().map(|f| vec![f]),
        (false, true) => d.blocking_pick_files(),
        (false, false) => d.blocking_pick_file().map(|f| vec![f]),
    });
    let paths: Vec<String> = got.unwrap_or_default().into_iter().filter_map(|p| p.simplified().into_path().ok()).map(|p| p.to_string_lossy().into_owned()).collect();
    chosen(&paths);
    paths
}

pub fn pick_folder(window: &tauri::WebviewWindow, title: &str) -> Option<String> {
    pick(window, Pick { title: Some(title.into()), directory: true, ..Pick::default() }).pop()
}

#[tauri::command(async)]
pub fn pick_files(window: tauri::WebviewWindow, options: Pick) -> Vec<String> {
    pick(&window, options)
}

// --------------------------------------------------------------- questions

static ASKING: Mutex<()> = Mutex::new(());

/// One line of a question. A page can't make it look like more than one.
fn line(s: &str) -> String {
    let clean: String = s.chars().map(|c| if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}') { ' ' } else { c }).collect();
    if clean.chars().count() <= 200 {
        return clean;
    }
    let end: String = clean.chars().rev().take(60).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{} … {end}", clean.chars().take(130).collect::<String>())
}

/// Up to ten lines, and how many more there are.
fn lines(all: &[String]) -> String {
    let mut out: Vec<String> = all.iter().take(10).map(|l| line(l)).collect();
    if all.len() > 10 {
        out.push(format!("and {} more", all.len() - 10));
    }
    out.join("\n")
}

/// Ask in a window of the system's own, which no page can answer. Waits for
/// the person, so never call it on the main thread.
pub fn ask(app: &AppHandle, question: &str, about: &[String], yes: &str) -> Result<(), String> {
    let _one = ASKING.try_lock().map_err(|_| "Answer the question that's already open first.".to_string())?;
    if crate::secrets::patiently(|| show(app, question, &lines(about), yes, "Cancel")) {
        Ok(())
    } else {
        Err("Cancelled, so nothing was changed.".into())
    }
}

/// Before an account's mail or calendar is saved or shown: is it theirs? A
/// browser may be signed in to someone else's. Waits for the person, as `ask` does.
pub fn is_mine(app: &AppHandle, what: &str, address: &str) -> bool {
    let Ok(_one) = ASKING.try_lock() else { return false };
    let shows = if what == "calendar" { "events" } else { "mail and calendar" };
    let about = format!("{}\n\nAru will show its {shows} on this computer.", line(address));
    crate::secrets::patiently(|| show(app, &format!("Is this your {what}?"), &about, "Yes, it's mine", "No"))
}

#[cfg(not(target_os = "linux"))]
fn show(app: &AppHandle, question: &str, about: &str, yes: &str, no: &str) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let d = app.dialog().message(format!("{question}\n\n{about}")).title("Aru").kind(MessageDialogKind::Warning);
    let d = d.buttons(MessageDialogButtons::OkCancelCustom(yes.into(), no.into()));
    // Over the notch, which stays on top of ordinary windows.
    let d = match app.get_webview_window("notch") {
        Some(w) => d.parent(&w),
        None => d,
    };
    d.blocking_show()
}

/// The dialog plugin's own can't belong to the notch here, and opened under it.
#[cfg(target_os = "linux")]
fn show(app: &AppHandle, question: &str, about: &str, yes: &str, no: &str) -> bool {
    use gtk::prelude::*;
    let (tx, rx) = std::sync::mpsc::channel();
    let (question, about, yes, no) = (question.to_string(), about.to_string(), yes.to_string(), no.to_string());
    let on = app.clone();
    let _ = app.run_on_main_thread(move || {
        // Where the notch puts itself on top (tiling desktops), it has to go.
        if crate::linux_notch::on_its_own() {
            crate::notch::fold(&on);
        }
        let notch = on.get_webview_window("notch").and_then(|w| w.gtk_window().ok());
        let d = gtk::MessageDialog::new(notch.as_ref(), gtk::DialogFlags::empty(), gtk::MessageType::Warning, gtk::ButtonsType::None, &question);
        d.set_title("Aru");
        d.set_secondary_text(Some(&about));
        d.add_button(&no, gtk::ResponseType::Cancel);
        d.add_button(&yes, gtk::ResponseType::Accept);
        d.set_default_response(gtk::ResponseType::Accept);
        d.set_position(gtk::WindowPosition::Center);
        d.set_keep_above(true);
        d.connect_response(move |d, r| {
            let _ = tx.send(r == gtk::ResponseType::Accept);
            // SAFETY: nothing else has it.
            unsafe { d.destroy() };
        });
        d.show_all();
        d.present();
    });
    rx.recv().unwrap_or(false)
}

// ------------------------------------------------------------ opening files

/// Files that do something when opened, rather than show something.
fn runs(path: &Path) -> bool {
    const KINDS: &[&str] = &[
        // Windows
        "exe", "com", "bat", "cmd", "ps1", "psm1", "msi", "msp", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "scr", "pif", "cpl", "msc", "lnk", "url", "vbs", "vbe", "js", "jse",
        "wsf", "wsh", "hta", "reg", "inf", "chm", "application", "gadget", "scf", "library-ms", "settingcontent-ms", "search-ms", "diagcab",
        // Mac
        "app", "command", "tool", "workflow", "action", "terminal", "pkg", "mpkg", "scpt", "applescript", "webloc", "inetloc", "fileloc", "prefpane", "mobileconfig", "dylib",
        // Linux and all
        "desktop", "appimage", "run", "sh", "bash", "zsh", "fish", "deb", "rpm", "flatpakref", "jar", "jnlp", "py", "pyw", "pyz", "rb", "pl",
    ];
    // Windows drops dots and spaces at the end of a name.
    let name = path.file_name().map(|n| n.to_string_lossy().trim_end_matches(['.', ' ']).to_lowercase()).unwrap_or_default();
    match name.rsplit_once('.') {
        Some((_, ext)) => KINDS.contains(&ext),
        None => program(path),
    }
}

/// A Mac opens a program without an ending in Terminal.
#[cfg(target_os = "macos")]
fn program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(target_os = "macos"))]
fn program(_: &Path) -> bool {
    false
}

fn opens_at_once(path: &Path) -> bool {
    is_chosen(path) || (is_known(path) && !runs(path) && !std::fs::canonicalize(path).is_ok_and(|p| runs(&p)))
}

/// Before opening a file with the app for it.
pub fn may_open(app: &AppHandle, path: &str) -> Result<(), String> {
    if opens_at_once(Path::new(path)) {
        return Ok(());
    }
    ask(app, "Open this file?", &[path.into()], "Open")?;
    chosen([path]);
    Ok(())
}

// ---------------------------------------------------------------- app sets

#[derive(Deserialize)]
pub struct App {
    pub path: String,
    #[serde(default)]
    pub aumid: Option<String>,
    #[serde(default)]
    pub args: String,
}

impl App {
    fn key(&self) -> [&str; 3] {
        [&self.path, self.aumid.as_deref().unwrap_or(""), &self.args]
    }
}

fn known_apps(app: &AppHandle) -> Vec<[String; 3]> {
    let state = app.state::<AppState>();
    let saved = state.db.lock().ok().and_then(|c| db::get_setting(&c, APPS));
    saved.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
}

/// These were open on the PC, or the person said yes to them.
pub fn keep_apps(app: &AppHandle, apps: &[App]) -> Result<(), String> {
    let mut known = known_apps(app);
    let had = known.len();
    for a in apps {
        if !known.iter().any(|k| *k == a.key()) {
            known.push(a.key().map(String::from));
        }
    }
    if known.len() == had {
        return Ok(());
    }
    let json = serde_json::to_string(&known).map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let conn = state.db.lock().map_err(|_| "database busy")?;
    db::set_setting(&conn, APPS, &json).map_err(|e| e.to_string())
}

/// Before starting a set: asks about any app in it that Aru didn't see open itself.
pub fn may_start(app: &AppHandle, apps: Vec<App>) -> Result<(), String> {
    let known = known_apps(app);
    let new: Vec<App> = apps.into_iter().filter(|a| !known.iter().any(|k| *k == a.key())).collect();
    if new.is_empty() {
        return Ok(());
    }
    let about: Vec<String> = new.iter().map(|a| format!("{} {}", a.aumid.as_deref().unwrap_or(&a.path), a.args)).collect();
    ask(app, "Start these apps?", &about, "Start")?;
    keep_apps(app, &new)
}

// --------------------------------------------------- environment variables

/// One variable, and its new value (None removes it).
pub type Change = (String, Option<String>);

/// What the person said yes to, for as long as switching a profile takes.
static AGREED: Mutex<Vec<(Change, Instant)>> = Mutex::new(Vec::new());
const AGREED_FOR: Duration = Duration::from_secs(60);

fn agreed(changes: &[Change]) -> bool {
    let mut a = AGREED.lock().unwrap_or_else(|e| e.into_inner());
    a.retain(|(_, at)| at.elapsed() < AGREED_FOR);
    changes.iter().all(|c| a.iter().any(|(x, _)| x == c))
}

/// Before changing variables: one question for all of them, and none for what
/// was just agreed to. `was`: their values now, which may be put back.
pub fn may_change_env(app: &AppHandle, changes: &[Change], was: Vec<Change>) -> Result<(), String> {
    if changes.is_empty() || agreed(changes) {
        return Ok(());
    }
    let about: Vec<String> = changes
        .iter()
        .map(|(name, value)| match value {
            Some(v) => format!("{name} = {v}"),
            None => format!("{name} (removed)"),
        })
        .collect();
    ask(app, if about.len() == 1 { "Change this environment variable?" } else { "Change these environment variables?" }, &about, "Change")?;
    let mut a = AGREED.lock().unwrap_or_else(|e| e.into_inner());
    a.extend(changes.iter().cloned().chain(was).map(|c| (c, Instant::now())));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_chosen_opens_at_once() {
        let root = std::env::temp_dir().join(format!("aru-picked-{:x}", rand::random::<u64>()));
        let (folder, script, other) = (root.join("folder"), root.join("folder/setup.exe"), root.join("other/a.txt"));
        assert!(!opens_at_once(&other) && check(&other.to_string_lossy()).is_err());
        chosen([&folder]);
        assert!(opens_at_once(&folder.join("a.txt")));
        assert!(!opens_at_once(&script), "a program inside it asks first");
        assert!(!opens_at_once(&folder.join("SETUP.EXE. ")));
        assert!(!opens_at_once(&folder.join("../other/a.txt")));
        assert!(!is_known(&root));
        chosen([&script]);
        assert!(opens_at_once(&script), "picked itself");
        #[cfg(unix)]
        {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(root.join("x.sh"), "").unwrap();
            std::os::unix::fs::symlink(root.join("x.sh"), folder.join("notes.txt")).unwrap();
            assert!(!opens_at_once(&folder.join("notes.txt")), "a link to a program");
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn pages_cant_choose_for_the_person() {
        let path = std::env::temp_dir().join(format!("aru-shelf-{:x}.txt", rand::random::<u64>())).to_string_lossy().into_owned();
        let shelf = serde_json::json!([{ "kind": "text", "value": "hi", "at": 1 }, { "kind": "file", "value": path, "at": 1 }]).to_string();
        assert!(check_setting(SHELF, &shelf).is_err() && check_setting(SHELF, "{").is_err());
        assert!(check_setting(SHELF, "[]").is_ok());
        assert!(check_setting(FOLDER, &serde_json::to_string(&path).unwrap()).is_err() && check_setting(FOLDER, "\"\"").is_ok());
        chosen([&path]);
        assert!(check_setting(SHELF, &shelf).is_ok());
        for key in ["vault.roots", "vault.root", "tool.app-sets.known"] {
            assert!(check_setting(key, "[]").is_err());
        }
        assert!(check_setting("vault.current", "x").is_ok());
    }

    #[test]
    fn what_was_there_before_stays() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)").unwrap();
        let n = rand::random::<u64>();
        let (file, folder) = (format!("/aru-was/{n}.exe"), format!("/aru-was/{n}"));
        db::set_setting(&conn, SHELF, &serde_json::json!([{ "kind": "file", "value": file, "at": 1 }]).to_string()).unwrap();
        db::set_setting(&conn, FOLDER, &serde_json::json!(folder).to_string()).unwrap();
        db::set_setting(&conn, SETS, r#"[{"id":"1","name":"Work","apps":[{"name":"Code","path":"/a/code","args":"-n","title":"","rect":{},"state":"normal"}]}]"#).unwrap();
        remember(&conn);
        assert!(is_chosen(Path::new(&file)) && is_known(&Path::new(&folder).join("a.png")));
        assert_eq!(db::get_setting(&conn, APPS).as_deref(), Some(r#"[["/a/code","","-n"]]"#));
        db::set_setting(&conn, SETS, r#"[{"id":"1","apps":[{"path":"/b"}]}]"#).unwrap();
        remember(&conn);
        assert_eq!(db::get_setting(&conn, APPS).as_deref(), Some(r#"[["/a/code","","-n"]]"#), "only once");
    }

    #[test]
    fn a_question_shows_what_it_is_about() {
        assert_eq!(line("a\nb\u{202E}c"), "a b c");
        assert!(line(&"x".repeat(500)).chars().count() < 200);
        let many: Vec<String> = (0..12).map(|i| i.to_string()).collect();
        assert!(lines(&many).ends_with("9\nand 2 more"));
    }

    #[test]
    fn agreeing_covers_only_those_values() {
        let c = |v: &str| (format!("ARU_{v}"), Some(v.to_string()));
        AGREED.lock().unwrap().push((c("one"), Instant::now()));
        assert!(agreed(&[c("one")]));
        assert!(!agreed(&[c("one"), c("two")]) && !agreed(&[("ARU_one".into(), Some("else".into()))]));
    }
}
