//! macOS window plumbing for the window tools, through the Accessibility API
//! (moving and listing an app's windows; needs Aru allowed under Privacy &
//! Security > Accessibility, the same switch the font finder uses) and
//! CGWindowList (which windows are on screen, no permission needed).
//!
//! Coordinates are points with the origin at the top left of the main
//! screen, the way the Accessibility API counts them.

use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use tauri::AppHandle;

use super::geom::Rect;

type CFTypeRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct CGPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct CGSize {
    w: f64,
    h: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;
const UTF8: u32 = 0x0800_0100;
const NUMBER_I64: isize = 4;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(el: CFTypeRef, attr: CFTypeRef, out: *mut CFTypeRef) -> i32;
    fn AXUIElementSetAttributeValue(el: CFTypeRef, attr: CFTypeRef, value: CFTypeRef) -> i32;
    fn AXUIElementPerformAction(el: CFTypeRef, action: CFTypeRef) -> i32;
    fn AXUIElementSetMessagingTimeout(el: CFTypeRef, secs: f32) -> i32;
    fn AXValueCreate(kind: u32, ptr: *const c_void) -> CFTypeRef;
    fn AXValueGetValue(v: CFTypeRef, kind: u32, ptr: *mut c_void) -> u8;
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const i8, enc: u32) -> CFTypeRef;
    fn CFStringGetLength(s: CFTypeRef) -> isize;
    fn CFStringGetCString(s: CFTypeRef, buf: *mut i8, size: isize, enc: u32) -> u8;
    fn CFArrayGetCount(a: CFTypeRef) -> isize;
    fn CFArrayGetValueAtIndex(a: CFTypeRef, i: isize) -> CFTypeRef;
    fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFNumberGetValue(n: CFTypeRef, kind: isize, out: *mut c_void) -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> CFTypeRef;
    fn CGRectMakeWithDictionaryRepresentation(dict: CFTypeRef, rect: *mut CGRect) -> u8;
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
// SAFETY: CF objects used here are immutable or thread-safe AX elements.
unsafe impl Send for Cf {}

fn cfstr(s: &str) -> Cf {
    let c = CString::new(s).unwrap_or_default();
    Cf(unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) })
}

unsafe fn to_string(s: CFTypeRef) -> Option<String> {
    if s.is_null() || CFGetTypeID(s) != CFStringGetTypeID() {
        return None;
    }
    let size = CFStringGetLength(s) * 4 + 1;
    let mut buf = vec![0i8; size as usize];
    (CFStringGetCString(s, buf.as_mut_ptr(), size, UTF8) != 0).then(|| {
        std::ffi::CStr::from_ptr(buf.as_ptr())
            .to_string_lossy()
            .into_owned()
    })
}

unsafe fn dict_i64(d: CFTypeRef, key: &str) -> Option<i64> {
    let v = CFDictionaryGetValue(d, cfstr(key).0);
    if v.is_null() {
        return None;
    }
    let mut out: i64 = 0;
    (CFNumberGetValue(v, NUMBER_I64, &mut out as *mut i64 as *mut c_void) != 0).then_some(out)
}

fn attr(el: CFTypeRef, name: &str) -> Option<Cf> {
    let mut out: CFTypeRef = std::ptr::null();
    let ok = unsafe { AXUIElementCopyAttributeValue(el, cfstr(name).0, &mut out) } == 0;
    (ok && !out.is_null()).then_some(Cf(out))
}

/// Whether Aru may use the Accessibility API.
pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

fn need_access() -> String {
    "Allow Aru under System Settings > Privacy & Security > Accessibility, then try again.".into()
}

fn app_el(pid: i32) -> Cf {
    let el = Cf(unsafe { AXUIElementCreateApplication(pid) });
    unsafe {
        AXUIElementSetMessagingTimeout(el.0, 1.0);
    }
    el
}

fn windows_of(pid: i32) -> Vec<Cf> {
    let app = app_el(pid);
    let Some(arr) = attr(app.0, "AXWindows") else {
        return Vec::new();
    };
    unsafe {
        if CFGetTypeID(arr.0) != CFArrayGetTypeID() {
            return Vec::new();
        }
        (0..CFArrayGetCount(arr.0))
            .map(|i| Cf(CFRetain(CFArrayGetValueAtIndex(arr.0, i))))
            .collect()
    }
}

fn frame_of(win: CFTypeRef) -> Option<Rect> {
    let pos = attr(win, "AXPosition")?;
    let size = attr(win, "AXSize")?;
    let mut p = CGPoint::default();
    let mut s = CGSize::default();
    unsafe {
        if AXValueGetValue(pos.0, AX_POINT, &mut p as *mut CGPoint as *mut c_void) == 0
            || AXValueGetValue(size.0, AX_SIZE, &mut s as *mut CGSize as *mut c_void) == 0
        {
            return None;
        }
    }
    Some(Rect {
        x: p.x.round() as i32,
        y: p.y.round() as i32,
        w: s.w.round() as i32,
        h: s.h.round() as i32,
    })
}

fn set_frame(win: CFTypeRef, r: &Rect) -> bool {
    let p = CGPoint {
        x: r.x as f64,
        y: r.y as f64,
    };
    let s = CGSize {
        w: r.w as f64,
        h: r.h as f64,
    };
    unsafe {
        let pv = Cf(AXValueCreate(
            AX_POINT,
            &p as *const CGPoint as *const c_void,
        ));
        let sv = Cf(AXValueCreate(AX_SIZE, &s as *const CGSize as *const c_void));
        // Size, move, size again: a window that couldn't grow before it moved
        // (the screen edge was in the way) gets its size on the second go.
        let _ = AXUIElementSetAttributeValue(win, cfstr("AXSize").0, sv.0);
        let moved = AXUIElementSetAttributeValue(win, cfstr("AXPosition").0, pv.0) == 0;
        let sized = AXUIElementSetAttributeValue(win, cfstr("AXSize").0, sv.0) == 0;
        moved || sized
    }
}

fn focused_window(pid: i32) -> Option<Cf> {
    let app = app_el(pid);
    attr(app.0, "AXFocusedWindow")
        .or_else(|| attr(app.0, "AXMainWindow"))
        .or_else(|| windows_of(pid).into_iter().next())
}

// --------------------------------------------------------------- tracking

static APP: OnceLock<AppHandle> = OnceLock::new();
static LAST_PID: AtomicI32 = AtomicI32::new(0);
static SCREENS: Mutex<Vec<Rect>> = Mutex::new(Vec::new());

/// Remember the last app in front that isn't Aru (clicking the notch makes
/// Aru frontmost), and keep the screen list fresh.
pub fn start_tracking(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("aru-wk-front".into())
        .spawn(|| {
            let me = std::process::id() as i32;
            let mut tick = 0u32;
            loop {
                let pid = crate::system::macos::frontmost_pid();
                if pid > 0 && pid != me {
                    LAST_PID.store(pid, Ordering::SeqCst);
                }
                if tick.is_multiple_of(10) {
                    refresh_screens();
                }
                tick = tick.wrapping_add(1);
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        });
}

fn measure_screens() -> Vec<Rect> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSScreen;
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    autoreleasepool(|_| {
        let screens = NSScreen::screens(mtm);
        let Some(main_h) = screens.iter().next().map(|s| s.frame().size.height) else {
            return Vec::new();
        };
        screens
            .iter()
            .map(|s| {
                let v = s.visibleFrame();
                Rect {
                    x: v.origin.x.round() as i32,
                    y: (main_h - (v.origin.y + v.size.height)).round() as i32,
                    w: v.size.width.round() as i32,
                    h: v.size.height.round() as i32,
                }
            })
            .collect()
    })
}

fn refresh_screens() {
    if objc2::MainThreadMarker::new().is_some() {
        *SCREENS.lock().unwrap_or_else(|e| e.into_inner()) = measure_screens();
        return;
    }
    if let Some(app) = APP.get() {
        let _ = app.run_on_main_thread(|| {
            *SCREENS.lock().unwrap_or_else(|e| e.into_inner()) = measure_screens();
        });
    }
}

/// Every screen's usable area (minus menu bar and Dock), main screen first.
pub fn screens() -> Vec<Rect> {
    if objc2::MainThreadMarker::new().is_some() {
        refresh_screens();
    }
    let s = SCREENS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if s.is_empty() {
        refresh_screens();
        std::thread::sleep(std::time::Duration::from_millis(150));
        return SCREENS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    }
    s
}

fn app_name(pid: i32) -> String {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .and_then(|a| a.localizedName())
            .map(|n| n.to_string())
            .unwrap_or_default()
    })
}

fn bundle_path(pid: i32) -> Option<String> {
    autoreleasepool(|_| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        unsafe {
            let url: *mut AnyObject = objc2::msg_send![&*app, bundleURL];
            if url.is_null() {
                return None;
            }
            let path: *mut objc2_foundation::NSString = objc2::msg_send![url, path];
            path.as_ref().map(|p| p.to_string())
        }
    })
}

/// The app a window tool should act on: (pid, name).
pub fn target_app() -> Option<(i32, String)> {
    let me = std::process::id() as i32;
    let front = crate::system::macos::frontmost_pid();
    let pid = if front > 0 && front != me {
        front
    } else {
        LAST_PID.load(Ordering::SeqCst)
    };
    (pid > 0).then(|| (pid, app_name(pid)))
}

pub fn focused_frame(pid: i32) -> Option<Rect> {
    frame_of(focused_window(pid)?.0)
}

pub fn move_focused(pid: i32, r: &Rect) -> bool {
    if !trusted() {
        return false;
    }
    focused_window(pid).is_some_and(|w| set_frame(w.0, r))
}

/// Explains a failed move: usually the missing Accessibility permission.
pub fn move_problem() -> Option<String> {
    (!trusted()).then(need_access)
}

/// An on-screen app window, from CGWindowList.
pub struct MacWin {
    pub pid: i32,
    pub name: String,
    pub path: String,
    pub title: String,
    pub rect: Rect,
}

/// Normal app windows on screen, front to back (not Aru's).
pub fn app_windows() -> Vec<MacWin> {
    const ON_SCREEN_ONLY: u32 = 1 << 0;
    const EXCLUDE_DESKTOP: u32 = 1 << 4;
    let me = std::process::id() as i32;
    let mut out = Vec::new();
    unsafe {
        let list = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0);
        if list.is_null() {
            return out;
        }
        let list = Cf(list);
        for i in 0..CFArrayGetCount(list.0) {
            let d = CFArrayGetValueAtIndex(list.0, i);
            if dict_i64(d, "kCGWindowLayer") != Some(0) {
                continue;
            }
            let Some(pid) = dict_i64(d, "kCGWindowOwnerPID").map(|p| p as i32) else {
                continue;
            };
            if pid == me {
                continue;
            }
            let bounds = CFDictionaryGetValue(d, cfstr("kCGWindowBounds").0);
            let mut r = CGRect::default();
            if bounds.is_null()
                || CGRectMakeWithDictionaryRepresentation(bounds, &mut r) == 0
                || r.size.w < 60.0
                || r.size.h < 40.0
            {
                continue;
            }
            let name = to_string(CFDictionaryGetValue(d, cfstr("kCGWindowOwnerName").0))
                .unwrap_or_default();
            let title =
                to_string(CFDictionaryGetValue(d, cfstr("kCGWindowName").0)).unwrap_or_default();
            let Some(path) = bundle_path(pid) else {
                continue;
            };
            if !path.ends_with(".app") {
                continue;
            }
            out.push(MacWin {
                pid,
                name,
                path,
                title,
                rect: Rect {
                    x: r.origin.x as i32,
                    y: r.origin.y as i32,
                    w: r.size.w as i32,
                    h: r.size.h as i32,
                },
            });
        }
    }
    out
}

/// Apps with windows on screen, front to back, one entry each.
pub fn regular_apps_front_to_back() -> Vec<i32> {
    let mut seen = Vec::new();
    for w in app_windows() {
        if !seen.contains(&w.pid) {
            seen.push(w.pid);
        }
    }
    seen
}

pub fn pid_for_bundle_path(path: &str) -> Option<i32> {
    let want = path.trim_end_matches('/').to_lowercase();
    let pids: Vec<i32> = autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .map(|a| a.processIdentifier())
            .collect()
    });
    pids.into_iter().find(|pid| {
        bundle_path(*pid).is_some_and(|p| p.trim_end_matches('/').to_lowercase() == want)
    })
}

pub fn open_app(path: &str) -> Result<(), String> {
    let st = std::process::Command::new("/usr/bin/open")
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    if st.success() {
        Ok(())
    } else {
        Err("macOS couldn't open it".into())
    }
}

pub fn window_count(pid: i32) -> usize {
    windows_of(pid).len()
}

/// Put an app's windows at these rects, in the app's own window order.
pub fn place_windows(pid: i32, rects: &[Rect]) -> usize {
    if !trusted() {
        return 0;
    }
    windows_of(pid)
        .iter()
        .zip(rects)
        .filter(|(w, r)| set_frame(w.0, r))
        .count()
}

/// A window for the window hopper.
pub struct HopWin {
    pub pid: i32,
    pub index: usize,
    pub app: String,
    pub title: String,
}

/// Every window of every running app with windows (needs Accessibility).
pub fn all_windows() -> Result<Vec<HopWin>, String> {
    if !trusted() {
        return Err(need_access());
    }
    let mut out = Vec::new();
    for pid in regular_apps_front_to_back() {
        let app = app_name(pid);
        for (i, w) in windows_of(pid).iter().enumerate() {
            let title = attr(w.0, "AXTitle")
                .and_then(|t| unsafe { to_string(t.0) })
                .unwrap_or_default();
            let minimized =
                attr(w.0, "AXMinimized").is_some_and(|m| unsafe { m.0 == kCFBooleanTrue });
            if title.is_empty() && minimized {
                continue;
            }
            out.push(HopWin {
                pid,
                index: i,
                app: app.clone(),
                title,
            });
        }
    }
    Ok(out)
}

/// Bring one window to the front.
pub fn raise(pid: i32, index: usize) -> Result<(), String> {
    if !trusted() {
        return Err(need_access());
    }
    let wins = windows_of(pid);
    let w = wins.get(index).ok_or("That window has closed")?;
    unsafe {
        let _ = AXUIElementSetAttributeValue(w.0, cfstr("AXMinimized").0, kCFBooleanFalseRef());
        AXUIElementPerformAction(w.0, cfstr("AXRaise").0);
    }
    autoreleasepool(|_| {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            #[allow(deprecated)]
            app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
        }
    });
    Ok(())
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFBooleanFalse: CFTypeRef;
}

#[allow(non_snake_case)]
fn kCFBooleanFalseRef() -> CFTypeRef {
    unsafe { kCFBooleanFalse }
}

/// Cycle the front app's windows (the next one comes to the front).
pub fn next_window_of_front_app() -> Result<(), String> {
    let (pid, _) = target_app().ok_or("No app in front")?;
    let n = window_count(pid);
    if n < 2 {
        return Err("That app has only one window".into());
    }
    raise(pid, n - 1)
}
