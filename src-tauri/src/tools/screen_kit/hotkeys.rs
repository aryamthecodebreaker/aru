//! Global shortcuts for the screen and mouse tools. Each one is a setting
//! (e.g. `tool.screen-ruler.key` = "win+alt+l"); "off" turns it off.

use super::geom::{parse_shortcut, Shortcut};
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

pub const ALL: [Key; 6] = [
    Key::Ruler,
    Key::Zoom,
    Key::Jump,
    Key::Rings,
    Key::Cross,
    Key::Crop,
];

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

    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    fn available(self) -> bool {
        self != Key::Crop || cfg!(windows)
    }
}

pub fn shortcut_text(app: &AppHandle, k: Key) -> String {
    super::setting(app, k.setting())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| k.default().to_string())
}

/// Shortcuts that are on and parse, per tool.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn wanted(app: &AppHandle) -> Vec<(Key, Shortcut)> {
    ALL.iter()
        .filter(|k| k.available())
        .filter_map(|&k| parse_shortcut(&shortcut_text(app, k)).map(|s| (k, s)))
        .collect()
}

/// Which shortcuts registered (others are taken by another app or off).
static ACTIVE: Mutex<Vec<Key>> = Mutex::new(Vec::new());

pub fn active(k: Key) -> bool {
    ACTIVE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&k)
}

/// Run a tool from its shortcut, off the shortcut thread.
pub fn fire(k: Key) {
    std::thread::spawn(move || {
        crate::life::guarded(|| {
            let r = match k {
                Key::Ruler => super::ruler().map(|_| ()),
                Key::Zoom => super::zoom().map(|_| ()),
                Key::Jump => super::jump().map(|_| ()),
                Key::Rings => {
                    super::toggle_rings();
                    Ok(())
                }
                Key::Cross => {
                    super::toggle_cross();
                    Ok(())
                }
                Key::Crop => super::crop().map(|_| ()),
            };
            if let Err(e) = r {
                crate::life::log(&format!("screen tools: {k:?}: {e}"));
                if let Some(app) = super::app() {
                    use tauri::Emitter;
                    let _ = app.emit(
                        "tool:flash",
                        serde_json::json!({ "title": "Aru", "body": e }),
                    );
                }
            }
        })
    });
}

pub use imp::{reload, start};

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        MOD_SHIFT, MOD_WIN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PostThreadMessageW, MSG, WM_APP, WM_HOTKEY,
    };

    static THREAD: AtomicU32 = AtomicU32::new(0);
    static APP: OnceLock<AppHandle> = OnceLock::new();
    const BASE: i32 = 0xB0;
    const WM_RELOAD: u32 = WM_APP + 7;

    pub fn start(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let _ = std::thread::Builder::new()
            .name("aru-tool-keys".into())
            .spawn(run);
    }

    pub fn reload() {
        let t = THREAD.load(Ordering::SeqCst);
        if t != 0 {
            // SAFETY: posts to our own thread's queue.
            unsafe {
                let _ = PostThreadMessageW(t, WM_RELOAD, WPARAM(0), LPARAM(0));
            }
        }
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
            if unsafe { RegisterHotKey(None, BASE + n, HOT_KEY_MODIFIERS(m.0), s.key as u32) }
                .is_ok()
            {
                got.push(k);
            } else {
                crate::life::log(&format!(
                    "screen tools: shortcut for {k:?} is taken by another app"
                ));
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
    use global_hotkey::GlobalHotKeyManager;
    use std::sync::OnceLock;

    struct Reg {
        manager: GlobalHotKeyManager,
        keys: Vec<(HotKey, Key)>,
    }
    // SAFETY: only touched on the main thread (run_on_main_thread).
    unsafe impl Send for Reg {}

    static REG: Mutex<Option<Reg>> = Mutex::new(None);
    static APP: OnceLock<AppHandle> = OnceLock::new();

    pub fn start(app: &AppHandle) {
        let _ = APP.set(app.clone());
        // The launcher's shortcut loop owns the event channel; it hands us
        // the presses that aren't the command bar's.
        crate::launcher::add_hotkey_handler(Box::new(|id| {
            let hit = REG
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .and_then(|r| r.keys.iter().find(|(h, _)| h.id() == id).map(|(_, k)| *k));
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

    fn code(c: char) -> Option<Code> {
        let name = if c.is_ascii_digit() {
            format!("Digit{c}")
        } else {
            format!("Key{c}")
        };
        name.parse().ok()
    }

    pub fn reload() {
        let Some(app) = APP.get() else { return };
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            let mut reg = REG.lock().unwrap_or_else(|e| e.into_inner());
            if reg.is_none() {
                match GlobalHotKeyManager::new() {
                    Ok(manager) => {
                        *reg = Some(Reg {
                            manager,
                            keys: Vec::new(),
                        })
                    }
                    Err(e) => {
                        crate::life::log(&format!("screen tools: shortcuts unavailable: {e}"));
                        return;
                    }
                }
            }
            let Some(r) = reg.as_mut() else { return };
            for (h, _) in r.keys.drain(..) {
                let _ = r.manager.unregister(h);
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
                if r.manager.register(h).is_ok() {
                    r.keys.push((h, k));
                    got.push(k);
                } else {
                    crate::life::log(&format!(
                        "screen tools: shortcut for {k:?} is taken by another app"
                    ));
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
}
