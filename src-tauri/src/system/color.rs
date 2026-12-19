//! Screen colour picker. While picking, a low-level mouse hook swallows the
//! left click (so the app underneath doesn't get it) and the pixel under the
//! cursor is read. Enter or Space also picks; Escape cancels.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Picked {
    pub hex: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub x: i32,
    pub y: i32,
}

/// Windows COLORREF is 0x00BBGGRR.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn from_colorref(c: u32, x: i32, y: i32) -> Picked {
    let (r, g, b) = (
        (c & 0xff) as u8,
        ((c >> 8) & 0xff) as u8,
        ((c >> 16) & 0xff) as u8,
    );
    Picked {
        hex: format!("#{r:02X}{g:02X}{b:02X}"),
        r,
        g,
        b,
        x,
        y,
    }
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
pub enum Event {
    #[cfg_attr(not(windows), allow(dead_code))]
    Hover(Picked),
    Picked(Picked),
    Cancelled,
}

pub use imp::pick;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_ESCAPE, VK_RETURN, VK_SPACE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetCursorPos, PeekMessageW, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, PM_REMOVE, WH_MOUSE_LL,
        WM_LBUTTONDOWN, WM_LBUTTONUP,
    };

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static CLICK: Mutex<Option<(i32, i32)>> = Mutex::new(None);

    unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && ACTIVE.load(Ordering::SeqCst) {
            let msg = w.0 as u32;
            if msg == WM_LBUTTONDOWN {
                let info = &*(l.0 as *const MSLLHOOKSTRUCT);
                *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = Some((info.pt.x, info.pt.y));
                return LRESULT(1);
            }
            if msg == WM_LBUTTONUP {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    fn pixel(x: i32, y: i32) -> Picked {
        unsafe {
            let dc = GetDC(None);
            let c = GetPixel(dc, x, y);
            ReleaseDC(None, dc);
            from_colorref(c.0, x, y)
        }
    }

    fn down(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    /// Runs on its own thread; calls `on` with hover updates and the result.
    pub fn pick(on: impl Fn(Event) + Send + 'static) -> Result<(), String> {
        if ACTIVE.swap(true, Ordering::SeqCst) {
            return Err("Already picking a colour.".into());
        }
        *CLICK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        std::thread::Builder::new()
            .name("aru-colorpick".into())
            .spawn(move || unsafe {
                let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0);
                let started = Instant::now();
                let mut last_hover = Instant::now() - Duration::from_secs(1);
                // Ignore keys already held when picking started (e.g. the Enter
                // that triggered it).
                let mut armed = false;
                let result = loop {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    if let Some((x, y)) = CLICK.lock().unwrap_or_else(|e| e.into_inner()).take() {
                        break Some(pixel(x, y));
                    }
                    let keys = [down(VK_ESCAPE.0), down(VK_RETURN.0), down(VK_SPACE.0)];
                    if !armed {
                        armed = !keys.iter().any(|k| *k);
                    } else if keys[0] {
                        break None;
                    } else if keys[1] || keys[2] {
                        break Some(pixel(pt.x, pt.y));
                    }
                    if started.elapsed() > Duration::from_secs(60) {
                        break None;
                    }
                    if last_hover.elapsed() >= Duration::from_millis(50) {
                        last_hover = Instant::now();
                        on(Event::Hover(pixel(pt.x, pt.y)));
                    }
                    std::thread::sleep(Duration::from_millis(12));
                };
                ACTIVE.store(false, Ordering::SeqCst);
                if let Ok(h) = hook {
                    let _ = UnhookWindowsHookEx(h);
                }
                on(match result {
                    Some(p) => Event::Picked(p),
                    None => Event::Cancelled,
                });
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// macOS has its own colour sampler (the magnifier loupe from the system
/// colour panel). It reports only the final pick, no live hover. Call on
/// the main thread.
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use block2::RcBlock;
    use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};

    fn channel(v: f64) -> u8 {
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    }

    pub fn pick(on: impl Fn(Event) + Send + 'static) -> Result<(), String> {
        let handler = RcBlock::new(move |color: *mut NSColor| {
            // SAFETY: AppKit passes a valid NSColor, or nil on cancel.
            let picked = unsafe { color.as_ref() }
                .and_then(|c| c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()))
                .map(|c| {
                    let (r, g, b) = (
                        channel(c.redComponent()),
                        channel(c.greenComponent()),
                        channel(c.blueComponent()),
                    );
                    Picked {
                        hex: format!("#{r:02X}{g:02X}{b:02X}"),
                        r,
                        g,
                        b,
                        x: 0,
                        y: 0,
                    }
                });
            on(picked.map_or(Event::Cancelled, Event::Picked));
        });
        let sampler = NSColorSampler::new();
        // SAFETY: the block lives as long as the session (AppKit copies it).
        unsafe { sampler.showSamplerWithSelectionHandler(&handler) };
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub fn pick(_on: impl Fn(Event) + Send + 'static) -> Result<(), String> {
        Err("Only on Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorref_is_bgr() {
        let p = from_colorref(0x00_3F_B2_FF, 1, 2);
        assert_eq!(p.hex, "#FFB23F");
        assert_eq!((p.r, p.g, p.b), (0xFF, 0xB2, 0x3F));
    }
}
