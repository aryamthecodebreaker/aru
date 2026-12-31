//! The notch window: a transparent, always-on-top strip at the top of one
//! screen: the main one, unless another was picked (see `screens`). The pill's centre sits at `notch.x` (a fraction of the
//! screen width, set by dragging the pill) or else at the spot named by
//! `notch.position`. It lets clicks through everywhere except over the part
//! the UI says is visible (the pill, or the open panel).
//!
//! Windows sends no mouse events to a click-through window, so hover is
//! detected here by polling the cursor and hit-testing against that rect.
//! The same loop moves the window while the pill is being dragged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

use crate::screens::{self, Area, Screen};

pub const LABEL: &str = "notch";

/// Visible area in logical pixels, relative to the notch window.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, px: f64, py: f64, pad: f64) -> bool {
        // An empty rect (the notch tucked away) is never hovered.
        if self.w <= 0.0 || self.h <= 0.0 {
            return false;
        }
        px >= self.x - pad && px <= self.x + self.w + pad && py >= self.y - pad && py <= self.y + self.h + pad
    }
}

/// A drag in progress, in units (see `screens`), on the screen the pointer
/// is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    /// Cursor x minus window x when the drag began.
    grab: i32,
    /// Half the window width: the pill always hangs at the window's centre.
    half: i32,
    mon_x: i32,
    mon_w: i32,
    mon_y: i32,
    pill: i32,
}

/// Logical widths, matching SIZE in Notch.tsx.
const PILL_W: f64 = 240.0;
const BOARD_W: f64 = 820.0;
/// The notch window: room for the board to open either way from the pill.
const WIN_W: f64 = 1480.0;
const WIN_H: f64 = 500.0;

pub struct NotchState {
    pub hit: Mutex<Rect>,
    /// Text only, for the main window even when its page has been closed.
    pub waiting: Mutex<Vec<Alert>>,
    /// The notch's size (setting `notch.scale`), applied as page zoom.
    pub zoom: Mutex<f64>,
    /// The board is open because of hover or a click (not pinning).
    pub open: AtomicBool,
    pub drag: Mutex<Option<Drag>>,
    /// The command bar is open (the global shortcut): the board stays open
    /// and takes keys until it's closed, wherever the pointer goes.
    pub command: AtomicBool,
    /// When the page was last told to open or close and hasn't said it got
    /// it yet (`notch_hover_ack`). A page that never answers is stuck.
    pub ack_wait: Mutex<Option<Instant>>,
    /// The page answered an open/close since the hover loop last looked:
    /// it's healthy, so reloads go back to the short gap.
    pub answered: AtomicBool,
    /// The panel on the board, for the log line when the page gets stuck.
    pub panel: Mutex<String>,
    /// The shortcut sheet holds the board open while the Windows key is down.
    pub held: AtomicBool,
    /// An icon is being carried along the bottom row: the board stays open
    /// wherever the pointer goes until the button is let go.
    pub arranging: AtomicBool,
    /// A file is being dragged out of the Shelf into another app: the board
    /// stays open, but clicks and drops beside it reach what's below.
    pub carrying: AtomicBool,
    /// Tells the hover loop to forget whether the pointer was inside.
    pub reset: AtomicBool,
    /// The window that had the keyboard before the command bar took it.
    pub prev_focus: Mutex<isize>,
    /// A text box in the board was clicked since it opened.
    pub typing: AtomicBool,
    /// The screen the notch was last placed on and where its window went, to
    /// notice a screen being plugged in or out, a resolution or scale change,
    /// the laptop waking up docked differently, or the system moving it.
    pub placed: Mutex<Option<Placed>>,
    /// The screens as they were when the drag began.
    pub drag_screens: Mutex<Vec<Screen>>,
}

/// Where `place` put the notch.
#[derive(Clone, Debug)]
pub struct Placed {
    screen: Screen,
    /// The window's left, top and width, in units.
    spot: (i32, i32, i32),
}

impl Default for NotchState {
    fn default() -> Self {
        // Matches the collapsed pill in the UI until it reports its real size.
        NotchState {
            waiting: Mutex::default(),
            hit: Mutex::new(Rect { x: 620.0, y: 0.0, w: 240.0, h: 36.0 }),
            zoom: Mutex::new(1.0),
            open: AtomicBool::new(false),
            drag: Mutex::new(None),
            command: AtomicBool::new(false),
            held: AtomicBool::new(false),
            arranging: AtomicBool::new(false),
            carrying: AtomicBool::new(false),
            ack_wait: Mutex::new(None),
            answered: AtomicBool::new(false),
            panel: Mutex::default(),
            reset: AtomicBool::new(false),
            prev_focus: Mutex::new(0),
            typing: AtomicBool::new(false),
            placed: Mutex::new(None),
            drag_screens: Mutex::new(Vec::new()),
        }
    }
}

/// Space between the pill and the MacBook camera notch, as a fraction of
/// the screen width (about 8 pt on a 14" MacBook Pro).
const NOTCH_GAP: f64 = 0.005;

/// With no mouse or keyboard used for this long, nobody is likely watching:
/// the pill holds still until someone is back.
const REST_AFTER_SECS: u64 = 60;

/// How long the pointer must be on the pill before the board opens, so
/// passing over it on the way to a browser tab doesn't open it.
const DWELL: Duration = Duration::from_millis(300);
/// ...and of that, how long it must have stayed put (within `REST_RADIUS`).
/// A pointer sweeping across the top of the screen keeps moving, so it never
/// opens the board; one that stops on the pill does.
const REST: Duration = Duration::from_millis(200);
/// How far (CSS px) the pointer may drift and still count as resting.
const REST_RADIUS: f64 = 8.0;
/// After the board folds away, it won't open again by hover this soon, so
/// the pointer wandering back over the pill doesn't bounce it open.
const REOPEN_GAP: Duration = Duration::from_millis(800);

/// The board open while the pointer has never been over it closes after this.
const STRAY_CLOSE: Duration = Duration::from_millis(1500);

/// Hover intent: decides when the pointer over the pill means "open".
#[derive(Default, Debug)]
struct Intent {
    entered: Option<Instant>,
    /// Where the pointer last settled (CSS px) and since when.
    rest: Option<(f64, f64, Instant)>,
    /// The pill grew under a still pointer (an alert dropped down): that's
    /// not the person reaching for it, so wait until the pointer moves.
    wait_for_move: bool,
    closed_at: Option<Instant>,
}

impl Intent {
    /// The pointer came over the visible area. `moved`: it moved since the
    /// last look (false when the area grew under it).
    fn enter(&mut self, now: Instant, x: f64, y: f64, moved: bool) {
        self.entered = Some(now);
        self.rest = Some((x, y, now));
        self.wait_for_move = !moved;
    }

    /// The pointer is still over the area, at (x, y).
    fn at(&mut self, now: Instant, x: f64, y: f64) {
        if let Some((rx, ry, _)) = self.rest {
            if (x - rx).hypot(y - ry) > REST_RADIUS {
                self.rest = Some((x, y, now));
                self.wait_for_move = false;
            }
        }
    }

    /// A button is held (maybe the start of a drag): the wait starts over.
    fn press(&mut self, now: Instant) {
        self.entered = Some(now);
        if let Some(r) = self.rest.as_mut() {
            r.2 = now;
        }
    }

    fn leave(&mut self) {
        self.entered = None;
        self.rest = None;
        self.wait_for_move = false;
    }

    /// The board folded away.
    fn closed(&mut self, now: Instant) {
        self.closed_at = Some(now);
    }

    fn should_open(&self, now: Instant) -> bool {
        let since = |t: Instant| now.saturating_duration_since(t);
        !self.wait_for_move
            && self.entered.is_some_and(|t| since(t) >= DWELL)
            && self.rest.is_some_and(|(_, _, t)| since(t) >= REST)
            && self.closed_at.is_none_or(|t| since(t) >= REOPEN_GAP)
    }
}

#[cfg(windows)]
fn primary_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // GetAsyncKeyState reads physical buttons; honour swapped buttons.
    let vk = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

#[cfg(target_os = "macos")]
fn primary_button_down() -> bool {
    crate::system::macos::left_button_down()
}

#[cfg(target_os = "linux")]
fn primary_button_down() -> bool {
    crate::system::linux::left_button_down()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn primary_button_down() -> bool {
    false
}

#[cfg(windows)]
fn keep_out_of_alt_tab(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    if let Ok(h) = w.hwnd() {
        unsafe {
            let hwnd = HWND(h.0);
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let want = (style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            if want != style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
            }
        }
    }
}

/// On macOS: float above the menu bar (the pill sits in it, beside the
/// camera notch), show on every Space, and stay
/// out of Cmd-Tab and Mission Control. AppKit wants this on the main thread.
#[cfg(target_os = "macos")]
fn keep_out_of_alt_tab(w: &WebviewWindow) {
    let w2 = w.clone();
    let _ = w.run_on_main_thread(move || {
        use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
        let Ok(ptr) = w2.ns_window() else { return };
        if ptr.is_null() {
            return;
        }
        // SAFETY: Tauri hands out the live NSWindow, and this runs on the
        // main thread as AppKit requires.
        let ns: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        crate::system::macos::unconstrain(ns);
        // NSMainMenuWindowLevel + 1 (NSStatusWindowLevel): above the menu bar.
        if ns.level() != 25 {
            ns.setLevel(25);
            crate::life::log(&format!("notch window level now {}", ns.level()));
        }
        ns.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        ns.setHidesOnDeactivate(false);
        // Hang from the very top of the screen, in the menu bar.
        if let Some(screen) = ns.screen() {
            let (sf, f) = (screen.frame(), ns.frame());
            let top = sf.origin.y + sf.size.height;
            if (f.origin.y + f.size.height - top).abs() > 0.5 {
                ns.setFrameTopLeftPoint(objc2_foundation::NSPoint::new(f.origin.x, top));
            }
        }
    });
}

/// On Linux: see linux_notch. GTK wants this on the main thread.
#[cfg(target_os = "linux")]
fn keep_out_of_alt_tab(w: &WebviewWindow) {
    let w2 = w.clone();
    let _ = w.run_on_main_thread(move || crate::linux_notch::prepare(&w2));
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn keep_out_of_alt_tab(_w: &WebviewWindow) {}

/// Bring the notch to the front of the always-on-top band. Numa's notch is
/// topmost too; whichever was raised last draws on top where they overlap.
#[cfg(windows)]
pub(crate) fn raise(w: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };
    if let Ok(h) = w.hwnd() {
        unsafe {
            // Async: callers are background threads, and one was found stuck
            // in here (22 Dec 2026) waiting for a main thread that had stalled.
            let _ = SetWindowPos(HWND(h.0), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

/// Is another window on top of the notch at this screen point? Numa and
/// other always-on-top apps raise themselves too, and a transparent window
/// of theirs over the pill takes the press, so the pill can't be dragged or
/// clicked although hovering (read from the cursor position) still works.
#[cfg(windows)]
fn covered_at(w: &WebviewWindow, x: f64, y: f64) -> bool {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, WindowFromPoint, GA_ROOT};
    let Ok(h) = w.hwnd() else { return false };
    let top = unsafe { GetAncestor(WindowFromPoint(POINT { x: x as i32, y: y as i32 }), GA_ROOT) };
    !top.is_invalid() && top != HWND(h.0)
}

#[cfg(not(windows))]
fn covered_at(_w: &WebviewWindow, _x: f64, _y: f64) -> bool {
    false
}

/// Is the system's snipping tool, or another screenshot app, holding the whole
/// screen for a picture? The notch then stays just as it is, below it. It used
/// to lift itself over it, so nobody could draw a box round the notch.
#[cfg(windows)]
fn snipping() -> bool {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsZoomed, WindowFromPoint, GA_ROOT,
    };
    unsafe {
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() {
            return false;
        }
        let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return false;
        }
        let s = m.rcMonitor;
        let holds = |h: HWND| {
            let mut r = RECT::default();
            if h.is_invalid() || IsZoomed(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
                return false;
            }
            if !covers((r.left, r.top, r.right, r.bottom), (s.left, s.top, s.right - s.left, s.bottom - s.top)) {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            crate::system::screentime::process_exe(pid).is_some_and(|exe| takes_pictures(&exe))
        };
        // The app in front too: its small toolbar can be under the pointer.
        holds(GetAncestor(WindowFromPoint(p), GA_ROOT)) || holds(GetForegroundWindow())
    }
}

#[cfg(not(windows))]
fn snipping() -> bool {
    false
}

/// Screenshot apps that cover the screen while you choose a part of it.
/// `exe` is a lower-case file name.
#[cfg_attr(not(windows), allow(dead_code))]
fn takes_pictures(exe: &str) -> bool {
    const APPS: [&str; 9] = [
        "screenclippinghost.exe",
        "snippingtool.exe",
        "screensketch.exe",
        "sharex.exe",
        "lightshot.exe",
        "greenshot.exe",
        "flameshot.exe",
        "picpick.exe",
        "snipaste.exe",
    ];
    APPS.contains(&exe)
}

/// Lift the notch the moment another app reorders the always-on-top band
/// while the pointer is on the notch, instead of waiting for the next tick
/// of the hover loop (a press in between would land on the other app).
#[cfg(windows)]
mod lift {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetCursorPos, SetWindowPos, WindowFromPoint, EVENT_OBJECT_REORDER, GA_ROOT, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    pub static NOTCH: AtomicIsize = AtomicIsize::new(0);
    pub static INSIDE: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn on_reorder(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
        let notch = NOTCH.load(Ordering::Relaxed);
        if notch == 0 || !INSIDE.load(Ordering::Relaxed) {
            return;
        }
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() {
            return;
        }
        let top = GetAncestor(WindowFromPoint(p), GA_ROOT);
        if top.0 as isize != notch && !super::snipping() {
            let _ = SetWindowPos(HWND(notch as _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Hook z-order changes from other apps (on the main thread, which has
    /// the message loop the hook reports through).
    pub fn install(w: &tauri::WebviewWindow) {
        let Ok(h) = w.hwnd() else { return };
        NOTCH.store(h.0 as isize, Ordering::Relaxed);
        let _ = w.run_on_main_thread(|| unsafe {
            // The hook lives as long as Aru does.
            let _ = SetWinEventHook(
                EVENT_OBJECT_REORDER,
                EVENT_OBJECT_REORDER,
                None,
                Some(on_reorder),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
        });
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn raise(w: &WebviewWindow) {
    let w2 = w.clone();
    let _ = w.run_on_main_thread(move || {
        let Ok(ptr) = w2.ns_window() else { return };
        if ptr.is_null() {
            return;
        }
        // SAFETY: as in keep_out_of_alt_tab.
        let ns: &objc2_app_kit::NSWindow = unsafe { &*(ptr as *const objc2_app_kit::NSWindow) };
        if w2.label() != LABEL || !hidden() {
            ns.orderFrontRegardless();
        }
    });
}

#[cfg(target_os = "linux")]
pub(crate) fn raise(w: &WebviewWindow) {
    let w2 = w.clone();
    let _ = w.run_on_main_thread(move || {
        use gtk::prelude::WidgetExt;
        if let Some(gdk) = w2.gtk_window().ok().and_then(|g| g.window()) {
            gdk.raise();
        }
    });
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(crate) fn raise(_w: &WebviewWindow) {}

/// Let clicks fall through to the windows below. On Linux the notch itself
/// always takes them, and only the notch: see `linux_notch::shape`.
fn pass_through(app: &AppHandle, w: &WebviewWindow) {
    // (tao's own version on Linux panics if the window isn't on screen yet.)
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        let _ = w.set_ignore_cursor_events(true);
    }
    #[cfg(target_os = "linux")]
    {
        let rect = *app.state::<NotchState>().hit.lock().unwrap_or_else(|e| e.into_inner());
        // GTK works in its own, unscaled units, so the screen's scale is left out.
        crate::linux_notch::shape(w, rect, zoom_of(app) * crate::linux_notch::text_scale());
    }
}

/// The pointer is on the notch: let it take clicks.
fn take_clicks(w: &WebviewWindow) {
    #[cfg(not(target_os = "linux"))]
    let _ = w.set_ignore_cursor_events(false);
    #[cfg(target_os = "linux")]
    let _ = w;
}

/// Give the notch the keyboard.
fn take_keyboard(w: &WebviewWindow) {
    if w.label() == LABEL && hidden() {
        return;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = w.set_focus();
    #[cfg(target_os = "linux")]
    crate::linux_notch::take_keyboard(w);
}

/// Does a window rect (left, top, right, bottom) cover the whole screen?
#[cfg_attr(not(windows), allow(dead_code))]
pub fn covers(r: (i32, i32, i32, i32), s: Area) -> bool {
    let (x, y, w, h) = s;
    w > 0 && h > 0 && r.0 <= x && r.1 <= y && r.2 >= x + w && r.3 >= y + h
}

/// Is a full-screen app (a game, a video, a slideshow, a browser after F11)
/// in front on screen `s`? Not the desktop, not the taskbar or Alt+Tab, not
/// Aru, and not an ordinary maximised window (which only covers the whole
/// screen when the taskbar auto-hides).
#[cfg(windows)]
fn fullscreen_app(s: Area) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsZoomed,
        GWL_STYLE, WS_CAPTION,
    };
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
    if pid == std::process::id() {
        return false;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(fg, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    const SHELL: [&str; 9] = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "MultitaskingViewFrame",
        "XamlExplorerHostIslandWindow",
        "TaskSwitcherWnd",
        "ForegroundStaging",
        "Windows.UI.Core.CoreWindow",
    ];
    if SHELL.contains(&class.as_str()) {
        return false;
    }
    if unsafe { IsIconic(fg) }.as_bool() {
        return false;
    }
    let captioned = (unsafe { GetWindowLongW(fg, GWL_STYLE) } as u32 & WS_CAPTION.0) == WS_CAPTION.0;
    if captioned && unsafe { IsZoomed(fg) }.as_bool() {
        return false;
    }
    let mut r = RECT::default();
    if unsafe { GetWindowRect(fg, &mut r) }.is_err() {
        return false;
    }
    covers((r.left, r.top, r.right, r.bottom), s)
}

// macOS keeps the notch out of another app's full screen by itself (seen on
// 30 Dec 2026 with 0.3.46, whatever its collection behaviour says).
#[cfg(target_os = "macos")]
fn fullscreen_app(_s: Area) -> bool {
    false
}

#[cfg(target_os = "linux")]
fn fullscreen_app(s: Area) -> bool {
    crate::system::linux::fullscreen_on(s)
}

/// Is the app in front stacked over the notch? A full-screen app normally
/// isn't, because the notch is always-on-top, but some players and games make
/// themselves always-on-top too. Left alone when a game has the screen to
/// itself (exclusive full screen): nothing can be drawn over it, and moving
/// windows about could throw it out of that mode.
#[cfg(windows)]
fn under_front_app(w: &WebviewWindow) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindow, GW_HWNDPREV};
    let Ok(h) = w.hwnd() else { return false };
    let front = unsafe { GetForegroundWindow() };
    if front.0.is_null() {
        return false;
    }
    let mut at = HWND(h.0);
    // Capped: the order can change while it's being walked.
    for _ in 0..500 {
        match unsafe { GetWindow(at, GW_HWNDPREV) } {
            Ok(above) if above == front => {
                return !unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
            }
            Ok(above) if !above.is_invalid() => at = above,
            _ => return false,
        }
    }
    false
}

#[cfg(not(windows))]
fn under_front_app(_w: &WebviewWindow) -> bool {
    false
}

/// Keep the pill (centre `frac`, half-width `half`, both as fractions of the
/// screen width) clear of the camera notch: if it would overlap, move it to
/// the nearer side, `gap` away. Without a notch it stays where it is.
pub fn avoid_notch(frac: f64, half: f64, notch: Option<(f64, f64)>, gap: f64) -> f64 {
    let Some((l, r)) = notch else { return frac };
    if frac + half <= l || frac - half >= r {
        return frac;
    }
    if frac < (l + r) / 2.0 {
        (l - gap - half).max(half)
    } else {
        (r + gap + half).min(1.0 - half)
    }
}

/// Where the pill goes with nothing saved: on a Mac, the middle of the menu
/// bar (beside the camera notch, if there is one); on Windows, the left
/// quarter so it can run beside Numa.
fn default_position(position: Option<String>) -> Option<String> {
    position.or_else(|| cfg!(target_os = "macos").then(|| "center".to_string()))
}

/// Where along the top edge the pill's centre sits, as a fraction of the
/// screen width: the dragged spot if there is one, else the named position.
/// Left by default so it can run beside Numa (top-centre).
pub fn anchor(x: Option<&str>, position: Option<&str>) -> f64 {
    if let Some(f) = x.and_then(|v| v.parse::<f64>().ok()).filter(|f| f.is_finite()) {
        return f.clamp(0.0, 1.0);
    }
    match position {
        Some("center") => 0.5,
        Some("right") => 0.75,
        _ => 0.25,
    }
}

/// Which way the board opens for a pill centred at `c` (physical px): away
/// from the nearer edge, centred in the middle fifth, and never off the
/// monitor if another way fits.
pub fn side_for(c: i32, mon_x: i32, mon_w: i32, board: i32, pill: i32) -> &'static str {
    let right_edge = mon_x + mon_w;
    let fits = |side: &str| match side {
        "left" => c - pill / 2 + board <= right_edge,
        "right" => c + pill / 2 - board >= mon_x,
        _ => c - board / 2 >= mon_x && c + board / 2 <= right_edge,
    };
    let frac = (c - mon_x) as f64 / mon_w.max(1) as f64;
    let order: [&'static str; 3] = if frac < 0.4 {
        ["left", "center", "right"]
    } else if frac > 0.6 {
        ["right", "center", "left"]
    } else if frac < 0.5 {
        ["center", "left", "right"]
    } else {
        ["center", "right", "left"]
    };
    order.into_iter().find(|s| fits(s)).unwrap_or("center")
}

/// Left edge of the notch window. The pill hangs at the window's centre (the
/// window is wide enough for the board to open either way without moving),
/// and the pill itself always stays on the monitor.
pub fn window_x(mon_x: i32, mon_w: i32, win: i32, pill: i32, frac: f64) -> i32 {
    let c = mon_x + (mon_w as f64 * frac) as i32;
    let lo = mon_x + pill / 2;
    c.clamp(lo, (mon_x + mon_w - pill / 2).max(lo)) - win / 2
}

/// Pill centre for a drag, kept fully on the monitor.
pub fn drag_centre(cursor_x: i32, d: &Drag) -> i32 {
    let lo = d.mon_x + d.pill / 2;
    let hi = (d.mon_x + d.mon_w - d.pill / 2).max(lo);
    (cursor_x - d.grab + d.half).clamp(lo, hi)
}

/// The notch size from `notch.scale`: 80% to 130%, 100% if unset.
pub fn zoom_from(v: Option<&str>) -> f64 {
    v.and_then(|v| v.parse::<f64>().ok()).filter(|z| z.is_finite()).map(|z| z.clamp(0.8, 1.3)).unwrap_or(1.0)
}

/// The notch size that still shows the whole board: a small screen set to
/// large text has less room than the board wants.
/// `frac` is where the pill hangs: the board opens from there to the left, to
/// the right or both ways, whichever has the most room.
fn fit_zoom(zoom: f64, s: &Screen, frac: f64) -> f64 {
    let (wide, high) = (s.area.2 as f64 / s.unit(), s.area.3 as f64 / s.unit());
    let (near, far) = (frac.min(1.0 - frac), frac.max(1.0 - frac));
    let across = (far / (BOARD_W - PILL_W / 2.0)).max(near / (BOARD_W / 2.0)) * wide;
    zoom.min(across).min(high / WIN_H).max(0.4)
}

fn zoom_of(app: &AppHandle) -> f64 {
    *app.state::<NotchState>().zoom.lock().unwrap_or_else(|e| e.into_inner())
}

fn settings_of(app: &AppHandle) -> (Option<String>, Option<String>) {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    (crate::db::get_setting(&db, "notch.x"), crate::db::get_setting(&db, "notch.position"))
}

fn saved(app: &AppHandle, key: &str) -> String {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::db::get_setting(&db, key).unwrap_or_default()
}

/// The pointer in units, or None when the system won't say.
fn pointer(app: &AppHandle) -> Option<(i32, i32)> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        Some(crate::system::macos::cursor())
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        match crate::system::linux::pointer()? {
            crate::system::linux::Pointer::At(x, y) => Some((x, y)),
            crate::system::linux::Pointer::Elsewhere => None,
        }
    }
    #[cfg(windows)]
    app.cursor_position().ok().map(|c| (c.x as i32, c.y as i32))
}

/// The screen the notch belongs on now, out of `list`.
fn home_screen(app: &AppHandle, list: &[Screen]) -> Option<Screen> {
    let want = saved(app, screens::KEY);
    let at = if want == screens::MOUSE { pointer(app) } else { None };
    let last = placed(app).map(|p| p.screen.id);
    screens::choose(list, &want, at, last.as_deref()).cloned()
}

/// The id of the screen the notch is on.
pub fn current_screen(app: &AppHandle) -> Option<String> {
    placed(app).map(|p| p.screen.id)
}

fn placed(app: &AppHandle) -> Option<Placed> {
    app.state::<NotchState>().placed.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Move the notch window's corner, in units.
fn move_to(w: &WebviewWindow, x: i32, y: i32) -> tauri::Result<()> {
    if cfg!(target_os = "macos") {
        w.set_position(tauri::LogicalPosition::new(x as f64, y as f64))
    } else {
        w.set_position(PhysicalPosition::new(x, y))
    }
}

/// Windows shrinks a new window to fit the screen; the notch needs its full
/// width (wider than many screens) so the board can open either way. The page
/// is zoomed to the notch size, so it still lays out in WIN_W x WIN_H CSS px
/// and only the window grows or shrinks. In units.
fn resize(w: &WebviewWindow, width: i32, height: i32) {
    let _ = if cfg!(target_os = "macos") {
        w.set_size(tauri::LogicalSize::new(width as f64, height as f64))
    } else {
        w.set_size(tauri::PhysicalSize::new(width as u32, height as u32))
    };
}

/// The notch window's width and height on a screen, in units.
fn window_size(s: &Screen, zoom: f64) -> (i32, i32) {
    let k = s.unit() * zoom;
    ((WIN_W * k).round() as i32, (WIN_H * k).round() as i32)
}

// A deliberate hide lasts only for this run. A desktop can temporarily
// unmap the window too, so its native visibility is not the user's choice.
static HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

fn change_hidden(state: &AtomicBool, toggle: bool) -> bool {
    if toggle {
        !state.fetch_xor(true, Ordering::SeqCst)
    } else {
        state.store(false, Ordering::SeqCst);
        false
    }
}

pub fn restore(app: &AppHandle) {
    if hidden() {
        change_hidden(&HIDDEN, false);
        let _ = place(app);
    }
}

pub fn toggle_hidden(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if change_hidden(&HIDDEN, true) {
            let state = a.state::<NotchState>();
            *state.drag.lock().unwrap_or_else(|e| e.into_inner()) = None;
            state.reset.store(true, Ordering::SeqCst);
            command_close(&a, true);
            fold(&a);
            if let Some(w) = a.get_webview_window(LABEL) {
                let _ = w.hide();
            }
        } else {
            let _ = place(&a);
        }
    });
}

/// Put the notch at the top of its screen and show it.
pub fn place(app: &AppHandle) -> Result<(), String> {
    if hidden() {
        return Ok(());
    }
    let (x_setting, position) = settings_of(app);
    let w = app.get_webview_window(LABEL).ok_or("notch window missing")?;
    let scr = home_screen(app, &screens::list(&w)).ok_or("no screen")?;
    let frac = anchor(x_setting.as_deref(), default_position(position.clone()).as_deref());
    let zoom = fit_zoom(zoom_from(Some(&saved(app, "notch.scale"))), &scr, frac);
    *app.state::<NotchState>().zoom.lock().unwrap_or_else(|e| e.into_inner()) = zoom;
    let (sx, sy, sw, _) = scr.area;
    let pill = (PILL_W * zoom * scr.unit()) as i32;
    let frac = avoid_notch(frac, pill as f64 / 2.0 / sw.max(1) as f64, scr.camera, NOTCH_GAP);
    let (win, high) = window_size(&scr, zoom);
    let x = window_x(sx, sw, win, pill, frac);
    // Onto its screen first: Windows and the page resize a window that
    // crosses to a screen with another scale, which would undo a size set
    // before. Then again, as that resize can also shift it.
    move_to(&w, x, sy).map_err(|e| e.to_string())?;
    resize(&w, win, high);
    let _ = w.set_zoom(zoom);
    move_to(&w, x, sy).map_err(|e| e.to_string())?;
    // A dragged spot can need the board to open the other way on a screen
    // of another width.
    if x_setting.as_deref().is_some_and(|v| !v.is_empty()) {
        let side = side_for(x + win / 2, sx, sw, (BOARD_W * zoom * scr.unit()) as i32, pill);
        if position.as_deref() != Some(side) {
            save(app, "notch.position", side);
        }
    }
    *app.state::<NotchState>().placed.lock().unwrap_or_else(|e| e.into_inner()) = Some(Placed { screen: scr, spot: (x, sy, win) });
    // On a Mac the window level is set in keep_out_of_alt_tab (above the
    // menu bar); "always on top" would put it back to the floating level.
    if !cfg!(target_os = "macos") {
        let _ = w.set_always_on_top(true);
    }
    pass_through(app, &w);
    keep_out_of_alt_tab(&w);
    crate::share::apply_to(app, &w);
    // Showing a window on a Mac also gives it Aru's keyboard, so moving the
    // notch took the typing away from Aru's own window.
    #[cfg(target_os = "macos")]
    raise(&w);
    #[cfg(not(target_os = "macos"))]
    {
        w.show().map_err(|e| e.to_string())?;
        // A shortcut may have arrived while a background placement ran.
        if hidden() {
            return w.hide().map_err(|e| e.to_string());
        }
    }
    keep_out_of_alt_tab(&w);
    // Linux shapes the clickable area once the window is on screen.
    #[cfg(target_os = "linux")]
    pass_through(app, &w);
    Ok(())
}

/// Save a setting and tell every page.
fn save(app: &AppHandle, key: &str, value: &str) {
    {
        let st = app.state::<crate::AppState>();
        let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = crate::db::set_setting(&db, key, value);
    }
    let _ = app.emit("settings:changed", (key, value));
}

/// Start dragging the notch: the hover loop moves the window with the cursor
/// until the button is let go. An open board folds back into the pill.
/// `x` is where in the window the pointer went down, in the page's CSS px: by
/// now it can be well past that, as a busy page starts the drag late.
pub fn drag_start(app: &AppHandle, x: f64) -> Result<(), String> {
    let w = app.get_webview_window(LABEL).ok_or("notch window missing")?;
    let list = screens::list(&w);
    let on = placed(app).map(|p| p.screen.id);
    let scr = screens::choose(&list, on.as_deref().unwrap_or(""), None, None).ok_or("no screen")?;
    let zoom = zoom_of(app);
    let d = drag_on(scr, zoom);
    let d = Drag { grab: grip((x * zoom * scr.unit()).round() as i32, d.half, d.pill), ..d };
    let st = app.state::<NotchState>();
    *st.drag_screens.lock().unwrap_or_else(|e| e.into_inner()) = list;
    *st.drag.lock().unwrap_or_else(|e| e.into_inner()) = Some(d);
    if st.open.swap(false, Ordering::SeqCst) {
        emit_hover(app, false);
    }
    Ok(())
}

/// Where the pill is held, from a press at `off`. Grabbed on the pill: right
/// there. Grabbed on the board's header: by its middle, so the pill comes to
/// the cursor as the board folds away.
fn grip(off: i32, half: i32, pill: i32) -> i32 {
    if (off - half).abs() <= pill / 2 {
        off
    } else {
        half
    }
}

/// A drag on this screen, held by the middle of the pill.
fn drag_on(s: &Screen, zoom: f64) -> Drag {
    let half = window_size(s, zoom).0 / 2;
    Drag { grab: half, half, mon_x: s.area.0, mon_w: s.area.2, mon_y: s.area.1, pill: (PILL_W * zoom * s.unit()) as i32 }
}

/// The pointer carried the pill onto another screen: the drag goes on there,
/// held at the same spot on the pill. None while it's still on `d`'s screen.
fn drag_across(d: &Drag, x: i32, y: i32, list: &[Screen], zoom: f64) -> Option<(Drag, (i32, i32))> {
    let s = list.iter().find(|s| s.contains(x, y))?;
    let next = drag_on(s, zoom);
    if (next.mon_x, next.mon_y) == (d.mon_x, d.mon_y) {
        return None;
    }
    let grip = (d.grab - d.half) as f64 / d.pill.max(1) as f64;
    Some((Drag { grab: next.half + (grip * next.pill as f64).round() as i32, ..next }, window_size(s, zoom)))
}

/// Save the screen and the spot the pill was dropped on, and which way the
/// board opens there. The window is already in place, so nothing jumps.
fn drag_end(app: &AppHandle, d: Drag, cursor_x: i32) {
    let st = app.state::<NotchState>();
    let list = std::mem::take(&mut *st.drag_screens.lock().unwrap_or_else(|e| e.into_inner()));
    let scr = list.iter().find(|s| (s.area.0, s.area.1) == (d.mon_x, d.mon_y)).cloned();
    let c = drag_centre(cursor_x, &d);
    let raw = (c - d.mon_x) as f64 / d.mon_w.max(1) as f64;
    // Dropped on the camera notch: slide to the nearer side of it.
    let frac = avoid_notch(raw, d.pill as f64 / 2.0 / d.mon_w.max(1) as f64, scr.as_ref().and_then(|s| s.camera), NOTCH_GAP);
    let c = d.mon_x + (frac * d.mon_w as f64) as i32;
    if frac != raw {
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = move_to(&w, c - d.half, d.mon_y);
        }
    }
    let side = side_for(c, d.mon_x, d.mon_w, (d.pill as f64 * BOARD_W / PILL_W) as i32, d.pill);
    save(app, "notch.x", &format!("{frac:.4}"));
    save(app, "notch.position", side);
    if let Some(scr) = scr {
        // Following the mouse, it goes on following it. Otherwise this is
        // now its screen, and "the main screen" stays that if it's the one.
        if saved(app, screens::KEY) != screens::MOUSE {
            let name = screens::choices(&list).into_iter().find(|c| c.id == scr.id).map(|c| c.name).unwrap_or_default();
            save(app, screens::NAME_KEY, if scr.main { "" } else { &name });
            save(app, screens::KEY, if scr.main { "" } else { &scr.id });
        }
        *st.placed.lock().unwrap_or_else(|e| e.into_inner()) = Some(Placed { screen: scr, spot: (c - d.half, d.mon_y, d.half * 2) });
    }
    let _ = app.emit_to(LABEL, "notch:land", side);
}

/// Where the closed pill can be hovered, in page px (the window is WIN_W
/// wide and the pill hangs centred in it, with a few px extra below).
const PILL_HIT: Rect = Rect { x: (WIN_W - PILL_W) / 2.0, y: 0.0, w: PILL_W, h: PILL_H + PILL_SLACK };
/// The pill, and how far below it the pointer still counts as on it
/// (Notch.tsx sends the two added up).
pub const PILL_H: f64 = 30.0;
pub const PILL_SLACK: f64 = 6.0;

/// A page that hasn't answered an open/close this long is stuck: reload it.
/// Not much less: on a busy PC (a build using every core) a healthy page can
/// take several seconds to answer, and reloading it then only makes it slower.
const ACK_TIMEOUT: Duration = Duration::from_secs(12);
/// After a reload, the next one waits at least this long, doubling each time
/// (up to `RELOAD_GAP_MAX`) while the page keeps not answering, so a starved
/// page can't be reloaded over and over.
const RELOAD_GAP: Duration = Duration::from_secs(30);
const RELOAD_GAP_MAX: Duration = Duration::from_secs(600);

/// Whether a page that hasn't answered for `waited` should be reloaded now,
/// given how long ago the last reload was and the current gap.
pub fn should_reload(waited: Duration, since_reload: Option<Duration>, gap: Duration) -> bool {
    waited >= ACK_TIMEOUT && since_reload.is_none_or(|s| s >= gap)
}

/// Tell the page to open or fold the board. Folding also puts the hover area
/// back to the pill right away: the page reports its own area once it has
/// redrawn, but if that report never comes, the whole board's area stayed
/// hoverable and clickable, opening the board out of nowhere and swallowing
/// clicks on whatever was under it.
pub fn emit_hover(app: &AppHandle, open: bool) {
    let st = app.state::<NotchState>();
    if open {
        remember_focus(app);
    } else {
        *st.hit.lock().unwrap_or_else(|e| e.into_inner()) = PILL_HIT;
        done_typing(app);
        // Sway leaves the keys with the notch even after a click elsewhere.
        #[cfg(target_os = "linux")]
        if crate::linux_notch::holds_keys() {
            hand_back(app, 0);
        }
    }
    *st.ack_wait.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    let _ = app.emit_to(LABEL, "notch:hover", open);
}

/// The board is opening: note which window has the keyboard, unless the
/// notch itself still does.
fn remember_focus(app: &AppHandle) {
    let st = app.state::<NotchState>();
    st.typing.store(false, Ordering::SeqCst);
    if !has_keyboard(app) {
        *st.prev_focus.lock().unwrap_or_else(|e| e.into_inner()) = foreground();
    }
}

/// A text box in the board was clicked. On Linux the notch is a dock, and
/// window managers don't give docks the keyboard on a click: ask for it.
pub fn start_typing(app: &AppHandle) {
    app.state::<NotchState>().typing.store(true, Ordering::SeqCst);
    #[cfg(target_os = "linux")]
    if let Some(w) = app.get_webview_window(LABEL) {
        take_keyboard(&w);
    }
}

/// The board is closing after someone typed in it: give the keyboard back
/// to the window they came from, so they can carry on there without a click.
/// Not while the mouse button is down: that click picks the next window.
fn done_typing(app: &AppHandle) {
    let st = app.state::<NotchState>();
    let picking = primary_button_down();
    // (The window under that click may already look focused to a window manager
    // that doesn't know the notch took the keyboard, and then never gets it.)
    #[cfg(target_os = "linux")]
    let picking = picking && !crate::linux_notch::on_its_own();
    if !st.typing.swap(false, Ordering::SeqCst) || picking {
        return;
    }
    if has_keyboard(app) {
        hand_back(app, *st.prev_focus.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

fn has_keyboard(app: &AppHandle) -> bool {
    #[cfg(target_os = "linux")]
    if crate::linux_notch::sway_like() {
        return crate::linux_notch::holds_keys();
    }
    app.get_webview_window(LABEL).is_some_and(|w| w.is_focused().unwrap_or(false))
}

/// Give the keyboard back to window `prev`.
fn hand_back(app: &AppHandle, prev: isize) {
    #[cfg(target_os = "linux")]
    if prev == 0 || crate::linux_notch::sway_like() {
        if let Some(w) = app.get_webview_window(LABEL) {
            crate::linux_notch::let_go_of_keyboard(&w);
        }
        return;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
    give_focus_back(prev);
}

/// The page got an open/close.
pub fn hover_ack(app: &AppHandle) {
    let st = app.state::<NotchState>();
    *st.ack_wait.lock().unwrap_or_else(|e| e.into_inner()) = None;
    st.answered.store(true, Ordering::SeqCst);
}

/// The page shows this panel now.
pub fn set_panel(app: &AppHandle, id: String) {
    *app.state::<NotchState>().panel.lock().unwrap_or_else(|e| e.into_inner()) = id;
}

fn panel_name(st: &NotchState) -> String {
    st.panel.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Log why the board opened (first 200 times a run), so "it opens by
/// itself" can be read from aru.log. Only screen coordinates, nothing else.
fn log_open(why: &str) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if N.fetch_add(1, Ordering::Relaxed) < 200 {
        crate::life::log(&format!("notch: open, {why}"));
    }
}

/// Setting `notch.click_open` = "1": resting on the pill never opens the
/// board, a click does. Hovering nudges the pill instead (see `nudge`).
fn click_to_open(app: &AppHandle) -> bool {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::db::get_setting(&db, "notch.click_open").as_deref() == Some("1")
}

/// Setting `notch.over_fullscreen` = "1": the pill stays in sight over a
/// full-screen app instead of tucking away (the page reads the same key).
fn stays_over_fullscreen(app: &AppHandle) -> bool {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::db::get_setting(&db, "notch.over_fullscreen").as_deref() == Some("1")
}

/// Whether that setting does anything here. On a Mac it wouldn't: see `fullscreen_app`.
pub fn can_stay_over() -> bool {
    #[cfg(target_os = "linux")]
    return crate::linux_notch::can_stay_over();
    #[cfg(not(target_os = "linux"))]
    cfg!(windows)
}

/// Whether the pointer resting on the notch opens the board by itself.
pub fn hover_opens(click_only: bool, board_open: bool) -> bool {
    !click_only && !board_open
}

/// Whether the pointer leaving the board folds it away. In click-to-open
/// mode the board stays until a click lands outside it.
/// On Wayland a click elsewhere can't be seen, so there it always folds.
pub fn leave_closes(click_only: bool) -> bool {
    #[cfg(target_os = "linux")]
    if crate::system::linux::wayland_session() {
        return true;
    }
    !click_only
}

/// A click outside the open board: the button went down this tick (not one
/// still held from the click that opened it).
pub fn outside_press(down: bool, was_down: bool) -> bool {
    down && !was_down
}

/// Tell the page the pointer came onto (or left) the closed pill in
/// click-to-open mode, so it can glow and wiggle to say "click me".
fn nudge(app: &AppHandle, on: bool) {
    let _ = app.emit_to(LABEL, "notch:nudge", on);
}

/// Open the board now (a click on the pill), without waiting for the dwell.
pub fn open_now(app: &AppHandle) {
    if hidden() {
        return;
    }
    log_open("asked (click, file dragged on, or shortcut sheet)");
    app.state::<NotchState>().open.store(true, Ordering::SeqCst);
    emit_hover(app, true);
}

#[cfg(windows)]
fn foreground() -> isize {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize }
}

#[cfg(windows)]
fn give_focus_back(h: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
    let hwnd = HWND(h as *mut _);
    if h != 0 && unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }
}

#[cfg(windows)]
fn handle_of(w: &WebviewWindow) -> isize {
    w.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

// On macOS the "handle" is the app's process id: focus goes back to an app.
#[cfg(target_os = "macos")]
fn handle_of(_w: &WebviewWindow) -> isize {
    std::process::id() as isize
}

#[cfg(target_os = "macos")]
fn foreground() -> isize {
    crate::system::macos::frontmost_pid() as isize
}

#[cfg(target_os = "macos")]
fn give_focus_back(pid: isize) {
    crate::system::macos::activate_pid(pid as i32);
}

// On Linux the handle is the X11 window that had the keyboard; Aru's own
// windows read as 0, so they never count as "the previous app".
#[cfg(target_os = "linux")]
fn handle_of(_w: &WebviewWindow) -> isize {
    0
}

#[cfg(target_os = "linux")]
fn foreground() -> isize {
    if crate::linux_notch::on_its_own() {
        crate::system::linux::focus_not_ours() as isize
    } else {
        crate::system::linux::active_window_not_ours() as isize
    }
}

#[cfg(target_os = "linux")]
fn give_focus_back(win: isize) {
    if crate::linux_notch::on_its_own() {
        // The window manager never knew the keyboard was away.
        crate::system::linux::focus(win as u32);
    } else {
        crate::system::linux::activate_window(win as u32);
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn handle_of(_w: &WebviewWindow) -> isize {
    0
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn foreground() -> isize {
    0
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn give_focus_back(_h: isize) {}

/// The global shortcut: open the command bar, or close it if it's open.
pub fn command_toggle(app: &AppHandle) {
    if app.state::<NotchState>().command.load(Ordering::SeqCst) {
        command_close(app, true);
    } else {
        command_open(app);
    }
}

/// Open the board as a search box and give it the keyboard.
pub fn command_open(app: &AppHandle) {
    if hidden() {
        return;
    }
    let Some(w) = app.get_webview_window(LABEL) else { return };
    let st = app.state::<NotchState>();
    if st.drag.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    let prev = foreground();
    let own = handle_of(&w);
    if prev != own {
        *st.prev_focus.lock().unwrap_or_else(|e| e.into_inner()) = prev;
    }
    st.command.store(true, Ordering::SeqCst);
    st.open.store(true, Ordering::SeqCst);
    // Following the mouse, the bar opens where you are, not a second later.
    let elsewhere = saved(app, screens::KEY) == screens::MOUSE && home_screen(app, &screens::list(&w)).map(|s| s.id) != placed(app).map(|p| p.screen.id);
    if elsewhere || !w.is_visible().unwrap_or(false) {
        let _ = place(app);
    }
    take_clicks(&w);
    raise(&w);
    take_keyboard(&w);
    keep_out_of_alt_tab(&w);
    let _ = app.emit_to(LABEL, "notch:command", true);
}

/// Close the command bar. `refocus`: hand the keyboard back to the window
/// that had it (not when the user clicked somewhere else to close it).
pub fn command_close(app: &AppHandle, refocus: bool) {
    let st = app.state::<NotchState>();
    if !st.command.swap(false, Ordering::SeqCst) {
        return;
    }
    st.open.store(false, Ordering::SeqCst);
    st.reset.store(true, Ordering::SeqCst);
    st.typing.store(false, Ordering::SeqCst); // `refocus` decides here
    if let Some(w) = app.get_webview_window(LABEL) {
        pass_through(app, &w);
    }
    let _ = app.emit_to(LABEL, "notch:command", false);
    emit_hover(app, false);
    let prev = std::mem::take(&mut *st.prev_focus.lock().unwrap_or_else(|e| e.into_inner()));
    if refocus {
        hand_back(app, prev);
    }
}

/// Fold the open board away without waiting for the pointer to leave it: the
/// user just went to another window from it.
pub fn fold(app: &AppHandle) {
    let st = app.state::<NotchState>();
    if st.command.load(Ordering::SeqCst) || !st.open.swap(false, Ordering::SeqCst) {
        return;
    }
    st.reset.store(true, Ordering::SeqCst);
    // The keyboard goes to the window that was just shown.
    st.typing.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(LABEL) {
        pass_through(app, &w);
    }
    emit_hover(app, false);
}

/// Cursor poll. Emits `notch:hover` (bool): true once the pointer has rested
/// on the visible area for `DWELL` with no button held, false when it leaves
/// (debounced, so moving from the pill into the opening board doesn't
/// flicker). While a drag is on, it moves the window with the cursor instead.
/// How long the notch must sit untouched before its page is asked to use
/// less memory.
const TRIM_AFTER: Duration = Duration::from_secs(30);

/// Ask WebView2 to keep the notch page small ("low" memory target: it trims
/// caches and lets idle memory be paged out) while the pill is just sitting
/// there, and back to normal when the pointer heads for it. Windows only;
/// WKWebView and WebKitGTK have no equivalent switch.
#[cfg(windows)]
pub fn webview_memory_low(w: &WebviewWindow, low: bool) {
    let _ = w.with_webview(move |wv| {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        use windows::core::Interface;
        // SAFETY: plain COM calls on the live controller, on the UI thread
        // (with_webview runs the closure there).
        unsafe {
            let Ok(core) = wv.controller().CoreWebView2() else { return };
            let Ok(core19) = core.cast::<ICoreWebView2_19>() else { return };
            let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            let _ = core19.SetMemoryUsageTargetLevel(level);
        }
    });
}

#[cfg(not(windows))]
pub fn webview_memory_low(_w: &WebviewWindow, _low: bool) {}

/// While the notch sits idle, hand the memory nobody is touching back to
/// Windows: its WebView2 processes' working sets (browser, GPU, renderer,
/// utilities). Nothing is freed or lost; pages come back the moment they're
/// used. On a real GPU the WebView2 GPU process alone holds 15-20 MB that only
/// the open board needs.
///
/// Once per quiet spell, and never aru.exe itself. From 0.3.6 to 0.3.18 this
/// also emptied aru.exe, every 10 minutes: the main thread then had to read
/// its own code and data back, from disk when the PC is short of memory (as
/// it often is just after waking), before it could answer anything.
#[cfg(windows)]
pub fn trim_idle_memory(w: &WebviewWindow) {
    let _ = w.with_webview(|wv| {
        // SAFETY: plain COM getters on the live controller, on the UI thread.
        let browser = unsafe {
            wv.controller().CoreWebView2().ok().and_then(|c| {
                let mut pid = 0u32;
                c.BrowserProcessId(&mut pid).ok().map(|_| pid)
            })
        };
        if let Some(pid) = browser.filter(|p| *p != 0) {
            std::thread::spawn(move || crate::life::guarded(|| trim_tree(pid)));
        }
    });
}

#[cfg(not(windows))]
pub fn trim_idle_memory(_w: &WebviewWindow) {}

#[cfg(windows)]
fn trim_tree(browser: u32) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, SetProcessWorkingSetSize, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    // The WebView2 browser process and everything under it.
    let mut pids = vec![browser];
    let mut i = 0;
    while i < pids.len() {
        let parent = pids[i];
        for (pid, p) in sys.processes() {
            let pid = pid.as_u32();
            if p.parent().map(|x| x.as_u32()) == Some(parent) && !pids.contains(&pid) {
                pids.push(pid);
            }
        }
        i += 1;
    }
    for pid in pids {
        // SAFETY: a handle we open and close here; (-1, -1) asks Windows to
        // trim the working set as far as it can.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let _ = SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
                let _ = CloseHandle(h);
            }
        }
    }
}

/// The notch's window handle, kept by `lift::install` (0 before that).
#[cfg(windows)]
fn notch_handle() -> Option<windows::Win32::Foundation::HWND> {
    let h = lift::NOTCH.load(std::sync::atomic::Ordering::Relaxed);
    (h != 0).then_some(windows::Win32::Foundation::HWND(h as *mut _))
}

/// Whether the notch is on screen. The hover loop asks this and `whereabouts`
/// up to 33 times a second, all day, so on Windows both ask Windows itself:
/// Tauri's own versions make the main thread wake up and answer each time.
fn on_show(w: &WebviewWindow) -> bool {
    if hidden() {
        return false;
    }
    #[cfg(windows)]
    if let Some(h) = notch_handle() {
        // SAFETY: a query; a dead handle only answers no.
        return unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(h) }.as_bool();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = w;
        crate::linux_notch::on_show()
    }
    #[cfg(not(target_os = "linux"))]
    w.is_visible().unwrap_or(false)
}

/// The pointer, the notch window's corner (both in units, see `screens`) and
/// how many units a CSS px is there.
fn whereabouts(app: &AppHandle, w: &WebviewWindow) -> Option<(PhysicalPosition<f64>, PhysicalPosition<i32>, f64)> {
    #[cfg(windows)]
    if let Some(h) = notch_handle() {
        use windows::Win32::Foundation::{POINT, RECT};
        use windows::Win32::UI::HiDpi::GetDpiForWindow;
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};
        let (mut p, mut r) = (POINT::default(), RECT::default());
        // SAFETY: queries that write into local structs.
        let dpi = unsafe {
            GetCursorPos(&mut p).ok()?;
            GetWindowRect(h, &mut r).ok()?;
            GetDpiForWindow(h)
        };
        return (dpi != 0).then(|| (PhysicalPosition::new(p.x as f64, p.y as f64), PhysicalPosition::new(r.left, r.top), dpi as f64 / 96.0));
    }
    #[cfg(target_os = "macos")]
    {
        // tao gives the window's corner in the pixels of the screen it's on.
        let (x, y) = pointer(app)?;
        let at = w.outer_position().ok()?.to_logical::<f64>(w.scale_factor().ok()?);
        Some((PhysicalPosition::new(x as f64, y as f64), PhysicalPosition::new(at.x.round() as i32, at.y.round() as i32), 1.0))
    }
    #[cfg(target_os = "linux")]
    {
        // Asked from X11 directly: Tauri's answers wake the main thread, and
        // on Wayland they say the pointer is still where it left the notch.
        use crate::system::linux::{corner, pointer, Pointer};
        let _ = (app, w);
        let (left, top) = corner(crate::linux_notch::xid()?)?;
        let (x, y) = match pointer()? {
            Pointer::At(x, y) => (x, y),
            Pointer::Elsewhere => (left - 100_000, top + 100_000),
        };
        Some((PhysicalPosition::new(x as f64, y as f64), PhysicalPosition::new(left, top), crate::linux_notch::scale() * crate::linux_notch::text_scale()))
    }
    #[cfg(windows)]
    Some((app.cursor_position().ok()?, w.outer_position().ok()?, w.scale_factor().ok()?))
}

/// How long until the hover loop looks at the pointer again. `resting`: no
/// key or mouse has been touched for a minute, so the pointer isn't going
/// anywhere, not even when it was left right beside the pill.
fn look_again(dragging: bool, folded: bool, far: bool, resting: bool) -> Duration {
    Duration::from_millis(match (dragging, folded) {
        (true, _) => 8,
        (_, true) if resting => 200,
        (_, true) if far => 90,
        _ => 30,
    })
}

pub fn start_hover_loop(app: AppHandle) {
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window(LABEL) {
        lift::install(&w);
    }
    std::thread::spawn(move || {
        let st = app.state::<NotchState>();
        // The pointer is over the visible area (window takes clicks).
        let mut inside = false;
        let mut intent = Intent::default();
        let mut left_at: Option<Instant> = None;
        // Where the cursor was on the last tick (physical px).
        let mut last_cur: Option<(f64, f64)> = None;
        // After a drop, don't open until the pointer leaves and comes back.
        let mut hold = false;
        // Click-to-open mode, read when the pointer arrives; and whether the
        // page is showing its "click me" nudge.
        let mut click_only = false;
        let mut nudging = false;
        // Over a full-screen app the pill needs a click too: a mouse on its way
        // to a player's or a game's own controls shouldn't drop the board on it.
        // Moving away still folds the board, or the click to do so would pause the film.
        let mut needs_click = false;
        // The primary button on the last tick, to spot a fresh press.
        let mut was_down = false;
        // The pointer is nowhere near the notch: look less often.
        let mut far = false;
        // Screen checks (monitor changes, full-screen apps) run about once a second.
        let mut last_check = Instant::now();
        let mut fullscreen = false;
        let mut strays = 0;
        let mut lifts = 0;
        let mut resting = false;
        let mut last_rest = Instant::now();
        // The page's memory is trimmed while nobody is near the notch.
        let mut last_active = Instant::now();
        let mut trimmed = false;
        // Reloads of a page that stopped answering, spaced out (see RELOAD_GAP).
        let mut last_reload: Option<Instant> = None;
        let mut reload_gap = RELOAD_GAP;
        // Already logged that a stalled main thread is holding up the page's answer.
        let mut spared = false;
        #[cfg(target_os = "linux")]
        let mut composited = crate::linux_notch::composited();
        #[cfg(target_os = "linux")]
        let mut last_pass: Option<(Rect, bool)> = None;
        // The board may open without the pointer ever entering (open_now from a
        // click, a drop or the shortcut sheet); refresh the mode on that edge.
        let mut was_open = false;
        loop {
            // A panic in one tick is logged and the loop carries on.
            crate::life::guarded(|| {
                let drag = *st.drag.lock().unwrap_or_else(|e| e.into_inner());
                let folded = !st.open.load(Ordering::SeqCst) && !st.command.load(Ordering::SeqCst);
                std::thread::sleep(look_again(drag.is_some(), folded, far, resting && !inside));
                let Some(w) = app.get_webview_window(LABEL) else { return };
                if !on_show(&w) {
                    far = true;
                    #[cfg(target_os = "linux")]
                    crate::system::hyprland::forget_pointer();
                    // A pending open/close must not age while the notch is hidden:
                    // showing it again would otherwise look like a stuck page.
                    if let Ok(mut wait) = st.ack_wait.lock() {
                        if wait.is_some() {
                            *wait = Some(Instant::now());
                        }
                    }
                    return;
                }
                let open = st.open.load(Ordering::SeqCst);
                if open && !was_open {
                    click_only = click_to_open(&app);
                }
                was_open = open;
                if drag.is_none() && last_check.elapsed() >= Duration::from_millis(1000) {
                    last_check = Instant::now();
                    #[cfg(target_os = "linux")]
                    {
                        composited = crate::linux_notch::composited();
                    }
                    check_screen(&app, &w, inside, &mut fullscreen, &mut strays, &mut lifts);
                }
                // Linux may have to start a program to ask, so not every second there.
                let gap = if resting && !cfg!(target_os = "linux") { 1 } else { 5 };
                if last_rest.elapsed() >= Duration::from_secs(gap) || (resting && inside) {
                    last_rest = Instant::now();
                    let now = !inside && crate::system::screentime::idle_secs() >= REST_AFTER_SECS;
                    if now != resting {
                        resting = now;
                        let _ = app.emit_to(LABEL, "notch:resting", now);
                    }
                }
                // Back to normal as soon as the pointer comes near (before the
                // board opens); trimmed after a quiet spell with it closed.
                let active = inside || !far || st.open.load(Ordering::SeqCst) || st.command.load(Ordering::SeqCst) || drag.is_some();
                if active {
                    last_active = Instant::now();
                    if trimmed {
                        trimmed = false;
                        webview_memory_low(&w, false);
                    }
                } else if !trimmed && last_active.elapsed() >= TRIM_AFTER {
                    trimmed = true;
                    webview_memory_low(&w, true);
                    trim_idle_memory(&w);
                }
                let Some((cur, pos, scale)) = whereabouts(&app, &w) else {
                    return;
                };
                if let Some(d) = drag {
                    if primary_button_down() {
                        let over = {
                            let list = st.drag_screens.lock().unwrap_or_else(|e| e.into_inner());
                            drag_across(&d, cur.x as i32, cur.y as i32, &list, zoom_of(&app))
                        };
                        if let Some((next, (win, high))) = over {
                            *st.drag.lock().unwrap_or_else(|e| e.into_inner()) = Some(next);
                            let _ = move_to(&w, drag_centre(cur.x as i32, &next) - next.half, next.mon_y);
                            resize(&w, win, high);
                            return;
                        }
                        let x = drag_centre(cur.x as i32, &d) - d.half;
                        if (x, d.mon_y) != (pos.x, pos.y) {
                            let _ = move_to(&w, x, d.mon_y);
                            // The UI swings the sign by how fast this changes.
                            let _ = app.emit_to(LABEL, "notch:drag", x as f64 / scale);
                        }
                    } else {
                        *st.drag.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        drag_end(&app, d, cur.x as i32);
                        hold = true;
                    }
                    return;
                }
                let down = primary_button_down();
                let pressed = outside_press(down, was_down);
                was_down = down;
                if !down {
                    // Let go (or the page never said so): leaving counts again.
                    st.arranging.store(false, Ordering::SeqCst);
                }
                let moved = last_cur.is_none_or(|(x, y)| (x - cur.x).abs() + (y - cur.y).abs() >= 1.0);
                last_cur = Some((cur.x, cur.y));
                // Somebody is back. Don't wait for the next idle check: a press
                // that comes before a look at the pill would go through it.
                if moved && resting {
                    resting = false;
                    last_rest = Instant::now();
                    let _ = app.emit_to(LABEL, "notch:resting", false);
                }
                if st.reset.swap(false, Ordering::SeqCst) {
                    inside = false;
                    nudging = false;
                    #[cfg(windows)]
                    lift::INSIDE.store(false, Ordering::Relaxed);
                    intent.leave();
                    intent.closed(Instant::now());
                    left_at = None;
                }
                // The page never answered an open/close: it's stuck (its
                // board could be frozen on screen, it can't be dragged).
                // Reload it; it comes back as the plain pill.
                let waited = st.ack_wait.lock().unwrap_or_else(|e| e.into_inner()).map(|t| t.elapsed());
                let overdue = waited.is_some_and(|w| should_reload(w, last_reload.map(|t| t.elapsed()), reload_gap));
                // The page's answer comes in through the main thread. While
                // that is stalled a healthy page looks stuck too, and a
                // reload would only throw away what it has loaded.
                let stalled = overdue && crate::hang::stalled();
                if stalled && !spared {
                    crate::life::log(&format!("notch: no answer from the page for {} s, but the main thread is stalled: not reloading it (panel: {})", waited.unwrap_or_default().as_secs(), panel_name(&st)));
                }
                spared = stalled;
                let stuck = overdue && !stalled;
                if st.answered.swap(false, Ordering::SeqCst) {
                    // The page answers again: back to the short gap.
                    last_reload = None;
                    reload_gap = RELOAD_GAP;
                }
                if stuck {
                    if last_reload.is_some() {
                        reload_gap = (reload_gap * 2).min(RELOAD_GAP_MAX);
                    }
                    last_reload = Some(Instant::now());
                    crate::life::log(&format!("notch: page didn't answer for {} s, reloading it (panel: {}; next reload no sooner than {} s)", waited.unwrap_or_default().as_secs(), panel_name(&st), reload_gap.as_secs()));
                    *st.ack_wait.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    *st.hit.lock().unwrap_or_else(|e| e.into_inner()) = PILL_HIT;
                    st.open.store(false, Ordering::SeqCst);
                    st.command.store(false, Ordering::SeqCst);
                    inside = false;
                    nudging = false;
                    #[cfg(windows)]
                    lift::INSIDE.store(false, Ordering::Relaxed);
                    intent.leave();
                    intent.closed(Instant::now());
                    left_at = None;
                    pass_through(&app, &w);
                    let _ = w.reload();
                    return;
                }
                // Linux: the clickable area is the visible one, whatever its size,
                // and so is the window's outline when there is no compositor.
                #[cfg(target_os = "linux")]
                {
                    let look = (*st.hit.lock().unwrap_or_else(|e| e.into_inner()), composited);
                    if last_pass != Some(look) {
                        last_pass = Some(look);
                        pass_through(&app, &w);
                    }
                    if crate::system::hyprland::here() {
                        let z = zoom_of(&app) * scale;
                        let over = look.0.contains((cur.x - pos.x as f64) / z, (cur.y - pos.y as f64) / z, 6.0);
                        let anew = crate::system::hyprland::take_pointer(over || crate::linux_notch::holds_keys() || st.command.load(Ordering::SeqCst));
                        if anew {
                            // Hyprland pushed it aside: put it back at once.
                            last_check = last_check.checked_sub(Duration::from_secs(1)).unwrap_or(last_check);
                        }
                    }
                }
                // Someone is taking a screenshot, maybe of the notch: no
                // folding, opening or lifting until they're done.
                if snipping() {
                    left_at = None;
                    return;
                }
                // The command bar keeps the board open and clickable until
                // it closes itself (Esc, a pick, or a click elsewhere).
                if st.command.load(Ordering::SeqCst) {
                    // On its own, the notch isn't told the keyboard went away.
                    #[cfg(target_os = "linux")]
                    if pressed && crate::linux_notch::on_its_own() {
                        let z = zoom_of(&app) * scale;
                        let rect = *st.hit.lock().unwrap_or_else(|e| e.into_inner());
                        if !rect.contains((cur.x - pos.x as f64) / z, (cur.y - pos.y as f64) / z, 6.0) {
                            command_close(&app, true);
                        }
                    }
                    return;
                }
                // Hit rect is in the page's CSS px: undo DPI and notch zoom.
                let z = zoom_of(&app);
                let lx = (cur.x - pos.x as f64) / scale / z;
                let ly = (cur.y - pos.y as f64) / scale / z;
                let rect = *st.hit.lock().unwrap_or_else(|e| e.into_inner());
                let now_in = rect.contains(lx, ly, if inside { 6.0 } else { 0.0 });
                // 120 px around the visible area counts as near: from there
                // the pointer can't reach it within one slow tick.
                far = !inside && !rect.contains(lx, ly, 120.0);
                let now = Instant::now();
                if now_in {
                    left_at = None;
                    if !inside {
                        inside = true;
                        #[cfg(windows)]
                        lift::INSIDE.store(true, Ordering::Relaxed);
                        intent.enter(now, lx, ly, moved);
                        take_clicks(&w);
                        keep_out_of_alt_tab(&w);
                        raise(&w);
                        click_only = click_to_open(&app);
                        needs_click = click_only || (fullscreen && stays_over_fullscreen(&app));
                        if needs_click && !hold && !st.open.load(Ordering::SeqCst) && moved {
                            nudging = true;
                            nudge(&app, true);
                        }
                    } else {
                        intent.at(now, lx, ly);
                        if covered_at(&w, cur.x, cur.y) {
                            // Another always-on-top app came up over the pill
                            // since: lift the notch again before the press lands.
                            raise(&w);
                        }
                    }
                    if down {
                        // A press (maybe the start of a drag) restarts the wait.
                        intent.press(now);
                    } else if !hold && hover_opens(needs_click, st.open.load(Ordering::SeqCst)) && intent.should_open(now) {
                        st.open.store(true, Ordering::SeqCst);
                        log_open(&format!(
                            "hover at {:.0},{:.0} (page {lx:.0},{ly:.0}), area {:.0},{:.0} {:.0}x{:.0}, window {},{} scale {scale} zoom {z}",
                            cur.x, cur.y, rect.x, rect.y, rect.w, rect.h, pos.x, pos.y
                        ));
                        emit_hover(&app, true);
                    }
                } else if !inside && click_only && st.open.load(Ordering::SeqCst) && !st.held.load(Ordering::SeqCst) {
                    // Click-to-open: the board stays put while the pointer is
                    // elsewhere, and folds away on a click outside it.
                    left_at = None;
                    if pressed && st.open.swap(false, Ordering::SeqCst) {
                        crate::life::log("notch: click outside the board, closing it");
                        intent.closed(now);
                        pass_through(&app, &w);
                        emit_hover(&app, false);
                    }
                } else if !inside {
                    // Opened without the pointer ever coming over it (a file
                    // dragged past, a click that landed as the board moved):
                    // nothing would ever close it. Fold it away once the
                    // pointer has stayed elsewhere for a moment.
                    let stray = st.open.load(Ordering::SeqCst) && !st.held.load(Ordering::SeqCst) && !st.carrying.load(Ordering::SeqCst);
                    if !stray {
                        left_at = None;
                    } else if now.saturating_duration_since(*left_at.get_or_insert(now)) >= STRAY_CLOSE {
                        left_at = None;
                        if st.open.swap(false, Ordering::SeqCst) {
                            crate::life::log("notch: open with the pointer away, closing it");
                            intent.closed(now);
                            pass_through(&app, &w);
                            emit_hover(&app, false);
                        }
                    }
                } else if st.arranging.load(Ordering::SeqCst) {
                    left_at = None;
                } else {
                    let t = *left_at.get_or_insert(now);
                    if t.elapsed() >= Duration::from_millis(280) {
                        inside = false;
                        #[cfg(windows)]
                        lift::INSIDE.store(false, Ordering::Relaxed);
                        hold = false;
                        intent.leave();
                        left_at = None;
                        if std::mem::take(&mut nudging) {
                            nudge(&app, false);
                        }
                        pass_through(&app, &w);
                        keep_out_of_alt_tab(&w);
                        if leave_closes(click_only) && !st.carrying.load(Ordering::SeqCst) && st.open.swap(false, Ordering::SeqCst) {
                            intent.closed(now);
                            emit_hover(&app, false);
                        }
                    }
                }
            });
        }
    });
}

/// How often in a row the notch is put back when something else keeps moving
/// it, before leaving it there.
const PUT_BACK: u32 = 3;

/// How many times the notch is lifted over one full-screen app that keeps
/// going above it, before letting it win: taking turns would flicker.
const LIFTS: u32 = 5;

/// Once a second: move the notch if it belongs somewhere else now (screens
/// changed, or it follows the mouse to another one), put it back if the
/// system moved it, and tuck it away (or keep it on top, if asked to) while a
/// full-screen app is in front on its screen.
fn check_screen(app: &AppHandle, w: &WebviewWindow, inside: bool, fullscreen: &mut bool, strays: &mut u32, lifts: &mut u32) {
    if snipping() {
        return;
    }
    let st = app.state::<NotchState>();
    let Some(scr) = home_screen(app, &screens::list(w)) else { return };
    let Some(was) = placed(app) else { return };
    let busy = inside || st.command.load(Ordering::SeqCst) || st.open.load(Ordering::SeqCst);
    let changed = scr != was.screen;
    if !busy {
        // Unplugging a screen makes Windows and macOS push its windows onto
        // another one, and a scale change can land after the notch was placed.
        let moved = !changed && whereabouts(app, w).is_some_and(|(_, pos, unit)| strayed(&was, (pos.x, pos.y), unit));
        *strays = if moved { *strays + 1 } else { 0 };
        if changed || (moved && *strays <= PUT_BACK) {
            // The mouse going back and forth isn't worth a line each time.
            if moved || saved(app, screens::KEY) != screens::MOUSE {
                crate::life::log(&format!("notch: {} {:?} x{} -> {:?} x{}, placing again", if moved { "moved from" } else { "screen changed" }, was.screen.area, was.screen.scale, scr.area, scr.scale));
            }
            if let Err(e) = place(app) {
                crate::life::log(&format!("notch: place failed: {e}"));
            }
        }
    }
    let on = placed(app).map_or(scr.area, |p| p.screen.area);
    let now = !st.command.load(Ordering::SeqCst) && fullscreen_app(on);
    if now != *fullscreen {
        *fullscreen = now;
        *lifts = 0;
        let _ = app.emit_to(LABEL, "notch:fullscreen", now);
    }
    #[cfg(target_os = "linux")]
    {
        let over = stays_over_fullscreen(app);
        // Not while it's in use: it would lose the keyboard.
        if !busy {
            crate::linux_notch::stand_over(w, now && over);
        }
        if !now || over {
            crate::linux_notch::stay_on_top();
        }
    }
    if now && *lifts < LIFTS && stays_over_fullscreen(app) && under_front_app(w) {
        *lifts += 1;
        raise(w);
    }
}

/// Whether the window isn't where it was placed, or still has another
/// screen's scale. On Linux only for Hyprland, which pushes new windows onto
/// the screen whole: window managers there may shift a window for good
/// reasons and report it differently.
fn strayed(p: &Placed, at: (i32, i32), unit: f64) -> bool {
    let moved = (at.0 - p.spot.0).abs() > 2 || (at.1 - p.spot.1).abs() > 2;
    #[cfg(target_os = "linux")]
    let away = moved && unit > 0.0 && crate::system::hyprland::here();
    #[cfg(not(target_os = "linux"))]
    let away = moved || (unit - p.screen.unit()).abs() > 0.01;
    away
}

#[derive(Serialize, Clone, Debug)]
pub struct Alert {
    pub kind: String,
    pub title: String,
    pub body: String,
    pub art: Option<String>,
    /// The app another app's notification came from.
    pub from: Option<String>,
    /// What it is about. A newer alert about the same thing takes its place.
    pub about: Option<String>,
}

/// Whether an alert type is switched on (Settings, Alerts). They all start on.
pub fn alert_on(app: &AppHandle, kind: &str) -> bool {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    crate::db::get_setting(&db, &format!("alert.{kind}")).as_deref() != Some("0")
}

/// Show a short alert in the pill (if that alert type is switched on).
pub fn alert(app: &AppHandle, kind: &str, title: impl Into<String>, body: impl Into<String>, art: Option<String>) {
    alert_from(app, kind, title, body, art, None);
}

pub fn alert_from(app: &AppHandle, kind: &str, title: impl Into<String>, body: impl Into<String>, art: Option<String>, from: Option<String>) {
    show_alert(app, Alert { kind: kind.into(), title: title.into(), body: body.into(), art, from, about: None });
}

pub fn alert_about(app: &AppHandle, kind: &str, title: impl Into<String>, body: impl Into<String>, about: String) {
    show_alert(app, Alert { kind: kind.into(), title: title.into(), body: body.into(), art: None, from: None, about: Some(about) });
}

fn remember_alert(waiting: &mut Vec<Alert>, mut alert: Alert) {
    alert.art = None;
    if alert.about.is_some() {
        waiting.retain(|old| old.about != alert.about);
    }
    waiting.insert(0, alert);
    waiting.truncate(50);
}

fn show_alert(app: &AppHandle, a: Alert) {
    if !alert_on(app, &a.kind) {
        return;
    }
    if hidden() {
        let state = app.state::<NotchState>();
        remember_alert(&mut state.waiting.lock().unwrap_or_else(|e| e.into_inner()), a);
        let _ = app.emit_to(crate::MAIN, "alerts:waiting", ());
    } else {
        if let Some(w) = app.get_webview_window(LABEL) {
            raise(&w);
        }
        let _ = app.emit_to(LABEL, "notch:alert", a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_screenshot_app() {
        assert!(takes_pictures("snippingtool.exe") && takes_pictures("screenclippinghost.exe"));
        assert!(!takes_pictures("vlc.exe") && !takes_pictures("explorer.exe"));
    }

    #[test]
    fn hidden_alerts_wait_in_the_main_window_without_album_art() {
        let mut waiting = Vec::new();
        for kind in ["agent-ask", "media"] {
            remember_alert(&mut waiting, Alert {
                kind: kind.into(), title: kind.into(), body: String::new(),
                art: Some("cover".into()), from: None, about: None,
            });
        }
        assert!(waiting[0].art.is_none());
        assert_eq!(waiting[1].kind, "agent-ask");
    }

    #[test]
    fn shortcut_toggles_and_reopening_restores_the_notch() {
        let hidden = AtomicBool::new(false);
        assert!(change_hidden(&hidden, true));
        assert!(!change_hidden(&hidden, true));
        assert!(change_hidden(&hidden, true));
        change_hidden(&hidden, false);
        assert!(!hidden.load(Ordering::SeqCst));
    }

    #[test]
    fn hover_intent_needs_a_rest() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        // Sweeping across the pill (moving 10 px a tick) never opens.
        let mut i = Intent::default();
        i.enter(t0, 0.0, 10.0, true);
        for k in 1..40u64 {
            i.at(ms(k * 30), k as f64 * 10.0, 10.0);
            assert!(!i.should_open(ms(k * 30)), "opened while sweeping at tick {k}");
        }
        // Stopping on it opens once DWELL and REST have both passed.
        let mut i = Intent::default();
        i.enter(t0, 50.0, 10.0, true);
        i.at(ms(150), 52.0, 11.0);
        assert!(!i.should_open(ms(150)));
        assert!(!i.should_open(ms(299)));
        assert!(i.should_open(ms(300)));
        // Moving on resets the rest clock.
        i.at(ms(310), 90.0, 10.0);
        assert!(!i.should_open(ms(400)));
        assert!(i.should_open(ms(510)));
    }

    #[test]
    fn hover_intent_ignores_the_notch_growing_under_a_still_pointer() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut i = Intent::default();
        // An alert dropped down under the pointer: no open, however long.
        i.enter(t0, 100.0, 40.0, false);
        i.at(ms(2000), 101.0, 40.0);
        assert!(!i.should_open(ms(2000)));
        // Once the person moves to it and stops, it opens.
        i.at(ms(2010), 120.0, 30.0);
        assert!(!i.should_open(ms(2100)));
        assert!(i.should_open(ms(2210)));
    }

    #[test]
    fn hover_intent_waits_after_closing() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut i = Intent::default();
        i.closed(t0);
        i.leave();
        i.enter(ms(10), 50.0, 10.0, true);
        assert!(!i.should_open(ms(500)));
        assert!(i.should_open(ms(800)));
    }

    #[test]
    fn hit_test_with_padding() {
        let r = Rect { x: 100.0, y: 0.0, w: 200.0, h: 30.0 };
        assert!(r.contains(150.0, 10.0, 0.0));
        assert!(!r.contains(99.0, 10.0, 0.0));
        assert!(r.contains(97.0, 10.0, 6.0));
        assert!(!r.contains(150.0, 40.0, 6.0));
        let empty = Rect::default();
        assert!(!empty.contains(0.0, 0.0, 6.0));
    }

    #[test]
    fn notch_stays_on_screen() {
        assert_eq!(anchor(None, None), 0.25);
        assert_eq!(anchor(None, Some("center")), 0.5);
        // a dragged spot wins over the named one, and stays in range
        assert_eq!(anchor(Some("0.62"), Some("left")), 0.62);
        assert_eq!(anchor(Some("1.7"), None), 1.0);
        assert_eq!(anchor(Some(""), Some("right")), 0.75);
        // a 1480 px window centred on the pill: pill at 480 on a 1920 screen
        assert_eq!(window_x(0, 1920, 1480, 240, 0.25), 480 - 740);
        // the pill never leaves the screen, even at the very edge
        assert_eq!(window_x(0, 1920, 1480, 240, 0.0), 120 - 740);
        assert_eq!(window_x(0, 1920, 1480, 240, 1.0), 1800 - 740);
        // second monitor offset
        assert_eq!(window_x(1920, 1920, 1480, 240, 0.5), 2880 - 740);
    }

    #[test]
    fn dropped_pill_opens_the_way_that_fits() {
        let side = |c| side_for(c, 0, 1920, 820, 240);
        assert_eq!(side(300), "left");
        assert_eq!(side(960), "center");
        assert_eq!(side(1700), "right");
        // on a narrow screen, left would run off the right edge: centre fits
        assert_eq!(side_for(420, 0, 1100, 820, 240), "center");
        // and if nothing fits, centre
        assert_eq!(side_for(300, 0, 600, 820, 240), "center");
    }

    #[test]
    fn pill_keeps_clear_of_the_camera_notch() {
        let notch = Some((0.45, 0.55));
        // no notch, or clear of it: unchanged
        assert_eq!(avoid_notch(0.5, 0.05, None, 0.0), 0.5);
        assert_eq!(avoid_notch(0.3, 0.05, notch, 0.0), 0.3);
        assert_eq!(avoid_notch(0.7, 0.05, notch, 0.0), 0.7);
        // on it: to the nearer side (the middle goes right)
        assert!((avoid_notch(0.47, 0.05, notch, 0.01) - 0.39).abs() < 1e-9);
        assert!((avoid_notch(0.5, 0.05, notch, 0.01) - 0.61).abs() < 1e-9);
        // and never off the screen
        assert!((avoid_notch(0.5, 0.05, Some((0.02, 0.98)), 0.0) - 0.95).abs() < 1e-9);
    }

    #[test]
    fn full_screen_means_covering_the_whole_screen() {
        let s = (0, 0, 1920, 1080);
        assert!(covers((0, 0, 1920, 1080), s));
        // a maximised window's frame spills a few px past the edges
        assert!(covers((-8, -8, 1928, 1088), s));
        // above a visible taskbar: not full screen
        assert!(!covers((-8, -8, 1928, 1040), s));
        // on the other monitor
        assert!(!covers((1920, 0, 3840, 1080), s));
        assert!(covers((1920, 0, 3840, 1080), (1920, 0, 1920, 1080)));
        assert!(!covers((0, 0, 0, 0), (0, 0, 0, 0)));
    }

    #[test]
    fn notch_size_is_kept_sensible() {
        assert_eq!(zoom_from(None), 1.0);
        assert_eq!(zoom_from(Some("1.15")), 1.15);
        assert_eq!(zoom_from(Some("5")), 1.3);
        assert_eq!(zoom_from(Some("0.1")), 0.8);
        assert_eq!(zoom_from(Some("big")), 1.0);
        let screen = |w, h, scale| Screen { id: "x".into(), name: "x".into(), main: true, area: (0, 0, w, h), scale, camera: None };
        assert_eq!(fit_zoom(1.3, &screen(1920, 1080, 1.0), 0.5), 1.3);
        if !cfg!(target_os = "macos") {
            // The board has to fit a small screen with large text.
            let z = fit_zoom(1.0, &screen(1024, 600, 1.5), 0.25);
            assert!(1024.0 * 0.25 + 700.0 * 1.5 * z <= 1024.5 && z > 0.7, "{z}");
        }
    }

    #[test]
    fn the_pill_is_held_where_it_was_pressed() {
        assert_eq!(grip(790, 740, 240), 790, "on the pill");
        assert_eq!(grip(620, 740, 240), 620, "at its very edge");
        assert_eq!(grip(300, 740, 240), 740, "on the board's header");
    }

    #[test]
    fn dragged_pill_follows_the_cursor_on_screen() {
        let d = Drag { grab: 750, half: 740, mon_x: 0, mon_w: 1920, mon_y: 0, pill: 240 };
        // grabbed 10 px right of its centre
        assert_eq!(drag_centre(1000, &d), 990);
        assert_eq!(drag_centre(-500, &d), 120);
        assert_eq!(drag_centre(5000, &d), 1800);
    }

    #[test]
    fn a_slow_page_is_not_reloaded_over_and_over() {
        let s = Duration::from_secs;
        // A busy PC: a few seconds without an answer is not stuck.
        assert!(!should_reload(s(4), None, RELOAD_GAP));
        assert!(should_reload(s(12), None, RELOAD_GAP));
        // Just reloaded: wait out the gap before the next one.
        assert!(!should_reload(s(20), Some(s(10)), RELOAD_GAP));
        assert!(should_reload(s(20), Some(s(30)), RELOAD_GAP));
        assert!(!should_reload(s(20), Some(s(45)), s(60)));
    }

    #[test]
    fn looks_at_the_pointer_only_as_often_as_it_must() {
        let ms = |d, f, a, r| look_again(d, f, a, r).as_millis();
        assert_eq!(ms(true, true, true, true), 8, "a drag stays smooth whatever else is true");
        assert_eq!(ms(false, true, false, false), 30, "the pointer is near the pill");
        assert_eq!(ms(false, true, true, false), 90);
        assert_eq!(ms(false, true, false, true), 200, "left beside the pill, nobody there");
        assert_eq!(ms(false, false, true, true), 30, "an open board or command bar is never slowed");
    }

    #[test]
    fn click_to_open_never_opens_on_hover() {
        assert!(hover_opens(false, false));
        assert!(!hover_opens(true, false), "click mode: resting on the pill must not open the board");
        assert!(!hover_opens(false, true), "already open");
        assert!(!hover_opens(true, true));
    }

    #[test]
    fn click_mode_board_stays_until_a_click_outside() {
        assert!(leave_closes(false), "hover mode: leaving folds the board");
        assert!(!leave_closes(true), "click mode: leaving keeps it open");
        assert!(outside_press(true, false), "a fresh press closes it");
        assert!(!outside_press(true, true), "the button still held from the opening click doesn't");
        assert!(!outside_press(false, true));
        assert!(!outside_press(false, false));
    }
}
