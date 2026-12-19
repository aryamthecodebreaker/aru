//! Windows-only tools: Alt-drag windows, accent keys (both from low-level
//! hooks on one thread), hide the pointer while typing, click lock and
//! window crop (a live DWM thumbnail of part of a window).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::accents;

// ------------------------------------------------------------------ hooks

/// Tag on the key presses Aru sends itself, so its own hooks let them by.
const OWN_INPUT: usize = 0x4152_5531; // "ARU1"

static GRAB_ON: AtomicBool = AtomicBool::new(false);
static ACCENT_ON: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);

/// Shows or hides the accent picker: (choices, highlighted) or None.
pub type AccentUi = Box<dyn Fn(Option<(Vec<String>, usize)>) + Send + Sync>;
static ACCENT_UI: OnceLock<AccentUi> = OnceLock::new();

pub fn set_accent_ui(f: AccentUi) {
    let _ = ACCENT_UI.set(f);
}

fn key_down(vk: i32) -> bool {
    // SAFETY: reads global key state.
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

/// Turn the hook-based tools on or off; the hook thread runs only while one
/// of them is on.
pub fn configure_hooks(grab: bool, accent: bool) {
    GRAB_ON.store(grab, Ordering::SeqCst);
    ACCENT_ON.store(accent, Ordering::SeqCst);
    let running = HOOK_THREAD.load(Ordering::SeqCst);
    if (grab || accent) && running == 0 {
        let _ = std::thread::Builder::new()
            .name("aru-tool-hooks".into())
            .spawn(hook_loop);
    } else if !(grab || accent) && running != 0 {
        // SAFETY: asks that thread's message loop to end.
        unsafe {
            let _ = PostThreadMessageW(running, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

fn hook_loop() {
    // SAFETY: hooks are installed and removed on this thread, which pumps
    // messages as low-level hooks require.
    unsafe {
        HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0);
        let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0);
        if mouse.is_err() || keys.is_err() {
            crate::life::log("screen tools: could not install input hooks");
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        if let Ok(h) = mouse {
            let _ = UnhookWindowsHookEx(h);
        }
        if let Ok(h) = keys {
            let _ = UnhookWindowsHookEx(h);
        }
        HOOK_THREAD.store(0, Ordering::SeqCst);
    }
}

// --------------------------------------------------------- alt-drag windows

#[derive(Clone, Copy)]
struct Drag {
    hwnd: HWND,
    start: POINT,
    rect: RECT,
    /// None = move; Some((left edge?, top edge?)) = resize from that corner.
    resize: Option<(bool, bool)>,
}
// SAFETY: HWND is a plain handle value; it is only used on the hook thread.
unsafe impl Send for Drag {}

static DRAG: Mutex<Option<Drag>> = Mutex::new(None);

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: fills a local buffer.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The top-level window under a point that may be moved (not the desktop,
/// taskbar or Aru's own overlays).
fn movable_at(pt: POINT) -> Option<HWND> {
    // SAFETY: plain window queries.
    unsafe {
        let hwnd = GetAncestor(WindowFromPoint(pt), GA_ROOT);
        if hwnd.is_invalid() || hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
            return None;
        }
        let class = class_of(hwnd);
        if [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Progman",
            "WorkerW",
        ]
        .contains(&class.as_str())
        {
            return None;
        }
        if own(hwnd) {
            return None;
        }
        Some(hwnd)
    }
}

/// A key nobody uses, tapped after an Alt-drag so letting go of Alt doesn't
/// open the window's menu bar.
fn swallow_alt_menu() {
    send(&[key(0xE8, KEYBD_EVENT_FLAGS(0)), key(0xE8, KEYEVENTF_KEYUP)]);
}

unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code < 0 || !GRAB_ON.load(Ordering::SeqCst) {
        return CallNextHookEx(None, code, w, l);
    }
    let info = &*(l.0 as *const MSLLHOOKSTRUCT);
    if info.dwExtraInfo == OWN_INPUT {
        return CallNextHookEx(None, code, w, l);
    }
    let msg = w.0 as u32;
    let mut drag = DRAG.lock().unwrap_or_else(|e| e.into_inner());
    match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN
            if drag.is_none()
                && key_down(0x12)
                && !key_down(0x11)
                && !key_down(0x5B)
                && !key_down(0x5C) =>
        {
            let Some(hwnd) = movable_at(info.pt) else {
                return CallNextHookEx(None, code, w, l);
            };
            if IsZoomed(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let mut rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rect);
            let resize = (msg == WM_RBUTTONDOWN).then(|| {
                let (cx, cy) = ((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2);
                (info.pt.x < cx, info.pt.y < cy)
            });
            if resize.is_none() && (info.pt.x < rect.left || info.pt.x > rect.right) {
                // A restored window may now be elsewhere: keep it under the pointer.
                let w = rect.right - rect.left;
                rect.left = info.pt.x - w / 2;
                rect.right = rect.left + w;
            }
            *drag = Some(Drag {
                hwnd,
                start: info.pt,
                rect,
                resize,
            });
            LRESULT(1)
        }
        WM_MOUSEMOVE if drag.is_some() => {
            if let Some(d) = *drag {
                let (dx, dy) = (info.pt.x - d.start.x, info.pt.y - d.start.y);
                let r = d.rect;
                let (mut x, mut y, mut cx, mut cy) =
                    (r.left, r.top, r.right - r.left, r.bottom - r.top);
                let flags = match d.resize {
                    None => {
                        x += dx;
                        y += dy;
                        SWP_NOSIZE
                    }
                    Some((left, top)) => {
                        if left {
                            x += dx;
                            cx -= dx;
                        } else {
                            cx += dx;
                        }
                        if top {
                            y += dy;
                            cy -= dy;
                        } else {
                            cy += dy;
                        }
                        cx = cx.max(120);
                        cy = cy.max(80);
                        SET_WINDOW_POS_FLAGS(0)
                    }
                };
                let _ = SetWindowPos(
                    d.hwnd,
                    None,
                    x,
                    y,
                    cx,
                    cy,
                    flags | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
            CallNextHookEx(None, code, w, l)
        }
        WM_LBUTTONUP | WM_RBUTTONUP if drag.is_some() => {
            *drag = None;
            drop(drag);
            std::thread::spawn(swallow_alt_menu);
            LRESULT(1)
        }
        _ => CallNextHookEx(None, code, w, l),
    }
}

// --------------------------------------------------------------- accents

struct Accent {
    /// Key held: (vk, character, pressed at, shift, times it went through).
    held: Option<(u32, char, Instant, bool, u32)>,
    active: bool,
    idx: usize,
    list: Vec<String>,
    /// We swallowed a Space/arrow press; swallow its release too.
    eat_up: Option<u32>,
}

static ACCENT: Mutex<Accent> = Mutex::new(Accent {
    held: None,
    active: false,
    idx: 0,
    list: Vec::new(),
    eat_up: None,
});

/// How long the letter must be held before Space opens the picker, so fast
/// typing ("a b") never does.
const HOLD: Duration = Duration::from_millis(250);

fn show_accents(ui: Option<(Vec<String>, usize)>) {
    std::thread::spawn(move || {
        if let Some(f) = ACCENT_UI.get() {
            f(ui);
        }
    });
}

fn key(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    }
}

fn unicode(unit: u16, up: bool) -> INPUT {
    let flags = if up {
        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
    } else {
        KEYEVENTF_UNICODE
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: inputs are fully initialised keyboard events.
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Replace the typed letter(s) with the chosen character.
fn commit(backspaces: u32, text: String) {
    let mut ev = Vec::new();
    for _ in 0..backspaces.clamp(1, 20) {
        ev.push(key(0x08, KEYBD_EVENT_FLAGS(0)));
        ev.push(key(0x08, KEYEVENTF_KEYUP));
    }
    for u in text.encode_utf16() {
        ev.push(unicode(u, false));
        ev.push(unicode(u, true));
    }
    send(&ev);
}

const VK_SPACE: u32 = 0x20;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_ESCAPE: u32 = 0x1B;

unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code < 0 || !ACCENT_ON.load(Ordering::SeqCst) {
        return CallNextHookEx(None, code, w, l);
    }
    let info = &*(l.0 as *const KBDLLHOOKSTRUCT);
    // Skip only Aru's own typing (the accent it sends); keys sent by
    // remappers, on-screen keyboards or tests still count.
    if info.dwExtraInfo == OWN_INPUT {
        return CallNextHookEx(None, code, w, l);
    }
    let msg = w.0 as u32;
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let vk = info.vkCode;
    let mut a = ACCENT.lock().unwrap_or_else(|e| e.into_inner());
    let swallow = if down {
        on_down(&mut a, vk)
    } else {
        on_up(&mut a, vk)
    };
    drop(a);
    if swallow {
        LRESULT(1)
    } else {
        CallNextHookEx(None, code, w, l)
    }
}

fn mods_down() -> bool {
    key_down(0x11) || key_down(0x12) || key_down(0x5B) || key_down(0x5C)
}

fn on_down(a: &mut Accent, vk: u32) -> bool {
    if let Some(c) = accents::key_for_vk(vk) {
        if let Some(h) = a.held.as_mut() {
            if h.0 == vk {
                // Auto-repeat of the held key.
                if a.active {
                    return true;
                }
                h.4 += 1;
                return false;
            }
        }
        if a.active {
            a.active = false;
            show_accents(None);
        }
        a.held = (!mods_down()).then(|| (vk, c, Instant::now(), key_down(0x10), 1));
        return false;
    }
    if matches!(vk, VK_SPACE | VK_LEFT | VK_RIGHT) {
        let Some((_, c, at, shift, _)) = a.held else {
            return false;
        };
        if !a.active {
            if at.elapsed() < HOLD || mods_down() {
                return false;
            }
            a.list = accents::for_key(c, shift);
            if a.list.is_empty() {
                return false;
            }
            a.active = true;
            a.idx = if vk == VK_LEFT { a.list.len() - 1 } else { 0 };
        } else {
            let back = vk == VK_LEFT || (vk == VK_SPACE && key_down(0x10));
            a.idx = accents::step(a.idx, a.list.len(), back);
        }
        a.eat_up = Some(vk);
        show_accents(Some((a.list.clone(), a.idx)));
        return true;
    }
    if a.active {
        a.active = false;
        show_accents(None);
        if vk == VK_ESCAPE {
            a.held = None;
            return true;
        }
    }
    false
}

fn on_up(a: &mut Accent, vk: u32) -> bool {
    if a.eat_up == Some(vk) {
        a.eat_up = None;
        return true;
    }
    if let Some((_, _, _, _, typed)) = a.held.filter(|h| h.0 == vk) {
        a.held = None;
        if a.active {
            a.active = false;
            let pick = a.list.get(a.idx).cloned().unwrap_or_default();
            show_accents(None);
            if !pick.is_empty() {
                std::thread::spawn(move || commit(typed, pick));
            }
        }
    }
    false
}

// ------------------------------------------------------- hide while typing

static HIDDEN: AtomicBool = AtomicBool::new(false);

const CURSORS: [u32; 14] = [
    32512, 32513, 32514, 32515, 32516, 32642, 32643, 32644, 32645, 32646, 32648, 32649, 32650,
    32651,
];

/// Swap every system pointer for a blank one.
pub fn hide_cursor() {
    if HIDDEN.swap(true, Ordering::SeqCst) {
        return;
    }
    let and = [0xFFu8; 128];
    let xor = [0u8; 128];
    for id in CURSORS {
        // SAFETY: SetSystemCursor takes ownership of the new cursor.
        unsafe {
            if let Ok(c) =
                CreateCursor(None, 0, 0, 32, 32, and.as_ptr().cast(), xor.as_ptr().cast())
            {
                if SetSystemCursor(c, SYSTEM_CURSOR_ID(id)).is_err() {
                    let _ = DestroyCursor(c);
                }
            }
        }
    }
}

/// Reload the user's pointer scheme.
pub fn show_cursor(force: bool) {
    if HIDDEN.swap(false, Ordering::SeqCst) || force {
        // SAFETY: reloads system cursors from the user's settings.
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_SETCURSORS,
                0,
                None,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
    }
}

pub fn cursor_hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

// ------------------------------------------------------------ click lock

/// Windows' own ClickLock: hold the button briefly and it stays down until
/// the next click.
pub fn click_lock_get() -> bool {
    let mut on = windows::core::BOOL(0);
    // SAFETY: writes a BOOL.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETMOUSECLICKLOCK,
            0,
            Some(&mut on as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}

pub fn click_lock_set(on: bool) -> Result<(), String> {
    // SAFETY: SPI_SETMOUSECLICKLOCK takes the on/off value in pvParam itself.
    unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSECLICKLOCK,
            0,
            Some(on as usize as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| e.to_string())
    }
}

// ------------------------------------------------------------- window crop

fn own(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    // SAFETY: plain window query.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid == std::process::id()
}

fn title_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: fills a local buffer.
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The window in front. When that's Aru itself (its Tools panel was just
/// clicked), the next real window down the stack.
pub fn foreground() -> Option<(isize, RECT, String)> {
    // SAFETY: plain window queries.
    unsafe {
        let mut hwnd = GetForegroundWindow();
        let mut guard = 0;
        while !hwnd.is_invalid() && guard < 500 {
            guard += 1;
            let mut r = RECT::default();
            let usable = IsWindowVisible(hwnd).as_bool()
                && !IsIconic(hwnd).as_bool()
                && !own(hwnd)
                && GetWindowRect(hwnd, &mut r).is_ok()
                && r.right - r.left > 40
                && r.bottom - r.top > 40
                && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
                && !title_of(hwnd).is_empty()
                && !["Shell_TrayWnd", "Progman", "WorkerW"].contains(&class_of(hwnd).as_str());
            if usable {
                return Some((hwnd.0 as isize, r, title_of(hwnd)));
            }
            hwnd = GetWindow(hwnd, GW_HWNDNEXT).unwrap_or_default();
        }
        None
    }
}

thread_local! {
    /// (thumbnail, source size) for the crop window on this thread.
    static THUMB: std::cell::Cell<(isize, i32, i32, isize)> = const { std::cell::Cell::new((0, 0, 0, 0)) };
}

fn fit(thumb: isize, hwnd: HWND, src: RECT) {
    let (sw, sh) = (src.right - src.left, src.bottom - src.top);
    let mut c = RECT::default();
    // SAFETY: plain window query.
    let _ = unsafe { GetClientRect(hwnd, &mut c) };
    let (cw, ch) = (c.right, c.bottom);
    if sw <= 0 || sh <= 0 || cw <= 0 || ch <= 0 {
        return;
    }
    // Keep the crop's shape, centred.
    let s = (cw as f64 / sw as f64).min(ch as f64 / sh as f64);
    let (dw, dh) = ((sw as f64 * s) as i32, (sh as f64 * s) as i32);
    let dest = RECT {
        left: (cw - dw) / 2,
        top: (ch - dh) / 2,
        right: (cw - dw) / 2 + dw,
        bottom: (ch - dh) / 2 + dh,
    };
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION
            | DWM_TNP_RECTSOURCE
            | DWM_TNP_VISIBLE
            | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: dest,
        rcSource: src,
        opacity: 255,
        fVisible: true.into(),
        fSourceClientAreaOnly: false.into(),
    };
    // SAFETY: thumb is a live thumbnail registered on this thread.
    let _ = unsafe { DwmUpdateThumbnailProperties(thumb, &props) };
}

thread_local! {
    static SRC: std::cell::Cell<RECT> = const { std::cell::Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) };
}

unsafe extern "system" fn crop_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            let (thumb, ..) = THUMB.get();
            if thumb != 0 {
                fit(thumb, hwnd, SRC.get());
            }
            LRESULT(0)
        }
        WM_TIMER => {
            // The source window closed: close the crop too.
            let (_, _, _, src) = THUMB.get();
            if !IsWindow(Some(HWND(src as *mut _))).as_bool() {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let (thumb, ..) = THUMB.get();
            if thumb != 0 {
                let _ = DwmUnregisterThumbnail(thumb);
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

/// Open a window showing a live view of `crop` (screen pixels) of the
/// source window. Runs its own message loop on a new thread.
pub fn crop_window(src: isize, crop: RECT, title: String) -> Result<(), String> {
    std::thread::Builder::new()
        .name("aru-crop".into())
        .spawn(move || {
            crate::life::guarded(|| run_crop(src, crop, &title));
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn run_crop(src: isize, crop: RECT, title: &str) {
    // SAFETY: the window, its class and thumbnail live on this thread.
    unsafe {
        let class = w!("AruCropWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(crop_proc),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        };
        RegisterClassW(&wc); // fails harmlessly when already registered
        let source = HWND(src as *mut _);
        let mut wr = RECT::default();
        if GetWindowRect(source, &mut wr).is_err() {
            return;
        }
        // Crop rectangle relative to the source window.
        let rel = RECT {
            left: crop.left - wr.left,
            top: crop.top - wr.top,
            right: crop.right - wr.left,
            bottom: crop.bottom - wr.top,
        };
        let mut outer = RECT {
            left: crop.left,
            top: crop.top,
            right: crop.right,
            bottom: crop.bottom,
        };
        let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let _ = AdjustWindowRectEx(&mut outer, style, false, WS_EX_APPWINDOW);
        let name: Vec<u16> = format!("{title} (cropped)")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            PCWSTR(name.as_ptr()),
            style,
            outer.left + 24,
            outer.top + 24,
            outer.right - outer.left,
            outer.bottom - outer.top,
            None,
            None,
            None,
            None,
        ) else {
            crate::life::log("window crop: could not create window");
            return;
        };
        let Ok(thumb) = DwmRegisterThumbnail(hwnd, source) else {
            let _ = DestroyWindow(hwnd);
            return;
        };
        SRC.set(rel);
        THUMB.set((thumb, rel.right - rel.left, rel.bottom - rel.top, src));
        fit(thumb, hwnd, rel);
        SetTimer(Some(hwnd), 1, 1000, None);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
