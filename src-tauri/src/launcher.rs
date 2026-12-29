//! The command bar: a global shortcut (Alt+Space by default) drops the notch
//! open as a search box. This module owns the shortcut and the list of
//! installed apps; the searching and ranking happen in the UI.
//!
//! Apps come from the Start menu's own list (`shell:AppsFolder`), so desktop
//! programs and Store apps both show up, with the names and icons Windows
//! uses. Each one opens through `explorer.exe shell:AppsFolder\<id>`, the
//! same way the Start menu opens it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    /// The Start menu's id for it (an AUMID, or a known-folder path).
    pub id: String,
    /// What else it's called: its file, or its name in English. Never shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

impl App {
    fn new(name: String, id: String) -> Self {
        App { name, id, also: Vec::new() }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn also(mut self, names: impl IntoIterator<Item = String>) -> Self {
        for n in names {
            if !n.is_empty() && !std::iter::once(&self.name).chain(&self.also).any(|had| had.eq_ignore_ascii_case(&n)) {
                self.also.push(n);
            }
        }
        self
    }
}

/// The shortcut setting `command.hotkey`. Off, or modifiers + Space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

pub const DEFAULT_HOTKEY: &str = "alt+space";

/// "alt+space", "ctrl+alt+space", "win+shift+space"... `None` for "off" or
/// anything that isn't modifiers plus Space (a bare Space would eat typing).
pub fn parse_hotkey(s: &str) -> Option<Hotkey> {
    let mut k = Hotkey { ctrl: false, alt: false, shift: false, win: false };
    let mut space = false;
    for part in s.to_lowercase().split('+').map(str::trim) {
        match part {
            "ctrl" | "control" => k.ctrl = true,
            "alt" => k.alt = true,
            "shift" => k.shift = true,
            "win" | "super" | "meta" => k.win = true,
            "space" => space = true,
            _ => return None,
        }
    }
    (space && (k.ctrl || k.alt || k.win)).then_some(k)
}

/// Names that are clutter in a launcher: uninstallers, readmes, help files.
/// Windows' Start menu lists documents and links with the apps. The others
/// list only apps, and one can well be called "License Manager".
pub fn is_clutter(name: &str) -> bool {
    clutter(name, cfg!(windows))
}

fn clutter(name: &str, documents_too: bool) -> bool {
    let n = name.to_lowercase();
    if !documents_too {
        return n.starts_with("uninstall") || ["readme", "read me", "release notes"].iter().any(|w| n.ends_with(w));
    }
    ["uninstall", "readme", "read me", "release notes", "license", "documentation", "help file", "website", "on the web"]
        .iter()
        .any(|w| n.contains(w))
}

/// Every app once, the clutter out, sorted by name.
pub fn tidy(apps: Vec<App>) -> Vec<App> {
    tidied(apps, cfg!(windows))
}

/// `by_name`: Windows' Start menu lists one app under several ids, so there a
/// name counts once. Elsewhere two of a name are two apps, told apart by where
/// they come from.
fn tidied(mut apps: Vec<App>, by_name: bool) -> Vec<App> {
    apps.retain(|a| !a.name.trim().is_empty() && !a.id.is_empty() && !is_clutter(&a.name));
    apps.sort_by_key(|a| a.name.to_lowercase());
    if by_name {
        apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
        return apps;
    }
    let mut seen = std::collections::HashSet::new();
    apps.retain(|a| seen.insert(a.id.clone()));
    let mut count: HashMap<String, usize> = HashMap::new();
    apps.iter().for_each(|a| *count.entry(a.name.to_lowercase()).or_default() += 1);
    for a in apps.iter_mut().filter(|a| count[&a.name.to_lowercase()] > 1) {
        let plain = std::mem::take(&mut a.name);
        a.name = format!("{plain} ({})", origin(&a.id));
        // Its plain name still finds it.
        a.also.push(plain);
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Where an app comes from, for one that shares its name with another: the
/// folder of a Mac app, else what installed it, or its file's name.
fn origin(id: &str) -> String {
    let path = std::path::Path::new(id);
    if path.extension().is_some_and(|x| x == "app") {
        let dir = path.parent().unwrap_or(path);
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|h| !h.as_os_str().is_empty());
        return match home.and_then(|h| dir.strip_prefix(h).ok().map(|d| d.display().to_string())) {
            Some(inside) => format!("~/{inside}"),
            None => dir.display().to_string(),
        };
    }
    if id.contains("/flatpak/") {
        return "Flatpak".into();
    }
    if id.contains("/snapd/") {
        return "Snap".into();
    }
    path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| id.to_string())
}

// ------------------------------------------------------------------- apps

struct AppCache {
    apps: Vec<App>,
    at: Option<Instant>,
    icons: HashMap<String, Option<String>>,
}

static CACHE: LazyLock<Mutex<AppCache>> = LazyLock::new(|| Mutex::new(AppCache { apps: Vec::new(), at: None, icons: HashMap::new() }));

/// Installed apps, re-read at most every five minutes.
pub fn apps() -> Vec<App> {
    {
        let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if c.at.is_some_and(|t| t.elapsed() < Duration::from_secs(300)) {
            return c.apps.clone();
        }
    }
    let apps = tidy(imp::list_apps());
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.apps = apps.clone();
    c.at = Some(Instant::now());
    // An app that was just updated or installed may have a new icon by now.
    c.icons.clear();
    apps
}

/// An app's icon as a data URL (PNG, or on Linux also SVG), cached. Like `open`, only for ids from
/// the list, so the UI can't use this to read other files.
pub fn icon(id: &str) -> Option<String> {
    if let Some(hit) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).icons.get(id) {
        return hit.clone();
    }
    if !apps().iter().any(|a| a.id == id) {
        return None;
    }
    let png = imp::icon_png(id, 64).map(|bytes| {
        use base64::Engine;
        let kind = if bytes.starts_with(b"\x89PNG") { "png" } else { "svg+xml" };
        format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
    });
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if c.icons.len() > 400 {
        c.icons.clear();
    }
    c.icons.insert(id.to_string(), png.clone());
    png
}

/// Open an app from the list. Only ids from the list are accepted, so the
/// UI can't ask this to run anything else.
pub fn open(id: &str) -> Result<(), String> {
    let known = apps().iter().any(|a| a.id == id);
    if !known {
        return Err("That app isn't installed any more.".into());
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    return imp::open_app(id);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    std::process::Command::new("explorer.exe")
        .arg(format!("shell:AppsFolder\\{id}"))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ----------------------------------------------------------------- hotkey

/// The shortcut registered right now: None if it's off, or if every choice
/// is already owned by another app (ChatGPT and PowerToys Run use Alt+Space).
static ACTIVE: Mutex<Option<String>> = Mutex::new(None);
/// The hotkey thread, so a settings change can ask it to re-register.
static HOTKEY_THREAD: AtomicU32 = AtomicU32::new(0);

pub fn active_hotkey() -> Option<String> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What to try, in order, for a `command.hotkey` setting. "auto" (the
/// default) takes the first one no other app has.
pub fn candidates(setting: &str) -> Vec<&str> {
    match setting {
        "" | "auto" => vec![DEFAULT_HOTKEY, "ctrl+alt+space", "win+alt+space"],
        "off" => vec![],
        s => vec![s],
    }
}

pub fn hotkey_setting(app: &AppHandle) -> String {
    use tauri::Manager;
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::db::get_setting(&db, "command.hotkey").filter(|s| !s.is_empty()).unwrap_or_else(|| "auto".to_string())
}

/// Register the shortcut and wait for it on a thread of its own.
pub fn start_hotkey(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("aru-hotkey".into()).spawn(move || imp::hotkey_loop(&app));
}

/// Re-read `command.hotkey` (after it changes in Settings).
pub fn reload_hotkey() {
    imp::poke(HOTKEY_THREAD.load(Ordering::SeqCst));
}

/// macOS and Linux: global shortcuts all arrive on one channel, read by the
/// command bar's loop; other features register here to get theirs.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use imp::{add_hotkey_handler, hotkey_manager};

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Foundation::{LPARAM, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_SPACE,
    };
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, IEnumShellItems, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY,
        SIGDN_PARENTRELATIVEPARSING, SIIGBF_ICONONLY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY};

    const ID: i32 = 0xA2;
    const WM_RELOAD: u32 = WM_APP + 1;

    fn com() {
        // Thread-pool threads may already be MTA (the audio code); that's fine.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    unsafe fn name_of(item: &IShellItem, kind: windows::Win32::UI::Shell::SIGDN) -> Option<String> {
        let p: PWSTR = item.GetDisplayName(kind).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }

    pub fn list_apps() -> Vec<App> {
        com();
        let mut out = Vec::new();
        unsafe {
            let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from("shell:AppsFolder"), None) else {
                return out;
            };
            let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
                return out;
            };
            loop {
                let mut one = [None];
                let mut got = 0u32;
                if items.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                if let (Some(name), Some(id)) = (name_of(&item, SIGDN_NORMALDISPLAY), name_of(&item, SIGDN_PARENTRELATIVEPARSING)) {
                    out.push(App::new(name, id));
                }
                if out.len() > 2000 {
                    break;
                }
            }
        }
        out
    }

    pub fn icon_png(id: &str, px: i32) -> Option<Vec<u8>> {
        com();
        unsafe {
            let item = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None).ok()?;
            let f: IShellItemImageFactory = item.cast().ok()?;
            let bmp: HBITMAP = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY).ok()?;
            let rgba = bitmap_rgba(bmp);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let (w, h, px) = rgba?;
            let mut png = Vec::new();
            image::RgbaImage::from_raw(w, h, px)?.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
            Some(png)
        }
    }

    /// Top-down RGBA pixels of a 32-bit bitmap.
    unsafe fn bitmap_rgba(bmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        let mut info = BITMAP::default();
        if GetObjectW(HGDIOBJ(bmp.0), std::mem::size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _)) == 0 {
            return None;
        }
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 512 || h > 512 {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        // BGRA (premultiplied) -> RGBA. Icons with no alpha at all are opaque.
        let any_alpha = buf.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
        for p in buf.as_chunks_mut::<4>().0 {
            let a = if any_alpha { p[3] } else { 255 };
            let un = |c: u8| if a == 0 || a == 255 { c } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
            let (b, g, r) = (p[0], p[1], p[2]);
            p[0] = un(r);
            p[1] = un(g);
            p[2] = un(b);
            p[3] = a;
        }
        Some((w as u32, h as u32, buf))
    }

    fn register(k: Hotkey) -> bool {
        let mut m = MOD_NOREPEAT;
        if k.ctrl {
            m |= MOD_CONTROL;
        }
        if k.alt {
            m |= MOD_ALT;
        }
        if k.shift {
            m |= MOD_SHIFT;
        }
        if k.win {
            m |= MOD_WIN;
        }
        unsafe { RegisterHotKey(None, ID, HOT_KEY_MODIFIERS(m.0), VK_SPACE.0 as u32).is_ok() }
    }

    pub fn hotkey_loop(app: &AppHandle) {
        HOTKEY_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        let apply = || {
            unsafe {
                let _ = UnregisterHotKey(None, ID);
            }
            let setting = hotkey_setting(app);
            let tries = candidates(&setting);
            let got = tries.iter().find(|h| parse_hotkey(h).is_some_and(register)).map(|h| h.to_string());
            if got.is_none() && !tries.is_empty() {
                crate::life::log(&format!("command bar shortcut ({}) is taken by another app", tries.join(", ")));
            }
            *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = got;
        };
        apply();
        let mut msg = MSG::default();
        // GetMessage returns 0 on WM_QUIT and -1 on error; stop on either.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            match msg.message {
                WM_HOTKEY if msg.wParam.0 == ID as usize => {
                    let app = app.clone();
                    crate::life::guarded(move || crate::notch::command_toggle(&app));
                }
                WM_RELOAD => apply(),
                _ => {}
            }
        }
    }

    pub fn poke(thread: u32) {
        if thread != 0 {
            unsafe {
                let _ = PostThreadMessageW(thread, WM_RELOAD, WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// macOS: apps are the .app bundles in the Applications folders (opened
/// with `open`, icons from Finder), and the shortcut is a Carbon hot key
/// through the global-hotkey crate, which needs no Accessibility permission.
/// Option+Space is the default, as on Windows Alt+Space.
/// macOS and Linux share the shortcut code (the global-hotkey crate: Carbon
/// on a Mac, X11 key grabs on Linux); the app lists differ.
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod imp {
    use super::*;
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use std::sync::OnceLock;

    #[cfg(target_os = "macos")]
    pub use super::mac_apps::{icon_png, list_apps, open_app};
    #[cfg(target_os = "linux")]
    pub use super::linux_apps::{icon_png, list_apps, open_app};

    /// The command bar's shortcut, while it has one.
    static KEY: Mutex<Option<HotKey>> = Mutex::new(None);
    pub(super) static APP: OnceLock<AppHandle> = OnceLock::new();

    fn to_hotkey(k: Hotkey) -> HotKey {
        let mut m = Modifiers::empty();
        if k.ctrl {
            m |= Modifiers::CONTROL;
        }
        if k.alt {
            m |= Modifiers::ALT;
        }
        if k.shift {
            m |= Modifiers::SHIFT;
        }
        if k.win {
            m |= Modifiers::SUPER;
        }
        HotKey::new(Some(m), Code::Space)
    }

    /// The one shortcut manager every feature shares. macOS lets an app
    /// install the crate's key listener once, so a second manager always
    /// fails: whichever feature came first got its shortcuts and the rest,
    /// the command bar included, had none. Call it on the main thread.
    pub fn hotkey_manager() -> global_hotkey::Result<&'static GlobalHotKeyManager> {
        static MANAGER: OnceLock<GlobalHotKeyManager> = OnceLock::new();
        if let Some(m) = MANAGER.get() {
            return Ok(m);
        }
        let m = GlobalHotKeyManager::new()?;
        Ok(MANAGER.get_or_init(|| m))
    }

    /// (Re)register the shortcut. AppKit wants this on the main thread.
    fn apply(app: &AppHandle) {
        // Wayland gives an X11 app no keys while another app has the keyboard,
        // so a shortcut registered below would only seem to work.
        #[cfg(target_os = "linux")]
        if super::linux_apps::own_keys_wayland() {
            return super::wayland_keys::apply(app, &hotkey_setting(app));
        }
        let manager = match hotkey_manager() {
            Ok(m) => m,
            Err(e) => {
                crate::life::log(&format!("command bar shortcut unavailable: {e}"));
                return;
            }
        };
        let mut key = KEY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = key.take() {
            let _ = manager.unregister(old);
        }
        let setting = hotkey_setting(app);
        #[allow(unused_mut)]
        let mut tries = candidates(&setting);
        // GNOME opens the window menu with Alt+Space. On Wayland nothing says
        // that it's taken, and both would open.
        #[cfg(target_os = "linux")]
        if tries.len() > 1 && super::linux_apps::gnome_has_alt_space() {
            tries.retain(|t| *t != DEFAULT_HOTKEY);
        }
        let mut got = None;
        for t in &tries {
            let Some(k) = parse_hotkey(t) else { continue };
            let hk = to_hotkey(k);
            if manager.register(hk).is_ok() {
                *key = Some(hk);
                got = Some(t.to_string());
                break;
            }
        }
        match &got {
            Some(g) => crate::life::log(&format!("command bar shortcut: {g}")),
            None if !tries.is_empty() => {
                crate::life::log(&format!("command bar shortcut ({}) is taken by another app", tries.join(", ")))
            }
            None => {}
        }
        #[cfg(target_os = "linux")]
        let want = got.clone().or_else(|| tries.first().map(|t| t.to_string()));
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = got;
        // GNOME on Wayland only passes keys to an X11 app while it has the
        // focus, so the shortcut also goes in GNOME's own custom shortcuts.
        #[cfg(target_os = "linux")]
        super::linux_apps::keep_gnome_shortcut(want);
    }

    pub fn hotkey_loop(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let a = app.clone();
        let _ = app.run_on_main_thread(move || apply(&a));
        let rx = GlobalHotKeyEvent::receiver();
        while let Ok(ev) = rx.recv() {
            // Other features' shortcuts share this channel; hand them theirs.
            if ev.state == HotKeyState::Pressed && other_hotkey(ev.id) {
                continue;
            }
            // A press can arrive just after its shortcut was changed or let go.
            let ours = KEY.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|k| k.id() == ev.id);
            if ours && ev.state == HotKeyState::Pressed {
                let app = app.clone();
                crate::life::guarded(move || crate::notch::command_toggle(&app));
            }
        }
    }

    /// A handler for another feature's global shortcut: gets the hotkey id,
    /// returns true when the press was its own.
    pub type HotkeyHandler = Box<dyn Fn(u32) -> bool + Send>;
    static HANDLERS: Mutex<Vec<HotkeyHandler>> = Mutex::new(Vec::new());

    pub fn add_hotkey_handler(f: HotkeyHandler) {
        HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).push(f);
    }

    fn other_hotkey(id: u32) -> bool {
        HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|f| f(id))
    }

    pub fn poke(_thread: u32) {
        if let Some(app) = APP.get() {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || apply(&a));
        }
    }
}

/// The shortcut on Wayland desktops other than GNOME.
#[cfg(target_os = "linux")]
mod wayland_keys {
    use super::*;
    use crate::system::linux;
    use zbus::blocking::{Connection, Proxy};

    /// What KDE calls the shortcut: app, action, and both as people read them.
    const ACTION: [&str; 4] = ["aru", "command-bar", "Aru", "Open the command bar"];
    const DEST: &str = "org.kde.kglobalaccel";

    /// One change at a time, off the main thread.
    pub fn apply(app: &AppHandle, setting: &str) {
        static TURN: Mutex<()> = Mutex::new(());
        let (app, setting) = (app.clone(), setting.to_string());
        std::thread::spawn(move || {
            let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
            let tries = candidates(&setting);
            let got = if linux::desktop().contains("kde") { kde(&app, &tries).inspect_err(|e| crate::life::log(&format!("command bar shortcut: KDE said {e}"))).ok().flatten() } else { None };
            match &got {
                Some(g) => crate::life::log(&format!("command bar shortcut: {g}")),
                None if !tries.is_empty() => crate::life::log("command bar shortcut: none; this desktop wants it set in its own settings"),
                None => {}
            }
            *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = got;
        });
    }

    fn bus() -> zbus::Result<&'static Connection> {
        static BUS: std::sync::OnceLock<Connection> = std::sync::OnceLock::new();
        if BUS.get().is_none() {
            let _ = BUS.set(zbus::blocking::connection::Builder::session()?.method_timeout(Duration::from_secs(3)).build()?);
        }
        BUS.get().ok_or(zbus::Error::Failure("no session bus".into()))
    }

    /// Ask KDE for the first of `tries` that nothing else has (KRunner has
    /// Alt+Space, as KDE comes), and listen for it.
    fn kde(app: &AppHandle, tries: &[&str]) -> zbus::Result<Option<String>> {
        let bus = bus()?;
        let keys = Proxy::new(bus, DEST, "/kglobalaccel", "org.kde.KGlobalAccel")?;
        if tries.is_empty() {
            keys.call_method("setInactive", &(&ACTION[..],))?;
            return Ok(None);
        }
        keys.call_method("doRegister", &(&ACTION[..],))?;
        listen(app)?;
        for t in tries {
            let Some(code) = parse_hotkey(t).map(qt_key) else { continue };
            // 2: Aru is running and wants it. 4: this key, not one from before.
            let given: Vec<i32> = keys.call("setShortcut", &(&ACTION[..], &[code][..], 6u32))?;
            if given.contains(&code) {
                return Ok(Some(t.to_string()));
            }
        }
        Ok(None)
    }

    /// A key as Qt numbers them.
    pub(super) fn qt_key(k: Hotkey) -> i32 {
        const SPACE: i32 = 0x20;
        [(k.shift, 0x0200_0000), (k.ctrl, 0x0400_0000), (k.alt, 0x0800_0000), (k.win, 0x1000_0000)].iter().filter(|m| m.0).fold(SPACE, |all, m| all | m.1)
    }

    fn listen(app: &AppHandle) -> zbus::Result<()> {
        static LISTENING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if LISTENING.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let ours = Proxy::new(bus()?, DEST, "/component/aru", "org.kde.kglobalaccel.Component")?;
        let presses = ours.receive_signal("globalShortcutPressed").inspect_err(|_| LISTENING.store(false, Ordering::SeqCst))?;
        let app = app.clone();
        std::thread::spawn(move || {
            for m in presses {
                if m.body().deserialize::<(String, String, i64)>().is_ok_and(|(_, action, _)| action == ACTION[1]) {
                    let app = app.clone();
                    crate::life::guarded(move || crate::notch::command_toggle(&app));
                }
            }
        });
        Ok(())
    }
}

/// What a key has to be set to run where a desktop lets no app set one
/// itself (Sway, Hyprland and others on Wayland).
pub fn command_to_bind() -> Option<String> {
    #[cfg(target_os = "linux")]
    if (linux_apps::own_keys_wayland() || linux_apps::gnome_refused()) && active_hotkey().is_none() {
        return Some(linux_apps::command_bar_command());
    }
    None
}

/// A real app, not a file or a leftover folder with an app's name. (Apps from
/// the iPhone keep theirs one folder further in.)
#[cfg(any(target_os = "macos", test))]
fn is_bundle(path: &std::path::Path) -> bool {
    path.join("Contents/Info.plist").is_file() || path.join("WrappedBundle").exists()
}

#[cfg(target_os = "macos")]
mod mac_apps {
    use super::*;
    use std::path::{Path, PathBuf};

    fn app_dirs() -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> =
            ["/Applications", "/Applications/Utilities", "/System/Applications", "/System/Applications/Utilities", "/System/Library/CoreServices/Applications"].iter().map(PathBuf::from).collect();
        if let Some(h) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(h).join("Applications"));
        }
        dirs
    }

    /// An app under the name Finder shows for it: "Kalender" on a German Mac.
    fn app(file: &str, path: &Path, lang: Option<&str>) -> App {
        let name = lang.and_then(|l| crate::system::macos::name_in(path, l)).unwrap_or_else(|| file.to_string());
        App::new(name, path.to_string_lossy().to_string()).also([file.to_string()])
    }

    /// `.app` bundles in `dir`, and one folder deeper (e.g. "Microsoft Office").
    fn bundles_in(dir: &Path, depth: u8, lang: Option<&str>, out: &mut Vec<App>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if let Some(stem) = name.strip_suffix(".app") {
                if is_bundle(&p) {
                    out.push(app(stem, &p, lang));
                }
            } else if depth > 0 && p.is_dir() {
                bundles_in(&p, depth - 1, lang, out);
            }
        }
    }

    pub fn list_apps() -> Vec<App> {
        let mut out = Vec::new();
        // Files are named in English.
        let lang = crate::system::macos::language().filter(|l| !l.starts_with("en"));
        for d in app_dirs() {
            bundles_in(&d, 1, lang.as_deref(), &mut out);
        }
        // Finder lives among the system's own helpers.
        out.push(app("Finder", Path::new("/System/Library/CoreServices/Finder.app"), lang.as_deref()));
        out
    }

    pub fn icon_png(id: &str, px: i32) -> Option<Vec<u8>> {
        crate::system::macos::icon_png(id, px.max(16) as u32)
    }

    pub fn open_app(id: &str) -> Result<(), String> {
        std::process::Command::new("/usr/bin/open").arg(id).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

}

/// Linux: apps from the desktop entries every menu reads, opened the way the
/// menu opens them. The id is the .desktop file's path.
#[cfg(target_os = "linux")]
mod linux_apps {
    use super::imp::APP;
    use super::*;
    use crate::system::linux;
    use std::sync::atomic::AtomicBool;

    pub fn list_apps() -> Vec<App> {
        // (Two files that do the same under one name are one app.)
        let mut seen = std::collections::HashSet::new();
        let entries = linux::desktop_entries().into_iter().filter(|e| e.exec.is_none() || seen.insert((e.name.to_lowercase(), e.exec.clone())));
        entries.map(|e| App::new(e.name, e.path.to_string_lossy().to_string()).also(e.also)).collect()
    }

    pub fn icon_png(id: &str, px: i32) -> Option<Vec<u8>> {
        let text = std::fs::read_to_string(id).ok()?;
        let (_, icon, _) = linux::parse_desktop(&text, None)?;
        let icon = icon?;
        let themed = APP.get().filter(|_| !icon.starts_with('/')).and_then(|app| linux::themed_icon(app, &icon, px));
        themed.or_else(|| linux::icon_png(&icon))
    }

    pub fn open_app(id: &str) -> Result<(), String> {
        linux::launch_desktop(std::path::Path::new(id))
    }

    const KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aru-command-bar/";

    /// "ctrl+alt+space" -> "<Control><Alt>space"
    pub fn gnome_accel(k: &str) -> Option<String> {
        let h = parse_hotkey(k)?;
        let mut s = String::new();
        if h.ctrl {
            s.push_str("<Control>");
        }
        if h.alt {
            s.push_str("<Alt>");
        }
        if h.shift {
            s.push_str("<Shift>");
        }
        if h.win {
            s.push_str("<Super>");
        }
        Some(s + "space")
    }

    fn gnome_wayland() -> bool {
        linux::wayland_session() && linux::desktop().contains("gnome") && linux::has("gsettings")
    }

    /// A Wayland desktop that isn't GNOME.
    pub fn own_keys_wayland() -> bool {
        linux::wayland_session() && !gnome_wayland()
    }

    pub fn command_bar_command() -> String {
        let exe = std::env::var("APPIMAGE").ok().or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().to_string())).unwrap_or_else(|| "aru".into());
        run_line(&exe)
    }

    /// As a shell reads it: a quote in the path ends the quoted part, stands
    /// by itself and starts the next.
    pub(super) fn run_line(exe: &str) -> String {
        format!("'{}' --command-bar", exe.replace('\'', r"'\''"))
    }

    /// Text as gsettings reads a value. It adds the quotes itself only where
    /// the text doesn't begin with one, as a command in quotes does.
    pub(super) fn gvariant(text: &str) -> String {
        format!("'{}'", text.replace('\\', r"\\").replace('\'', r"\'"))
    }

    /// GNOME on Wayland has Alt+Space for its window menu, as it comes.
    pub fn gnome_has_alt_space() -> bool {
        gnome_wayland()
            && linux::run("gsettings", &["get", "org.gnome.desktop.wm.keybindings", "activate-window-menu"])
                .is_ok_and(|keys| keys.to_lowercase().contains("'<alt>space'"))
    }

    static REFUSED: AtomicBool = AtomicBool::new(false);

    /// GNOME didn't take the shortcut, so it has to be set by hand.
    pub fn gnome_refused() -> bool {
        REFUSED.load(Ordering::SeqCst)
    }

    /// Bring GNOME's own custom shortcuts in line with the setting, off the
    /// main thread. One change at a time, and only the newest: they'd mix up
    /// or end with an older one.
    pub fn keep_gnome_shortcut(want: Option<String>) {
        static TURN: Mutex<()> = Mutex::new(());
        static NEWEST: AtomicU32 = AtomicU32::new(0);
        if !gnome_wayland() {
            return;
        }
        let mine = NEWEST.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
            if NEWEST.load(Ordering::SeqCst) != mine {
                return;
            }
            let done = sync_gnome_shortcut(want.as_deref(), |args| linux::run("gsettings", args));
            if NEWEST.load(Ordering::SeqCst) != mine {
                return;
            }
            REFUSED.store(done.is_err(), Ordering::SeqCst);
            let works = match done {
                Ok(()) => want,
                Err(e) => {
                    crate::life::log(&format!("command bar shortcut: GNOME didn't take it: {e}"));
                    None
                }
            };
            *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = works;
        });
    }

    /// Add, update or remove Aru's entry in GNOME's custom shortcuts (which
    /// runs `aru --command-bar`; the running Aru opens the bar). Only on
    /// GNOME under Wayland; elsewhere the X11 shortcut works by itself.
    pub(super) fn sync_gnome_shortcut(hotkey: Option<&str>, gsettings: impl Fn(&[&str]) -> Result<String, String>) -> Result<(), String> {
        let list = gsettings(&["get", KEYS, "custom-keybindings"])?;
        let mut paths: Vec<String> = list.split('\'').filter(|p| p.starts_with('/')).map(str::to_string).collect();
        let had = paths.iter().any(|p| p == PATH);
        let schema = format!("{KEYS}.custom-keybinding:{PATH}");
        match hotkey.and_then(gnome_accel) {
            Some(accel) => {
                for (key, value) in [("name", "Aru command bar"), ("command", &command_bar_command()), ("binding", &accel)] {
                    gsettings(&["set", &schema, key, &gvariant(value)])?;
                }
                if had {
                    return Ok(());
                }
                paths.push(PATH.to_string());
            }
            None if had => paths.retain(|p| p != PATH),
            None => return Ok(()),
        }
        let value = format!("[{}]", paths.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
        gsettings(&["set", KEYS, "custom-keybindings", &value]).map(drop)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use super::*;
    pub fn list_apps() -> Vec<App> {
        Vec::new()
    }
    pub fn icon_png(_id: &str, _px: i32) -> Option<Vec<u8>> {
        None
    }
    pub fn hotkey_loop(_app: &AppHandle) {}
    pub fn poke(_thread: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn gnome_accelerators() {
        assert_eq!(linux_apps::gnome_accel("ctrl+alt+space").as_deref(), Some("<Control><Alt>space"));
        assert_eq!(linux_apps::gnome_accel("off"), None);
        assert_eq!(wayland_keys::qt_key(parse_hotkey("ctrl+alt+space").unwrap()), 0x0C00_0020);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn gnome_shortcut_runs_aru() {
        use linux_apps::{gvariant, run_line, sync_gnome_shortcut};
        assert_eq!(run_line("/home/o'neil/Aru"), r"'/home/o'\''neil/Aru' --command-bar");
        assert_eq!(gvariant(r"'/a\b' x"), r"'\'/a\\b\' x'");
        let asked = std::cell::RefCell::new(Vec::new());
        let gnome = |refuse: &'static str| {
            let asked = &asked;
            move |a: &[&str]| {
                asked.borrow_mut().push(a.join(" "));
                if a[0] == "get" { Ok("['/other/']".into()) } else if a[2] == refuse { Err("no".to_string()) } else { Ok(String::new()) }
            }
        };
        assert_eq!(sync_gnome_shortcut(Some("ctrl+alt+space"), gnome("")), Ok(()));
        assert!(asked.borrow().last().unwrap().contains("['/other/', '/org/gnome/"));
        assert!(asked.borrow().iter().any(|a| a.contains(r"command '\'/")), "in quotes of its own");
        assert_eq!(sync_gnome_shortcut(Some("ctrl+alt+space"), gnome("binding")), Err("no".into()), "a refusal is passed on");
    }

    #[test]
    fn only_real_mac_apps() {
        let d = std::env::temp_dir().join(format!("aru-bundles-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Good.app/Contents")).unwrap();
        std::fs::write(d.join("Good.app/Contents/Info.plist"), "x").unwrap();
        std::fs::create_dir_all(d.join("Empty.app")).unwrap();
        std::fs::write(d.join("File.app"), "x").unwrap();
        assert!(is_bundle(&d.join("Good.app")) && !is_bundle(&d.join("Empty.app")) && !is_bundle(&d.join("File.app")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn apps_named_like_documents_stay() {
        assert!(!clutter("License Manager", false) && !clutter("Website Builder", false) && !clutter("Readme Studio", false));
        assert!(clutter("Uninstall Foo", false) && clutter("Foo Readme", false));
        assert!(clutter("Foo License", true) && clutter("Foo Website", true));
    }

    #[test]
    fn hotkeys_need_a_modifier_and_space() {
        assert_eq!(parse_hotkey("alt+space"), Some(Hotkey { ctrl: false, alt: true, shift: false, win: false }));
        assert_eq!(parse_hotkey("Ctrl + Alt + Space"), Some(Hotkey { ctrl: true, alt: true, shift: false, win: false }));
        assert!(parse_hotkey("win+shift+space").is_some());
        assert_eq!(parse_hotkey("off"), None);
        assert_eq!(parse_hotkey("space"), None);
        assert_eq!(parse_hotkey("shift+space"), None);
        assert_eq!(parse_hotkey("alt+k"), None);
        // Auto falls back when Alt+Space is taken; off tries nothing.
        assert_eq!(candidates("auto"), ["alt+space", "ctrl+alt+space", "win+alt+space"]);
        assert_eq!(candidates("ctrl+space"), ["ctrl+space"]);
        assert!(candidates("off").is_empty());
    }

    #[test]
    fn app_list_is_tidy() {
        let a = |n: &str, id: &str| App::new(n.into(), id.into());
        let got = tidied(vec![
            a("spotify", "SpotifyAB.Spotify!Spotify"),
            a("Uninstall Foo", "foo-uninstall"),
            a("Calculator", "Microsoft.WindowsCalculator!App"),
            a("Spotify", "dup"),
            a("", "blank"),
            a("Foo Readme", "readme"),
        ], true);
        let names: Vec<_> = got.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Calculator", "spotify"]);
    }

    #[test]
    fn two_apps_of_one_name_can_both_be_opened() {
        let a = |n: &str, id: &str| App::new(n.into(), id.into());
        let got = tidied(
            vec![
                a("Editor", "/Applications/Second/Editor.app"),
                a("Editor", "/Applications/First/Editor.app"),
                a("Editor", "/Applications/First/Editor.app"),
                a("Firefox", "/usr/share/applications/firefox.desktop"),
                a("Firefox", "/var/lib/flatpak/exports/share/applications/org.mozilla.firefox.desktop"),
                a("Mail", "/usr/share/applications/mail.desktop"),
            ],
            false,
        );
        let names: Vec<_> = got.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Editor (/Applications/First)", "Editor (/Applications/Second)", "Firefox (firefox)", "Firefox (Flatpak)", "Mail"]);
        assert_eq!(got[0].also, ["Editor"]);
    }
}
