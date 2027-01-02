//! Font finder: point at text anywhere on screen and the notch shows which
//! font it is; click (or Enter) copies the font's name. Works like the
//! colour picker, but instead of a pixel it asks the app under the pointer
//! what its text is drawn with, through the accessibility interfaces apps
//! already expose to screen readers:
//!   Windows: UI Automation TextPattern (browsers, Office, Notepad, most
//!            modern apps; apps that draw their own text report nothing).
//!   macOS:   the Accessibility API (AXAttributedStringForRange, or text
//!            markers in Safari/Chrome). Needs Accessibility permission.
//!
//! Asking another app can be slow or hang, so the asking happens on its own
//! thread; the thread watching the mouse never waits on it.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows, target_os = "macos"))]
use std::sync::atomic::AtomicU8;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Font {
    /// Family name as the app reports it ("Segoe UI", "Inter").
    pub family: String,
    /// Size in CSS pixels, when known.
    pub px: Option<f64>,
    /// 100-900, when known.
    pub weight: Option<i32>,
    pub italic: bool,
    /// A few characters of the text under the pointer.
    pub sample: String,
}

pub enum Event {
    /// What's under the pointer now; None when there's no readable text.
    Hover(Option<Font>),
    Picked(Font),
    /// Clicked where no app reported a font.
    NotFound,
    Cancelled,
}

/// Clean up a family name: first entry of a CSS-style list, no quotes.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn tidy_family(raw: &str) -> Option<String> {
    let first = raw.split(',').next()?.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    // macOS reports hidden system families with a leading dot (".SF NS").
    let first = first.trim_start_matches('.');
    if first.is_empty() {
        return None;
    }
    Some(first.to_string())
}

/// Points (1/72 inch) to CSS pixels (1/96 inch), to the nearest half pixel.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pt_to_px(pt: f64) -> f64 {
    (pt * 96.0 / 72.0 * 2.0).round() / 2.0
}

enum Req {
    Hover(i32, i32),
    Pick(i32, i32),
    Cancel,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Starts picking; `on` gets hover updates and then exactly one of
/// Picked / NotFound / Cancelled.
pub fn pick(on: impl Fn(Event) + Send + Sync + 'static) -> Result<(), String> {
    imp::ready()?;
    if ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("Already finding a font.".into());
    }
    let on: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(on);
    let (tx, rx) = mpsc::channel::<Req>();
    let busy = Arc::new(AtomicBool::new(false));

    // Asker: one platform probe, answering one request at a time.
    let (on2, busy2) = (on.clone(), busy.clone());
    let asker = std::thread::Builder::new().name("aru-fontask".into()).spawn(move || {
        let probe = imp::Probe::new();
        for req in rx {
            match req {
                Req::Hover(x, y) => {
                    on2(Event::Hover(probe.at(x, y)));
                    busy2.store(false, Ordering::SeqCst);
                }
                Req::Pick(x, y) => {
                    on2(probe.at(x, y).map_or(Event::NotFound, Event::Picked));
                    return;
                }
                Req::Cancel => {
                    on2(Event::Cancelled);
                    return;
                }
            }
        }
    });
    if let Err(e) = asker {
        ACTIVE.store(false, Ordering::SeqCst);
        return Err(e.to_string());
    }

    // Watcher: follows the mouse and waits for a click, Enter or Escape.
    std::thread::Builder::new()
        .name("aru-fontpick".into())
        .spawn(move || {
            let mut last = (i32::MIN, i32::MIN);
            let mut asked = Instant::now() - Duration::from_secs(1);
            let result = imp::track(&mut |x, y| {
                let moved = (x - last.0).abs() + (y - last.1).abs() > 2;
                let due = asked.elapsed() >= Duration::from_millis(if moved { 90 } else { 700 });
                if due && !busy.swap(true, Ordering::SeqCst) {
                    last = (x, y);
                    asked = Instant::now();
                    let _ = tx.send(Req::Hover(x, y));
                }
            });
            let _ = tx.send(match result {
                Some((x, y)) => Req::Pick(x, y),
                None => Req::Cancel,
            });
            ACTIVE.store(false, Ordering::SeqCst);
        })
        .map(|_| ())
        .map_err(|e| {
            ACTIVE.store(false, Ordering::SeqCst);
            e.to_string()
        })
}

/// One reading, for `aru --font-at X Y` (CI checks and bug reports).
pub fn at(x: i32, y: i32) -> Option<Font> {
    imp::Probe::new().at(x, y)
}

// ------------------------------------------------------------------ Windows

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::Mutex;
    use windows::core::Interface;
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetObjectW, HGDIOBJ, LOGFONTW};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::Variant::{VariantClear, VariantToBoolean, VariantToDouble, VariantToInt32, VARIANT, VT_BSTR};
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange,
        TextUnit_Character, TextUnit_Word, UIA_FontNameAttributeId, UIA_FontSizeAttributeId, UIA_FontWeightAttributeId,
        UIA_IsItalicAttributeId, UIA_TextPatternId, UIA_TEXTATTRIBUTE_ID,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_RETURN, VK_SPACE};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetCursorPos, GetWindowThreadProcessId, PeekMessageW, SendMessageTimeoutW,
        SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT,
        PM_REMOVE, SMTO_ABORTIFHUNG, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_GETFONT, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    pub fn ready() -> Result<(), String> {
        Ok(())
    }

    pub struct Probe {
        uia: Option<IUIAutomation>,
    }

    struct Var(VARIANT);
    impl Drop for Var {
        fn drop(&mut self) {
            unsafe {
                let _ = VariantClear(&mut self.0);
            }
        }
    }
    impl Var {
        fn string(&self) -> Option<String> {
            unsafe {
                let inner = &self.0.Anonymous.Anonymous;
                (inner.vt == VT_BSTR).then(|| inner.Anonymous.bstrVal.to_string())
            }
        }
    }

    fn attr(range: &IUIAutomationTextRange, id: UIA_TEXTATTRIBUTE_ID) -> Option<Var> {
        unsafe { range.GetAttributeValue(id).ok().map(Var) }
    }

    impl Probe {
        pub fn new() -> Self {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let uia: Option<IUIAutomation> = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
                // A hung app shouldn't stall the finder for long.
                if let Some(u2) = uia.as_ref().and_then(|u| u.cast::<IUIAutomation2>().ok()) {
                    let _ = u2.SetConnectionTimeout(1500);
                    let _ = u2.SetTransactionTimeout(1500);
                }
                Probe { uia }
            }
        }

        pub fn at(&self, x: i32, y: i32) -> Option<Font> {
            let uia = self.uia.as_ref()?;
            unsafe {
                let pt = POINT { x, y };
                let Ok(el) = uia.ElementFromPoint(pt) else { return classic(pt) };
                // The notch itself is not something to identify.
                if el.CurrentProcessId().ok()? as u32 == std::process::id() {
                    return None;
                }
                // Text lives in the nearest ancestor with a TextPattern
                // (a browser's document, an edit box, a Word page).
                let walker = uia.RawViewWalker().ok()?;
                let mut cur: Option<IUIAutomationElement> = Some(el);
                for _ in 0..30 {
                    let Some(e) = cur else { break };
                    if let Ok(tp) = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                        if let Some(f) = read(&tp, pt) {
                            return Some(f);
                        }
                    }
                    cur = walker.GetParentElement(&e).ok();
                }
                classic(pt)
            }
        }
    }

    /// Classic Win32 controls (dialogs, older apps) often have no text
    /// attributes in UI Automation, but still answer WM_GETFONT.
    unsafe fn classic(pt: POINT) -> Option<Font> {
        let hwnd = WindowFromPoint(pt);
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        let mut res = 0usize;
        let ok = SendMessageTimeoutW(hwnd, WM_GETFONT, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 300, Some(&mut res));
        if ok.0 == 0 || res == 0 {
            return None;
        }
        let mut lf = LOGFONTW::default();
        let n = GetObjectW(HGDIOBJ(res as *mut _), std::mem::size_of::<LOGFONTW>() as i32, Some(&mut lf as *mut _ as *mut _));
        if n == 0 {
            return None;
        }
        let len = lf.lfFaceName.iter().position(|c| *c == 0).unwrap_or(lf.lfFaceName.len());
        let family = tidy_family(&String::from_utf16_lossy(&lf.lfFaceName[..len]))?;
        // lfHeight < 0 is the character height in device pixels.
        let px = (lf.lfHeight != 0).then(|| lf.lfHeight.unsigned_abs() as f64);
        // FW_DONTCARE (0) draws as normal.
        let weight = Some(if lf.lfWeight > 0 { lf.lfWeight } else { 400 });
        Some(Font { family, px, weight, italic: lf.lfItalic != 0, sample: String::new() })
    }

    unsafe fn read(tp: &IUIAutomationTextPattern, pt: POINT) -> Option<Font> {
        let range = tp.RangeFromPoint(pt).ok()?;
        let word = range.Clone().ok();
        range.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
        let family = attr(&range, UIA_FontNameAttributeId)?.string().and_then(|f| tidy_family(&f))?;
        let px = attr(&range, UIA_FontSizeAttributeId)
            .and_then(|v| VariantToDouble(&v.0).ok())
            .filter(|s| *s > 0.0)
            .map(pt_to_px);
        let weight = attr(&range, UIA_FontWeightAttributeId).and_then(|v| VariantToInt32(&v.0).ok()).filter(|w| *w > 0);
        let italic = attr(&range, UIA_IsItalicAttributeId).and_then(|v| VariantToBoolean(&v.0).ok()).is_some_and(|b| b.as_bool());
        let sample = word
            .and_then(|w| {
                w.ExpandToEnclosingUnit(TextUnit_Word).ok()?;
                w.GetText(40).ok()
            })
            .map(|t| t.to_string().trim().to_string())
            .unwrap_or_default();
        Some(Font { family, px, weight, italic, sample })
    }

    // Low-level hooks swallow the pick keys and click so the app underneath
    // doesn't receive either input.
    static CLICK: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    static HOOKED: AtomicBool = AtomicBool::new(false);
    static KEYBOARD_ARMED: AtomicBool = AtomicBool::new(false);
    static PICKER_KEY_DOWNS: AtomicU8 = AtomicU8::new(0);
    static PICKER_KEYS_HELD: AtomicU8 = AtomicU8::new(0);
    static BUTTON_RELEASED: AtomicBool = AtomicBool::new(false);
    const ESCAPE_BIT: u8 = 1;
    const ENTER_BIT: u8 = 2;
    const SPACE_BIT: u8 = 4;

    fn picker_key_bit(vk_code: u32) -> Option<u8> {
        match vk_code {
            0x1B => Some(ESCAPE_BIT),
            0x0D => Some(ENTER_BIT),
            0x20 => Some(SPACE_BIT),
            _ => None,
        }
    }

    unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && HOOKED.load(Ordering::SeqCst) {
            let msg = w.0 as u32;
            if msg == WM_LBUTTONDOWN {
                let info = &*(l.0 as *const MSLLHOOKSTRUCT);
                BUTTON_RELEASED.store(false, Ordering::SeqCst);
                *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = Some((info.pt.x, info.pt.y));
                return LRESULT(1);
            }
            if msg == WM_LBUTTONUP {
                BUTTON_RELEASED.store(true, Ordering::SeqCst);
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    unsafe extern "system" fn keyboard_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && HOOKED.load(Ordering::SeqCst) {
            let msg = w.0 as u32;
            if matches!(msg, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP) {
                let info = &*(l.0 as *const KBDLLHOOKSTRUCT);
                if let Some(bit) = picker_key_bit(info.vkCode) {
                    if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) {
                        if KEYBOARD_ARMED.load(Ordering::SeqCst) {
                            PICKER_KEY_DOWNS.fetch_or(bit, Ordering::SeqCst);
                            PICKER_KEYS_HELD.fetch_or(bit, Ordering::SeqCst);
                            return LRESULT(1);
                        }
                    } else if PICKER_KEYS_HELD.fetch_and(!bit, Ordering::SeqCst) & bit != 0 {
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    fn down(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    unsafe fn pump_messages() {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    fn wait_for_keys_release() {
        while PICKER_KEYS_HELD.load(Ordering::SeqCst) != 0 {
            unsafe { pump_messages() };
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    pub fn track(on_move: &mut dyn FnMut(i32, i32)) -> Option<(i32, i32)> {
        unsafe {
            *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = None;
            KEYBOARD_ARMED.store(false, Ordering::SeqCst);
            PICKER_KEY_DOWNS.store(0, Ordering::SeqCst);
            PICKER_KEYS_HELD.store(0, Ordering::SeqCst);
            BUTTON_RELEASED.store(false, Ordering::SeqCst);
            HOOKED.store(true, Ordering::SeqCst);
            let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0).ok();
            let keyboard_hook =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0).ok();
            let (mouse_hook, keyboard_hook) = match (mouse_hook, keyboard_hook) {
                (Some(mouse_hook), Some(keyboard_hook)) => (mouse_hook, keyboard_hook),
                (mouse_hook, keyboard_hook) => {
                    KEYBOARD_ARMED.store(false, Ordering::SeqCst);
                    HOOKED.store(false, Ordering::SeqCst);
                    if let Some(hook) = mouse_hook {
                        let _ = UnhookWindowsHookEx(hook);
                    }
                    if let Some(hook) = keyboard_hook {
                        let _ = UnhookWindowsHookEx(hook);
                    }
                    return None;
                }
            };
            let started = Instant::now();
            let mut armed = false;
            let result = loop {
                pump_messages();
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if let Some(p) = CLICK.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    let release_started = Instant::now();
                    while !BUTTON_RELEASED.load(Ordering::SeqCst)
                        && release_started.elapsed() < Duration::from_secs(1)
                    {
                        pump_messages();
                        std::thread::sleep(Duration::from_millis(4));
                    }
                    break Some(p);
                }
                let keys = [down(VK_ESCAPE.0), down(VK_RETURN.0), down(VK_SPACE.0)];
                if !armed {
                    armed = !keys.iter().any(|k| *k);
                    if armed {
                        KEYBOARD_ARMED.store(true, Ordering::SeqCst);
                    }
                } else {
                    let pressed = PICKER_KEY_DOWNS.swap(0, Ordering::SeqCst);
                    if pressed & ESCAPE_BIT != 0 {
                        break None;
                    } else if pressed & (ENTER_BIT | SPACE_BIT) != 0 {
                        break Some((pt.x, pt.y));
                    }
                }
                if started.elapsed() > Duration::from_secs(60) {
                    break None;
                }
                on_move(pt.x, pt.y);
                std::thread::sleep(Duration::from_millis(12));
            };
            KEYBOARD_ARMED.store(false, Ordering::SeqCst);
            wait_for_keys_release();
            HOOKED.store(false, Ordering::SeqCst);
            let _ = UnhookWindowsHookEx(mouse_hook);
            let _ = UnhookWindowsHookEx(keyboard_hook);
            result
        }
    }
}

// -------------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::ffi::{c_void, CString};
    use std::sync::atomic::AtomicPtr;
    use std::sync::Mutex;

    type CFTypeRef = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CFRange {
        location: isize,
        length: isize,
    }

    const AX_POINT: u32 = 1; // kAXValueCGPointType
    const AX_RANGE: u32 = 4; // kAXValueCFRangeType
    const UTF8: u32 = 0x0800_0100;
    const NUMBER_F64: isize = 6; // kCFNumberFloat64Type

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateSystemWide() -> CFTypeRef;
        fn AXUIElementCopyElementAtPosition(app: CFTypeRef, x: f32, y: f32, el: *mut CFTypeRef) -> i32;
        fn AXUIElementCopyAttributeValue(el: CFTypeRef, attr: CFTypeRef, out: *mut CFTypeRef) -> i32;
        fn AXUIElementCopyParameterizedAttributeValue(el: CFTypeRef, attr: CFTypeRef, param: CFTypeRef, out: *mut CFTypeRef) -> i32;
        fn AXUIElementGetPid(el: CFTypeRef, pid: *mut i32) -> i32;
        fn AXUIElementSetMessagingTimeout(el: CFTypeRef, secs: f32) -> i32;
        fn AXValueCreate(kind: u32, ptr: *const c_void) -> CFTypeRef;
        fn AXValueGetValue(v: CFTypeRef, kind: u32, ptr: *mut c_void) -> u8;
        fn AXIsProcessTrustedWithOptions(opts: CFTypeRef) -> u8;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFTypeArrayCallBacks: c_void;
        static kCFRunLoopDefaultMode: CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFNumberGetTypeID() -> usize;
        fn CFAttributedStringGetTypeID() -> usize;
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const i8, enc: u32) -> CFTypeRef;
        fn CFStringGetLength(s: CFTypeRef) -> isize;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut i8, size: isize, enc: u32) -> u8;
        fn CFDictionaryCreate(alloc: CFTypeRef, keys: *const CFTypeRef, values: *const CFTypeRef, n: isize, kc: *const c_void, vc: *const c_void) -> CFTypeRef;
        fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFNumberGetValue(n: CFTypeRef, kind: isize, out: *mut c_void) -> u8;
        fn CFArrayCreate(alloc: CFTypeRef, values: *const CFTypeRef, n: isize, cb: *const c_void) -> CFTypeRef;
        fn CFAttributedStringGetString(s: CFTypeRef) -> CFTypeRef;
        fn CFAttributedStringGetLength(s: CFTypeRef) -> isize;
        fn CFAttributedStringGetAttribute(s: CFTypeRef, at: isize, name: CFTypeRef, eff: *mut CFRange) -> CFTypeRef;
        fn CFRunLoopGetCurrent() -> CFTypeRef;
        fn CFRunLoopAddSource(rl: CFTypeRef, src: CFTypeRef, mode: CFTypeRef);
        fn CFRunLoopRemoveSource(rl: CFTypeRef, src: CFTypeRef, mode: CFTypeRef);
        fn CFRunLoopRunInMode(mode: CFTypeRef, secs: f64, once: u8) -> i32;
        fn CFMachPortCreateRunLoopSource(alloc: CFTypeRef, port: CFTypeRef, order: isize) -> CFTypeRef;
        fn CFMachPortInvalidate(port: CFTypeRef);
    }

    type TapCallback = extern "C" fn(proxy: CFTypeRef, kind: u32, event: CFTypeRef, user: *mut c_void) -> CFTypeRef;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(src: CFTypeRef) -> CFTypeRef;
        fn CGEventGetLocation(e: CFTypeRef) -> CGPoint;
        fn CGEventGetIntegerValueField(e: CFTypeRef, field: u32) -> i64;
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64, cb: TapCallback, user: *mut c_void) -> CFTypeRef;
        fn CGEventTapEnable(tap: CFTypeRef, enable: u8);
    }

    /// Owns a +1 Core Foundation reference.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }
    impl Cf {
        fn new(p: CFTypeRef) -> Option<Cf> {
            (!p.is_null()).then_some(Cf(p))
        }
    }

    fn cfstr(s: &str) -> Cf {
        let c = CString::new(s).unwrap_or_default();
        Cf(unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) })
    }

    /// A CFString (not owned) to a Rust String.
    unsafe fn to_string(s: CFTypeRef) -> Option<String> {
        if s.is_null() || CFGetTypeID(s) != CFStringGetTypeID() {
            return None;
        }
        let size = CFStringGetLength(s) * 4 + 1;
        let mut buf = vec![0i8; size as usize];
        (CFStringGetCString(s, buf.as_mut_ptr(), size, UTF8) != 0).then(|| std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }

    fn attr(el: CFTypeRef, name: &str) -> Option<Cf> {
        let mut out: CFTypeRef = std::ptr::null();
        let ok = unsafe { AXUIElementCopyAttributeValue(el, cfstr(name).0, &mut out) } == 0;
        if ok { Cf::new(out) } else { None }
    }

    fn param(el: CFTypeRef, name: &str, p: CFTypeRef) -> Option<Cf> {
        let mut out: CFTypeRef = std::ptr::null();
        let ok = unsafe { AXUIElementCopyParameterizedAttributeValue(el, cfstr(name).0, p, &mut out) } == 0;
        if ok { Cf::new(out) } else { None }
    }

    pub fn ready() -> Result<(), String> {
        unsafe {
            let key = cfstr("AXTrustedCheckOptionPrompt");
            let opts = Cf(CFDictionaryCreate(
                std::ptr::null(),
                &key.0,
                &kCFBooleanTrue,
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            ));
            if AXIsProcessTrustedWithOptions(opts.0) != 0 {
                return Ok(());
            }
        }
        let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility").spawn();
        Err("To read fonts, Aru needs Accessibility access. Turn on Aru in System Settings › Privacy & Security › Accessibility, then try again.".into())
    }

    pub struct Probe {
        sys: Cf,
    }

    // SAFETY: AXUIElement refs are thread-safe CF objects; the probe lives
    // on one thread anyway.
    unsafe impl Send for Probe {}

    impl Probe {
        pub fn new() -> Self {
            let sys = Cf(unsafe { AXUIElementCreateSystemWide() });
            unsafe {
                AXUIElementSetMessagingTimeout(sys.0, 1.0);
            }
            Probe { sys }
        }

        pub fn at(&self, x: i32, y: i32) -> Option<Font> {
            unsafe {
                let mut el: CFTypeRef = std::ptr::null();
                if AXUIElementCopyElementAtPosition(self.sys.0, x as f32, y as f32, &mut el) != 0 {
                    return None;
                }
                let el = Cf::new(el)?;
                let mut pid = 0;
                if AXUIElementGetPid(el.0, &mut pid) == 0 && pid as u32 == std::process::id() {
                    return None;
                }
                let pt = CGPoint { x: x as f64, y: y as f64 };
                let point = Cf::new(AXValueCreate(AX_POINT, &pt as *const _ as *const c_void))?;
                // Walk up from the element under the pointer to the first
                // one that answers for a position (text views, web areas).
                let mut owned: Vec<Cf> = Vec::new();
                let mut cur = el.0;
                for _ in 0..12 {
                    if let Some(f) = by_range(cur, point.0).or_else(|| by_marker(cur, point.0)) {
                        return Some(f);
                    }
                    let Some(parent) = attr(cur, "AXParent") else { break };
                    cur = parent.0;
                    owned.push(parent);
                }
                None
            }
        }
    }

    /// Cocoa text (TextEdit, Notes, Mail, Xcode...): character ranges.
    unsafe fn by_range(el: CFTypeRef, point: CFTypeRef) -> Option<Font> {
        let r = param(el, "AXRangeForPosition", point)?;
        let mut range = CFRange::default();
        if AXValueGetValue(r.0, AX_RANGE, &mut range as *mut _ as *mut c_void) == 0 || range.location < 0 {
            return None;
        }
        let one = CFRange { location: range.location, length: 1 };
        let v = Cf::new(AXValueCreate(AX_RANGE, &one as *const _ as *const c_void))?;
        let s = param(el, "AXAttributedStringForRange", v.0)?;
        let mut font = from_attributed(s.0)?;
        // A word of context, when the element gives its plain text.
        let ctx = CFRange { location: (range.location - 8).max(0), length: 24 };
        if let Some(cv) = Cf::new(AXValueCreate(AX_RANGE, &ctx as *const _ as *const c_void)) {
            if let Some(t) = param(el, "AXStringForRange", cv.0) {
                font.sample = to_string(t.0).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
            }
        }
        Some(font)
    }

    /// Web content (Safari, Chrome, Electron apps): text markers.
    unsafe fn by_marker(el: CFTypeRef, point: CFTypeRef) -> Option<Font> {
        let start = param(el, "AXTextMarkerForPosition", point)?;
        let end = param(el, "AXNextTextMarkerForTextMarker", start.0)?;
        let pair = [start.0, end.0];
        let arr = Cf::new(CFArrayCreate(std::ptr::null(), pair.as_ptr(), 2, &kCFTypeArrayCallBacks))?;
        let range = param(el, "AXTextMarkerRangeForUnorderedTextMarkers", arr.0)?;
        let s = param(el, "AXAttributedStringForTextMarkerRange", range.0)?;
        from_attributed(s.0)
    }

    unsafe fn from_attributed(s: CFTypeRef) -> Option<Font> {
        if CFGetTypeID(s) != CFAttributedStringGetTypeID() || CFAttributedStringGetLength(s) < 1 {
            return None;
        }
        let key = cfstr("AXFont");
        let d = CFAttributedStringGetAttribute(s, 0, key.0, std::ptr::null_mut());
        if d.is_null() || CFGetTypeID(d) != CFDictionaryGetTypeID() {
            return None;
        }
        let get = |k: &str| CFDictionaryGetValue(d, cfstr(k).0);
        let name = to_string(get("AXFontName"));
        let family = to_string(get("AXFontFamily")).or_else(|| name.clone()).and_then(|f| tidy_family(&f))?;
        let size = get("AXFontSize");
        let mut px = None;
        if !size.is_null() && CFGetTypeID(size) == CFNumberGetTypeID() {
            let mut v = 0f64;
            if CFNumberGetValue(size, NUMBER_F64, &mut v as *mut _ as *mut c_void) != 0 && v > 0.0 {
                // On a Mac a point is a CSS pixel.
                px = Some((v * 2.0).round() / 2.0);
            }
        }
        let face = name.unwrap_or_default().to_ascii_lowercase();
        let weight = WEIGHTS.iter().find(|(w, _)| face.contains(w)).map(|(_, n)| *n).or(Some(400));
        let italic = face.contains("italic") || face.contains("oblique");
        let sample = to_string(CFAttributedStringGetString(s)).unwrap_or_default();
        Some(Font { family, px, weight, italic, sample })
    }

    /// Weight from the PostScript face name ("Inter-SemiBold").
    const WEIGHTS: [(&str, i32); 9] = [
        ("thin", 100),
        ("extralight", 200),
        ("ultralight", 200),
        ("light", 300),
        ("medium", 500),
        ("semibold", 600),
        ("extrabold", 800),
        ("bold", 700),
        ("black", 900),
    ];

    // The event tap swallows pick keys and clicks; it needs the same
    // Accessibility permission we already checked.
    static CLICK: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    static TAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static KEYBOARD_ARMED: AtomicBool = AtomicBool::new(false);
    static PICKER_KEY_DOWNS: AtomicU8 = AtomicU8::new(0);
    static PICKER_KEYS_HELD: AtomicU8 = AtomicU8::new(0);
    static BUTTON_RELEASED: AtomicBool = AtomicBool::new(false);
    const ESCAPE_BIT: u8 = 1;
    const ENTER_BIT: u8 = 2;
    const SPACE_BIT: u8 = 4;

    extern "C" fn tap_cb(_proxy: CFTypeRef, kind: u32, event: CFTypeRef, _user: *mut c_void) -> CFTypeRef {
        const DOWN: u32 = 1;
        const UP: u32 = 2;
        const KEY_DOWN: u32 = 10;
        const KEY_UP: u32 = 11;
        const KEY_CODE_FIELD: u32 = 9;
        const DISABLED_TIMEOUT: u32 = 0xFFFF_FFFE;
        const DISABLED_USER: u32 = 0xFFFF_FFFF;
        unsafe {
            match kind {
                DOWN => {
                    let p = CGEventGetLocation(event);
                    BUTTON_RELEASED.store(false, Ordering::SeqCst);
                    *CLICK.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some((p.x as i32, p.y as i32));
                    std::ptr::null()
                }
                UP => {
                    BUTTON_RELEASED.store(true, Ordering::SeqCst);
                    std::ptr::null()
                }
                KEY_DOWN | KEY_UP => {
                    let key = CGEventGetIntegerValueField(event, KEY_CODE_FIELD);
                    let bit = match key {
                        53 => Some(ESCAPE_BIT),
                        36 => Some(ENTER_BIT),
                        49 => Some(SPACE_BIT),
                        _ => None,
                    };
                    if let Some(bit) = bit {
                        if kind == KEY_DOWN {
                            if KEYBOARD_ARMED.load(Ordering::SeqCst) {
                                PICKER_KEY_DOWNS.fetch_or(bit, Ordering::SeqCst);
                                PICKER_KEYS_HELD.fetch_or(bit, Ordering::SeqCst);
                                return std::ptr::null();
                            }
                        } else if PICKER_KEYS_HELD.fetch_and(!bit, Ordering::SeqCst) & bit != 0 {
                            return std::ptr::null();
                        }
                    }
                    event
                }
                DISABLED_TIMEOUT | DISABLED_USER => {
                    let t = TAP.load(Ordering::SeqCst);
                    if !t.is_null() {
                        CGEventTapEnable(t, 1);
                    }
                    event
                }
                _ => event,
            }
        }
    }

    fn cursor() -> (i32, i32) {
        unsafe {
            let e = CGEventCreate(std::ptr::null());
            if e.is_null() {
                return (0, 0);
            }
            let p = CGEventGetLocation(e);
            CFRelease(e);
            (p.x as i32, p.y as i32)
        }
    }

    pub fn track(on_move: &mut dyn FnMut(i32, i32)) -> Option<(i32, i32)> {
        const COMBINED: i32 = 0; // kCGEventSourceStateCombinedSessionState
        let key = |code: u16| unsafe { CGEventSourceKeyState(COMBINED, code) };
        unsafe {
            *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = None;
            KEYBOARD_ARMED.store(false, Ordering::SeqCst);
            PICKER_KEY_DOWNS.store(0, Ordering::SeqCst);
            PICKER_KEYS_HELD.store(0, Ordering::SeqCst);
            BUTTON_RELEASED.store(false, Ordering::SeqCst);
            // Session tap, head insert, default (can modify) options.
            let mask = (1u64 << 1) | (1u64 << 2) | (1u64 << 10) | (1u64 << 11);
            let tap = CGEventTapCreate(1, 0, 0, mask, tap_cb, std::ptr::null_mut());
            if tap.is_null() {
                return None;
            }
            let rl = CFRunLoopGetCurrent();
            let src = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
            if src.is_null() {
                CFMachPortInvalidate(tap);
                CFRelease(tap);
                return None;
            }
            TAP.store(tap as *mut c_void, Ordering::SeqCst);
            CFRunLoopAddSource(rl, src, kCFRunLoopDefaultMode);
            CGEventTapEnable(tap, 1);
            let started = Instant::now();
            let mut armed = false;
            let result = loop {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.012, 1);
                let (x, y) = cursor();
                if let Some(p) = CLICK.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    let release_started = Instant::now();
                    while !BUTTON_RELEASED.load(Ordering::SeqCst)
                        && release_started.elapsed() < Duration::from_secs(1)
                    {
                        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.012, 1);
                    }
                    break Some(p);
                }
                // Escape 53, Return 36, Space 49.
                let keys = [key(53), key(36), key(49)];
                if !armed {
                    armed = !keys.iter().any(|k| *k);
                    if armed {
                        KEYBOARD_ARMED.store(true, Ordering::SeqCst);
                    }
                } else {
                    let pressed = PICKER_KEY_DOWNS.swap(0, Ordering::SeqCst);
                    if pressed & ESCAPE_BIT != 0 {
                        break None;
                    } else if pressed & (ENTER_BIT | SPACE_BIT) != 0 {
                        break Some((x, y));
                    }
                }
                if started.elapsed() > Duration::from_secs(60) {
                    break None;
                }
                on_move(x, y);
            };
            KEYBOARD_ARMED.store(false, Ordering::SeqCst);
            while PICKER_KEYS_HELD.load(Ordering::SeqCst) != 0 {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.012, 1);
            }
            CGEventTapEnable(tap, 0);
            CFRunLoopRemoveSource(rl, src, kCFRunLoopDefaultMode);
            CFRelease(src);
            TAP.store(std::ptr::null_mut(), Ordering::SeqCst);
            CFMachPortInvalidate(tap);
            CFRelease(tap);
            result
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub fn ready() -> Result<(), String> {
        Err("Only on Windows and macOS".into())
    }
    pub struct Probe;
    impl Probe {
        pub fn new() -> Self {
            Probe
        }
        pub fn at(&self, _x: i32, _y: i32) -> Option<Font> {
            None
        }
    }
    pub fn track(_on_move: &mut dyn FnMut(i32, i32)) -> Option<(i32, i32)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_is_tidied() {
        assert_eq!(tidy_family("\"Segoe UI\", Arial, sans-serif").as_deref(), Some("Segoe UI"));
        assert_eq!(tidy_family(".SF NS").as_deref(), Some("SF NS"));
        assert_eq!(tidy_family("  "), None);
        assert_eq!(tidy_family("Inter").as_deref(), Some("Inter"));
    }

    #[test]
    fn points_become_pixels() {
        assert_eq!(pt_to_px(12.0), 16.0);
        assert_eq!(pt_to_px(10.5), 14.0);
        assert_eq!(pt_to_px(11.0), 14.5);
    }

    /// Presses a key for a moment, the way a person would.
    #[cfg(windows)]
    fn press(key: u16) {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
            let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(key), dwFlags: flags, ..Default::default() };
            let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
            // SAFETY: one well-formed keyboard event.
            assert_eq!(unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) }, 1);
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[cfg(target_os = "macos")]
    fn press(key: u16) {
        use std::ffi::c_void;
        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn CGEventCreateKeyboardEvent(src: *const c_void, key: u16, down: bool) -> *const c_void;
            fn CGEventPost(tap: u32, event: *const c_void);
            fn CFRelease(cf: *const c_void);
        }
        for down in [true, false] {
            // SAFETY: the event is checked, posted once and released.
            unsafe {
                let e = CGEventCreateKeyboardEvent(std::ptr::null(), key, down);
                assert!(!e.is_null());
                CGEventPost(0, e);
                CFRelease(e);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Presses real keys, so it only runs in the font finder's smoke test.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    #[ignore]
    fn enter_and_space_pick_and_escape_cancels() {
        let keys: [(&str, u16, bool); 3] =
            if cfg!(windows) { [("Escape", 0x1B, false), ("Enter", 0x0D, true), ("Space", 0x20, true)] } else { [("Escape", 53, false), ("Enter", 36, true), ("Space", 49, true)] };
        let mut wrong = vec![];
        for (name, key, picks) in keys {
            let presser = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(700));
                press(key);
            });
            let started = Instant::now();
            let got = imp::track(&mut |_, _| {});
            let took = started.elapsed();
            presser.join().unwrap();
            println!("{name}: {got:?} after {took:?}");
            if got.is_some() != picks || took > Duration::from_secs(5) || took < Duration::from_millis(600) {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "not noticed while finding a font: {wrong:?}");
    }
}
