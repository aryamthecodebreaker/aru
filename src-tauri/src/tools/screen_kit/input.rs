//! Reading and moving the pointer, and polling keys, without hooks. Global
//! units: physical pixels on Windows, points on macOS.

pub use imp::*;

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

    fn down(vk: i32) -> bool {
        // SAFETY: reads global key state.
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    pub fn cursor() -> (i32, i32) {
        let mut p = POINT::default();
        // SAFETY: writes into a local POINT.
        let _ = unsafe { GetCursorPos(&mut p) };
        (p.x, p.y)
    }

    pub fn set_cursor(x: i32, y: i32) {
        // SAFETY: moves the pointer.
        let _ = unsafe { SetCursorPos(x, y) };
    }

    /// (left, right) mouse buttons.
    pub fn buttons() -> (bool, bool) {
        (down(0x01), down(0x02))
    }

    /// Left Ctrl.
    pub fn ctrl_down() -> bool {
        down(0xA2)
    }

    /// Any key or button held other than the Ctrl keys.
    pub fn other_down() -> bool {
        (0x01..=0xFE).filter(|vk| !matches!(vk, 0x11 | 0xA2 | 0xA3)).any(down)
    }

    /// Either Shift.
    pub fn shift_down() -> bool {
        down(0x10)
    }

    /// Any key or button held other than the Shift keys.
    pub fn other_down_than_shift() -> bool {
        (0x01..=0xFE).filter(|vk| !matches!(vk, 0x10 | 0xA0 | 0xA1)).any(down)
    }

    pub fn esc_down() -> bool {
        down(0x1B)
    }

    /// Tick count (ms) of the last keyboard or mouse input.
    pub fn last_input() -> u32 {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: writes into a local struct.
        let _ = unsafe { GetLastInputInfo(&mut li) };
        li.dwTime
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CGEventSourceFlagsState(state: i32) -> u64;
        fn CGWarpMouseCursorPosition(p: CGPoint) -> i32;
        fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    const COMBINED: i32 = 0;
    const SHIFT: u64 = 0x20000;
    const CONTROL: u64 = 0x40000;
    const OPTION: u64 = 0x80000;
    const COMMAND: u64 = 0x100000;

    pub fn cursor() -> (i32, i32) {
        // SAFETY: a null-source event just reports the pointer; released here.
        unsafe {
            let ev = CGEventCreate(std::ptr::null());
            if ev.is_null() {
                return (0, 0);
            }
            let p = CGEventGetLocation(ev);
            CFRelease(ev);
            (p.x.round() as i32, p.y.round() as i32)
        }
    }

    pub fn set_cursor(x: i32, y: i32) {
        // SAFETY: moves the pointer; re-associating avoids a short freeze.
        unsafe {
            CGWarpMouseCursorPosition(CGPoint { x: x as f64, y: y as f64 });
            CGAssociateMouseAndMouseCursorPosition(1);
        }
    }

    pub fn buttons() -> (bool, bool) {
        // SAFETY: reads button state.
        unsafe { (CGEventSourceButtonState(COMBINED, 0), CGEventSourceButtonState(COMBINED, 1)) }
    }

    pub fn ctrl_down() -> bool {
        // SAFETY: reads modifier state.
        unsafe { CGEventSourceFlagsState(COMBINED) & CONTROL != 0 }
    }

    pub fn shift_down() -> bool {
        // SAFETY: reads modifier state.
        unsafe { CGEventSourceFlagsState(COMBINED) & SHIFT != 0 }
    }

    pub fn esc_down() -> bool {
        // SAFETY: reads key state.
        unsafe { CGEventSourceKeyState(COMBINED, 53) }
    }

    /// Any non-modifier key, a mouse button, or Shift/Option/Command held.
    pub fn other_down() -> bool {
        held(SHIFT | OPTION | COMMAND)
    }

    /// The same, with Control in place of Shift.
    pub fn other_down_than_shift() -> bool {
        held(CONTROL | OPTION | COMMAND)
    }

    /// Any of these modifiers, a non-modifier key or a mouse button held.
    fn held(mods: u64) -> bool {
        // SAFETY: reads key state.
        unsafe {
            if CGEventSourceFlagsState(COMBINED) & mods != 0 {
                return true;
            }
            (0u16..=50).any(|k| CGEventSourceKeyState(COMBINED, k)) || CGEventSourceButtonState(COMBINED, 0) || CGEventSourceButtonState(COMBINED, 1)
        }
    }

    pub fn last_input() -> u32 {
        0
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    pub fn cursor() -> (i32, i32) {
        (0, 0)
    }
    pub fn set_cursor(_x: i32, _y: i32) {}
    pub fn buttons() -> (bool, bool) {
        (false, false)
    }
    pub fn ctrl_down() -> bool {
        false
    }
    pub fn other_down() -> bool {
        false
    }
    pub fn shift_down() -> bool {
        false
    }
    pub fn other_down_than_shift() -> bool {
        false
    }
    pub fn esc_down() -> bool {
        false
    }
    pub fn last_input() -> u32 {
        0
    }
}
