//! Global shortcuts for the screen and mouse tools. Each one is a setting
//! (e.g. `tool.screen-ruler.key` = "win+alt+l"); "off" turns it off.

use super::geom::{parse_shortcut, Shortcut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::AppHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Ruler,
    Zoom,
    Jump,
    Rings,
    Cross,
    Crop,
}

pub const ALL: [Key; 6] = [Key::Ruler, Key::Zoom, Key::Jump, Key::Rings, Key::Cross, Key::Crop];

impl Key {
    pub fn setting(self) -> &'static str {
        match self {
            Key::Ruler => "tool.screen-ruler.key",
            Key::Zoom => "tool.zoom-draw.key",
            Key::Jump => "tool.mouse-helpers.jump-key",
            Key::Rings => "tool.mouse-helpers.rings-key",
            Key::Cross => "tool.mouse-helpers.cross-key",
            Key::Crop => "tool.window-crop.key",
        }
    }

    /// Win+Alt on Windows (like Aru's command bar), Control+Option on a Mac.
    pub fn default(self) -> &'static str {
        let mac = cfg!(target_os = "macos");
        match (self, mac) {
            (Key::Ruler, false) => "win+alt+l",
            (Key::Ruler, true) => "ctrl+alt+l",
            (Key::Zoom, false) => "win+alt+z",
            (Key::Zoom, true) => "ctrl+alt+z",
            (Key::Jump, false) => "win+alt+j",
            (Key::Jump, true) => "ctrl+alt+j",
            (Key::Rings, false) => "win+alt+h",
            (Key::Rings, true) => "ctrl+alt+h",
            (Key::Cross, false) => "win+alt+x",
            (Key::Cross, true) => "ctrl+alt+x",
            (Key::Crop, _) => "win+alt+c",
        }
    }

    /// The tool's name, for a message about it.
    fn name(self) -> &'static str {
        match self {
            Key::Ruler => "Screen ruler",
            Key::Zoom => "Zoom & draw",
            Key::Jump => "Pointer jump",
            Key::Rings => "Click rings",
            Key::Cross => "Crosshairs",
            Key::Crop => "Window crop",
        }
    }

    fn available(self) -> bool {
        #[cfg(target_os = "linux")]
        if !crate::system::x11::can().screen {
            return false;
        }
        match self {
            Key::Crop => cfg!(windows),
            // The map is for getting to another screen; with one, its keys
            // go to the app in front.
            Key::Jump => super::several_screens(),
            _ => true,
        }
    }
}

pub fn shortcut_text(app: &AppHandle, k: Key) -> String {
    super::setting(app, k.setting()).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| unset(k).to_string())
}

/// On Linux people bind Super+Alt keys themselves (bspwm's own example does),
/// so there a tool has none until it's given one.
fn unset(k: Key) -> &'static str {
    if cfg!(target_os = "linux") { "off" } else { k.default() }
}

/// Shortcuts that are on and parse, per tool.
fn wanted(app: &AppHandle) -> Vec<(Key, Shortcut)> {
    ALL.iter().filter(|k| k.available()).filter_map(|&k| parse_shortcut(&shortcut_text(app, k)).map(|s| (k, s))).collect()
}

/// Which shortcuts registered (others are taken by another app or off).
static ACTIVE: Mutex<Vec<Key>> = Mutex::new(Vec::new());

pub fn active(k: Key) -> bool {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).contains(&k)
}

/// Run a tool from its shortcut, off the shortcut thread.
pub fn fire(k: Key) {
    std::thread::spawn(move || {
        crate::life::guarded(|| {
            let r = match k {
                Key::Ruler => super::ruler().map(|_| ()),
                Key::Zoom => super::zoom().map(|_| ()),
                Key::Jump => super::jump().map(|_| ()),
                Key::Rings => super::toggle_rings().map(|_| ()),
                Key::Cross => super::toggle_cross().map(|_| ()),
                Key::Crop => super::crop().map(|_| ()),
            };
            if let Err(e) = r {
                crate::life::log(&format!("screen tools: {k:?}: {e}"));
                if let Some(app) = super::app() {
                    crate::notch::alert(app, "tool", k.name(), e, None);
                }
            }
        })
    });
}

/// Esc is ours right now: pressing it ends the ring that follows the
/// pointer and reaches no other app.
static ESC: AtomicBool = AtomicBool::new(false);

pub fn esc_held() -> bool {
    ESC.load(Ordering::SeqCst)
}

pub use imp::{hold_esc, reload, start};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_ESCAPE};
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY};

    static THREAD: AtomicU32 = AtomicU32::new(0);
    static APP: OnceLock<AppHandle> = OnceLock::new();
    const BASE: i32 = 0xB0;
    const ESC_ID: i32 = BASE + ALL.len() as i32;
    const WM_RELOAD: u32 = WM_APP + 7;
    const WM_ESC: u32 = WM_APP + 8;

    pub fn start(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let _ = std::thread::Builder::new().name("aru-tool-keys".into()).spawn(run);
    }

    fn post(message: u32, w: usize) {
        let t = THREAD.load(Ordering::SeqCst);
        if t != 0 {
            // SAFETY: posts to our own thread's queue.
            unsafe {
                let _ = PostThreadMessageW(t, message, WPARAM(w), LPARAM(0));
            }
        }
    }

    pub fn reload() {
        post(WM_RELOAD, 0);
    }

    /// Take Esc for the ring, or give it back.
    pub fn hold_esc(on: bool) {
        post(WM_ESC, on as usize);
    }

    fn esc(on: bool) {
        // SAFETY: registers and unregisters an id this thread owns.
        let ours = unsafe {
            let _ = UnregisterHotKey(None, ESC_ID);
            on && RegisterHotKey(None, ESC_ID, MOD_NOREPEAT, VK_ESCAPE.0 as u32).is_ok()
        };
        ESC.store(ours, Ordering::SeqCst);
    }

    fn apply() {
        let Some(app) = APP.get() else { return };
        let mut got = Vec::new();
        for n in 0..ALL.len() as i32 {
            // SAFETY: unregisters ids this thread owns.
            unsafe {
                let _ = UnregisterHotKey(None, BASE + n);
            }
        }
        for (k, s) in wanted(app) {
            let n = ALL.iter().position(|x| *x == k).unwrap_or(0) as i32;
            let mut m = MOD_NOREPEAT;
            if s.ctrl {
                m |= MOD_CONTROL;
            }
            if s.alt {
                m |= MOD_ALT;
            }
            if s.shift {
                m |= MOD_SHIFT;
            }
            if s.win {
                m |= MOD_WIN;
            }
            // Letters and digits: the virtual-key code is the ASCII code.
            // SAFETY: registers a thread hotkey.
            if unsafe { RegisterHotKey(None, BASE + n, HOT_KEY_MODIFIERS(m.0), s.key as u32) }.is_ok() {
                got.push(k);
            } else {
                crate::life::log(&format!("screen tools: shortcut for {k:?} is taken by another app"));
            }
        }
        *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = got;
    }

    fn run() {
        // SAFETY: the thread id is only used to post messages to this loop.
        THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        apply();
        let mut msg = MSG::default();
        // SAFETY: standard message loop.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            match msg.message {
                WM_HOTKEY if msg.wParam.0 as i32 == ESC_ID => crate::life::guarded(|| super::super::follow(false)),
                WM_ESC => esc(msg.wParam.0 != 0),
                WM_HOTKEY => {
                    let n = msg.wParam.0 as i32 - BASE;
                    if let Some(&k) = usize::try_from(n).ok().and_then(|n| ALL.get(n)) {
                        fire(k);
                    }
                }
                WM_RELOAD => apply(),
                _ => {}
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod imp {
    use super::*;
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use std::sync::OnceLock;

    static KEYS: Mutex<Vec<(HotKey, Key)>> = Mutex::new(Vec::new());
    static APP: OnceLock<AppHandle> = OnceLock::new();

    pub fn start(app: &AppHandle) {
        let _ = APP.set(app.clone());
        // The launcher's shortcut loop owns the event channel; it hands us
        // the presses that aren't the command bar's.
        crate::launcher::add_hotkey_handler(Box::new(|id| {
            if esc_held() && id == esc_key().id() {
                std::thread::spawn(|| crate::life::guarded(|| super::super::follow(false)));
                return true;
            }
            let hit = KEYS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(h, _)| h.id() == id).map(|(_, k)| *k);
            match hit {
                Some(k) => {
                    fire(k);
                    true
                }
                None => false,
            }
        }));
        reload();
    }

    fn esc_key() -> HotKey {
        HotKey::new(None, Code::Escape)
    }

    /// Take Esc for the ring, or give it back.
    pub fn hold_esc(on: bool) {
        let Some(app) = APP.get() else { return };
        let _ = app.run_on_main_thread(move || {
            let Ok(manager) = crate::launcher::hotkey_manager() else { return };
            if ESC.swap(false, Ordering::SeqCst) {
                let _ = manager.unregister(esc_key());
            }
            if on {
                ESC.store(manager.register(esc_key()).is_ok(), Ordering::SeqCst);
            }
        });
    }

    fn code(c: char) -> Option<Code> {
        let name = if c.is_ascii_digit() { format!("Digit{c}") } else { format!("Key{c}") };
        name.parse().ok()
    }

    pub fn reload() {
        let Some(app) = APP.get() else { return };
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            let manager = match crate::launcher::hotkey_manager() {
                Ok(m) => m,
                Err(e) => {
                    crate::life::log(&format!("screen tools: shortcuts unavailable: {e}"));
                    return;
                }
            };
            let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
            for (h, _) in keys.drain(..) {
                let _ = manager.unregister(h);
            }
            let mut got = Vec::new();
            for (k, s) in wanted(&a) {
                let mut m = Modifiers::empty();
                if s.ctrl {
                    m |= Modifiers::CONTROL;
                }
                if s.alt {
                    m |= Modifiers::ALT;
                }
                if s.shift {
                    m |= Modifiers::SHIFT;
                }
                if s.win {
                    m |= Modifiers::SUPER;
                }
                let Some(c) = code(s.key) else { continue };
                let h = HotKey::new(Some(m), c);
                if manager.register(h).is_ok() {
                    keys.push((h, k));
                    got.push(k);
                } else {
                    crate::life::log(&format!("screen tools: shortcut for {k:?} is taken by another app"));
                }
            }
            *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = got;
        });
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use super::*;
    pub fn start(_app: &AppHandle) {}
    pub fn reload() {}
    pub fn hold_esc(_on: bool) {}
}
