//! Windows helpers for the window tools: screens, top-level app windows,
//! which program owns a window, and moving windows so their visible frame
//! lands exactly where asked.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowPlacement, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SetWindowPos,
    ShowWindow, GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE,
    WINDOWPLACEMENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use super::geom::{self, Rect};

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut core::ffi::c_void)
}

fn rect(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    }
}

fn monitor_work(m: HMONITOR) -> Option<Rect> {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(m, &mut mi) }
        .as_bool()
        .then(|| rect(mi.rcWork))
}

/// The work area (screen minus taskbar) of every screen, primary first.
pub fn screens() -> Vec<Rect> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<(bool, Rect)>);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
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
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
            .is_ok();
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// "chrome.exe" from a full path, lowercased.
pub fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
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
    unsafe { DwmGetWindowAttribute(hwnd(h), DWMWA_CLOAKED, &mut v as *mut u32 as *mut _, 4) }
        .is_ok()
        && v != 0
}

/// A window a person would call an app window: visible, on screen (not
/// cloaked on another desktop), titled, not a tool palette or one of Aru's.
pub fn is_app_window(h: isize) -> bool {
    unsafe {
        let w = hwnd(h);
        if !IsWindowVisible(w).as_bool() || cloaked(h) || is_ours(h) {
            return false;
        }
        if GetAncestor(w, GA_ROOTOWNER) != w
            && GetWindow(w, GW_OWNER).is_ok_and(|o| !o.is_invalid())
        {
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
        !matches!(
            class.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
        )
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
    unsafe { GetWindowRect(hwnd(h), &mut r) }
        .ok()
        .map(|_| rect(r))
}

fn visible_rect(h: isize) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd(h),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
    }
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
    let mut wp = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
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
        let (Some(outer), Some(visible)) =
            (outer_rect(h), visible_rect(h).or_else(|| outer_rect(h)))
        else {
            return false;
        };
        let r = geom::with_borders(target, &outer, &visible);
        ok = unsafe {
            SetWindowPos(
                hwnd(h),
                None,
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .is_ok();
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
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Com::StructuredStorage::{
        PropVariantClear, PropVariantToStringAlloc,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow,
    };
    // PKEY_AppUserModel_ID {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5
    let key = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };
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

/// Real-desktop checks on Windows (CI runners have one): a real Notepad
/// window is found, moved into a zone, and typed into through a key remap.
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// One Notepad at a time: tests run in parallel.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct Pad(
        std::process::Child,
        #[allow(dead_code)] std::sync::MutexGuard<'static, ()>,
    );
    impl Drop for Pad {
        fn drop(&mut self) {
            let _ = self.0.kill();
        }
    }

    /// Start Notepad and wait for its window; None when this machine has no
    /// desktop to show one (then the checks below have nothing to drive).
    fn notepad() -> Option<(Pad, isize)> {
        let guard = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let before: Vec<isize> = app_windows();
        let child = std::process::Command::new("notepad.exe").spawn().ok()?;
        let pad = Pad(child, guard);
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(250));
            let found = app_windows().into_iter().find(|h| {
                !before.contains(h)
                    && exe_of_pid(pid_of(*h)).is_some_and(|p| exe_name(&p) == "notepad.exe")
            });
            if let Some(h) = found {
                std::thread::sleep(Duration::from_millis(500));
                return Some((pad, h));
            }
        }
        eprintln!("no Notepad window appeared; skipping desktop checks");
        None
    }

    #[test]
    fn finds_screens_and_moves_a_real_window_into_a_zone() {
        let screens = screens();
        assert!(!screens.is_empty(), "at least one screen");
        let Some((_pad, h)) = notepad() else { return };
        assert!(is_app_window(h));
        assert!(!title_of(h).is_empty());
        let work = work_of(h).expect("screen of the window");
        let zone = geom::Zone {
            x: 0.5,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        };
        let want = geom::zone_rect(&zone, &work, 8);
        assert!(move_to(h, &want));
        std::thread::sleep(Duration::from_millis(300));
        let got = frame_of(h).expect("frame");
        let close = |a: i32, b: i32| (a - b).abs() <= 2;
        assert!(
            close(got.x, want.x)
                && close(got.y, want.y)
                && close(got.w, want.w)
                && close(got.h, want.h),
            "wanted {want:?}, got {got:?}"
        );
        // A maximised window is restored first, then placed.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                hwnd(h),
                windows::Win32::UI::WindowsAndMessaging::SW_MAXIMIZE,
            );
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(state_of(h), "max");
        let left = geom::zone_rect(
            &geom::Zone {
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 1.0,
            },
            &work,
            0,
        );
        assert!(move_to(h, &left));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(state_of(h), "normal");
        let got = frame_of(h).expect("frame");
        assert!(
            close(got.x, left.x) && close(got.w, left.w),
            "wanted {left:?}, got {got:?}"
        );
    }

    #[test]
    fn app_sets_capture_and_place_a_real_window() {
        use crate::tools::wk::appsets;
        let Some((_pad, h)) = notepad() else { return };
        let list = appsets::capture();
        let mut entry = list
            .into_iter()
            .find(|a| exe_name(&a.path) == "notepad.exe")
            .expect("Notepad in the captured set");
        let work = work_of(h).expect("screen");
        entry.rect = geom::Rect {
            x: work.x + 40,
            y: work.y + 30,
            w: 700,
            h: 500,
        };
        entry.state = "normal".into();
        let report = appsets::launch(vec![entry.clone()]);
        assert_eq!(report.moved, 1, "{report:?}");
        assert_eq!(report.started, 0);
        std::thread::sleep(Duration::from_millis(300));
        let got = frame_of(h).expect("frame");
        assert!(
            (got.x - entry.rect.x).abs() <= 2 && (got.w - entry.rect.w).abs() <= 2,
            "wanted {:?}, got {got:?}",
            entry.rect
        );
    }
}
