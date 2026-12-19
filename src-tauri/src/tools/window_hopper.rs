//! Window hopper: cycle through the windows of the app you're in.
//! Called from the UI as `api.tool("window-hopper", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Windows: Alt+` brings up the next window of the app in front (the one you
//! used longest ago), like Cmd+` on a Mac; `tool.window-hopper.keys` = "0"
//! turns the shortcut off. Both: the tool lists every open window, grouped
//! by app, and a click brings one to the front.

use serde::Serialize;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::wk;

#[derive(Serialize)]
pub struct Win {
    /// Pass back to "focus".
    pub id: String,
    pub app: String,
    pub title: String,
    pub minimized: bool,
}

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "list" => wk::json(imp::list()?),
        "focus" => {
            let id: String = wk::arg(&args, "id")?;
            imp::focus(&id)?;
            Ok(Value::Null)
        }
        "next" => {
            imp::next()?;
            Ok(Value::Null)
        }
        "apply" => {
            imp::set_keys(
                app,
                wk::setting(app, "tool.window-hopper.keys").as_deref() != Some("0"),
            );
            Ok(json!(imp::key_ok()))
        }
        _ => Err(super::unknown("window-hopper", action)),
    }
}

pub fn start(app: &AppHandle) {
    imp::set_keys(
        app,
        wk::setting(app, "tool.window-hopper.keys").as_deref() != Some("0"),
    );
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::tools::wk::win;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetMessageW, IsIconic, PostThreadMessageW,
        SetForegroundWindow, ShowWindow, MSG, SW_RESTORE, WM_APP, WM_HOTKEY,
    };

    const WM_SET: u32 = WM_APP + 3;
    static THREAD: AtomicU32 = AtomicU32::new(0);
    static WANT: AtomicBool = AtomicBool::new(false);
    static OK: AtomicBool = AtomicBool::new(false);

    pub fn list() -> Result<Vec<Win>, String> {
        let mut out: Vec<Win> = win::app_windows()
            .into_iter()
            .map(|h| {
                let exe = win::exe_of_pid(win::pid_of(h))
                    .map(|p| win::exe_name(&p))
                    .unwrap_or_default();
                Win {
                    id: h.to_string(),
                    app: exe.strip_suffix(".exe").unwrap_or(&exe).to_string(),
                    title: win::title_of(h),
                    minimized: win::state_of(h) == "min",
                }
            })
            .collect();
        // Stable grouping by app, windows in front-to-back order within each.
        let order: Vec<String> = out.iter().fold(Vec::new(), |mut acc, w| {
            if !acc.contains(&w.app) {
                acc.push(w.app.clone());
            }
            acc
        });
        out.sort_by_key(|w| order.iter().position(|a| *a == w.app));
        Ok(out)
    }

    pub fn bring(h: isize) -> bool {
        unsafe {
            if IsIconic(win::hwnd(h)).as_bool() {
                let _ = ShowWindow(win::hwnd(h), SW_RESTORE);
            }
            let _ = BringWindowToTop(win::hwnd(h));
            SetForegroundWindow(win::hwnd(h)).as_bool()
        }
    }

    pub fn focus(id: &str) -> Result<(), String> {
        let h: isize = id.parse().map_err(|_| "bad window")?;
        if !win::alive(h) {
            return Err("That window has closed".into());
        }
        bring(h);
        Ok(())
    }

    /// The front app's window you used longest ago comes to the front.
    pub fn next() -> Result<(), String> {
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        let cur = if win::is_app_window(fg) {
            Some(fg)
        } else {
            win::target_window()
        };
        let cur = cur.ok_or("No window in front")?;
        let exe = win::exe_of_pid(win::pid_of(cur)).ok_or("Can't tell which app that is")?;
        let same: Vec<isize> = win::app_windows()
            .into_iter()
            .filter(|h| win::exe_of_pid(win::pid_of(*h)).as_deref() == Some(exe.as_str()))
            .collect();
        if same.len() < 2 {
            return Err("That app has only one window open".into());
        }
        let last = *same.last().unwrap_or(&cur);
        bring(last);
        Ok(())
    }

    fn register(on: bool) {
        unsafe {
            let _ = UnregisterHotKey(None, 1);
            // Alt + the key left of 1 (` on US keyboards).
            let ok =
                on && RegisterHotKey(None, 1, HOT_KEY_MODIFIERS(MOD_ALT.0 | 0x4000), 0xC0).is_ok();
            OK.store(ok, Ordering::SeqCst);
            if on && !ok {
                crate::life::log("window hopper: Alt+` is taken by another app");
            }
        }
    }

    pub fn set_keys(_app: &AppHandle, on: bool) {
        WANT.store(on, Ordering::SeqCst);
        let t = THREAD.load(Ordering::SeqCst);
        if t != 0 {
            unsafe {
                let _ = PostThreadMessageW(t, WM_SET, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if !on {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("aru-hopper".into())
            .spawn(|| unsafe {
                THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
                register(WANT.load(Ordering::SeqCst));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    match msg.message {
                        WM_HOTKEY => {
                            let _ = next();
                        }
                        WM_SET => register(WANT.load(Ordering::SeqCst)),
                        _ => {}
                    }
                }
            });
        // Give the thread a moment so "apply" can report whether it worked.
        std::thread::sleep(std::time::Duration::from_millis(60));
    }

    pub fn key_ok() -> bool {
        OK.load(Ordering::SeqCst)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::tools::wk::mac;

    pub fn list() -> Result<Vec<Win>, String> {
        Ok(mac::all_windows()?
            .into_iter()
            .map(|w| Win {
                id: format!("{}:{}", w.pid, w.index),
                app: w.app,
                title: w.title,
                minimized: false,
            })
            .collect())
    }
    pub fn focus(id: &str) -> Result<(), String> {
        let (pid, idx) = id.split_once(':').ok_or("bad window")?;
        mac::raise(
            pid.parse().map_err(|_| "bad window")?,
            idx.parse().map_err(|_| "bad window")?,
        )
    }
    pub fn next() -> Result<(), String> {
        mac::next_window_of_front_app()
    }
    // macOS has Cmd+` built in.
    pub fn set_keys(_app: &AppHandle, _on: bool) {}
    pub fn key_ok() -> bool {
        true
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub fn list() -> Result<Vec<Win>, String> {
        Err("Window hopper works on Windows and macOS".into())
    }
    pub fn focus(_id: &str) -> Result<(), String> {
        Err("Window hopper works on Windows and macOS".into())
    }
    pub fn next() -> Result<(), String> {
        Err("Window hopper works on Windows and macOS".into())
    }
    pub fn set_keys(_app: &AppHandle, _on: bool) {}
    pub fn key_ok() -> bool {
        false
    }
}
