//! Windows helpers for the window tools: screens, top-level app windows,
//! which program owns a window, and moving windows so their visible frame
//! lands exactly where asked.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowPlacement, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SetWindowPos, ShowWindow, GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE, WINDOWPLACEMENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use super::geom::{self, Rect};

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut core::ffi::c_void)
}

fn rect(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
}

fn monitor_work(m: HMONITOR) -> Option<Rect> {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(m, &mut mi) }.as_bool().then(|| rect(mi.rcWork))
}

/// The work area (screen minus taskbar) of every screen, primary first.
pub fn screens() -> Vec<Rect> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<(bool, Rect)>);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut mi).as_bool() {
            out.push((mi.dwFlags & 1 != 0, rect(mi.rcWork)));
        }
        BOOL(1)
    }
    let mut out: Vec<(bool, Rect)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out.sort_by_key(|(primary, _)| !*primary);
    out.into_iter().map(|(_, r)| r).collect()
}

pub fn work_at(x: i32, y: i32) -> Option<Rect> {
    monitor_work(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

pub fn work_of(h: isize) -> Option<Rect> {
    monitor_work(unsafe { MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONEAREST) })
}

pub fn pid_of(h: isize) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd(h), Some(&mut pid)) };
    pid
}

pub fn exe_of_pid(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// "chrome.exe" from a full path, lowercased.
pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase()
}

pub fn title_of(h: isize) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd(h));
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(hwnd(h), &mut buf);
        String::from_utf16_lossy(&buf[..got.max(0) as usize])
    }
}

pub fn class_of(h: isize) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd(h), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn is_ours(h: isize) -> bool {
    pid_of(h) == unsafe { GetCurrentProcessId() }
}

fn cloaked(h: isize) -> bool {
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(hwnd(h), DWMWA_CLOAKED, &mut v as *mut u32 as *mut _, 4) }.is_ok() && v != 0
}

/// A window a person would call an app window: visible, on screen (not
/// cloaked on another desktop), titled, not a tool palette or one of Aru's.
pub fn is_app_window(h: isize) -> bool {
    unsafe {
        let w = hwnd(h);
        if !IsWindowVisible(w).as_bool() || cloaked(h) || is_ours(h) {
            return false;
        }
        if GetAncestor(w, GA_ROOTOWNER) != w && GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return false;
        }
        let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 {
            return false;
        }
        if GetWindowTextLengthW(w) == 0 {
            return false;
        }
        let class = class_of(h);
        !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow")
    }
}

/// Every app window, front to back.
pub fn app_windows() -> Vec<isize> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<isize>);
        if is_app_window(h.0 as isize) {
            out.push(h.0 as isize);
        }
        BOOL(1)
    }
    let mut out: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

pub fn alive(h: isize) -> bool {
    h != 0 && unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
}

pub fn outer_rect(h: isize) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok().map(|_| rect(r))
}

fn visible_rect(h: isize) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(hwnd(h), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32) }
        .ok()
        .map(|_| rect(r))
}

/// The visible frame (what people see as the window's edges).
pub fn frame_of(h: isize) -> Option<Rect> {
    visible_rect(h).or_else(|| outer_rect(h))
}

/// "max", "min" or "normal".
pub fn state_of(h: isize) -> &'static str {
    unsafe {
        if IsIconic(hwnd(h)).as_bool() {
            "min"
        } else if IsZoomed(hwnd(h)).as_bool() {
            "max"
        } else {
            "normal"
        }
    }
}

/// The restored (not maximised) rect of a window, for saving layouts.
pub fn normal_rect(h: isize) -> Option<Rect> {
    if state_of(h) == "normal" {
        return frame_of(h);
    }
    let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(h), &mut wp) }.ok()?;
    // Workspace coordinates; close enough to screen ones for a saved layout.
    Some(rect(wp.rcNormalPosition))
}

/// Move a window so its visible frame fills `target`. Restores it first if it
/// was maximised or minimised. Twice, because a window that lands on a screen
/// with a different scale resizes itself after the first move.
pub fn move_to(h: isize, target: &Rect) -> bool {
    if !alive(h) {
        return false;
    }
    unsafe {
        if IsIconic(hwnd(h)).as_bool() || IsZoomed(hwnd(h)).as_bool() {
            let _ = ShowWindow(hwnd(h), SW_RESTORE);
        }
    }
    let mut ok = false;
    for _ in 0..2 {
        let (Some(outer), Some(visible)) = (outer_rect(h), visible_rect(h).or_else(|| outer_rect(h))) else { return false };
        let r = geom::with_borders(target, &outer, &visible);
        ok = unsafe { SetWindowPos(hwnd(h), None, r.x, r.y, r.w, r.h, SWP_NOZORDER | SWP_NOACTIVATE) }.is_ok();
    }
    ok
}

// ------------------------------------------------- the window you meant

static LAST_FG: AtomicIsize = AtomicIsize::new(0);

/// Called whenever the foreground window changes: remember the last app
/// window that wasn't Aru's, since clicking the notch makes Aru foreground.
pub fn remember_foreground(h: isize) {
    if h != 0 && !is_ours(h) && is_app_window(h) {
        LAST_FG.store(h, Ordering::SeqCst);
    }
}

/// The window a tool should act on: the foreground one, or the last app
/// window you used before reaching for Aru.
pub fn target_window() -> Option<isize> {
    let fg = unsafe { GetForegroundWindow() }.0 as isize;
    if fg != 0 && !is_ours(fg) && is_app_window(fg) {
        return Some(fg);
    }
    let last = LAST_FG.load(Ordering::SeqCst);
    (alive(last) && is_app_window(last)).then_some(last)
}

/// The AppUserModelID of a window (Store apps, PWAs), if it has one.
pub fn aumid_of(h: isize) -> Option<String> {
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    // PKEY_AppUserModel_ID {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5
    let key = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd(h)).ok()?;
        let mut v = store.GetValue(&key).ok()?;
        let s = PropVariantToStringAlloc(&v).ok();
        let _ = PropVariantClear(&mut v);
        let s = s?;
        let out = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as *const _));
        out.filter(|x| !x.is_empty())
    }
}
