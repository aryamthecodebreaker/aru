//! Text snippets: type a shortcut in any app and Aru swaps it for a phrase.
//!
//! A low-level keyboard hook keeps the last few typed characters in memory
//! only (never stored, cleared whenever the foreground window changes). When
//! they end with a saved shortcut, the hook swallows the shortcut's last key,
//! erases the rest with backspaces and types the phrase. The hook is only
//! installed while snippets are on and at least one is saved, and it ignores
//! typing in Aru's own windows.
//!
//! On a Mac Aru only listens (an event tap that can't hold a key back, so it
//! can never slow typing down): the whole shortcut is typed, then erased.
//! Password boxes are never heard: macOS keeps their keys from every tap.

// No keyboard hook on Linux: there only the tests use the rest.
#![cfg_attr(target_os = "linux", allow(dead_code))]

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Snippet {
    pub trigger: String,
    pub text: String,
}

/// How many typed characters the hook remembers.
pub const KEEP: usize = 64;

/// The saved list from `snippets.items`: shortcuts must be 2+ characters with
/// no whitespace, the phrase non-empty, first one wins on repeats. Longest
/// shortcut first, so `;addr2` is tried before `;addr`.
pub fn parse(json: Option<&str>) -> Vec<Snippet> {
    let raw: Vec<Snippet> = json.and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
    let mut out: Vec<Snippet> = Vec::new();
    for s in raw {
        let ok = s.trigger.chars().count() >= 2 && !s.trigger.chars().any(char::is_whitespace) && !s.text.is_empty();
        if ok && !out.iter().any(|o| o.trigger == s.trigger) {
            out.push(s);
        }
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.trigger.chars().count()));
    out
}

/// The snippet whose shortcut the typed text ends with (list is longest-first).
pub fn find<'a>(typed: &str, list: &'a [Snippet]) -> Option<&'a Snippet> {
    list.iter().find(|s| typed.ends_with(&s.trigger))
}

/// Whether the typed text ends partway through a shortcut.
#[cfg(any(windows, test))]
pub fn partway(typed: &str, list: &[Snippet]) -> bool {
    list.iter().any(|s| s.trigger.char_indices().skip(1).any(|(i, _)| typed.ends_with(&s.trigger[..i])))
}

/// Add a typed character, keeping only the last `KEEP`.
pub fn push(buf: &mut String, c: char) {
    buf.push(c);
    let n = buf.chars().count();
    if n > KEEP {
        let cut = buf.char_indices().nth(n - KEEP).map(|(i, _)| i).unwrap_or(0);
        buf.drain(..cut);
    }
}

/// Should the hook run? On unless switched off, and only with something saved.
pub fn wanted(on: Option<&str>, list: &[Snippet]) -> bool {
    on != Some("0") && !list.is_empty()
}

pub use imp::{access, configure};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::tools::wk::pump::Pump;
    use std::cell::Cell;
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, GetKeyboardLayout, SendInput, ToUnicodeEx, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU,
        VK_RETURN, VK_RWIN, VK_SHIFT, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, GetWindowThreadProcessId, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
        WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
    };

    /// Tag on Aru's own key presses so the hook ignores them.
    const MARK: usize = 0x4152_5553; // "ARUS"

    struct Typed {
        list: Vec<Snippet>,
        buf: String,
        window: isize,
    }
    static TYPED: Mutex<Typed> = Mutex::new(Typed { list: Vec::new(), buf: String::new(), window: 0 });
    static HOOK: Pump = Pump::new("aru-snippets");
    static TYPER: OnceLock<Mutex<Sender<(usize, String)>>> = OnceLock::new();

    fn held(vk: VIRTUAL_KEY) -> bool {
        unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
    }

    /// The character a key press makes in the foreground window's layout,
    /// without disturbing dead-key state (flag 0x4, Windows 10 1607+).
    fn char_for(vk: u32, scan: u32, fg: HWND) -> Option<char> {
        let mut state = [0u8; 256];
        if held(VK_SHIFT) {
            state[VK_SHIFT.0 as usize] = 0x80;
        }
        if unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0 {
            state[VK_CAPITAL.0 as usize] = 0x01;
        }
        if held(VK_CONTROL) && held(VK_MENU) {
            // AltGr
            state[VK_CONTROL.0 as usize] = 0x80;
            state[VK_MENU.0 as usize] = 0x80;
        }
        let mut out = [0u16; 4];
        let n = unsafe {
            let tid = GetWindowThreadProcessId(fg, None);
            ToUnicodeEx(vk, scan, &state, &mut out, 0x4, Some(GetKeyboardLayout(tid)))
        };
        if n != 1 {
            return None;
        }
        char::from_u32(out[0] as u32).filter(|c| !c.is_control())
    }

    unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && (w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN) {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != MARK {
                let done = on_key(k.vkCode, k.scanCode);
                let t = TYPED.lock().unwrap_or_else(|e| e.into_inner());
                let halfway = partway(&t.buf, &t.list);
                drop(t);
                watch_clicks(halfway);
                if done {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    thread_local! {
        /// The mouse hook, on the thread that owns the keyboard's.
        static CLICKS: Cell<Option<HHOOK>> = const { Cell::new(None) };
    }

    /// Listen for clicks only while a shortcut is half typed: a mouse hook
    /// hears every move, so it isn't left on.
    fn watch_clicks(on: bool) {
        let now = CLICKS.get();
        if on && now.is_none() {
            // SAFETY: called on the pump's thread, with a static callback.
            CLICKS.set(unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) }.ok());
        } else if let (false, Some(hook)) = (on, now) {
            CLICKS.set(None);
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
    }

    unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        let next = CallNextHookEx(None, code, w, l);
        if code >= 0 && [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN, WM_XBUTTONDOWN].contains(&(w.0 as u32)) {
            // A click moves the text cursor.
            TYPED.lock().unwrap_or_else(|e| e.into_inner()).buf.clear();
            watch_clicks(false);
        }
        next
    }

    /// Returns true when the key completed a shortcut and should be swallowed.
    fn on_key(vk: u32, scan: u32) -> bool {
        let mut t = TYPED.lock().unwrap_or_else(|e| e.into_inner());
        let fg = unsafe { GetForegroundWindow() };
        if fg.0 as isize != t.window {
            t.window = fg.0 as isize;
            t.buf.clear();
        }
        let vkey = VIRTUAL_KEY(vk as u16);
        // Modifiers alone change nothing.
        if [0x10, 0x11, 0x12, 0x14, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C].contains(&vk) {
            return false;
        }
        if vkey == VK_BACK {
            t.buf.pop();
            return false;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
        let shortcut = held(VK_LWIN) || held(VK_RWIN) || (held(VK_CONTROL) != held(VK_MENU));
        if pid == unsafe { GetCurrentProcessId() } || shortcut {
            t.buf.clear();
            return false;
        }
        // VK_PACKET carries the character itself (on-screen keyboards, remote
        // desktop, automation); anything else goes through the layout.
        let typed = if vk == 0xE7 { char::from_u32(scan).filter(|c| !c.is_control()) } else { char_for(vk, scan, fg) };
        let Some(c) = typed else {
            // Enter, Tab, arrows, Escape and friends end the word.
            t.buf.clear();
            return false;
        };
        push(&mut t.buf, c);
        let Some(s) = find(&t.buf, &t.list) else { return false };
        let erase = s.trigger.chars().count() - 1;
        let text = s.text.clone();
        t.buf.clear();
        match TYPER.get() {
            Some(tx) => tx.lock().unwrap_or_else(|e| e.into_inner()).send((erase, text)).is_ok(),
            None => false,
        }
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: MARK },
            },
        }
    }

    fn unit(u: u16, up: bool) -> INPUT {
        let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: flags, time: 0, dwExtraInfo: MARK } } }
    }

    fn send(seq: &mut Vec<INPUT>) {
        if !seq.is_empty() {
            unsafe { SendInput(seq, std::mem::size_of::<INPUT>() as i32) };
            seq.clear();
        }
    }

    /// Backspaces, then the phrase. New lines go in as Shift+Enter so chat
    /// apps add a line instead of sending, with a pause after each: editors
    /// like Notepad garble characters that arrive while they lay out a new line.
    fn type_out(erase: usize, text: &str) {
        let mut seq: Vec<INPUT> = Vec::new();
        for _ in 0..erase {
            seq.push(key(VK_BACK, false));
            seq.push(key(VK_BACK, true));
        }
        for c in text.chars() {
            match c {
                '\r' => {}
                '\n' => {
                    seq.extend([key(VK_SHIFT, false), key(VK_RETURN, false), key(VK_RETURN, true), key(VK_SHIFT, true)]);
                    send(&mut seq);
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                '\t' => seq.extend([key(VK_TAB, false), key(VK_TAB, true)]),
                _ => {
                    let mut b = [0u16; 2];
                    for u in c.encode_utf16(&mut b).iter() {
                        seq.push(unit(*u, false));
                        seq.push(unit(*u, true));
                    }
                }
            }
        }
        send(&mut seq);
    }

    fn typer() -> &'static Mutex<Sender<(usize, String)>> {
        TYPER.get_or_init(|| {
            let (tx, rx) = channel::<(usize, String)>();
            let _ = std::thread::Builder::new().name("aru-snippet-typer".into()).spawn(move || {
                for (erase, text) in rx {
                    // Let the hook return before typing.
                    std::thread::sleep(std::time::Duration::from_millis(15));
                    type_out(erase, &text);
                }
            });
            Mutex::new(tx)
        })
    }

    fn start() {
        typer();
        let up = HOOK.start(
            // SAFETY: the hook is set and removed on the pump's thread, with a static callback.
            || unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) }.ok(),
            |_| false,
            |hook| {
                watch_clicks(false);
                drop(unsafe { UnhookWindowsHookEx(hook) })
            },
        );
        if !up {
            crate::life::log("snippets: keyboard hook refused");
        }
    }

    /// Apply the saved settings: swap in the list and start or stop the hook.
    pub fn configure(items: Option<&str>, on: Option<&str>) {
        let list = parse(items);
        let run = wanted(on, &list);
        {
            let mut t = TYPED.lock().unwrap_or_else(|e| e.into_inner());
            t.list = list;
            t.buf.clear();
        }
        if run {
            start();
        } else {
            HOOK.stop();
        }
    }

    pub fn access(_ask: bool) -> bool {
        true
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::tools::wk::mac;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::Duration;

    type Ref = *const c_void;
    type TapCallback = extern "C" fn(proxy: Ref, kind: u32, event: Ref, user: *mut c_void) -> Ref;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, cb: TapCallback, user: *mut c_void) -> Ref;
        fn CGEventTapEnable(tap: Ref, enable: u8);
        fn CGEventGetFlags(e: Ref) -> u64;
        fn CGEventSetFlags(e: Ref, flags: u64);
        fn CGEventGetIntegerValueField(e: Ref, field: u32) -> i64;
        fn CGEventSetIntegerValueField(e: Ref, field: u32, value: i64);
        fn CGEventKeyboardGetUnicodeString(e: Ref, max: usize, len: *mut usize, out: *mut u16);
        fn CGEventKeyboardSetUnicodeString(e: Ref, len: usize, s: *const u16);
        fn CGEventSourceCreate(state: i32) -> Ref;
        fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
        fn CGEventPost(tap: u32, e: Ref);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopDefaultMode: Ref;
        fn CFRelease(cf: Ref);
        fn CFRunLoopGetCurrent() -> Ref;
        fn CFRunLoopStop(rl: Ref);
        fn CFRunLoopAddSource(rl: Ref, src: Ref, mode: Ref);
        fn CFRunLoopRemoveSource(rl: Ref, src: Ref, mode: Ref);
        fn CFRunLoopRunInMode(mode: Ref, secs: f64, once: u8) -> i32;
        fn CFMachPortCreateRunLoopSource(alloc: Ref, port: Ref, order: isize) -> Ref;
        fn CFMachPortInvalidate(port: Ref);
        fn CFMachPortIsValid(port: Ref) -> u8;
    }

    /// Tag on Aru's own key presses so the tap ignores them.
    const MARK: i64 = 0x4152_5553; // "ARUS"
    const KEY_CODE: u32 = 9;
    const GOES_TO_PID: u32 = 40;
    const USER_DATA: u32 = 42;

    const KEY_DOWN: u32 = 10;
    const MOUSE_DOWNS: [u32; 3] = [1, 3, 25];

    const SHIFT: u64 = 0x2_0000;
    const CONTROL: u64 = 0x4_0000;
    const OPTION: u64 = 0x8_0000;
    const COMMAND: u64 = 0x10_0000;

    const RETURN: u16 = 36;
    const TAB: u16 = 48;
    const DELETE: u16 = 51;

    struct Typed {
        list: Vec<Snippet>,
        buf: String,
        pid: i32,
    }
    static TYPED: Mutex<Typed> = Mutex::new(Typed { list: Vec::new(), buf: String::new(), pid: 0 });
    static WANTED: Mutex<bool> = Mutex::new(false);
    static CHANGED: Condvar = Condvar::new();
    static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    /// The listening thread's run loop, while it listens.
    static LOOP: Mutex<usize> = Mutex::new(0);
    static TYPER: OnceLock<Mutex<Sender<(usize, String)>>> = OnceLock::new();

    fn typed() -> std::sync::MutexGuard<'static, Typed> {
        TYPED.lock().unwrap_or_else(|e| e.into_inner())
    }

    extern "C" fn on_event(_proxy: Ref, kind: u32, event: Ref, _user: *mut c_void) -> Ref {
        const DISABLED_TIMEOUT: u32 = 0xFFFF_FFFE;
        const DISABLED_USER: u32 = 0xFFFF_FFFF;
        match kind {
            KEY_DOWN => {
                if unsafe { CGEventGetIntegerValueField(event, USER_DATA) } != MARK {
                    on_key(event);
                }
            }
            DISABLED_TIMEOUT | DISABLED_USER => {
                let tap = TAP.load(Ordering::SeqCst);
                if !tap.is_null() {
                    unsafe { CGEventTapEnable(tap, 1) };
                }
            }
            // A click moves the text cursor.
            _ => typed().buf.clear(),
        }
        event
    }

    fn on_key(event: Ref) {
        // SAFETY: reads fields of the live event it was given.
        let (goes_to, flags, key) =
            unsafe { (CGEventGetIntegerValueField(event, GOES_TO_PID) as i32, CGEventGetFlags(event), CGEventGetIntegerValueField(event, KEY_CODE) as u16) };
        // The notch can have the keyboard while another app is in front, so
        // where the key goes counts, not which app is in front.
        let pid = if goes_to > 0 { goes_to } else { crate::system::macos::frontmost_pid() };
        let mut t = typed();
        if pid != t.pid {
            t.pid = pid;
            t.buf.clear();
        }
        if pid as u32 == std::process::id() || flags & (COMMAND | CONTROL) != 0 {
            t.buf.clear();
            return;
        }
        if key == DELETE {
            // With Option it takes a whole word.
            if flags & OPTION != 0 {
                t.buf.clear();
            } else {
                t.buf.pop();
            }
            return;
        }
        let mut units = [0u16; 8];
        let mut n = 0;
        unsafe { CGEventKeyboardGetUnicodeString(event, units.len(), &mut n, units.as_mut_ptr()) };
        let chars: Vec<char> = char::decode_utf16(units[..n.min(units.len())].iter().copied()).map(|c| c.unwrap_or('\u{1}')).collect();
        if chars.iter().any(|c| c.is_control() || ends_word(*c)) {
            t.buf.clear();
            return;
        }
        // (None: an accent waiting for its letter.)
        for c in chars {
            push(&mut t.buf, c);
        }
        let Some(s) = find(&t.buf, &t.list) else { return };
        let job = (s.trigger.chars().count(), s.text.clone());
        t.buf.clear();
        if let Some(tx) = TYPER.get() {
            let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(job);
        }
    }

    /// Arrows, Home, F1 and friends arrive as characters of Apple's own.
    fn ends_word(c: char) -> bool {
        ('\u{F700}'..='\u{F8FF}').contains(&c)
    }

    /// Press and let go of a key, or type `text` with it. The flags are set
    /// outright, so a Shift still held from the shortcut doesn't count.
    fn press(source: Ref, key: u16, flags: u64, text: &[u16]) {
        for down in [true, false] {
            // SAFETY: an event made, filled in, posted and released here.
            unsafe {
                let e = CGEventCreateKeyboardEvent(source, key, down);
                if e.is_null() {
                    return;
                }
                CGEventSetFlags(e, flags);
                CGEventSetIntegerValueField(e, USER_DATA, MARK);
                if !text.is_empty() {
                    CGEventKeyboardSetUnicodeString(e, text.len(), text.as_ptr());
                }
                CGEventPost(1, e);
                CFRelease(e);
            }
            // Some apps lose keys that come all at once.
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Erase the shortcut, then type the phrase. New lines go in as
    /// Shift+Return so chat apps add a line instead of sending.
    fn type_out(erase: usize, text: &str) {
        const PRIVATE: i32 = -1;
        let source = unsafe { CGEventSourceCreate(PRIVATE) };
        for _ in 0..erase {
            press(source, DELETE, 0, &[]);
        }
        for part in pieces(text) {
            match part {
                Piece::Line => {
                    press(source, RETURN, SHIFT, &[]);
                    std::thread::sleep(Duration::from_millis(30));
                }
                Piece::Tab => press(source, TAB, 0, &[]),
                Piece::Text(units) => press(source, 0, 0, &units),
            }
        }
        if !source.is_null() {
            unsafe { CFRelease(source) };
        }
    }

    fn start_typer() {
        TYPER.get_or_init(|| {
            let (tx, rx) = channel::<(usize, String)>();
            let _ = std::thread::Builder::new().name("aru-snippet-typer".into()).spawn(move || {
                for (erase, text) in rx {
                    // Let the shortcut's last key arrive first.
                    std::thread::sleep(Duration::from_millis(40));
                    type_out(erase, &text);
                }
            });
            Mutex::new(tx)
        });
    }

    fn wanted_now() -> bool {
        *WANTED.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Listens until snippets go off or the permission does. False if macOS refused.
    fn listen() -> bool {
        const ANNOTATED_SESSION: u32 = 2; // says which app each key goes to
        const LAST: u32 = 1;
        const LISTEN_ONLY: u32 = 1;
        let mask = MOUSE_DOWNS.iter().fold(1u64 << KEY_DOWN, |m, b| m | 1 << b);
        // SAFETY: the tap and its source are made, used and released on this
        // thread, with a static callback.
        unsafe {
            let tap = CGEventTapCreate(ANNOTATED_SESSION, LAST, LISTEN_ONLY, mask, on_event, std::ptr::null_mut());
            if tap.is_null() {
                return false;
            }
            let src = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
            if src.is_null() {
                CFRelease(tap);
                return false;
            }
            let rl = CFRunLoopGetCurrent();
            TAP.store(tap as *mut c_void, Ordering::SeqCst);
            CFRunLoopAddSource(rl, src, kCFRunLoopDefaultMode);
            CGEventTapEnable(tap, 1);
            *LOOP.lock().unwrap_or_else(|e| e.into_inner()) = rl as usize;
            while wanted_now() && mac::trusted() && CFMachPortIsValid(tap) != 0 {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, 10.0, 0);
            }
            *LOOP.lock().unwrap_or_else(|e| e.into_inner()) = 0;
            CGEventTapEnable(tap, 0);
            TAP.store(std::ptr::null_mut(), Ordering::SeqCst);
            CFRunLoopRemoveSource(rl, src, kCFRunLoopDefaultMode);
            CFMachPortInvalidate(tap);
            CFRelease(src);
            CFRelease(tap);
        }
        typed().buf.clear();
        true
    }

    fn start_listener() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let _ = std::thread::Builder::new().name("aru-snippets".into()).spawn(|| {
                let mut refused = false;
                loop {
                    let mut on = WANTED.lock().unwrap_or_else(|e| e.into_inner());
                    while !*on {
                        on = CHANGED.wait(on).unwrap_or_else(|e| e.into_inner());
                    }
                    drop(on);
                    if mac::trusted() {
                        let ok = listen();
                        if !ok && !refused {
                            crate::life::log("snippets: macOS refused the keyboard tap");
                        }
                        refused = !ok;
                        if ok {
                            continue;
                        }
                    }
                    // Until it's allowed in System Settings.
                    std::thread::sleep(Duration::from_secs(3));
                }
            });
        });
    }

    /// Apply the saved settings: swap in the list and start or stop listening.
    pub fn configure(items: Option<&str>, on: Option<&str>) {
        let list = parse(items);
        let run = wanted(on, &list);
        {
            let mut t = typed();
            t.list = if run { list } else { Vec::new() };
            t.buf.clear();
        }
        *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = run;
        if run {
            start_typer();
            start_listener();
            CHANGED.notify_all();
        } else {
            let rl = LOOP.lock().unwrap_or_else(|e| e.into_inner());
            if *rl != 0 {
                // SAFETY: the loop is alive while it is in LOOP, which is held.
                unsafe { CFRunLoopStop(*rl as Ref) };
            }
        }
    }

    /// Whether macOS lets Aru hear and press keys. `ask` brings up its question.
    pub fn access(ask: bool) -> bool {
        mac::trusted() || (ask && mac::ask_access())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn configure(_items: Option<&str>, _on: Option<&str>) {}
    pub fn access(_ask: bool) -> bool {
        true
    }
}

/// A phrase as key presses on a Mac.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, PartialEq)]
enum Piece {
    Text(Vec<u16>),
    Line,
    Tab,
}

/// One key press carries at most 20 UTF-16 units there; never half an emoji.
#[cfg(any(target_os = "macos", test))]
fn pieces(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    for c in text.chars() {
        match c {
            '\r' => {}
            '\n' => out.push(Piece::Line),
            '\t' => out.push(Piece::Tab),
            _ => {
                let mut b = [0u16; 2];
                let units = c.encode_utf16(&mut b);
                match out.last_mut() {
                    Some(Piece::Text(t)) if t.len() + units.len() <= 20 => t.extend_from_slice(units),
                    _ => out.push(Piece::Text(units.to_vec())),
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str, x: &str) -> Snippet {
        Snippet { trigger: t.into(), text: x.into() }
    }

    #[test]
    fn saved_list_is_cleaned_and_longest_first() {
        let j = r#"[{"trigger":";a","text":"one"},{"trigger":"x","text":"too short"},{"trigger":"; b","text":"space"},
                   {"trigger":";addr","text":"street"},{"trigger":";a","text":"dupe"},{"trigger":";e","text":""}]"#;
        assert_eq!(parse(Some(j)), vec![s(";addr", "street"), s(";a", "one")]);
        assert!(parse(Some("nope")).is_empty());
        assert!(parse(None).is_empty());
    }

    #[test]
    fn matches_the_end_of_what_was_typed() {
        let list = parse(Some(r#"[{"trigger":";addr","text":"A"},{"trigger":";addr2","text":"B"},{"trigger":";sig","text":"C"}]"#));
        assert_eq!(find("hello ;addr", &list).map(|s| s.text.as_str()), Some("A"));
        assert_eq!(find("hello ;addr2", &list).map(|s| s.text.as_str()), Some("B"));
        assert_eq!(find("hi;sig", &list).map(|s| s.text.as_str()), Some("C"));
        assert!(find(";ad", &list).is_none());
        assert!(find(";SIG", &list).is_none());
    }

    #[test]
    fn knows_when_a_shortcut_is_half_typed() {
        let list = parse(Some(r#"[{"trigger":";addr","text":"A"},{"trigger":"éé!","text":"B"}]"#));
        for on in [";", "KEEP ;add", "é", "caféé"] {
            assert!(partway(on, &list), "{on}");
        }
        for off in ["", "KEEP", ";addr", ";a ", "add"] {
            assert!(!partway(off, &list), "{off}");
        }
    }

    #[test]
    fn keeps_only_the_last_characters() {
        let mut b = String::new();
        for _ in 0..KEEP + 10 {
            push(&mut b, 'é');
        }
        push(&mut b, 'z');
        assert_eq!(b.chars().count(), KEEP);
        assert!(b.ends_with('z'));
    }

    #[test]
    fn runs_only_when_on_with_something_saved() {
        let one = vec![s(";a", "x")];
        assert!(wanted(None, &one));
        assert!(wanted(Some("1"), &one));
        assert!(!wanted(Some("0"), &one));
        assert!(!wanted(None, &[]));
    }

    #[test]
    fn a_phrase_goes_out_in_whole_characters() {
        let u = |s: &str| Piece::Text(s.encode_utf16().collect());
        assert_eq!(pieces("Hi\r\n\tyou"), [u("Hi"), Piece::Line, Piece::Tab, u("you")]);
        // The emoji would be the 20th and 21st unit.
        let long = format!("{}🙂b", "a".repeat(19));
        assert_eq!(pieces(&long), [u(&"a".repeat(19)), u("🙂b")]);
        assert!(pieces("").is_empty());
    }
}
