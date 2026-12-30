//! The screens plugged in, and which one the notch hangs on.
//!
//! Setting `notch.screen`: "" (the main screen), "mouse" (whichever screen
//! the pointer is on), or the id of one screen. A chosen screen that's
//! unplugged keeps its place: the notch waits on the main screen and goes
//! back when it returns.
//!
//! Lengths here are in "units": physical pixels on Windows and Linux, points
//! on a Mac. A Mac places windows in points across all its screens, and
//! pixels there mean something different on each one.

use serde::Serialize;
use tauri::WebviewWindow;

pub const KEY: &str = "notch.screen";
/// The chosen screen's name, to show it in Settings while it's unplugged.
pub const NAME_KEY: &str = "notch.screen.name";
pub const MOUSE: &str = "mouse";

/// A screen as (x, y, width, height), in units.
pub type Area = (i32, i32, i32, i32);

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Names the same screen after it's unplugged and plugged back in.
    pub id: String,
    pub name: String,
    pub main: bool,
    pub area: Area,
    /// Pixels per CSS px at 100% zoom, as the system has it set. On Linux
    /// this includes its text size, which WebKit zooms pages by.
    pub scale: f64,
    /// The MacBook camera notch: (left, right) as fractions of the width.
    pub camera: Option<(f64, f64)>,
    /// Full-screen windows may start just below the camera housing.
    pub safe_top: i32,
}

impl Screen {
    /// Units per CSS px: what a length on the page measures on this screen.
    pub fn unit(&self) -> f64 {
        if cfg!(target_os = "macos") {
            1.0
        } else {
            self.scale
        }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (sx, sy, w, h) = self.area;
        x >= sx && x < sx + w && y >= sy && y < sy + h
    }
}

/// The part of a Windows screen id that names the model, not the socket it
/// was plugged into: "\\?\DISPLAY#GSM5B09#5&2e6b&0&UID4353" -> "GSM5B09".
fn model(id: &str) -> Option<&str> {
    id.strip_prefix(r"\\?\DISPLAY#")?.split('#').next().filter(|m| !m.is_empty())
}

/// The id without the number `number_twins` gave it.
fn untwinned(id: &str) -> &str {
    match id.rsplit_once('#') {
        Some((base, n)) if !id.starts_with(r"\\?\") && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => id,
    }
}

/// The screen to hang on: `want` is the setting, `at` the pointer and `last`
/// the id of the screen the notch is on now. None only with no screens.
pub fn choose<'a>(screens: &'a [Screen], want: &str, at: Option<(i32, i32)>, last: Option<&str>) -> Option<&'a Screen> {
    let by_id = |id: &str| screens.iter().find(|s| s.id == id);
    let found = match want {
        "" => None,
        // Between screens, or with the pointer unknown, it stays put.
        MOUSE => at.and_then(|(x, y)| screens.iter().find(|s| s.contains(x, y))).or_else(|| last.and_then(by_id)),
        id => by_id(id).or_else(|| {
            // The same monitor in another socket or dock has a new id. Take
            // it if it's the only one of that model. And of two that read the
            // same, the one left is "the first" once the other is unplugged.
            let m = model(id);
            let mut same = screens.iter().filter(|s| if m.is_some() { model(&s.id) == m } else { untwinned(&s.id) == untwinned(id) });
            same.next().filter(|_| same.next().is_none())
        }),
    };
    found.or_else(|| screens.iter().find(|s| s.main)).or_else(|| screens.first())
}

/// Give screens that read the same (two of one model with no serial number)
/// different ids and names, left to right.
#[cfg_attr(windows, allow(dead_code))]
fn number_twins(screens: &mut [Screen]) {
    let mut order: Vec<usize> = (0..screens.len()).collect();
    order.sort_by_key(|&i| (screens[i].area.0, screens[i].area.1));
    let mut seen: Vec<(String, u32)> = Vec::new();
    for i in order {
        let id = screens[i].id.clone();
        let n = match seen.iter_mut().find(|(s, _)| *s == id) {
            Some((_, n)) => {
                *n += 1;
                *n
            }
            None => {
                seen.push((id.clone(), 1));
                1
            }
        };
        if n > 1 {
            screens[i].id = format!("{id}#{n}");
        }
    }
}

/// Every screen that's on. Asked about once a second, so on Windows this
/// goes straight to Windows instead of waking the main thread.
#[cfg(windows)]
pub fn list(_w: &WebviewWindow) -> Vec<Screen> {
    win::list()
}

#[cfg(target_os = "macos")]
pub fn list(w: &WebviewWindow) -> Vec<Screen> {
    // AppKit answers on the main thread only (this runs at once if we're on it).
    let (tx, rx) = std::sync::mpsc::channel();
    let asked = w.run_on_main_thread(move || {
        let _ = tx.send(crate::system::macos::screens());
    });
    if asked.is_err() {
        return Vec::new();
    }
    let mut out = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default();
    number_twins(&mut out);
    out
}

#[cfg(target_os = "linux")]
pub fn list(w: &WebviewWindow) -> Vec<Screen> {
    let area = |m: &tauri::Monitor| -> Area {
        let (p, s) = (m.position(), m.size());
        // Below GNOME's top bar, which covers every window.
        let bar = if crate::linux_notch::under_top_bar() { (m.work_area().position.y - p.y).clamp(0, 100) } else { 0 };
        (p.x, p.y + bar, s.width as i32, s.height as i32 - bar)
    };
    let main = w.primary_monitor().ok().flatten().map(|m| area(&m));
    let mut out: Vec<Screen> = w
        .available_monitors()
        .unwrap_or_default()
        .iter()
        // With every screen off, XWayland leaves one of no size.
        .filter(|m| m.size().width > 0 && m.size().height > 0)
        .map(|m| {
            let name = m.name().cloned().unwrap_or_default();
            Screen { id: if name.is_empty() { "screen".into() } else { name.clone() }, name, main: main == Some(area(m)), area: area(m), scale: m.scale_factor() * crate::linux_notch::text_scale(), camera: None, safe_top: 0 }
        })
        .collect();
    number_twins(&mut out);
    out
}

#[cfg(windows)]
mod win {
    use super::Screen;
    use windows::core::PCWSTR;
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED, QDC_ONLY_ACTIVE_PATHS,
    };
    use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;

    const MONITORINFOF_PRIMARY: u32 = 1;

    fn text(b: &[u16]) -> String {
        String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
    }

    pub fn list() -> Vec<Screen> {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> windows::core::BOOL {
            (*(data.0 as *mut Vec<HMONITOR>)).push(m);
            true.into()
        }
        let mut found: Vec<HMONITOR> = Vec::new();
        // SAFETY: the callback only runs during this call and pushes to `found`.
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize));
        }
        found.into_iter().filter_map(read).collect()
    }

    fn read(m: HMONITOR) -> Option<Screen> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let (mut dx, mut dy) = (96u32, 96u32);
        // SAFETY: both write into local structs sized as they say.
        unsafe {
            if !GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
                return None;
            }
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        }
        let r = info.monitorInfo.rcMonitor;
        let gdi = text(&info.szDevice);
        let mut dev = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: szDevice is a terminated string and `dev` says its size.
        let known = unsafe { EnumDisplayDevicesW(PCWSTR(info.szDevice.as_ptr()), 0, &mut dev, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool();
        let path = if known { text(&dev.DeviceID) } else { String::new() };
        Some(Screen {
            // The path ends in "#{class guid}", the same for every monitor.
            id: match path.rsplit_once("#{") {
                Some((p, _)) => p.to_string(),
                None if path.is_empty() => gdi.clone(),
                None => path,
            },
            name: gdi,
            main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            area: (r.left, r.top, r.right - r.left, r.bottom - r.top),
            scale: dx as f64 / 96.0,
            camera: None,
            safe_top: 0,
        })
    }

    /// (`\\.\DISPLAY1`, "DELL U2720Q") for each screen, by its maker's name
    /// if it says one. A laptop's own screen usually doesn't.
    pub fn names() -> Vec<(String, String)> {
        let (mut np, mut nm) = (0u32, 0u32);
        // SAFETY: sizes first, then buffers of those sizes; each request
        // struct carries its own size and kind in its header.
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
                return Vec::new();
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
                return Vec::new();
            }
            paths.truncate(np as usize);
            let mut out = Vec::new();
            for p in &paths {
                let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                        adapterId: p.sourceInfo.adapterId,
                        id: p.sourceInfo.id,
                    },
                    ..Default::default()
                };
                let mut dst = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                        size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                        adapterId: p.targetInfo.adapterId,
                        id: p.targetInfo.id,
                    },
                    ..Default::default()
                };
                if DisplayConfigGetDeviceInfo(&mut src.header) == 0 && DisplayConfigGetDeviceInfo(&mut dst.header) == 0 {
                    let inside = [
                        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
                        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
                        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
                        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
                    ];
                    let made = text(&dst.monitorFriendlyDeviceName).trim().to_string();
                    let name = if inside.contains(&dst.outputTechnology) { super::BUILT_IN.to_string() } else { made };
                    out.push((text(&src.viewGdiDeviceName), name));
                }
            }
            out
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
const BUILT_IN: &str = "Built-in screen";

/// A screen as Settings shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub main: bool,
}

/// Names a person can tell apart: the maker's name where there is one, and a
/// number where two would read the same.
fn label(screens: &[Screen], names: &[(String, String)]) -> Vec<Choice> {
    let base: Vec<String> = screens
        .iter()
        .map(|s| {
            let known = names.iter().find(|(gdi, _)| *gdi == s.name).map(|(_, n)| n.clone());
            let n = known.unwrap_or_else(|| if s.name.starts_with(r"\\.\") { String::new() } else { s.name.clone() });
            if n.is_empty() {
                "Screen".to_string()
            } else {
                n
            }
        })
        .collect();
    let mut order: Vec<usize> = (0..screens.len()).collect();
    order.sort_by_key(|&i| (screens[i].area.0, screens[i].area.1));
    let mut out: Vec<Choice> = Vec::new();
    for (at, &i) in order.iter().enumerate() {
        let twin = base.iter().filter(|b| **b == base[i]).count() > 1;
        let n = order[..=at].iter().filter(|&&j| base[j] == base[i]).count();
        out.push(Choice { id: screens[i].id.clone(), name: if twin { format!("{} {n}", base[i]) } else { base[i].clone() }, main: screens[i].main });
    }
    out
}

/// The screens to choose from, left to right.
pub fn choices(screens: &[Screen]) -> Vec<Choice> {
    #[cfg(windows)]
    let names = win::names();
    #[cfg(not(windows))]
    let names = Vec::new();
    label(screens, &names)
}

/// Whether Aru can tell where the pointer is on every screen. Wayland only
/// says while it's over one of Aru's own windows.
pub fn can_follow_mouse() -> bool {
    #[cfg(target_os = "linux")]
    return !crate::system::linux::wayland_session();
    #[cfg(not(target_os = "linux"))]
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(id: &str, main: bool, area: Area) -> Screen {
        Screen { id: id.into(), name: id.into(), main, area, scale: 1.0, camera: None, safe_top: 0 }
    }

    fn two() -> Vec<Screen> {
        vec![screen("laptop", true, (0, 0, 1536, 864)), screen("desk", false, (1536, -200, 2560, 1440))]
    }

    #[test]
    fn main_screen_unless_told_otherwise() {
        let s = two();
        assert_eq!(choose(&s, "", Some((2000, 0)), Some("desk")).unwrap().id, "laptop");
        assert_eq!(choose(&s, "desk", None, None).unwrap().id, "desk");
        assert!(choose(&[], "desk", None, None).is_none());
        // No screen marked as main (some Linux desktops): the first one.
        assert_eq!(choose(&[screen("a", false, (0, 0, 10, 10))], "", None, None).unwrap().id, "a");
    }

    #[test]
    fn unplugged_screen_falls_back_and_comes_home() {
        let s = two();
        assert_eq!(choose(&s[..1], "desk", None, Some("desk")).unwrap().id, "laptop");
        assert_eq!(choose(&s, "desk", None, Some("laptop")).unwrap().id, "desk");
    }

    #[test]
    fn stays_on_a_twin_when_the_other_is_unplugged() {
        let mut s = vec![screen("main", true, (0, 0, 100, 100)), screen("ext", false, (100, 0, 100, 100)), screen("ext", false, (200, 0, 100, 100))];
        number_twins(&mut s);
        assert_eq!(choose(&s, "ext#2", None, None).unwrap().area.0, 200);
        let mut left = vec![screen("main", true, (0, 0, 100, 100)), screen("ext", false, (200, 0, 100, 100))];
        number_twins(&mut left);
        assert_eq!(choose(&left, "ext#2", None, None).unwrap().area.0, 200);
        assert_eq!(choose(&left[..1], "ext#2", None, None).unwrap().id, "main");
    }

    #[test]
    fn follows_the_mouse() {
        let s = two();
        assert_eq!(choose(&s, MOUSE, Some((1535, 10)), None).unwrap().id, "laptop");
        assert_eq!(choose(&s, MOUSE, Some((1536, -10)), None).unwrap().id, "desk");
        // Pointer nowhere: stay on the screen it's on, not back to the main one.
        assert_eq!(choose(&s, MOUSE, Some((-50, 5000)), Some("desk")).unwrap().id, "desk");
        assert_eq!(choose(&s, MOUSE, None, None).unwrap().id, "laptop");
    }

    #[test]
    fn same_monitor_in_another_socket() {
        let old = r"\\?\DISPLAY#GSM5B09#5&2e6b&0&UID4353";
        let lap = screen(r"\\?\DISPLAY#AUO1234#4&1&0&UID1", true, (0, 0, 10, 10));
        let moved = screen(r"\\?\DISPLAY#GSM5B09#5&9999&0&UID9", false, (10, 0, 10, 10));
        let twin = screen(r"\\?\DISPLAY#GSM5B09#5&9999&0&UID8", false, (20, 0, 10, 10));
        assert_eq!(choose(&[lap.clone(), moved.clone()], old, None, None).unwrap().id, moved.id);
        // Two of that model: no telling which, so the main screen.
        assert_eq!(choose(&[lap.clone(), moved, twin], old, None, None).unwrap().id, lap.id);
    }

    #[test]
    fn twins_get_their_own_ids_and_names() {
        let mut s = vec![screen("LG", false, (1920, 0, 1920, 1080)), screen("LG", true, (0, 0, 1920, 1080))];
        number_twins(&mut s);
        assert_eq!((s[0].id.as_str(), s[1].id.as_str()), ("LG#2", "LG"));
        let l = label(&s, &[]);
        assert_eq!(l.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["LG 1", "LG 2"]);
        assert!(l[0].main);
    }

    #[test]
    fn windows_names() {
        let mut a = screen("a", true, (0, 0, 10, 10));
        let mut b = screen("b", false, (10, 0, 10, 10));
        a.name = r"\\.\DISPLAY1".into();
        b.name = r"\\.\DISPLAY2".into();
        let l = label(&[a, b], &[(r"\\.\DISPLAY1".into(), BUILT_IN.into()), (r"\\.\DISPLAY2".into(), "DELL U2720Q".into())]);
        assert_eq!((l[0].name.as_str(), l[1].name.as_str()), ("Built-in screen", "DELL U2720Q"));
        // Two that say nothing about themselves still read differently.
        let l = label(&[screen("", true, (0, 0, 10, 10)), screen("", false, (10, 0, 10, 10))], &[]);
        assert_eq!((l[0].name.as_str(), l[1].name.as_str()), ("Screen 1", "Screen 2"));
    }
}
