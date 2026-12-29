//! Shared native side of the screen and mouse tools (ruler, mouse helpers,
//! window crop, zoom and draw, drag windows, accent picker).
//!
//! One see-through overlay window per screen draws everything (click
//! rings, crosshairs, the spotlight, the accent strip) and turns
//! interactive for the ruler, zoom, cursor jump and crop picker. A poll
//! thread watches the pointer only while a mouse helper needs it, and a
//! shortcut thread owns the global shortcuts.

pub mod accents;
pub mod capture;
pub mod geom;
pub mod hotkeys;
pub mod input;
#[cfg(windows)]
pub mod win;

use base64::Engine;
use geom::Mon;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, EventTarget, Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const OVL: &str = "tool-ovl-";

// Switches kept in settings, so they stay as they were left when Aru
// updates or the computer restarts.
const RINGS: &str = "tool.mouse-helpers.rings";
const CROSS: &str = "tool.mouse-helpers.cross";

/// What one screen's overlay is doing beyond the always-on effects.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Mode {
    None,
    Ruler,
    Zoom,
    Jump,
    /// Drag a box around words to read (Linux; elsewhere the system's own
    /// snipping tool does it).
    Text,
    /// Pick part of a window to crop. Rect in global units.
    Crop { x: i32, y: i32, w: i32, h: i32, title: String },
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Fx {
    pub rings: bool,
    pub cross: bool,
    pub spot: bool,
    /// The pulsing ring that stays on the pointer.
    pub follow: bool,
    /// Accent picker strip: (choices, highlighted).
    pub accent: Option<(Vec<String>, usize)>,
    /// The screen the accent strip shows on (the pointer's).
    pub accent_mon: usize,
}

impl Fx {
    #[cfg(not(target_os = "linux"))]
    fn any(&self) -> bool {
        self.rings || self.cross || self.spot || self.follow || self.accent.is_some()
    }
}

#[derive(Default)]
struct State {
    mons: Vec<Mon>,
    mons_at: Option<Instant>,
    modes: HashMap<usize, Mode>,
    shots: HashMap<usize, (u32, u32, Vec<u8>)>,
    jump: Vec<Value>,
    /// Where the pointer was when the jump map opened (the map centres there).
    jump_at: (i32, i32),
    fx: Fx,
    /// The screens the overlays were last laid out for.
    laid: Vec<Mon>,
    spot_until: Option<Instant>,
    /// Overlays whose page has loaded (shown only then: no flash of an
    /// unstyled page).
    ready: std::collections::HashSet<usize>,
    /// Window being cropped (Windows HWND as a number).
    #[cfg_attr(not(windows), allow(dead_code))]
    crop_src: isize,
    /// Who waits for the box of `Mode::Text`.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    boxed: Option<std::sync::mpsc::Sender<image::RgbaImage>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

pub fn app() -> Option<&'static AppHandle> {
    APP.get()
}

// ---------------------------------------------------------------- settings

pub fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let state = app.try_state::<crate::AppState>()?;
    let db = state.db.lock().ok()?;
    crate::db::get_setting(&db, key)
}

pub fn on(app: &AppHandle, key: &str, default: bool) -> bool {
    match setting(app, key).as_deref() {
        Some("1") | Some("true") => true,
        Some("0") | Some("false") => false,
        _ => default,
    }
}

/// Flip a saved switch; the watcher acts on it.
fn flip(app: &AppHandle, key: &str) -> Result<bool, String> {
    let on = !on(app, key, false);
    let value = if on { "1" } else { "0" };
    {
        let state = app.try_state::<crate::AppState>().ok_or("Aru is still starting")?;
        let db = state.db.lock().map_err(|_| "database busy")?;
        crate::db::set_setting(&db, key, value).map_err(|e| e.to_string())?;
    }
    let _ = app.emit("settings:changed", (key, value));
    Ok(on)
}

/// Start once (any of the six tools' `start` may call it).
pub fn start(app: &AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = APP.set(app.clone());
    #[cfg(target_os = "linux")]
    if !crate::system::x11::can().screen {
        return;
    }
    #[cfg(windows)]
    {
        win::set_accent_ui(Box::new(set_accent));
        // A crash while the pointer was hidden leaves it hidden; put it back.
        win::show_cursor(true);
    }
    hotkeys::start(app);
    std::thread::Builder::new()
        .name("aru-mouse-watch".into())
        .spawn(|| loop {
            crate::life::guarded(watch);
            std::thread::sleep(Duration::from_secs(1));
        })
        .ok();
    let a = app.clone();
    app.listen_any("settings:changed", move |ev| {
        if ev.payload().contains("\"tool.") {
            apply(&a);
        }
    });
    apply(app);
}

/// Re-read settings: shortcuts, hooks, the pointer watcher.
pub fn apply(app: &AppHandle) {
    hotkeys::reload();
    #[cfg(windows)]
    {
        win::configure_hooks(on(app, "tool.drag-windows.on", false), on(app, "tool.accent-picker.on", false));
        if !on(app, "tool.mouse-helpers.hide", false) {
            win::show_cursor(false);
        }
    }
    let _ = app;
    wake_watch();
}

// ---------------------------------------------------------------- screens

/// Screens in global units (cached for a couple of seconds).
pub fn monitors() -> Vec<Mon> {
    let cached = with(|s| s.mons_at.filter(|t| t.elapsed() < Duration::from_secs(3)).map(|_| s.mons.clone()));
    if let Some(m) = cached {
        return m;
    }
    let Some(app) = app() else { return Vec::new() };
    let mons: Vec<Mon> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| {
            let (p, z, sf) = (m.position(), m.size(), m.scale_factor());
            if cfg!(target_os = "macos") {
                // Points: Core Graphics works in points from the main screen's top-left.
                Mon { x: (p.x as f64 / sf).round() as i32, y: (p.y as f64 / sf).round() as i32, w: (z.width as f64 / sf).round() as i32, h: (z.height as f64 / sf).round() as i32, unit: 1.0 }
            } else {
                Mon { x: p.x, y: p.y, w: z.width as i32, h: z.height as i32, unit: page_px(sf) }
            }
        })
        .collect();
    with(|s| {
        s.mons = mons.clone();
        s.mons_at = Some(Instant::now());
    });
    mons
}

/// More than one screen? As last seen while there's none (a laptop waking up).
pub fn several_screens() -> bool {
    static SEVERAL: AtomicBool = AtomicBool::new(false);
    match monitors().len() {
        0 => {}
        n => SEVERAL.store(n > 1, Ordering::SeqCst),
    }
    SEVERAL.load(Ordering::SeqCst)
}

/// A second screen came or went: the pointer jump comes and goes with it.
fn follow_screens(several: &mut bool) {
    if std::mem::replace(several, several_screens()) != *several {
        hotkeys::reload();
        if !*several {
            // An open map would still offer the screen that's gone.
            let open: Vec<usize> = with(|s| s.modes.iter().filter(|(_, m)| **m == Mode::Jump).map(|(i, _)| *i).collect());
            for i in open {
                set_mode(i, Mode::None);
            }
        }
        if let Some(app) = app() {
            let _ = app.emit("screen-kit:screens", ());
        }
    }
}

pub fn cursor_mon() -> Option<(usize, Mon)> {
    let mons = monitors();
    let (x, y) = input::cursor();
    geom::mon_at(&mons, x, y).map(|i| (i, mons[i]))
}

// ---------------------------------------------------------------- overlays

fn label(i: usize) -> String {
    format!("{OVL}{i}")
}

/// Global units per CSS pixel. WebKit on Linux zooms its pages by the
/// desktop's text size on top of the screen's scale.
#[cfg(target_os = "linux")]
fn page_px(scale: f64) -> f64 {
    scale * crate::linux_notch::text_scale()
}
#[cfg(not(target_os = "linux"))]
fn page_px(scale: f64) -> f64 {
    scale
}

/// Outside the window manager, which would tile it or keep it off the bars.
#[cfg(target_os = "linux")]
fn place(w: &WebviewWindow, m: &Mon, _interactive: bool) {
    let (w2, m) = (w.clone(), *m);
    let _ = w.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(gw) = w2.gtk_window() else { return };
        gw.realize();
        let Some(gdk) = gw.window() else { return };
        gdk.set_override_redirect(true);
        // GTK counts in its own whole-number scale.
        let s = gw.scale_factor().max(1);
        gw.move_(m.x / s, m.y / s);
        gw.resize(m.w / s, m.h / s);
    });
}

#[cfg(not(target_os = "linux"))]
fn place(w: &WebviewWindow, m: &Mon, interactive: bool) {
    // A window exactly the size of the screen that stays on top makes
    // Windows treat it as a full-screen app (the taskbar hides, alerts
    // wait); one pixel short avoids that while nothing needs clicks.
    let h = if interactive || cfg!(target_os = "macos") { m.h } else { m.h - 1 };
    if cfg!(target_os = "macos") {
        let _ = w.set_position(tauri::LogicalPosition::new(m.x as f64, m.y as f64));
        let _ = w.set_size(tauri::LogicalSize::new(m.w as f64, h as f64));
    } else {
        let _ = w.set_position(tauri::PhysicalPosition::new(m.x, m.y));
        let _ = w.set_size(tauri::PhysicalSize::new(m.w as u32, h as u32));
    }
}

#[cfg(target_os = "macos")]
fn mac_float(w: &WebviewWindow) {
    let w2 = w.clone();
    let _ = w.run_on_main_thread(move || {
        use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
        let Ok(ptr) = w2.ns_window() else { return };
        if ptr.is_null() {
            return;
        }
        // SAFETY: Tauri hands out the live NSWindow; this is the main thread.
        let ns: &NSWindow = unsafe { &*(ptr as *const NSWindow) };
        crate::system::macos::unconstrain(ns);
        // Above the menu bar, the Dock and Aru's notch.
        ns.setLevel(101);
        ns.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        ns.setHidesOnDeactivate(false);
        ns.setHasShadow(false);
    });
}

/// The overlay's colour behind its page. Only Linux has one: there it shows a
/// frozen screen and isn't see-through. A see-through window must have none,
/// not even one with alpha 0: Windows paints the red, green and blue anyway
/// and adds them to everything below, a whitish film over the whole screen.
const BACKDROP: Option<Color> = if cfg!(target_os = "linux") { Some(Color(20, 20, 22, 255)) } else { None };

fn overlay(app: &AppHandle, i: usize, m: &Mon) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(&label(i)) {
        return Some(w);
    }
    let mut b = WebviewWindowBuilder::new(app, label(i), WebviewUrl::App(format!("index.html?w=overlay&m={i}").into()))
        .title("Aru overlay")
        // On Linux it only ever shows a frozen screen, and without a
        // compositor see-through would be black.
        .transparent(!cfg!(target_os = "linux"))
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(cfg!(target_os = "linux"))
        .focused(false)
        // On a Mac the first click on a window of a background app only
        // brings it forward; the jump map and crop picker need that click.
        .accept_first_mouse(true)
        .visible(false);
    if let Some(c) = BACKDROP {
        b = b.background_color(c);
    }
    let w = b
        .build()
        .map_err(|e| crate::life::log(&format!("screen tools: overlay failed: {e}")))
        .ok()?;
    #[cfg(not(target_os = "linux"))]
    let _ = w.set_ignore_cursor_events(true);
    place(&w, m, false);
    #[cfg(target_os = "macos")]
    mac_float(&w);
    Some(w)
}

/// Linux draws the effects itself (`x11::marks`) and has a window only while
/// the ruler, zoom or jump map is open: one that isn't there costs nothing.
#[cfg(target_os = "linux")]
pub fn refresh() {
    use crate::system::x11;
    let Some(app) = app() else { return };
    let mons = monitors();
    let (modes, fx) = with(|s| {
        s.laid = mons.clone();
        (s.modes.clone(), s.fx.clone())
    });
    // The ruler and zoom freeze the screen: nothing follows the pointer there.
    let marks = if modes.is_empty() { x11::Marks { cross: fx.cross, ring: fx.follow, spot: fx.spot } } else { x11::Marks::default() };
    x11::marks(marks, input::cursor());
    for (i, m) in mons.iter().enumerate() {
        let Some(mode) = modes.get(&i) else {
            if let Some(w) = app.get_webview_window(&label(i)) {
                with(|s| s.ready.remove(&i));
                let _ = w.destroy();
                let before = std::mem::take(&mut *BEFORE.lock().unwrap_or_else(|e| e.into_inner()));
                crate::system::linux::focus(before);
            }
            continue;
        };
        let Some(w) = overlay(app, i, m) else { continue };
        if !with(|s| s.ready.contains(&i)) {
            continue; // shown when its page says hello
        }
        place(&w, m, true);
        let _ = app.emit_to(label(i).as_str(), "screen-kit:mode", mode);
        let _ = w.show();
        let (w2, app2) = (w.clone(), app.clone());
        let _ = w.run_on_main_thread(move || {
            use gtk::prelude::*;
            let Some(g) = w2.gtk_window().ok().and_then(|g| g.window()) else { return };
            g.raise();
            // The keyboard only goes to a window that's on screen.
            g.display().sync();
            let Ok(x) = g.downcast::<gdkx11::X11Window>() else { return };
            // Aru's own big window counts too, the notch doesn't.
            let main = app2.get_webview_window("main").filter(|m| m.is_focused().unwrap_or(false));
            let main = main.and_then(|m| m.gtk_window().ok()?.window()?.downcast::<gdkx11::X11Window>().ok());
            let before = main.map(|m| m.xid() as u32).unwrap_or_else(crate::system::linux::focus_not_ours);
            *BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = before;
            crate::system::linux::focus(x.xid() as u32);
        });
    }
}

/// The window that had the keyboard before the overlay took it.
#[cfg(target_os = "linux")]
static BEFORE: Mutex<u32> = Mutex::new(0);

/// Show, hide and arm the overlays to match the current modes and effects.
#[cfg(not(target_os = "linux"))]
pub fn refresh() {
    let Some(app) = app() else { return };
    let mons = monitors();
    let (modes, fx, before) = with(|s| (s.modes.clone(), s.fx.clone(), std::mem::replace(&mut s.laid, mons.clone())));
    // A screen that was unplugged leaves its overlay behind.
    for i in mons.len()..before.len() {
        if let Some(w) = app.get_webview_window(&label(i)) {
            let _ = w.hide();
        }
    }
    for (i, m) in mons.iter().enumerate() {
        let mode = modes.get(&i).cloned().unwrap_or(Mode::None);
        let interactive = mode != Mode::None;
        let want = interactive || fx.any();
        if !want {
            if let Some(w) = app.get_webview_window(&label(i)) {
                let _ = w.hide();
                let _ = w.set_ignore_cursor_events(true);
            }
            continue;
        }
        let Some(w) = overlay(app, i, m) else { continue };
        if !with(|s| s.ready.contains(&i)) {
            continue; // shown when its page says hello
        }
        place(&w, m, interactive);
        let _ = w.set_ignore_cursor_events(!interactive);
        let _ = app.emit_to(label(i).as_str(), "screen-kit:mon", m);
        let _ = app.emit_to(label(i).as_str(), "screen-kit:mode", &mode);
        // Not with `show` on a Mac: that gives it the keyboard.
        #[cfg(target_os = "macos")]
        crate::notch::raise(&w);
        #[cfg(not(target_os = "macos"))]
        let _ = w.show();
        if interactive {
            let _ = w.set_focus();
        }
    }
    emit_overlays("screen-kit:fx", &fx);
}

pub fn emit_overlays<S: Serialize + Clone>(event: &str, payload: &S) {
    let Some(app) = app() else { return };
    let _ = app.emit_filter(event, payload.clone(), |t| match t {
        EventTarget::WebviewWindow { label } | EventTarget::Window { label } | EventTarget::Webview { label } => label.starts_with(OVL),
        _ => false,
    });
}

pub fn set_mode(i: usize, mode: Mode) {
    with(|s| {
        if mode == Mode::None {
            if s.modes.remove(&i) == Some(Mode::Text) {
                s.boxed = None;
            }
            s.shots.remove(&i);
        } else {
            // The ring would sit on top of the tool and take its first Esc.
            s.fx.follow = false;
            s.modes.insert(i, mode);
        }
    });
    refresh();
}

#[cfg_attr(not(windows), allow(dead_code))]
fn set_accent(ui: Option<(Vec<String>, usize)>) {
    let mons = monitors();
    let was = with(|s| {
        let was = s.fx.accent.is_some();
        s.fx.accent = ui.clone();
        if !was {
            let (x, y) = input::cursor();
            s.fx.accent_mon = geom::mon_at(&mons, x, y).unwrap_or(0);
        }
        was
    });
    if was != ui.is_some() {
        refresh();
    } else {
        emit_overlays("screen-kit:fx", &with(|s| s.fx.clone()));
    }
}

/// Freeze the screen under the pointer and open a tool on it.
pub fn open_on_shot(mode: Mode) -> Result<Value, String> {
    let (i, m) = cursor_mon().ok_or("No screen found")?;
    open_on_shot_at(i, m, mode)
}

/// Fold Aru's own notch board away (the tool was opened from its Tools
/// panel) so it isn't in the screenshot.
fn clear_notch() {
    // Crosshairs and rings aren't part of the picture either. The next
    // refresh brings them back.
    #[cfg(target_os = "linux")]
    if with(|s| s.fx.cross || s.fx.follow || s.fx.spot) {
        crate::system::x11::marks(Default::default(), input::cursor());
        std::thread::sleep(Duration::from_millis(60));
    }
    let Some(app) = app() else { return };
    let Some(st) = app.try_state::<crate::notch::NotchState>() else { return };
    let was_open = st.open.load(Ordering::SeqCst) || st.command.load(Ordering::SeqCst);
    if !was_open {
        return;
    }
    crate::notch::command_close(app, false);
    st.open.store(false, Ordering::SeqCst);
    let _ = app.emit_to(crate::notch::LABEL, "notch:hover", false);
    std::thread::sleep(Duration::from_millis(380));
}

fn open_on_shot_at(i: usize, m: Mon, mode: Mode) -> Result<Value, String> {
    if with(|s| s.modes.get(&i).is_some_and(|x| *x == mode)) {
        set_mode(i, Mode::None);
        return Ok(json!({ "closed": true }));
    }
    clear_notch();
    let img = capture::grab(&m).inspect_err(|_| refresh())?;
    let png = capture::png(&img)?;
    with(|s| s.shots.insert(i, (img.width(), img.height(), png)));
    set_mode(i, mode);
    Ok(json!({ "opened": true }))
}

// ---------------------------------------------------------------- tools

pub fn ruler() -> Result<Value, String> {
    open_on_shot(Mode::Ruler)
}

pub fn zoom() -> Result<Value, String> {
    open_on_shot(Mode::Zoom)
}

/// Lets the person drag a box, and waits for it. None when they cancel.
#[cfg(target_os = "linux")]
pub fn text_box() -> Result<Option<image::RgbaImage>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    with(|s| s.boxed = Some(tx));
    let opened = open_on_shot(Mode::Text);
    if !matches!(&opened, Ok(v) if v["opened"] == true) {
        with(|s| s.boxed = None);
        return opened.map(|_| None);
    }
    // Closing the overlay drops the other end.
    Ok(rx.recv().ok())
}

/// The box was drawn (in the picture's own pixels): cut it out.
fn text_make(i: usize, x: u32, y: u32, w: u32, h: u32) -> Result<Value, String> {
    let (tx, shot) = with(|s| (s.boxed.take(), s.shots.get(&i).map(|(_, _, png)| png.clone())));
    let cut = shot.ok_or_else(|| "no screenshot".to_string()).and_then(|png| image::load_from_memory(&png).map_err(|e| e.to_string()));
    let cut = cut.map(|img| img.crop_imm(x, y, w, h).to_rgba8());
    set_mode(i, Mode::None);
    if let Some(tx) = tx {
        let _ = tx.send(cut?);
    }
    Ok(json!({ "ok": true }))
}

/// Cursor jump: a small map of every screen; click to send the pointer there.
pub fn jump() -> Result<Value, String> {
    let (i, _) = cursor_mon().ok_or("No screen found")?;
    if with(|s| s.modes.get(&i).is_some_and(|x| *x == Mode::Jump)) {
        set_mode(i, Mode::None);
        return Ok(json!({ "closed": true }));
    }
    clear_notch();
    let mut maps = Vec::new();
    for m in monitors() {
        let img = capture::peek(&m).ok();
        let thumb = img.map(|img| {
            let w = 480u32.min(img.width());
            let h = (img.height() as u64 * w as u64 / img.width().max(1) as u64) as u32;
            image::imageops::thumbnail(&img, w, h.max(1))
        });
        let url = thumb.and_then(|t| capture::png(&t).ok()).map(|p| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(p)));
        maps.push(json!({ "x": m.x, "y": m.y, "w": m.w, "h": m.h, "img": url }));
    }
    let at = input::cursor();
    // Behind the map: the overlay there can't be see-through.
    #[cfg(target_os = "linux")]
    if let Some((i, m)) = cursor_mon() {
        let img = capture::grab(&m).inspect_err(|_| refresh())?;
        let png = capture::png(&img)?;
        with(|s| s.shots.insert(i, (img.width(), img.height(), png)));
    }
    with(|s| {
        s.jump = maps;
        s.jump_at = at;
    });
    set_mode(i, Mode::Jump);
    Ok(json!({ "opened": true }))
}

/// Window crop: pick part of the front window.
#[cfg(windows)]
pub fn crop() -> Result<Value, String> {
    let (hwnd, r, title) = win::foreground().ok_or("Click the window you want to crop first, then press the shortcut.")?;
    let mons = monitors();
    let i = geom::mon_at(&mons, (r.left + r.right) / 2, (r.top + r.bottom) / 2).ok_or("No screen found")?;
    with(|s| s.crop_src = hwnd);
    open_on_shot_at(i, mons[i], Mode::Crop { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, title })
}

#[cfg(not(windows))]
pub fn crop() -> Result<Value, String> {
    Err("Window crop works on Windows only.".into())
}

#[cfg(windows)]
pub fn crop_make(x: i32, y: i32, w: i32, h: i32, title: String) -> Result<Value, String> {
    use windows::Win32::Foundation::RECT;
    if w < 8 || h < 8 {
        return Err("Drag a bigger area.".into());
    }
    let src = with(|s| s.crop_src);
    win::crop_window(src, RECT { left: x, top: y, right: x + w, bottom: y + h }, title)?;
    Ok(json!({ "ok": true }))
}

#[cfg(not(windows))]
pub fn crop_make(_x: i32, _y: i32, _w: i32, _h: i32, _title: String) -> Result<Value, String> {
    Err("Window crop works on Windows only.".into())
}

pub fn toggle_rings() -> Result<bool, String> {
    flip(app().ok_or("Aru is still starting")?, RINGS)
}

pub fn toggle_cross() -> Result<bool, String> {
    flip(app().ok_or("Aru is still starting")?, CROSS)
}

pub fn spotlight() {
    with(|s| {
        s.fx.spot = true;
        s.spot_until = Some(Instant::now() + Duration::from_millis(1600));
    });
    refresh();
    let (x, y) = input::cursor();
    emit_overlays("screen-kit:cursor", &(x, y));
    wake_watch();
}

/// Keep the pulsing ring on the pointer, or take it off. It isn't saved: it
/// is for now, not a switch. The watcher ends it on Shift, Esc or a double Ctrl.
pub fn follow(on: bool) {
    let changed = with(|s| {
        let on = on && s.modes.is_empty();
        if on {
            s.fx.spot = false;
            s.spot_until = None;
        }
        std::mem::replace(&mut s.fx.follow, on) != on
    });
    if changed {
        refresh();
        emit_overlays("screen-kit:cursor", &input::cursor());
        wake_watch();
    }
}

/// Put the overlays back in front: another always-on-top window (a full
/// screen video, say) may have opened over them.
fn raise() {
    #[cfg(target_os = "linux")]
    crate::system::x11::marks_on_top();
    let Some(app) = app() else { return };
    for i in 0..monitors().len() {
        if let Some(w) = app.get_webview_window(&label(i)) {
            crate::notch::raise(&w);
        }
    }
}

/// Show or hide the click rings and crosshairs to match their switches.
fn follow_switches(want: &Wants) {
    let changed = with(|s| {
        let changed = (s.fx.rings, s.fx.cross) != (want.rings, want.cross);
        (s.fx.rings, s.fx.cross) = (want.rings, want.cross);
        changed
    });
    if changed {
        refresh();
        emit_overlays("screen-kit:cursor", &input::cursor());
    }
}

pub fn fx() -> Fx {
    with(|s| s.fx.clone())
}

// ------------------------------------------------- calls from the overlay

/// Actions the overlay page sends through `api.tool("mouse-helpers", …)`.
pub fn overlay_call(action: &str, args: &Value) -> Option<Result<Value, String>> {
    let idx = || args.get("index").and_then(Value::as_u64).map(|v| v as usize).ok_or_else(|| "no index".to_string());
    let num = |k: &str| args.get(k).and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
    Some(match action {
        "hello" => idx().map(|i| {
            if with(|s| s.ready.insert(i)) {
                std::thread::spawn(refresh);
            }
            let mons = monitors();
            let (mode, fx) = with(|s| (s.modes.get(&i).cloned().unwrap_or(Mode::None), s.fx.clone()));
            // On Linux they are drawn apart from the page.
            let fx = if cfg!(target_os = "linux") { Fx::default() } else { fx };
            json!({ "mon": mons.get(i), "mode": mode, "fx": fx, "cursor": input::cursor(), "mac": cfg!(target_os = "macos") })
        }),
        "shot" => idx().and_then(|i| {
            with(|s| s.shots.get(&i).map(|(w, h, png)| json!({ "w": w, "h": h, "url": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)) })))
                .ok_or_else(|| "no screenshot".to_string())
        }),
        "jump-data" => Ok(with(|s| json!({ "screens": s.jump.clone(), "at": s.jump_at }))),
        "jump-to" => {
            let (x, y) = (num("x"), num("y"));
            input::set_cursor(x, y);
            if let Ok(i) = idx() {
                set_mode(i, Mode::None);
            }
            Ok(json!({ "ok": true }))
        }
        "close" => idx().map(|i| {
            set_mode(i, Mode::None);
            json!({ "ok": true })
        }),
        "text-make" => idx().and_then(|i| text_make(i, num("x").max(0) as u32, num("y").max(0) as u32, num("w").max(1) as u32, num("h").max(1) as u32)),
        // Not every WebKit on Linux lets a page copy a picture.
        #[cfg(target_os = "linux")]
        "copy-picture" => (|| {
            let png = args.get("png").and_then(Value::as_str).ok_or("no picture")?;
            let png = base64::engine::general_purpose::STANDARD.decode(png).map_err(|e| e.to_string())?;
            let img = image::load_from_memory(&png).map_err(|e| e.to_string())?.to_rgba8();
            crate::system::clipboard::native::write_picture(&img).map(|_| json!({ "ok": true }))
        })(),
        "crop-make" => {
            let r = crop_make(num("x"), num("y"), num("w"), num("h"), args.get("title").and_then(Value::as_str).unwrap_or("Window").to_string());
            if let Ok(i) = idx() {
                set_mode(i, Mode::None);
            }
            r
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- watcher

static WATCH: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

fn wake_watch() {
    *WATCH.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    WATCH.1.notify_all();
}

struct Wants {
    find: bool,
    /// Shift after a double Ctrl keeps the ring on the pointer.
    follow: bool,
    wrap: bool,
    hide: bool,
    rings: bool,
    cross: bool,
}

fn wants(app: &AppHandle) -> Wants {
    Wants {
        find: on(app, "tool.mouse-helpers.find", false),
        follow: on(app, "tool.mouse-helpers.find", false) && on(app, "tool.mouse-helpers.follow", false),
        wrap: on(app, "tool.mouse-helpers.wrap", false),
        hide: on(app, "tool.mouse-helpers.hide", false),
        rings: on(app, RINGS, false),
        cross: on(app, CROSS, false),
    }
}

/// How long after a double Ctrl a tap of Shift still keeps the ring.
const SHIFT_WITHIN: Duration = Duration::from_secs(2);
/// A pointer this still doesn't need the quick look.
const STILL: Duration = Duration::from_millis(400);

/// The pointer watcher: double-tap Ctrl spotlight, edge wrap, hide while
/// typing, and pointer/click updates for rings and crosshairs. Sleeps when
/// none of them is on.
fn watch() {
    let Some(app) = app() else { return };
    let mut want = wants(app);
    let mut checked = Instant::now();
    let mut tap = geom::DoubleTap::default();
    let mut last = (i32::MIN, i32::MIN);
    let mut btn = (false, false);
    let mut last_input = input::last_input();
    let mut looked = Instant::now();
    let mut several = several_screens();
    let mut shift = geom::Tap::default();
    let mut shift_until: Option<Instant> = None;
    let mut esc_ours = false;
    let mut moved = Instant::now();
    let mut raised = Instant::now();
    follow_switches(&want);
    loop {
        let fx = fx();
        let busy = want.find || want.wrap || want.hide || fx.rings || fx.cross || fx.spot || fx.follow || esc_ours;
        if !busy {
            let g = WATCH.0.lock().unwrap_or_else(|e| e.into_inner());
            // Woken since the settings were read? Then don't wait.
            let (mut g, _) = WATCH.1.wait_timeout_while(g, Duration::from_secs(5), |woken| !*woken).unwrap_or_else(|e| e.into_inner());
            *g = false;
            drop(g);
            want = wants(app);
            follow_switches(&want);
            follow_screens(&mut several);
            continue;
        }
        // Following the pointer needs a quick look; spotting a tap doesn't.
        let quick = want.wrap || fx.rings || fx.cross || fx.spot || (fx.follow && moved.elapsed() < STILL);
        std::thread::sleep(Duration::from_millis(if quick { 12 } else { 25 }));
        if checked.elapsed() > Duration::from_millis(700) || std::mem::take(&mut *WATCH.0.lock().unwrap_or_else(|e| e.into_inner())) {
            let had = want.follow;
            want = wants(app);
            follow_switches(&want);
            if had && !want.follow {
                follow(false);
            }
            checked = Instant::now();
        }
        // These stay on for days: keep up with screens that are plugged in,
        // unplugged, resized, or not there yet right after a restart.
        if looked.elapsed() > Duration::from_secs(4) {
            looked = Instant::now();
            follow_screens(&mut several);
            let mons = monitors();
            if (fx.rings || fx.cross || fx.follow) && !mons.is_empty() && with(|s| s.laid != mons) {
                refresh();
            }
        }
        let now = Instant::now();
        let pos = input::cursor();
        let b = input::buttons();

        if (fx.follow || cfg!(target_os = "linux") && fx.cross) && raised.elapsed() > Duration::from_secs(1) {
            raised = Instant::now();
            raise();
        }
        if want.find || fx.follow {
            let ctrl = input::ctrl_down();
            // Checking every other key takes some 250 calls to Windows, so
            // only while a double tap could be on its way.
            let other = (ctrl || !tap.idle()) && input::other_down();
            if tap.feed(ctrl, other, now) {
                if fx.follow {
                    follow(false);
                } else {
                    spotlight();
                    shift_until = want.follow.then(|| now + SHIFT_WITHIN);
                }
            }
        }
        // Only a tap of Shift by itself counts, so capitals, shortcuts and
        // Shift-clicks neither start the ring nor end it.
        if fx.follow || shift_until.is_some() {
            let down = input::shift_down();
            let other = (down || !shift.idle()) && input::other_down_than_shift();
            if shift.feed(down, other, now) {
                follow(!fx.follow);
                shift_until = None;
            }
            // (A tap that began in time may end just after.)
            if shift_until.is_some_and(|t| now >= t) && shift.idle() {
                shift_until = None;
            }
        } else {
            shift = geom::Tap::default();
        }
        // Esc ends the ring without also reaching the app in front. If
        // another app owns the key, look at it directly instead.
        if fx.follow && !hotkeys::esc_held() && input::esc_down() {
            follow(false);
        }
        // Given back only once it's up, so holding it doesn't leak through.
        let esc_wanted = fx.follow || (esc_ours && input::esc_down());
        if esc_wanted != esc_ours {
            esc_ours = esc_wanted;
            hotkeys::hold_esc(esc_ours);
        }
        if fx.spot && with(|s| s.spot_until.is_some_and(|t| now >= t)) {
            with(|s| {
                s.fx.spot = false;
                s.spot_until = None;
            });
            refresh();
        }
        if want.wrap && !b.0 && !b.1 {
            if let Some((x, y)) = geom::wrap(&monitors(), pos.0, pos.1) {
                input::set_cursor(x, y);
                // `last` stays behind, so what follows the pointer hears of it.
                continue;
            }
        }
        #[cfg(windows)]
        if want.hide {
            let li = input::last_input();
            if li != last_input {
                if pos == last && b == (false, false) {
                    win::hide_cursor();
                } else {
                    win::show_cursor(false);
                }
                last_input = li;
            } else if win::cursor_hidden() && (pos != last || b != (false, false)) {
                win::show_cursor(false);
            }
        }
        let _ = &mut last_input;
        // Click rings only need the pointer while a button is down, so moving
        // the mouse costs nothing while they're just switched on.
        let pressed = fx.rings && (b.0 || b.1);
        if (fx.cross || fx.spot || fx.follow || pressed) && (pos != last || b != btn) {
            #[cfg(target_os = "linux")]
            crate::system::x11::marks_follow(pos);
            #[cfg(not(target_os = "linux"))]
            emit_overlays("screen-kit:cursor", &pos);
        }
        if fx.rings && b != btn {
            #[cfg(target_os = "linux")]
            crate::system::x11::marks_click(pos, b.0, b.1);
            #[cfg(not(target_os = "linux"))]
            emit_overlays("screen-kit:click", &json!({ "x": pos.0, "y": pos.1, "left": b.0, "right": b.1 }));
        }
        #[cfg(target_os = "linux")]
        if fx.rings || fx.spot {
            crate::system::x11::marks_step();
        }
        if pos != last {
            moved = now;
        }
        last = pos;
        btn = b;
    }
}

/// A tool shortcut for the UI: what it is and whether it registered.
pub fn key_status(app: &AppHandle, k: hotkeys::Key) -> Value {
    json!({ "key": hotkeys::shortcut_text(app, k), "default": k.default(), "active": hotkeys::active(k), "setting": k.setting() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_see_through_overlay_has_no_backdrop() {
        // Any colour that isn't opaque tints the whole screen on Windows.
        assert!(BACKDROP.is_none_or(|c| c.3 == 255));
        assert_eq!(BACKDROP.is_some(), cfg!(target_os = "linux"));
    }
}
