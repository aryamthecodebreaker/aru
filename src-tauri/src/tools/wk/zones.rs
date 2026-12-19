//! Zones: lay the screen out in areas and drop windows into them.
//!
//! - Windows: hold Shift while dragging a window and the zones light up on
//!   that screen; let go over one and the window fills it.
//! - Both: Ctrl+Alt+Win (Ctrl+Option+Cmd on a Mac) + 1..9 puts the window
//!   you're using into that zone, + Left/Right steps it along the zones.
//! - Both: clicking a zone in the panel does the same for the last window
//!   you used before opening the notch.
//!
//! The layout is a list of fractions of each screen's work area, so one
//! layout fits every screen whatever its size.

use std::collections::HashMap;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter};

use super::geom::{self, Rect, Zone};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub zones: Vec<Zone>,
    pub gap: i32,
    pub drag: bool,
    pub keys: bool,
}

impl Config {
    pub fn from_settings(
        zones: Option<&str>,
        gap: Option<&str>,
        drag: Option<&str>,
        keys: Option<&str>,
    ) -> Config {
        let mut z = geom::parse_zones(zones);
        if z.is_empty() {
            z = default_zones();
        }
        Config {
            zones: z,
            gap: gap.and_then(|g| g.parse().ok()).unwrap_or(8).clamp(0, 64),
            drag: drag != Some("0"),
            keys: keys != Some("0"),
        }
    }
}

/// Until you pick one: a wide middle with two sides, the most used layout.
pub fn default_zones() -> Vec<Zone> {
    vec![
        Zone {
            x: 0.0,
            y: 0.0,
            w: 0.25,
            h: 1.0,
        },
        Zone {
            x: 0.25,
            y: 0.0,
            w: 0.5,
            h: 1.0,
        },
        Zone {
            x: 0.75,
            y: 0.0,
            w: 0.25,
            h: 1.0,
        },
    ]
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
/// Which zone each window was last put in, for stepping left and right.
static PLACED: Mutex<Option<HashMap<isize, usize>>> = Mutex::new(None);

pub fn config() -> Config {
    CONFIG
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| Config::from_settings(None, None, None, None))
}

fn remember(h: isize, zone: usize) {
    let mut p = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let m = p.get_or_insert_with(HashMap::new);
    if m.len() > 500 {
        m.clear();
    }
    m.insert(h, zone);
}

fn placed(h: isize) -> Option<usize> {
    PLACED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(&h).copied())
}

/// Apply new settings (from Settings or the panel).
pub fn configure(app: &AppHandle, cfg: Config) {
    let changed_keys = {
        CONFIG
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|c| c.keys)
            != Some(cfg.keys)
    };
    *CONFIG.lock().unwrap_or_else(|e| e.into_inner()) = Some(cfg.clone());
    if changed_keys {
        imp::reload_keys(app);
    }
}

pub fn start(app: &AppHandle) {
    imp::start(app);
}

/// Put the window you're using into zone `index` on its own screen.
pub fn snap(index: usize) -> Result<String, String> {
    let cfg = config();
    let zone = cfg
        .zones
        .get(index)
        .ok_or("That zone isn't in the layout")?;
    let (h, name) =
        imp::target().ok_or("Click the window you want to place first, then pick a zone.")?;
    let work = imp::work_of(h).ok_or("Can't find that window's screen")?;
    let r = geom::zone_rect(zone, &work, cfg.gap);
    if !imp::move_to(h, &r) {
        return Err(imp::problem().unwrap_or_else(|| {
            format!("{name} wouldn't move. Apps running as administrator can't be moved by Aru.")
        }));
    }
    remember(h, index);
    Ok(name)
}

/// Step the window you're using to the next or previous zone.
pub fn step(forward: bool) -> Result<String, String> {
    let cfg = config();
    let (h, _) = imp::target().ok_or("No window to move")?;
    let next =
        geom::step_zone(placed(h), cfg.zones.len(), forward).ok_or("The layout has no zones")?;
    snap(next)
}

/// Fill the zones with the open windows on the main screen, front to back.
pub fn fill() -> Result<usize, String> {
    let cfg = config();
    let wins = imp::windows_to_fill();
    let mut n = 0;
    for (i, (h, work)) in wins.into_iter().take(cfg.zones.len()).enumerate() {
        let r = geom::zone_rect(&cfg.zones[i], &work, cfg.gap);
        if imp::move_to(h, &r) {
            remember(h, i);
            n += 1;
        }
    }
    if n == 0 {
        return Err("No windows to arrange on this screen".into());
    }
    Ok(n)
}

/// Each screen's work area, so the panel can draw the layout to scale.
pub fn screens() -> Vec<Rect> {
    imp::screens()
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn hotkey_action(app: &AppHandle, id: u32) {
    let res = match id {
        1..=9 => snap(id as usize - 1).map(|_| ()),
        10 => step(false).map(|_| ()),
        11 => step(true).map(|_| ()),
        _ => Ok(()),
    };
    if let Err(e) = res {
        let _ = app.emit("zones:error", e);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::tools::wk::win;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
    use std::sync::OnceLock;
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
        FrameRect, InvalidateRect, SelectObject, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE,
        DT_VCENTER, HDC, PAINTSTRUCT, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT,
        MOD_CONTROL, MOD_NOREPEAT, MOD_WIN, VK_LEFT, VK_RIGHT, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetCursorPos, GetMessageW, PostMessageW,
        PostThreadMessageW, RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
        TranslateMessage, HWND_TOPMOST, LWA_ALPHA, LWA_COLORKEY, MSG, SWP_NOACTIVATE,
        SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_ERASEBKGND, WM_HOTKEY, WM_PAINT, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_POPUP,
    };

    const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    const EVENT_SYSTEM_MOVESIZESTART: u32 = 0x000A;
    const EVENT_SYSTEM_MOVESIZEEND: u32 = 0x000B;
    const WINEVENT_OUTOFCONTEXT: u32 = 0;
    const WINEVENT_SKIPOWNPROCESS: u32 = 2;
    const WM_RELOAD: u32 = WM_APP + 7;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    static THREAD: AtomicU32 = AtomicU32::new(0);
    static DRAGGING: AtomicBool = AtomicBool::new(false);

    pub fn target() -> Option<(isize, String)> {
        let h = win::target_window()?;
        let name = win::exe_of_pid(win::pid_of(h))
            .map(|p| win::exe_name(&p))
            .unwrap_or_else(|| "That window".into());
        Some((h, name))
    }
    pub fn work_of(h: isize) -> Option<Rect> {
        win::work_of(h)
    }
    pub fn move_to(h: isize, r: &Rect) -> bool {
        win::move_to(h, r)
    }
    pub fn problem() -> Option<String> {
        None
    }
    pub fn screens() -> Vec<Rect> {
        win::screens()
    }
    pub fn windows_to_fill() -> Vec<(isize, Rect)> {
        let target = win::target_window();
        let work = target
            .and_then(win::work_of)
            .or_else(|| win::screens().into_iter().next());
        let Some(work) = work else { return Vec::new() };
        win::app_windows()
            .into_iter()
            .filter(|h| win::state_of(*h) != "min" && win::work_of(*h) == Some(work))
            .map(|h| (h, work))
            .collect()
    }

    fn held(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    fn cursor() -> (i32, i32) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        (p.x, p.y)
    }

    // The overlay is a plain layered Win32 window owned by the wintools
    // thread: it never takes focus (that would end the drag) and lets every
    // click through. Magenta is the see-through colour.
    const WM_SHOW: u32 = WM_APP + 1;
    const WM_HIDE: u32 = WM_APP + 2;
    static OVERLAY: AtomicIsize = AtomicIsize::new(0);
    struct Drawn {
        work: Rect,
        zones: Vec<Zone>,
        gap: i32,
        hover: Option<usize>,
    }
    static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);

    fn colour(rgb: u32) -> COLORREF {
        // 0xRRGGBB -> COLORREF 0x00BBGGRR
        COLORREF(((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF))
    }

    unsafe extern "system" fn overlay_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_SHOW => {
                let work = DRAWN
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .map(|d| d.work);
                if let Some(r) = work {
                    let _ = SetWindowPos(
                        h,
                        Some(HWND_TOPMOST),
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    let _ = InvalidateRect(Some(h), None, true);
                }
                LRESULT(0)
            }
            WM_HIDE => {
                let _ = ShowWindow(h, SW_HIDE);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                paint(dc);
                let _ = EndPaint(h, &ps);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            _ => DefWindowProcW(h, msg, w, l),
        }
    }

    unsafe fn paint(dc: HDC) {
        let guard = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(d) = guard.as_ref() else { return };
        let all = RECT {
            left: 0,
            top: 0,
            right: d.work.w,
            bottom: d.work.h,
        };
        let key = CreateSolidBrush(colour(0xFF00FF));
        FillRect(dc, &all, key);
        let _ = DeleteObject(key.into());
        let local = Rect {
            x: 0,
            y: 0,
            w: d.work.w,
            h: d.work.h,
        };
        let font = CreateFontW(
            -(d.work.h / 9).clamp(28, 120),
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            Default::default(),
            Default::default(),
            Default::default(),
            Default::default(),
            0,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        for (i, z) in d.zones.iter().enumerate() {
            let r = geom::zone_rect(z, &local, d.gap.max(6));
            let rc = RECT {
                left: r.x,
                top: r.y,
                right: r.right(),
                bottom: r.bottom(),
            };
            let hot = d.hover == Some(i);
            let fill = CreateSolidBrush(colour(if hot { 0xFFB23F } else { 0x141416 }));
            FillRect(dc, &rc, fill);
            let _ = DeleteObject(fill.into());
            let edge = CreateSolidBrush(colour(if hot { 0xFFD089 } else { 0xFFB23F }));
            for k in 0..3 {
                let e = RECT {
                    left: rc.left + k,
                    top: rc.top + k,
                    right: rc.right - k,
                    bottom: rc.bottom - k,
                };
                FrameRect(dc, &e, edge);
            }
            let _ = DeleteObject(edge.into());
            SetTextColor(dc, colour(if hot { 0x1A1206 } else { 0xFFB23F }));
            let mut label: Vec<u16> = (i + 1).to_string().encode_utf16().collect();
            let mut t = rc;
            DrawTextW(
                dc,
                &mut label,
                &mut t,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        SelectObject(dc, old_font);
        let _ = DeleteObject(font.into());
    }

    unsafe fn make_overlay() {
        let class = w!("AruZonesOverlay");
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_proc),
            hInstance: inst.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let ex =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let Ok(h) = CreateWindowExW(
            ex,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(inst.into()),
            None,
        ) else {
            crate::life::log("zones: overlay window refused");
            return;
        };
        let _ = SetLayeredWindowAttributes(h, colour(0xFF00FF), 215, LWA_COLORKEY | LWA_ALPHA);
        OVERLAY.store(h.0 as isize, Ordering::SeqCst);
    }

    fn show_overlay(work: &Rect, hover: Option<usize>, cfg: &Config) {
        *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Drawn {
            work: *work,
            zones: cfg.zones.clone(),
            gap: cfg.gap,
            hover,
        });
        let h = OVERLAY.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(win::hwnd(h)), WM_SHOW, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn hide_overlay() {
        let h = OVERLAY.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(Some(win::hwnd(h)), WM_HIDE, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// While a window is being dragged: follow the pointer and Shift.
    fn track(dragged: isize) {
        let mut shown: Option<(Rect, Option<usize>)> = None;
        let mut last: Option<(Rect, usize)> = None;
        while DRAGGING.load(Ordering::SeqCst) {
            let cfg = config();
            let (x, y) = cursor();
            if cfg.drag && held(VK_SHIFT.0) {
                if let Some(work) = win::work_at(x, y) {
                    let hover = geom::zone_at(x, y, &cfg.zones, &work);
                    if shown != Some((work, hover)) {
                        show_overlay(&work, hover, &cfg);
                        shown = Some((work, hover));
                    }
                    last = hover.map(|i| (work, i));
                }
            } else {
                if shown.is_some() {
                    hide_overlay();
                    shown = None;
                }
                last = None;
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        if shown.is_some() {
            hide_overlay();
        }
        if let Some((work, i)) = last {
            let cfg = config();
            if let Some(z) = cfg.zones.get(i) {
                // Let Windows finish its own move first.
                std::thread::sleep(std::time::Duration::from_millis(40));
                if win::move_to(dragged, &geom::zone_rect(z, &work, cfg.gap)) {
                    remember(dragged, i);
                }
            }
        }
    }

    unsafe extern "system" fn on_event(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        if id_object != 0 {
            return;
        }
        let h = hwnd.0 as isize;
        match event {
            EVENT_SYSTEM_FOREGROUND => win::remember_foreground(h),
            EVENT_SYSTEM_MOVESIZESTART => {
                if !DRAGGING.swap(true, Ordering::SeqCst) {
                    let _ = std::thread::Builder::new()
                        .name("aru-zones-drag".into())
                        .spawn(move || track(h));
                }
            }
            EVENT_SYSTEM_MOVESIZEEND => DRAGGING.store(false, Ordering::SeqCst),
            _ => {}
        }
    }

    fn register_keys(on: bool) {
        let m = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_WIN.0 | MOD_NOREPEAT.0);
        unsafe {
            for id in 1..=11 {
                let _ = UnregisterHotKey(None, id);
            }
            if !on {
                return;
            }
            let mut taken = Vec::new();
            for n in 1..=9u32 {
                if RegisterHotKey(None, n as i32, m, 0x30 + n).is_err() {
                    taken.push(n.to_string());
                }
            }
            if RegisterHotKey(None, 10, m, VK_LEFT.0 as u32).is_err() {
                taken.push("Left".into());
            }
            if RegisterHotKey(None, 11, m, VK_RIGHT.0 as u32).is_err() {
                taken.push("Right".into());
            }
            if !taken.is_empty() {
                crate::life::log(&format!(
                    "zones: Ctrl+Alt+Win+{} taken by another app",
                    taken.join("/")
                ));
            }
        }
    }

    pub fn start(app: &AppHandle) {
        if APP.set(app.clone()).is_err() {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("aru-wintools".into())
            .spawn(|| unsafe {
                THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
                let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                let _fg = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(on_event),
                    0,
                    0,
                    flags,
                );
                let _mv = SetWinEventHook(
                    EVENT_SYSTEM_MOVESIZESTART,
                    EVENT_SYSTEM_MOVESIZEEND,
                    None,
                    Some(on_event),
                    0,
                    0,
                    flags,
                );
                make_overlay();
                register_keys(config().keys);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_HOTKEY {
                        if let Some(app) = APP.get() {
                            let id = msg.wParam.0 as u32;
                            let app = app.clone();
                            // Off this thread: moving windows can take a moment.
                            std::thread::spawn(move || {
                                crate::life::guarded(move || hotkey_action(&app, id))
                            });
                        }
                        continue;
                    }
                    if msg.message == WM_RELOAD {
                        register_keys(config().keys);
                        continue;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
    }

    pub fn reload_keys(_app: &AppHandle) {
        let t = THREAD.load(Ordering::SeqCst);
        if t != 0 {
            unsafe {
                let _ = PostThreadMessageW(t, WM_RELOAD, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::tools::wk::mac;
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::GlobalHotKeyManager;

    pub fn target() -> Option<(isize, String)> {
        mac::target_app().map(|(pid, name)| (pid as isize, name))
    }
    pub fn work_of(pid: isize) -> Option<Rect> {
        let f = mac::focused_frame(pid as i32)?;
        let screens = mac::screens();
        (!screens.is_empty()).then(|| screens[geom::best_screen(&f, &screens)])
    }
    pub fn move_to(pid: isize, r: &Rect) -> bool {
        mac::move_focused(pid as i32, r)
    }
    pub fn problem() -> Option<String> {
        mac::move_problem()
    }
    pub fn screens() -> Vec<Rect> {
        mac::screens()
    }
    pub fn windows_to_fill() -> Vec<(isize, Rect)> {
        // One window per app (each app's focused window), on the main screen.
        let Some(work) = mac::screens().into_iter().next() else {
            return Vec::new();
        };
        mac::regular_apps_front_to_back()
            .into_iter()
            .map(|pid| (pid as isize, work))
            .collect()
    }
    pub fn start(app: &AppHandle) {
        mac::start_tracking(app);
        let a = app.clone();
        // Our shortcuts arrive on global-hotkey's one shared channel, read
        // by the command bar's loop: claim ours there.
        crate::launcher::add_hotkey_handler(Box::new(move |id| {
            let action = KEYS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
                .find(|(k, _)| k.id() == id)
                .map(|(_, a)| *a);
            match action {
                Some(n) => {
                    let a = a.clone();
                    std::thread::spawn(move || crate::life::guarded(move || hotkey_action(&a, n)));
                    true
                }
                None => false,
            }
        }));
        reload_keys(app);
    }

    struct Manager(GlobalHotKeyManager);
    // SAFETY: only touched on the main thread (run_on_main_thread below).
    unsafe impl Send for Manager {}
    static MANAGER: Mutex<Option<Manager>> = Mutex::new(None);
    static KEYS: Mutex<Vec<(HotKey, u32)>> = Mutex::new(Vec::new());

    /// Ctrl+Option+Cmd + 1..9 and Left/Right. AppKit wants the main thread.
    pub fn reload_keys(app: &AppHandle) {
        let on = config().keys;
        let _ = app.run_on_main_thread(move || {
            let mut m = MANAGER.lock().unwrap_or_else(|e| e.into_inner());
            if m.is_none() {
                match GlobalHotKeyManager::new() {
                    Ok(g) => *m = Some(Manager(g)),
                    Err(e) => {
                        crate::life::log(&format!("zones: shortcuts unavailable: {e}"));
                        return;
                    }
                }
            }
            let Some(Manager(g)) = m.as_ref() else { return };
            let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
            for (k, _) in keys.drain(..) {
                let _ = g.unregister(k);
            }
            if !on {
                return;
            }
            let mods = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
            let digits = [
                Code::Digit1,
                Code::Digit2,
                Code::Digit3,
                Code::Digit4,
                Code::Digit5,
                Code::Digit6,
                Code::Digit7,
                Code::Digit8,
                Code::Digit9,
            ];
            let mut want: Vec<(HotKey, u32)> = digits
                .iter()
                .enumerate()
                .map(|(i, c)| (HotKey::new(Some(mods), *c), i as u32 + 1))
                .collect();
            want.push((HotKey::new(Some(mods), Code::ArrowLeft), 10));
            want.push((HotKey::new(Some(mods), Code::ArrowRight), 11));
            for (k, a) in want {
                if g.register(k).is_ok() {
                    keys.push((k, a));
                }
            }
        });
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub fn target() -> Option<(isize, String)> {
        None
    }
    pub fn work_of(_h: isize) -> Option<Rect> {
        None
    }
    pub fn move_to(_h: isize, _r: &Rect) -> bool {
        false
    }
    pub fn problem() -> Option<String> {
        Some("Window layouts work on Windows and macOS".into())
    }
    pub fn screens() -> Vec<Rect> {
        Vec::new()
    }
    pub fn windows_to_fill() -> Vec<(isize, Rect)> {
        Vec::new()
    }
    pub fn start(_app: &AppHandle) {}
    pub fn reload_keys(_app: &AppHandle) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_have_sensible_defaults() {
        let c = Config::from_settings(None, None, None, None);
        assert_eq!(c.zones, default_zones());
        assert_eq!(c.gap, 8);
        assert!(c.drag && c.keys);
        let c = Config::from_settings(
            Some(r#"[{"x":0,"y":0,"w":1,"h":1}]"#),
            Some("200"),
            Some("0"),
            Some("0"),
        );
        assert_eq!(c.zones.len(), 1);
        assert_eq!(c.gap, 64);
        assert!(!c.drag && !c.keys);
    }
}
