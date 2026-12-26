//! Pin on top: keep a window above all others. Windows, and
//! Linux where the window manager can; macOS gives apps no public way to
//! change another app's window level.
//!
//! Actions: `windows` (open windows, each with `pinned`), `toggle`
//! ({handle}) and `toggle_front` (the window in front, for the command bar,
//! which hands focus back before the action runs).

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

#[derive(Serialize, Clone, Debug)]
pub struct Win {
    pub handle: i64,
    pub title: String,
    pub app: String,
    pub pinned: bool,
}

pub fn call(_app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    let to_json = |v: Win| serde_json::to_value(v).map_err(|e| e.to_string());
    match action {
        "windows" => serde_json::to_value(imp::windows()).map_err(|e| e.to_string()),
        "toggle" => {
            let h = args.get("handle").and_then(Value::as_i64).ok_or("Which window?")?;
            to_json(imp::toggle(h as isize)?)
        }
        "toggle_front" => {
            // Give the command bar a moment to hand focus back.
            std::thread::sleep(std::time::Duration::from_millis(250));
            to_json(imp::toggle(imp::front().ok_or("Click the window you want to pin first.")?)?)
        }
        _ => Err(super::unknown("pin-on-top", action)),
    }
}

pub fn start(_app: &AppHandle) {}

#[cfg(windows)]
mod imp {
    use super::Win;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindow, IsWindowVisible, SetWindowPos, GWL_EXSTYLE, GW_OWNER, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };

    const SHELL: [&str; 6] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "MultitaskingViewFrame", "XamlExplorerHostIslandWindow"];

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut _)
    }

    fn title(w: HWND) -> String {
        let n = unsafe { GetWindowTextLengthW(w) }.max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = unsafe { GetWindowTextW(w, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..got.min(n)])
    }

    fn class(w: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(w, &mut buf) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..n.min(buf.len())])
    }

    fn pid(w: HWND) -> u32 {
        let mut p = 0u32;
        unsafe { GetWindowThreadProcessId(w, Some(&mut p)) };
        p
    }

    fn pinned(w: HWND) -> bool {
        (unsafe { GetWindowLongW(w, GWL_EXSTYLE) } as u32) & WS_EX_TOPMOST.0 != 0
    }

    /// A window a person would call "a window": visible, titled, not a tool
    /// palette, not hidden by the shell (cloaked), not owned, not Aru's.
    fn pickable(w: HWND) -> bool {
        unsafe {
            if !IsWindowVisible(w).as_bool() || GetWindowTextLengthW(w) == 0 {
                return false;
            }
            if (GetWindowLongW(w, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0 != 0 {
                return false;
            }
            if GetWindow(w, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
                return false;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
            if cloaked != 0 {
                return false;
            }
        }
        pid(w) != std::process::id() && !SHELL.contains(&class(w).as_str())
    }

    fn describe(w: HWND) -> Win {
        Win {
            handle: w.0 as i64,
            title: title(w),
            app: crate::system::screentime::process_exe(pid(w)).unwrap_or_default().trim_end_matches(".exe").to_string(),
            pinned: pinned(w),
        }
    }

    unsafe extern "system" fn collect(w: HWND, l: LPARAM) -> BOOL {
        let out = &mut *(l.0 as *mut Vec<isize>);
        if pickable(w) {
            out.push(w.0 as isize);
        }
        BOOL(1)
    }

    pub fn windows() -> Vec<Win> {
        let mut hs: Vec<isize> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut hs as *mut Vec<isize> as isize));
        }
        // Pinned first, then front-to-back (EnumWindows' z-order).
        let mut v: Vec<Win> = hs.into_iter().map(|h| describe(hwnd(h))).collect();
        v.sort_by_key(|w| !w.pinned);
        v
    }

    pub fn front() -> Option<isize> {
        let w = unsafe { GetForegroundWindow() };
        (!w.0.is_null() && pickable(w)).then_some(w.0 as isize)
    }

    pub fn toggle(h: isize) -> Result<Win, String> {
        let w = hwnd(h);
        if h == 0 || !unsafe { IsWindow(Some(w)) }.as_bool() {
            return Err("That window has closed.".into());
        }
        let after = if pinned(w) { HWND_NOTOPMOST } else { HWND_TOPMOST };
        unsafe { SetWindowPos(w, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
            .map_err(|_| "Windows didn't allow it. Apps running as administrator can't be pinned by Aru.".to_string())?;
        Ok(describe(w))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Win;
    use crate::tools::wk::linux;
    use std::time::Duration;

    fn describe(w: linux::Win) -> Win {
        Win { handle: w.id.into(), title: w.title, app: w.app, pinned: w.above }
    }
    pub fn windows() -> Vec<Win> {
        linux::app_windows().into_iter().map(describe).collect()
    }
    pub fn front() -> Option<isize> {
        linux::target().map(|w| w.id as isize)
    }
    pub fn toggle(h: isize) -> Result<Win, String> {
        let w = linux::app_windows().into_iter().find(|w| w.id as isize == h).ok_or("That window has closed.")?;
        linux::keep_above(w.id, !w.above);
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(30));
            if linux::is_above(w.id) != w.above {
                return Ok(describe(linux::Win { above: !w.above, ..w }));
            }
        }
        Err("Your window manager didn't allow it.".into())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Win;
    const NO: &str = "Pin on top needs Windows: macOS doesn't let apps keep other apps' windows on top.";
    pub fn windows() -> Vec<Win> {
        Vec::new()
    }
    pub fn front() -> Option<isize> {
        None
    }
    pub fn toggle(_h: isize) -> Result<Win, String> {
        Err(NO.into())
    }
}
