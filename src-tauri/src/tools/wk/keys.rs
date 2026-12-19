//! Keys: the key table (browser `KeyboardEvent.code` names, Windows virtual
//! keys, USB HID usages), remap rules, and the keyboard hook that runs the
//! key remapper and the shortcut sheet's "hold Win" trigger.
//!
//! Remaps on Windows go through a low-level keyboard hook: a key-to-key remap
//! swaps each press and release (so holding works, e.g. Caps Lock as Ctrl);
//! a shortcut remap swallows the shortcut and types the new one. On a Mac,
//! key-to-key remaps go to the keyboard driver with `hidutil` (no permission
//! needed, reapplied at launch); shortcut remaps are Windows only.

#![cfg_attr(not(windows), allow(dead_code))]

use serde::{Deserialize, Serialize};

/// (code, label, Windows VK, HID usage on page 7; 0 = none)
pub const KEYS: &[(&str, &str, u16, u16)] = &[
    ("KeyA", "A", 0x41, 0x04),
    ("KeyB", "B", 0x42, 0x05),
    ("KeyC", "C", 0x43, 0x06),
    ("KeyD", "D", 0x44, 0x07),
    ("KeyE", "E", 0x45, 0x08),
    ("KeyF", "F", 0x46, 0x09),
    ("KeyG", "G", 0x47, 0x0A),
    ("KeyH", "H", 0x48, 0x0B),
    ("KeyI", "I", 0x49, 0x0C),
    ("KeyJ", "J", 0x4A, 0x0D),
    ("KeyK", "K", 0x4B, 0x0E),
    ("KeyL", "L", 0x4C, 0x0F),
    ("KeyM", "M", 0x4D, 0x10),
    ("KeyN", "N", 0x4E, 0x11),
    ("KeyO", "O", 0x4F, 0x12),
    ("KeyP", "P", 0x50, 0x13),
    ("KeyQ", "Q", 0x51, 0x14),
    ("KeyR", "R", 0x52, 0x15),
    ("KeyS", "S", 0x53, 0x16),
    ("KeyT", "T", 0x54, 0x17),
    ("KeyU", "U", 0x55, 0x18),
    ("KeyV", "V", 0x56, 0x19),
    ("KeyW", "W", 0x57, 0x1A),
    ("KeyX", "X", 0x58, 0x1B),
    ("KeyY", "Y", 0x59, 0x1C),
    ("KeyZ", "Z", 0x5A, 0x1D),
    ("Digit1", "1", 0x31, 0x1E),
    ("Digit2", "2", 0x32, 0x1F),
    ("Digit3", "3", 0x33, 0x20),
    ("Digit4", "4", 0x34, 0x21),
    ("Digit5", "5", 0x35, 0x22),
    ("Digit6", "6", 0x36, 0x23),
    ("Digit7", "7", 0x37, 0x24),
    ("Digit8", "8", 0x38, 0x25),
    ("Digit9", "9", 0x39, 0x26),
    ("Digit0", "0", 0x30, 0x27),
    ("Enter", "Enter", 0x0D, 0x28),
    ("Escape", "Esc", 0x1B, 0x29),
    ("Backspace", "Backspace", 0x08, 0x2A),
    ("Tab", "Tab", 0x09, 0x2B),
    ("Space", "Space", 0x20, 0x2C),
    ("Minus", "-", 0xBD, 0x2D),
    ("Equal", "=", 0xBB, 0x2E),
    ("BracketLeft", "[", 0xDB, 0x2F),
    ("BracketRight", "]", 0xDD, 0x30),
    ("Backslash", "\\", 0xDC, 0x31),
    ("Semicolon", ";", 0xBA, 0x33),
    ("Quote", "'", 0xDE, 0x34),
    ("Backquote", "`", 0xC0, 0x35),
    ("Comma", ",", 0xBC, 0x36),
    ("Period", ".", 0xBE, 0x37),
    ("Slash", "/", 0xBF, 0x38),
    ("CapsLock", "Caps Lock", 0x14, 0x39),
    ("F1", "F1", 0x70, 0x3A),
    ("F2", "F2", 0x71, 0x3B),
    ("F3", "F3", 0x72, 0x3C),
    ("F4", "F4", 0x73, 0x3D),
    ("F5", "F5", 0x74, 0x3E),
    ("F6", "F6", 0x75, 0x3F),
    ("F7", "F7", 0x76, 0x40),
    ("F8", "F8", 0x77, 0x41),
    ("F9", "F9", 0x78, 0x42),
    ("F10", "F10", 0x79, 0x43),
    ("F11", "F11", 0x7A, 0x44),
    ("F12", "F12", 0x7B, 0x45),
    ("F13", "F13", 0x7C, 0x68),
    ("F14", "F14", 0x7D, 0x69),
    ("F15", "F15", 0x7E, 0x6A),
    ("F16", "F16", 0x7F, 0x6B),
    ("F17", "F17", 0x80, 0x6C),
    ("F18", "F18", 0x81, 0x6D),
    ("F19", "F19", 0x82, 0x6E),
    ("F20", "F20", 0x83, 0x6F),
    ("PrintScreen", "Print Screen", 0x2C, 0x46),
    ("ScrollLock", "Scroll Lock", 0x91, 0x47),
    ("Pause", "Pause", 0x13, 0x48),
    ("Insert", "Insert", 0x2D, 0x49),
    ("Home", "Home", 0x24, 0x4A),
    ("PageUp", "Page Up", 0x21, 0x4B),
    ("Delete", "Delete", 0x2E, 0x4C),
    ("End", "End", 0x23, 0x4D),
    ("PageDown", "Page Down", 0x22, 0x4E),
    ("ArrowRight", "Right", 0x27, 0x4F),
    ("ArrowLeft", "Left", 0x25, 0x50),
    ("ArrowDown", "Down", 0x28, 0x51),
    ("ArrowUp", "Up", 0x26, 0x52),
    ("NumLock", "Num Lock", 0x90, 0x53),
    ("ContextMenu", "Menu", 0x5D, 0x65),
    ("IntlBackslash", "\\ (ISO)", 0xE2, 0x64),
    ("NumpadDivide", "Num /", 0x6F, 0x54),
    ("NumpadMultiply", "Num *", 0x6A, 0x55),
    ("NumpadSubtract", "Num -", 0x6D, 0x56),
    ("NumpadAdd", "Num +", 0x6B, 0x57),
    ("NumpadDecimal", "Num .", 0x6E, 0x63),
    ("Numpad1", "Num 1", 0x61, 0x59),
    ("Numpad2", "Num 2", 0x62, 0x5A),
    ("Numpad3", "Num 3", 0x63, 0x5B),
    ("Numpad4", "Num 4", 0x64, 0x5C),
    ("Numpad5", "Num 5", 0x65, 0x5D),
    ("Numpad6", "Num 6", 0x66, 0x5E),
    ("Numpad7", "Num 7", 0x67, 0x5F),
    ("Numpad8", "Num 8", 0x68, 0x60),
    ("Numpad9", "Num 9", 0x69, 0x61),
    ("Numpad0", "Num 0", 0x60, 0x62),
    ("ControlLeft", "Left Ctrl", 0xA2, 0xE0),
    ("ShiftLeft", "Left Shift", 0xA0, 0xE1),
    ("AltLeft", "Left Alt", 0xA4, 0xE2),
    ("MetaLeft", "Left Win", 0x5B, 0xE3),
    ("ControlRight", "Right Ctrl", 0xA3, 0xE4),
    ("ShiftRight", "Right Shift", 0xA1, 0xE5),
    ("AltRight", "Right Alt", 0xA5, 0xE6),
    ("MetaRight", "Right Win", 0x5C, 0xE7),
    ("AudioVolumeMute", "Mute", 0xAD, 0),
    ("AudioVolumeDown", "Volume down", 0xAE, 0),
    ("AudioVolumeUp", "Volume up", 0xAF, 0),
    ("MediaPlayPause", "Play/pause", 0xB3, 0),
    ("MediaTrackNext", "Next track", 0xB0, 0),
    ("MediaTrackPrevious", "Previous track", 0xB1, 0),
    ("BrowserBack", "Browser back", 0xA6, 0),
    ("BrowserForward", "Browser forward", 0xA7, 0),
];

/// The target that turns a key off.
pub const DISABLED: &str = "Disabled";

pub fn vk_of(code: &str) -> Option<u16> {
    KEYS.iter().find(|k| k.0 == code).map(|k| k.2)
}

pub fn hid_of(code: &str) -> Option<u16> {
    KEYS.iter()
        .find(|k| k.0 == code)
        .map(|k| k.3)
        .filter(|u| *u != 0)
}

/// The code for a Windows virtual key; generic Shift/Ctrl/Alt count as left.
pub fn code_of_vk(vk: u16) -> Option<&'static str> {
    let vk = match vk {
        0x10 => 0xA0,
        0x11 => 0xA2,
        0x12 => 0xA4,
        v => v,
    };
    KEYS.iter().find(|k| k.2 == vk).map(|k| k.0)
}

pub fn is_modifier(code: &str) -> bool {
    matches!(
        code,
        "ControlLeft"
            | "ControlRight"
            | "ShiftLeft"
            | "ShiftRight"
            | "AltLeft"
            | "AltRight"
            | "MetaLeft"
            | "MetaRight"
    )
}

/// A key with the modifiers held with it. Modifiers match either side.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Combo {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub win: bool,
    pub key: String,
}

impl Combo {
    pub fn mods(&self) -> u8 {
        (self.ctrl as u8) | (self.alt as u8) << 1 | (self.shift as u8) << 2 | (self.win as u8) << 3
    }
    pub fn plain(&self) -> bool {
        self.mods() == 0
    }
}

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;

/// The modifier bit a modifier key sets.
pub fn mod_bit(code: &str) -> u8 {
    match code {
        "ControlLeft" | "ControlRight" => CTRL,
        "AltLeft" | "AltRight" => ALT,
        "ShiftLeft" | "ShiftRight" => SHIFT,
        "MetaLeft" | "MetaRight" => WIN,
        _ => 0,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rule {
    pub from: Combo,
    pub to: Combo,
    /// Only in this program ("code.exe"); empty = everywhere.
    #[serde(default)]
    pub app: String,
    #[serde(default = "yes")]
    pub on: bool,
}

fn yes() -> bool {
    true
}

/// The saved rules, cleaned: known keys only, no modifier-only shortcuts,
/// no rule that maps a key to itself, first rule wins per (key, app).
pub fn parse_rules(json: Option<&str>) -> Vec<Rule> {
    let raw: Vec<Rule> = json
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    let mut out: Vec<Rule> = Vec::new();
    for mut r in raw {
        r.app = r.app.trim().to_lowercase();
        let from_ok = vk_of(&r.from.key).is_some() && (r.from.plain() || !is_modifier(&r.from.key));
        let to_ok = r.to.key == DISABLED || vk_of(&r.to.key).is_some();
        let same = r.from == r.to;
        let dupe = out.iter().any(|o| o.from == r.from && o.app == r.app);
        if r.on && from_ok && to_ok && !same && !dupe {
            out.push(r);
        }
    }
    // App rules win over everywhere rules.
    out.sort_by_key(|r| r.app.is_empty());
    out
}

/// The rule for a key press: `mods` are the modifiers held (excluding the
/// key itself), `app` the foreground program.
pub fn find_rule<'a>(rules: &'a [Rule], code: &str, mods: u8, app: &str) -> Option<&'a Rule> {
    rules.iter().find(|r| {
        r.from.key == code
            && (r.app.is_empty() || r.app == app)
            && if r.from.plain() {
                true
            } else {
                r.from.mods() == mods
            }
    })
}

/// The `hidutil` mapping for a Mac: key-to-key rules for every app.
pub fn hidutil_json(rules: &[Rule]) -> String {
    let maps: Vec<String> = rules
        .iter()
        .filter(|r| r.app.is_empty() && r.from.plain() && r.to.plain())
        .filter_map(|r| {
            let src = hid_of(&r.from.key)?;
            let dst = if r.to.key == DISABLED {
                0
            } else {
                hid_of(&r.to.key)?
            };
            Some(format!(
                "{{\"HIDKeyboardModifierMappingSrc\":{},\"HIDKeyboardModifierMappingDst\":{}}}",
                0x7_0000_0000u64 | src as u64,
                0x7_0000_0000u64 | dst as u64
            ))
        })
        .collect();
    format!("{{\"UserKeyMapping\":[{}]}}", maps.join(","))
}

pub use imp::{configure, hold_events};

/// What the hook should do now.
#[derive(Clone, Debug, Default)]
pub struct HookConfig {
    pub rules: Vec<Rule>,
    /// Hold the Windows key this long (ms) to show the shortcut sheet; 0 = off.
    pub hold_ms: u64,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, PostThreadMessageW,
        SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
        MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    /// Tags on Aru's own key presses. REMAP ones count as real key state
    /// (Caps Lock held as Ctrl is Ctrl); SHORT ones are a typed shortcut.
    const MARK_REMAP: usize = 0x4152_4B31; // "ARK1"
    const MARK_SHORT: usize = 0x4152_4B32; // "ARK2"
    /// An unassigned key, pressed so Windows doesn't open Start when Win is
    /// let go after a hold (or after a shortcut Aru typed).
    const VK_DUMMY: u16 = 0xE8;

    struct State {
        cfg: HookConfig,
        /// Modifier bits held, from real and remapped presses.
        mods: u8,
        /// Keys whose press Aru swallowed, so their release is swallowed too.
        eaten: HashSet<u16>,
        /// Key-to-key remaps in progress: source vk -> target code.
        held_maps: Vec<(u16, String)>,
        fg: isize,
        fg_app: String,
    }
    static STATE: Mutex<Option<State>> = Mutex::new(None);
    static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
    /// When the Win key went down alone (ms since START), 0 = not.
    static WIN_DOWN_AT: AtomicU64 = AtomicU64::new(0);
    static WIN_SHOWN: AtomicBool = AtomicBool::new(false);
    static START: OnceLock<Instant> = OnceLock::new();
    static HOLD_TX: OnceLock<Mutex<Option<Sender<bool>>>> = OnceLock::new();

    fn now_ms() -> u64 {
        START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
    }

    fn input(vk: u16, up: bool, mark: usize) -> INPUT {
        let ext = matches!(
            vk,
            0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x6F | 0x90 | 0xA3 | 0xA5 | 0x2C
        );
        let mut flags = if up {
            KEYEVENTF_KEYUP
        } else {
            KEYBD_EVENT_FLAGS(0)
        };
        if ext {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: mark,
                },
            },
        }
    }

    fn send(seq: &[INPUT]) {
        if !seq.is_empty() {
            unsafe { SendInput(seq, std::mem::size_of::<INPUT>() as i32) };
        }
    }

    const MOD_VKS: [(u8, u16); 4] = [(CTRL, 0xA2), (ALT, 0xA4), (SHIFT, 0xA0), (WIN, 0x5B)];

    /// Type `to` while the modifiers in `held` are physically down: lift the
    /// ones `to` doesn't use, press the ones it needs, the key, then put the
    /// modifiers back the way the person is holding them.
    fn type_shortcut(to: &Combo, held: u8) {
        let Some(vk) = vk_of(&to.key) else { return };
        let want = to.mods();
        let mut seq = Vec::new();
        if held & (WIN | ALT) & !want != 0 {
            seq.push(input(VK_DUMMY, false, MARK_SHORT));
            seq.push(input(VK_DUMMY, true, MARK_SHORT));
        }
        for (bit, mvk) in MOD_VKS {
            if held & bit != 0 && want & bit == 0 {
                seq.push(input(mvk, true, MARK_SHORT));
            }
        }
        for (bit, mvk) in MOD_VKS {
            if want & bit != 0 && held & bit == 0 {
                seq.push(input(mvk, false, MARK_SHORT));
            }
        }
        seq.push(input(vk, false, MARK_SHORT));
        seq.push(input(vk, true, MARK_SHORT));
        if want & (WIN | ALT) & !held != 0 {
            seq.push(input(VK_DUMMY, false, MARK_SHORT));
            seq.push(input(VK_DUMMY, true, MARK_SHORT));
        }
        for (bit, mvk) in MOD_VKS {
            if want & bit != 0 && held & bit == 0 {
                seq.push(input(mvk, true, MARK_SHORT));
            }
        }
        for (bit, mvk) in MOD_VKS {
            if held & bit != 0 && want & bit == 0 {
                seq.push(input(mvk, false, MARK_SHORT));
            }
        }
        send(&seq);
    }

    fn fg_app(st: &mut State) -> String {
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        if fg != st.fg {
            st.fg = fg;
            st.fg_app = crate::tools::wk::win::exe_of_pid(crate::tools::wk::win::pid_of(fg))
                .map(|p| crate::tools::wk::win::exe_name(&p))
                .unwrap_or_default();
        }
        st.fg_app.clone()
    }

    unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let up = matches!(w.0 as u32, WM_KEYUP | WM_SYSKEYUP);
            if (down || up)
                && on_key(
                    k.vkCode as u16,
                    down,
                    k.dwExtraInfo,
                    k.flags.0 & LLKHF_INJECTED.0 != 0,
                )
            {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    /// Returns true to swallow the key.
    fn on_key(vk: u16, down: bool, extra: usize, injected: bool) -> bool {
        if extra == MARK_SHORT || vk == VK_DUMMY {
            return false;
        }
        let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(st) = guard.as_mut() else {
            return false;
        };
        let code = code_of_vk(vk).unwrap_or("");
        let bit = mod_bit(code);

        // Hold-Win for the shortcut sheet: Win alone, nothing else pressed.
        if !injected || extra == MARK_REMAP {
            if bit == WIN {
                if down
                    && WIN_DOWN_AT.load(Ordering::SeqCst) == 0
                    && st.mods & !WIN == 0
                    && st.cfg.hold_ms > 0
                {
                    WIN_DOWN_AT.store(now_ms(), Ordering::SeqCst);
                } else if !down {
                    WIN_DOWN_AT.store(0, Ordering::SeqCst);
                    if WIN_SHOWN.swap(false, Ordering::SeqCst) {
                        hold_send(false);
                    }
                }
            } else if down {
                WIN_DOWN_AT.store(0, Ordering::SeqCst);
                if WIN_SHOWN.swap(false, Ordering::SeqCst) {
                    hold_send(false);
                }
            }
        }

        // Aru's remapped presses and other programs' injected keys: only
        // keep the modifier state right.
        if extra == MARK_REMAP || (injected && extra != 0) {
            if bit != 0 {
                if down {
                    st.mods |= bit;
                } else {
                    st.mods &= !bit;
                }
            }
            return false;
        }

        // The release of a key whose press was swallowed or remapped.
        if !down {
            if let Some(i) = st.held_maps.iter().position(|(v, _)| *v == vk) {
                let (_, to) = st.held_maps.remove(i);
                release_map(&to);
                return true;
            }
            if st.eaten.remove(&vk) {
                return true;
            }
            if bit != 0 {
                st.mods &= !bit;
            }
            return false;
        }

        let app = if st.cfg.rules.iter().any(|r| !r.app.is_empty()) {
            fg_app(st)
        } else {
            String::new()
        };
        let mods_without_self = st.mods & !bit;
        let Some(rule) = find_rule(&st.cfg.rules, code, mods_without_self, &app).cloned() else {
            if bit != 0 {
                st.mods |= bit;
            }
            return false;
        };

        if rule.from.plain() {
            // Key-to-key or key-to-shortcut: hold the target while held.
            if rule.to.key == DISABLED {
                st.eaten.insert(vk);
                return true;
            }
            let repeat = st.held_maps.iter().any(|(v, _)| *v == vk);
            if !repeat {
                st.held_maps
                    .push((vk, serde_json::to_string(&rule.to).unwrap_or_default()));
            }
            press_map(&rule.to, repeat);
            return true;
        }

        // Shortcut-to-shortcut: swallow, type the new one.
        st.eaten.insert(vk);
        if rule.to.key != DISABLED {
            let held = st.mods;
            drop(guard);
            type_shortcut(&rule.to, held);
        }
        true
    }

    fn press_map(to: &Combo, repeat: bool) {
        let Some(vk) = vk_of(&to.key) else { return };
        let mut seq = Vec::new();
        if !repeat {
            for (bit, mvk) in MOD_VKS {
                if to.mods() & bit != 0 {
                    seq.push(input(mvk, false, MARK_REMAP));
                }
            }
        }
        seq.push(input(vk, false, MARK_REMAP));
        send(&seq);
    }

    fn release_map(to_json: &str) {
        let Ok(to) = serde_json::from_str::<Combo>(to_json) else {
            return;
        };
        let Some(vk) = vk_of(&to.key) else { return };
        let mut seq = vec![input(vk, true, MARK_REMAP)];
        if to.mods() & (WIN | ALT) != 0 {
            seq.push(input(VK_DUMMY, false, MARK_SHORT));
            seq.push(input(VK_DUMMY, true, MARK_SHORT));
        }
        for (bit, mvk) in MOD_VKS {
            if to.mods() & bit != 0 {
                seq.push(input(mvk, true, MARK_REMAP));
            }
        }
        send(&seq);
    }

    fn hold_send(show: bool) {
        if let Some(m) = HOLD_TX.get() {
            if let Some(tx) = m.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                let _ = tx.send(show);
            }
        }
    }

    /// The hook thread only fires the "show" side of a hold from a timer,
    /// since the hook itself can't wait.
    fn hold_watch() {
        std::thread::Builder::new()
            .name("aru-keys-hold".into())
            .spawn(|| loop {
                std::thread::sleep(std::time::Duration::from_millis(40));
                if HOOK_THREAD.load(Ordering::SeqCst) == 0 {
                    continue;
                }
                let at = WIN_DOWN_AT.load(Ordering::SeqCst);
                let hold = STATE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .map(|s| s.cfg.hold_ms)
                    .unwrap_or(0);
                if at != 0
                    && hold > 0
                    && now_ms().saturating_sub(at) >= hold
                    && !WIN_SHOWN.swap(true, Ordering::SeqCst)
                {
                    // Win + another key: Start won't open when Win goes up.
                    send(&[
                        input(VK_DUMMY, false, MARK_SHORT),
                        input(VK_DUMMY, true, MARK_SHORT),
                    ]);
                    hold_send(true);
                }
            })
            .ok();
    }

    fn start() {
        let _ = std::thread::Builder::new()
            .name("aru-keys".into())
            .spawn(|| unsafe {
                let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) else {
                    crate::life::log("keys: keyboard hook refused");
                    return;
                };
                HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
                HOOK_THREAD.store(0, Ordering::SeqCst);
            });
    }

    fn stop() {
        let tid = HOOK_THREAD.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Swap in new rules / hold setting; the hook runs only when needed.
    pub fn configure(cfg: HookConfig) -> Result<(), String> {
        let run = !cfg.rules.is_empty() || cfg.hold_ms > 0;
        {
            let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
            match g.as_mut() {
                Some(st) => st.cfg = cfg,
                None => {
                    *g = Some(State {
                        cfg,
                        mods: 0,
                        eaten: HashSet::new(),
                        held_maps: Vec::new(),
                        fg: 0,
                        fg_app: String::new(),
                    })
                }
            }
        }
        let running = HOOK_THREAD.load(Ordering::SeqCst) != 0;
        if run && !running {
            start();
        } else if !run && running {
            stop();
        }
        Ok(())
    }

    /// Where "hold Win" shows (true) and hides (false) the sheet.
    pub fn hold_events(tx: Sender<bool>) {
        let first = HOLD_TX.set(Mutex::new(Some(tx.clone()))).is_ok();
        if first {
            hold_watch();
        } else if let Some(m) = HOLD_TX.get() {
            *m.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::sync::mpsc::Sender;

    pub fn configure(cfg: HookConfig) -> Result<(), String> {
        let json = hidutil_json(&cfg.rules);
        let out = std::process::Command::new("/usr/bin/hidutil")
            .args(["property", "--set", &json])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    pub fn hold_events(_tx: Sender<bool>) {}
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    use std::sync::mpsc::Sender;
    pub fn configure(_cfg: HookConfig) -> Result<(), String> {
        Ok(())
    }
    pub fn hold_events(_tx: Sender<bool>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(key: &str, ctrl: bool, shift: bool) -> Combo {
        Combo {
            ctrl,
            alt: false,
            shift,
            win: false,
            key: key.into(),
        }
    }

    #[test]
    fn key_table_is_consistent() {
        let mut codes = std::collections::HashSet::new();
        let mut vks = std::collections::HashSet::new();
        for k in KEYS {
            assert!(codes.insert(k.0), "duplicate code {}", k.0);
            assert!(vks.insert(k.2), "duplicate vk {:x}", k.2);
        }
        assert_eq!(vk_of("CapsLock"), Some(0x14));
        assert_eq!(hid_of("CapsLock"), Some(0x39));
        assert_eq!(hid_of("AudioVolumeUp"), None);
        assert_eq!(code_of_vk(0x11), Some("ControlLeft"));
        assert_eq!(code_of_vk(0xA3), Some("ControlRight"));
    }

    #[test]
    fn rules_are_cleaned() {
        let j = r#"[
            {"from":{"key":"CapsLock"},"to":{"key":"ControlLeft"}},
            {"from":{"key":"CapsLock"},"to":{"key":"Escape"}},
            {"from":{"key":"Nope"},"to":{"key":"KeyA"}},
            {"from":{"key":"KeyA"},"to":{"key":"KeyA"}},
            {"from":{"key":"ControlLeft","shift":true},"to":{"key":"KeyA"}},
            {"from":{"key":"KeyC","ctrl":true,"shift":true},"to":{"key":"KeyC","ctrl":true},"app":" Code.exe "},
            {"from":{"key":"Insert"},"to":{"key":"Disabled"}},
            {"from":{"key":"F1"},"to":{"key":"F2"},"on":false}
        ]"#;
        let r = parse_rules(Some(j));
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].app, "code.exe", "app rules first");
        assert!(r.iter().any(|x| x.to.key == DISABLED));
    }

    #[test]
    fn finds_the_rule_for_a_press() {
        let rules = parse_rules(Some(
            r#"[{"from":{"key":"CapsLock"},"to":{"key":"Escape"}},
                {"from":{"key":"KeyC","ctrl":true,"shift":true},"to":{"key":"KeyC","ctrl":true}},
                {"from":{"key":"KeyC","ctrl":true,"shift":true},"to":{"key":"KeyX","ctrl":true},"app":"code.exe"}]"#,
        ));
        assert_eq!(
            find_rule(&rules, "CapsLock", 0, "").map(|r| r.to.key.as_str()),
            Some("Escape")
        );
        // A plain key remap applies with any modifiers (Shift+Caps too).
        assert!(find_rule(&rules, "CapsLock", SHIFT, "").is_some());
        assert_eq!(
            find_rule(&rules, "KeyC", CTRL | SHIFT, "notepad.exe").map(|r| r.to.key.as_str()),
            Some("KeyC")
        );
        assert_eq!(
            find_rule(&rules, "KeyC", CTRL | SHIFT, "code.exe").map(|r| r.to.key.as_str()),
            Some("KeyX")
        );
        assert!(find_rule(&rules, "KeyC", CTRL, "").is_none());
        assert!(find_rule(&rules, "KeyC", 0, "").is_none());
        let _ = c("x", false, false);
    }

    #[test]
    fn mac_mapping_json() {
        let rules = parse_rules(Some(
            r#"[{"from":{"key":"CapsLock"},"to":{"key":"Escape"}},{"from":{"key":"Insert"},"to":{"key":"Disabled"}},
                {"from":{"key":"KeyC","ctrl":true},"to":{"key":"KeyV","ctrl":true}}]"#,
        ));
        let j = hidutil_json(&rules);
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        let maps = v["UserKeyMapping"].as_array().unwrap();
        assert_eq!(maps.len(), 2, "shortcut rules aren't sent to hidutil");
        assert!(maps
            .iter()
            .any(|m| m["HIDKeyboardModifierMappingSrc"] == 0x700000039u64
                && m["HIDKeyboardModifierMappingDst"] == 0x700000029u64));
        assert_eq!(hidutil_json(&[]), r#"{"UserKeyMapping":[]}"#);
    }
}
