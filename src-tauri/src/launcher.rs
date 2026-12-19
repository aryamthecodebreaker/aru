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
    let mut k = Hotkey {
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
    };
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
pub fn is_clutter(name: &str) -> bool {
    let n = name.to_lowercase();
    [
        "uninstall",
        "readme",
        "read me",
        "release notes",
        "license",
        "documentation",
        "help file",
        "website",
        "on the web",
    ]
    .iter()
    .any(|w| n.contains(w))
}

/// Keep one entry per name, the clutter out, sorted by name.
pub fn tidy(mut apps: Vec<App>) -> Vec<App> {
    apps.retain(|a| !a.name.trim().is_empty() && !a.id.is_empty() && !is_clutter(&a.name));
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    apps
}

// ------------------------------------------------------------------- apps

struct AppCache {
    apps: Vec<App>,
    at: Option<Instant>,
    icons: HashMap<String, Option<String>>,
}

static CACHE: LazyLock<Mutex<AppCache>> = LazyLock::new(|| {
    Mutex::new(AppCache {
        apps: Vec::new(),
        at: None,
        icons: HashMap::new(),
    })
});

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
    apps
}

/// An app's icon as a PNG data URL, cached.
pub fn icon(id: &str) -> Option<String> {
    if let Some(hit) = CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .icons
        .get(id)
    {
        return hit.clone();
    }
    let png = imp::icon_png(id, 64).map(|bytes| {
        use base64::Engine;
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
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
    crate::db::get_setting(&db, "command.hotkey")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string())
}

/// Register the shortcut and wait for it on a thread of its own.
pub fn start_hotkey(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("aru-hotkey".into())
        .spawn(move || imp::hotkey_loop(&app));
}

/// Re-read `command.hotkey` (after it changes in Settings).
pub fn reload_hotkey() {
    imp::poke(HOTKEY_THREAD.load(Ordering::SeqCst));
}

/// macOS and Linux: global shortcuts all arrive on one channel, read by the
/// command bar's loop; other features register here to get theirs.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use imp::add_hotkey_handler;

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Foundation::{LPARAM, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        MOD_SHIFT, MOD_WIN, VK_SPACE,
    };
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, IEnumShellItems, IShellItem, IShellItemImageFactory,
        SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
        SIIGBF_ICONONLY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY,
    };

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
            let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from("shell:AppsFolder"),
                None,
            ) else {
                return out;
            };
            let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
            else {
                return out;
            };
            loop {
                let mut one = [None];
                let mut got = 0u32;
                if items.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                if let (Some(name), Some(id)) = (
                    name_of(&item, SIGDN_NORMALDISPLAY),
                    name_of(&item, SIGDN_PARENTRELATIVEPARSING),
                ) {
                    out.push(App { name, id });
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
            let item = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(format!("shell:AppsFolder\\{id}")),
                None,
            )
            .ok()?;
            let f: IShellItemImageFactory = item.cast().ok()?;
            let bmp: HBITMAP = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY).ok()?;
            let rgba = bitmap_rgba(bmp);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let (w, h, px) = rgba?;
            let mut png = Vec::new();
            image::RgbaImage::from_raw(w, h, px)?
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .ok()?;
            Some(png)
        }
    }

    /// Top-down RGBA pixels of a 32-bit bitmap.
    unsafe fn bitmap_rgba(bmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        let mut info = BITMAP::default();
        if GetObjectW(
            HGDIOBJ(bmp.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut _ as *mut _),
        ) == 0
        {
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
        let lines = GetDIBits(
            dc,
            bmp,
            0,
            h as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
        // BGRA (premultiplied) -> RGBA. Icons with no alpha at all are opaque.
        let any_alpha = buf.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
        for p in buf.as_chunks_mut::<4>().0 {
            let a = if any_alpha { p[3] } else { 255 };
            let un = |c: u8| {
                if a == 0 || a == 255 {
                    c
                } else {
                    ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8
                }
            };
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
            let got = tries
                .iter()
                .find(|h| parse_hotkey(h).is_some_and(register))
                .map(|h| h.to_string());
            if got.is_none() && !tries.is_empty() {
                crate::life::log(&format!(
                    "command bar shortcut ({}) is taken by another app",
                    tries.join(", ")
                ));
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

    #[cfg(target_os = "linux")]
    pub use super::linux_apps::{icon_png, list_apps, open_app};
    #[cfg(target_os = "macos")]
    pub use super::mac_apps::{icon_png, list_apps, open_app};

    struct Registered {
        manager: GlobalHotKeyManager,
        key: Option<HotKey>,
    }

    static REG: Mutex<Option<Registered>> = Mutex::new(None);
    static APP: OnceLock<AppHandle> = OnceLock::new();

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

    /// (Re)register the shortcut. AppKit wants this on the main thread.
    fn apply(app: &AppHandle) {
        let mut reg = REG.lock().unwrap_or_else(|e| e.into_inner());
        if reg.is_none() {
            match GlobalHotKeyManager::new() {
                Ok(manager) => *reg = Some(Registered { manager, key: None }),
                Err(e) => {
                    crate::life::log(&format!("command bar shortcut unavailable: {e}"));
                    return;
                }
            }
        }
        let Some(r) = reg.as_mut() else { return };
        if let Some(old) = r.key.take() {
            let _ = r.manager.unregister(old);
        }
        let setting = hotkey_setting(app);
        let tries = candidates(&setting);
        let mut got = None;
        for t in &tries {
            let Some(k) = parse_hotkey(t) else { continue };
            let hk = to_hotkey(k);
            if r.manager.register(hk).is_ok() {
                r.key = Some(hk);
                got = Some(t.to_string());
                break;
            }
        }
        match &got {
            Some(g) => crate::life::log(&format!("command bar shortcut: {g}")),
            None if !tries.is_empty() => crate::life::log(&format!(
                "command bar shortcut ({}) is taken by another app",
                tries.join(", ")
            )),
            None => {}
        }
        // GNOME on Wayland only passes keys to an X11 app while it has the
        // focus, so the shortcut also goes in GNOME's own custom shortcuts.
        #[cfg(target_os = "linux")]
        {
            let want = got.clone().or_else(|| tries.first().map(|t| t.to_string()));
            std::thread::spawn(move || super::linux_apps::sync_gnome_shortcut(want.as_deref()));
        }
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = got;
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
            if ev.state == HotKeyState::Pressed {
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
        HANDLERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|f| f(id))
    }

    pub fn poke(_thread: u32) {
        if let Some(app) = APP.get() {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || apply(&a));
        }
    }
}

#[cfg(target_os = "macos")]
mod mac_apps {
    use super::*;
    use std::path::{Path, PathBuf};

    fn app_dirs() -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = [
            "/Applications",
            "/Applications/Utilities",
            "/System/Applications",
            "/System/Applications/Utilities",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        if let Some(h) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(h).join("Applications"));
        }
        dirs
    }

    /// `.app` bundles in `dir`, and one folder deeper (e.g. "Microsoft Office").
    fn bundles_in(dir: &Path, depth: u8, out: &mut Vec<App>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if let Some(stem) = name.strip_suffix(".app") {
                out.push(App {
                    name: stem.to_string(),
                    id: p.to_string_lossy().to_string(),
                });
            } else if depth > 0 && p.is_dir() {
                bundles_in(&p, depth - 1, out);
            }
        }
    }

    pub fn list_apps() -> Vec<App> {
        let mut out = Vec::new();
        for d in app_dirs() {
            bundles_in(&d, 1, &mut out);
        }
        out
    }

    pub fn icon_png(id: &str, px: i32) -> Option<Vec<u8>> {
        crate::system::macos::icon_png(id, px.max(16) as u32)
    }

    pub fn open_app(id: &str) -> Result<(), String> {
        std::process::Command::new("/usr/bin/open")
            .arg(id)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Linux: apps from the desktop entries every menu reads, opened the way the
/// menu opens them. The id is the .desktop file's path.
#[cfg(target_os = "linux")]
mod linux_apps {
    use super::*;
    use crate::system::linux;

    pub fn list_apps() -> Vec<App> {
        linux::desktop_entries()
            .into_iter()
            .map(|e| App {
                name: e.name,
                id: e.path.to_string_lossy().to_string(),
            })
            .collect()
    }

    pub fn icon_png(id: &str, _px: i32) -> Option<Vec<u8>> {
        let text = std::fs::read_to_string(id).ok()?;
        let (_, icon, _) = linux::parse_desktop(&text, None)?;
        linux::icon_png(&icon?)
    }

    pub fn open_app(id: &str) -> Result<(), String> {
        linux::launch_desktop(std::path::Path::new(id))
    }

    const KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const PATH: &str =
        "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/aru-command-bar/";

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

    /// Add, update or remove Aru's entry in GNOME's custom shortcuts (which
    /// runs `aru --command-bar`; the running Aru opens the bar). Only on
    /// GNOME under Wayland; elsewhere the X11 shortcut works by itself.
    pub fn sync_gnome_shortcut(hotkey: Option<&str>) {
        if !linux::wayland_session()
            || !linux::desktop().contains("gnome")
            || !linux::has("gsettings")
        {
            return;
        }
        let Ok(list) = linux::run("gsettings", &["get", KEYS, "custom-keybindings"]) else {
            return;
        };
        let mut paths: Vec<String> = list
            .split('\'')
            .filter(|p| p.starts_with('/'))
            .map(str::to_string)
            .collect();
        let had = paths.iter().any(|p| p == PATH);
        let schema = format!("{KEYS}.custom-keybinding:{PATH}");
        match hotkey.and_then(gnome_accel) {
            Some(accel) => {
                let exe = std::env::var("APPIMAGE")
                    .ok()
                    .or_else(|| {
                        std::env::current_exe()
                            .ok()
                            .map(|p| p.to_string_lossy().to_string())
                    })
                    .unwrap_or_else(|| "aru".into());
                let _ = linux::run("gsettings", &["set", &schema, "name", "Aru command bar"]);
                let _ = linux::run(
                    "gsettings",
                    &["set", &schema, "command", &format!("'{exe}' --command-bar")],
                );
                let _ = linux::run("gsettings", &["set", &schema, "binding", &accel]);
                if !had {
                    paths.push(PATH.to_string());
                }
            }
            None if had => paths.retain(|p| p != PATH),
            None => return,
        }
        let value = format!(
            "[{}]",
            paths
                .iter()
                .map(|p| format!("'{p}'"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let _ = linux::run("gsettings", &["set", KEYS, "custom-keybindings", &value]);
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
        assert_eq!(
            linux_apps::gnome_accel("ctrl+alt+space").as_deref(),
            Some("<Control><Alt>space")
        );
        assert_eq!(linux_apps::gnome_accel("off"), None);
    }

    #[test]
    fn hotkeys_need_a_modifier_and_space() {
        assert_eq!(
            parse_hotkey("alt+space"),
            Some(Hotkey {
                ctrl: false,
                alt: true,
                shift: false,
                win: false
            })
        );
        assert_eq!(
            parse_hotkey("Ctrl + Alt + Space"),
            Some(Hotkey {
                ctrl: true,
                alt: true,
                shift: false,
                win: false
            })
        );
        assert!(parse_hotkey("win+shift+space").is_some());
        assert_eq!(parse_hotkey("off"), None);
        assert_eq!(parse_hotkey("space"), None);
        assert_eq!(parse_hotkey("shift+space"), None);
        assert_eq!(parse_hotkey("alt+k"), None);
        // Auto falls back when Alt+Space is taken; off tries nothing.
        assert_eq!(
            candidates("auto"),
            ["alt+space", "ctrl+alt+space", "win+alt+space"]
        );
        assert_eq!(candidates("ctrl+space"), ["ctrl+space"]);
        assert!(candidates("off").is_empty());
    }

    #[test]
    fn app_list_is_tidy() {
        let a = |n: &str, id: &str| App {
            name: n.into(),
            id: id.into(),
        };
        let got = tidy(vec![
            a("spotify", "SpotifyAB.Spotify!Spotify"),
            a("Uninstall Foo", "foo-uninstall"),
            a("Calculator", "Microsoft.WindowsCalculator!App"),
            a("Spotify", "dup"),
            a("", "blank"),
            a("Foo Readme", "readme"),
        ]);
        let names: Vec<_> = got.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Calculator", "spotify"]);
    }
}
