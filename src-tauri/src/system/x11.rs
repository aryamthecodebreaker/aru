//! What the tools ask of an X11 desktop: pictures of the screen, the pointer
//! and the keys, picking a colour, and marks drawn around the pointer.
//!
//! All of it needs a real X11 session. Under Wayland an X11 app only sees
//! other X11 windows, so there `can` says no and the tools stay hidden.
//!
//! The marks are small windows cut to their shape: they need no compositor,
//! no web page and no redrawing while the pointer moves, and clicks go
//! through them.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use image::RgbaImage;
use serde::Serialize;
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, GrabMode, GrabStatus, ImageFormat, KeyButMask, PropMode, Rectangle, StackMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::color::{Event, Picked};
use super::linux;

/// Which kinds of tools work on this desktop. The pages read it too (see
/// `page_script`), to list only those.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Can {
    /// See the screen, the pointer and the keys.
    pub screen: bool,
    /// List the open windows and bring one forward.
    pub windows: bool,
    /// Keep a window above the others.
    pub above: bool,
    /// Move and resize windows. Not where the window manager tiles them.
    pub place: bool,
}

/// Window managers that lay windows out themselves.
const TILING: &[&str] = &["i3", "bspwm", "awesome", "xmonad", "qtile", "herbstluftwm", "dwm", "leftwm", "spectrwm", "ratpoison", "stumpwm", "notion"];

fn from_manager(name: &str, supports: impl Fn(&str) -> bool) -> (bool, bool, bool) {
    let name = name.split_whitespace().next().unwrap_or("").to_lowercase();
    let windows = supports("_NET_CLIENT_LIST") && supports("_NET_ACTIVE_WINDOW");
    let place = supports("_NET_MOVERESIZE_WINDOW") && !TILING.contains(&name.as_str());
    (windows, windows && supports("_NET_WM_STATE_ABOVE"), windows && place)
}

pub fn can() -> Can {
    static CAN: OnceLock<Can> = OnceLock::new();
    *CAN.get_or_init(|| {
        if linux::wayland_session() || with(|_| Some(())).is_none() {
            return Can::default();
        }
        // At login Aru and the window manager start together, and people's
        // startup files often name Aru first.
        let started = Instant::now();
        let (name, known) = loop {
            let (name, known) = (linux::window_manager(), supported());
            if (name.is_some() && !known.is_empty()) || started.elapsed() > Duration::from_secs(2) {
                break (name.unwrap_or_default(), known);
            }
            std::thread::sleep(Duration::from_millis(25));
        };
        let (windows, above, place) = from_manager(&name, |a| known.iter().any(|k| k == a));
        Can { screen: true, windows, above, place }
    })
}

/// What the window manager says it answers to.
fn supported() -> Vec<String> {
    with(|x| {
        let r = x.conn.get_property(false, x.root, atom(&x.conn, "_NET_SUPPORTED")?, AtomEnum::ATOM, 0, 1024).ok()?.reply().ok()?;
        let asked: Vec<_> = r.value32()?.filter_map(|a| x.conn.get_atom_name(a).ok()).collect();
        Some(asked.into_iter().filter_map(|c| Some(String::from_utf8_lossy(&c.reply().ok()?.name).into_owned())).collect())
    })
    .unwrap_or_default()
}

/// Tells every page what `can` says, before its own scripts run.
pub fn page_script() -> String {
    format!("window.__ARU_LINUX__ = {};", serde_json::to_string(&can()).unwrap_or_else(|_| "{}".into()))
}

struct X {
    conn: RustConnection,
    root: Window,
    keys: Keys,
}

/// Which keys (by number) are Shift and Ctrl, and Esc's.
#[derive(Default)]
struct Keys {
    shift: Vec<u8>,
    ctrl: Vec<u8>,
    esc: Vec<u8>,
}

fn connect() -> Option<X> {
    let (conn, n) = x11rb::connect(None).ok()?;
    let s = conn.setup().roots.get(n)?;
    let root = s.root;
    let keys = Keys { shift: modifier(&conn, 0), ctrl: modifier(&conn, 2), esc: keys_for(&conn, &[ESC]) };
    Some(X { conn, root, keys })
}

/// A connection of its own: the mouse helpers ask many times a second, and
/// must not hold up the notch, which asks through `linux`.
fn with<T>(f: impl FnOnce(&X) -> Option<T>) -> Option<T> {
    static X11: OnceLock<Option<Mutex<X>>> = OnceLock::new();
    let g = X11.get_or_init(|| connect().map(Mutex::new)).as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
    f(&g)
}

fn atom(conn: &RustConnection, name: &str) -> Option<u32> {
    Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
}

// ----------------------------------------------------------------- keys

const ESC: u32 = 0xff1b;
const ENTER: [u32; 3] = [0xff0d, 0xff8d, 0x20];

/// The keys that act as a modifier: 0 is Shift, 2 is Ctrl.
fn modifier(conn: &RustConnection, which: usize) -> Vec<u8> {
    let Some(m) = conn.get_modifier_mapping().ok().and_then(|c| c.reply().ok()) else { return Vec::new() };
    let each = usize::from(m.keycodes_per_modifier());
    m.keycodes.iter().skip(which * each).take(each).copied().filter(|k| *k != 0).collect()
}

/// The keys that type any of these symbols.
fn keys_for(conn: &RustConnection, symbols: &[u32]) -> Vec<u8> {
    let (first, last) = (conn.setup().min_keycode, conn.setup().max_keycode);
    let Some(m) = conn.get_keyboard_mapping(first, last - first + 1).ok().and_then(|c| c.reply().ok()) else { return Vec::new() };
    let each = usize::from(m.keysyms_per_keycode).max(1);
    m.keysyms.chunks(each).zip(first..=last).filter(|(s, _)| s.first().is_some_and(|s| symbols.contains(s))).map(|(_, k)| k).collect()
}

/// Is any key held but these? `map` has one bit for each key.
fn held_but(map: &[u8; 32], these: &[u8]) -> bool {
    (0..=255u8).any(|k| map[usize::from(k / 8)] & (1 << (k % 8)) != 0 && !these.contains(&k))
}

fn mask() -> u16 {
    with(|x| Some(x.conn.query_pointer(x.root).ok()?.reply().ok()?.mask.into())).unwrap_or(0)
}

fn has(bit: KeyButMask) -> bool {
    mask() & u16::from(bit) != 0
}

pub fn cursor() -> (i32, i32) {
    with(|x| {
        let r = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
        Some((r.root_x.into(), r.root_y.into()))
    })
    .unwrap_or((0, 0))
}

pub fn set_cursor(px: i32, py: i32) {
    with(|x| {
        x.conn.warp_pointer(x11rb::NONE, x.root, 0, 0, 0, 0, px as i16, py as i16).ok()?;
        x.conn.flush().ok()
    });
}

/// (left, right) mouse buttons.
pub fn buttons() -> (bool, bool) {
    let m = mask();
    (m & u16::from(KeyButMask::BUTTON1) != 0, m & u16::from(KeyButMask::BUTTON3) != 0)
}

pub fn ctrl_down() -> bool {
    has(KeyButMask::CONTROL)
}

pub fn shift_down() -> bool {
    has(KeyButMask::SHIFT)
}

fn other(but: impl FnOnce(&Keys) -> &[u8]) -> bool {
    let keys = with(|x| Some(held_but(&x.conn.query_keymap().ok()?.reply().ok()?.keys, but(&x.keys)))).unwrap_or(false);
    keys || buttons() != (false, false)
}

/// Any key or button held other than the Ctrl keys.
pub fn other_down() -> bool {
    other(|k| &k.ctrl)
}

/// Any key or button held other than the Shift keys.
pub fn other_down_than_shift() -> bool {
    other(|k| &k.shift)
}

pub fn esc_down() -> bool {
    with(|x| {
        let map = x.conn.query_keymap().ok()?.reply().ok()?.keys;
        Some(x.keys.esc.iter().any(|k| map[usize::from(k / 8)] & (1 << (k % 8)) != 0))
    })
    .unwrap_or(false)
}

/// (Only the Windows helper that hides the pointer asks.)
pub fn last_input() -> u32 {
    0
}

// -------------------------------------------------------------- pictures

/// Where a screen keeps red, green and blue in a pixel, and how many bytes
/// a pixel takes.
#[derive(Clone, Copy)]
struct Layout {
    masks: [u32; 3],
    bytes: usize,
    big_endian: bool,
}

fn layout(conn: &RustConnection, root: Window) -> Option<Layout> {
    let setup = conn.setup();
    let s = setup.roots.iter().find(|s| s.root == root)?;
    let v = s.allowed_depths.iter().flat_map(|d| &d.visuals).find(|v| v.visual_id == s.root_visual)?;
    let f = setup.pixmap_formats.iter().find(|f| f.depth == s.root_depth)?;
    Some(Layout {
        masks: [v.red_mask, v.green_mask, v.blue_mask],
        bytes: usize::from(f.bits_per_pixel / 8),
        big_endian: setup.image_byte_order == x11rb::protocol::xproto::ImageOrder::MSB_FIRST,
    })
}

impl Layout {
    fn rgb(&self, px: &[u8]) -> [u8; 3] {
        let v = if self.big_endian { px.iter().fold(0u32, |v, b| v << 8 | u32::from(*b)) } else { px.iter().rev().fold(0u32, |v, b| v << 8 | u32::from(*b)) };
        self.masks.map(|m| if m == 0 { 0 } else { (u64::from((v & m) >> m.trailing_zeros()) * 255 / u64::from(m >> m.trailing_zeros())) as u8 })
    }
}

fn picture(conn: &RustConnection, root: Window, at: (i16, i16), size: (u16, u16)) -> Option<RgbaImage> {
    let l = layout(conn, root)?;
    let img = conn.get_image(ImageFormat::Z_PIXMAP, root, at.0, at.1, size.0, size.1, !0).ok()?.reply().ok()?;
    let (w, h) = (usize::from(size.0), usize::from(size.1));
    // Rows are padded to whole words.
    let row = img.data.len() / h.max(1);
    let mut out = Vec::with_capacity(w * h * 4);
    for line in img.data.chunks_exact(row) {
        for px in line.chunks_exact(l.bytes).take(w) {
            let [r, g, b] = l.rgb(px);
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    RgbaImage::from_raw(w as u32, h as u32, out)
}

pub fn grab(x: i32, y: i32, w: i32, h: i32) -> Result<RgbaImage, String> {
    if w <= 0 || h <= 0 {
        return Err("empty screen".into());
    }
    with(|c| picture(&c.conn, c.root, (x as i16, y as i16), (w as u16, h as u16))).ok_or_else(|| "The screen can't be read right now".into())
}

// ---------------------------------------------------------- colour picker

/// Holds the pointer and the keys while you point, so the click doesn't
/// reach the app underneath.
pub fn pick(on: impl Fn(Event) + Send + 'static) -> Result<(), String> {
    static PICKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering;
    if !can().screen {
        return Err("Picking a colour needs an X11 session.".into());
    }
    if PICKING.swap(true, Ordering::SeqCst) {
        return Err("Already picking a colour.".into());
    }
    std::thread::Builder::new()
        .name("aru-colorpick".into())
        .spawn(move || {
            let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| point(&on))).unwrap_or_default();
            PICKING.store(false, Ordering::SeqCst);
            on(got.map_or(Event::Cancelled, Event::Picked));
        })
        .map(|_| ())
        .map_err(|e| {
            PICKING.store(false, Ordering::SeqCst);
            e.to_string()
        })
}

fn point(on: &impl Fn(Event)) -> Option<Picked> {
    // Its own connection: closing it lets go of everything, come what may.
    let x = connect()?;
    let (conn, root) = (&x.conn, x.root);
    let cross = conn.generate_id().ok()?;
    let font = conn.generate_id().ok()?;
    conn.open_font(font, b"cursor").ok()?;
    const CROSSHAIR: u16 = 34;
    conn.create_glyph_cursor(cross, font, font, CROSSHAIR, CROSSHAIR + 1, 0, 0, 0, 0xffff, 0xffff, 0xffff).ok()?;
    let mask = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
    // The button or key that started this may still be held by someone.
    let mut held = false;
    for _ in 0..40 {
        let p = conn.grab_pointer(false, root, mask, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, cross, x11rb::CURRENT_TIME).ok()?.reply().ok()?.status;
        let k = conn.grab_keyboard(false, root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC).ok()?.reply().ok()?.status;
        if p == GrabStatus::SUCCESS && k == GrabStatus::SUCCESS {
            held = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !held {
        crate::life::log("colour picker: another app is holding the mouse or the keyboard");
        return None;
    }
    let read = |px: i16, py: i16| {
        let img = picture(conn, root, (px, py), (1, 1))?;
        let [r, g, b, _] = img.get_pixel(0, 0).0;
        Some(Picked { hex: format!("#{r:02X}{g:02X}{b:02X}"), r, g, b, x: px.into(), y: py.into() })
    };
    let done_keys = keys_for(conn, &ENTER);
    let at = || conn.query_pointer(root).ok()?.reply().ok().map(|r| (r.root_x, r.root_y));
    if let Some(p) = at().and_then(|(px, py)| read(px, py)) {
        on(Event::Hover(p));
    }
    let started = Instant::now();
    let mut told = Instant::now();
    let mut moved = None;
    let mut got: Option<Picked> = None;
    use x11rb::protocol::Event as E;
    while started.elapsed() < Duration::from_secs(60) {
        while let Some(ev) = conn.poll_for_event().ok()? {
            match ev {
                E::MotionNotify(m) => moved = Some((m.root_x, m.root_y)),
                E::ButtonPress(b) if b.detail == 1 && got.is_none() => got = read(b.root_x, b.root_y),
                E::ButtonPress(b) if b.detail == 3 => return None,
                // Let go only now, or the app underneath would see it.
                E::ButtonRelease(b) if b.detail == 1 && got.is_some() => return got,
                E::KeyPress(k) if x.keys.esc.contains(&k.detail) => return None,
                E::KeyPress(k) if done_keys.contains(&k.detail) => return at().and_then(|(px, py)| read(px, py)),
                _ => {}
            }
        }
        if told.elapsed() >= Duration::from_millis(50) {
            if let Some(p) = moved.take().filter(|_| got.is_none()).and_then(|(px, py)| read(px, py)) {
                on(Event::Hover(p));
                told = Instant::now();
            }
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    None
}

// ------------------------------------------------- marks at the pointer

const AMBER: u32 = 0xFFB23F;
const RED: u32 = 0xFF6B5E;
/// Space around the pointer the crosshairs leave free.
const GAP: i32 = 12;
const LINE: i32 = 2;
/// A click's ring: its size while the button is down, and how it leaves.
const HELD: i32 = 16;
const BURST: i32 = 34;
const BURST_FOR: Duration = Duration::from_millis(320);
/// The spotlight's hole closes in on the pointer.
const HOLE: i32 = 70;
const HOLE_FROM: i32 = 420;
const CLOSES_IN: Duration = Duration::from_millis(260);
const RING: i32 = 34;

/// A ring's rows: up to two pieces for each.
fn ring_rows(r: i32, thick: i32) -> Vec<Rectangle> {
    let half = |r: i32, y: i32| if y.abs() > r { -1 } else { f64::from(r * r - y * y).sqrt().round() as i32 };
    let inner = (r - thick).max(0);
    let rect = |x: i32, y: i32, w: i32| Rectangle { x: x as i16, y: y as i16, width: w as u16, height: 1 };
    let mut out = Vec::new();
    for y in -r..=r {
        let (o, i) = (half(r, y), half(inner, y));
        if i < 0 || inner == 0 {
            out.push(rect(r - o, y + r, 2 * o + 1));
        } else if o > i {
            out.push(rect(r - o, y + r, o - i));
            out.push(rect(r + i + 1, y + r, o - i));
        }
    }
    out
}

/// All of a w × h desktop but a round hole at (x, y).
fn around_hole(w: i32, h: i32, (x, y): (i32, i32), r: i32) -> Vec<Rectangle> {
    let mut out = Vec::new();
    let mut add = |x0: i32, y0: i32, x1: i32, y1: i32| {
        let (x0, x1, y0, y1) = (x0.clamp(0, w), x1.clamp(0, w), y0.clamp(0, h), y1.clamp(0, h));
        if x1 > x0 && y1 > y0 {
            out.push(Rectangle { x: x0 as i16, y: y0 as i16, width: (x1 - x0) as u16, height: (y1 - y0) as u16 });
        }
    };
    add(0, 0, w, y - r);
    add(0, y + r + 1, w, h);
    for dy in -r..=r {
        let half = f64::from(r * r - dy * dy).sqrt().round() as i32;
        add(0, y + dy, x - half, y + dy + 1);
        add(x + half + 1, y + dy, w, y + dy + 1);
    }
    out
}

/// What the mouse helpers want drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    pub cross: bool,
    /// The ring that stays on the pointer.
    pub ring: bool,
    pub spot: bool,
}

#[derive(Default)]
struct Drawn {
    want: Marks,
    /// The whole desktop, read again whenever `marks` runs.
    size: (u16, u16),
    at: (i32, i32),
    cross: Option<[Window; 4]>,
    ring: Option<Window>,
    dim: Option<Window>,
    spot_since: Option<Instant>,
    held: Option<(Window, u32)>,
    bursts: Vec<(Window, (i32, i32), Instant)>,
}

static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);

fn drawn<T>(f: impl FnOnce(&X, &mut Drawn) -> Option<T>) -> Option<T> {
    let mut d = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    let d = d.get_or_insert_with(Drawn::default);
    with(|x| {
        let r = f(x, d);
        x.conn.flush().ok()?;
        r
    })
}

/// A plain coloured window outside the window manager that clicks go through.
fn mark(x: &X, colour: u32, (px, py, w, h): (i32, i32, i32, i32), rows: Option<&[Rectangle]>) -> Option<Window> {
    let c = &x.conn;
    let win = c.generate_id().ok()?;
    let aux = CreateWindowAux::new().override_redirect(1).background_pixel(colour).border_pixel(0).save_under(1);
    c.create_window(x11rb::COPY_DEPTH_FROM_PARENT, win, x.root, px as i16, py as i16, w.max(1) as u16, h.max(1) as u16, 0, WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT, &aux).ok()?;
    c.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, b"Aru pointer mark").ok()?;
    c.change_property32(PropMode::REPLACE, win, atom(c, "_COMPTON_SHADOW")?, AtomEnum::CARDINAL, &[0]).ok()?;
    c.change_property32(PropMode::REPLACE, win, atom(c, "_NET_WM_WINDOW_TYPE")?, AtomEnum::ATOM, &[atom(c, "_NET_WM_WINDOW_TYPE_TOOLTIP")?]).ok()?;
    if let Some(rows) = rows {
        c.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, win, 0, 0, rows).ok()?;
    }
    c.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &[]).ok()?;
    Some(win)
}

fn ring_at(x: &X, colour: u32, (px, py): (i32, i32), r: i32) -> Option<Window> {
    let w = mark(x, colour, (px - r, py - r, 2 * r + 1, 2 * r + 1), Some(&ring_rows(r, 4)))?;
    x.conn.map_window(w).ok()?;
    Some(w)
}

fn put(x: &X, w: Window, (px, py): (i32, i32)) {
    let _ = x.conn.configure_window(w, &ConfigureWindowAux::new().x(px).y(py));
}

fn cross_rects((w, h): (u16, u16), (x, y): (i32, i32)) -> [(i32, i32, i32, i32); 4] {
    let (w, h, l) = (i32::from(w), i32::from(h), LINE / 2);
    [(0, y - l, x - GAP, LINE), (x + GAP, y - l, w - x - GAP, LINE), (x - l, 0, LINE, y - GAP), (x - l, y + GAP, LINE, h - y - GAP)]
}

/// Draw, or take away, what follows the pointer.
pub fn marks(want: Marks, at: (i32, i32)) {
    drawn(|x, d| {
        let c = &x.conn;
        let g = c.get_geometry(x.root).ok()?.reply().ok()?;
        d.size = (g.width, g.height);
        d.at = at;
        if want.cross && d.cross.is_none() {
            let made: Vec<Window> = cross_rects(d.size, at).into_iter().filter_map(|r| mark(x, AMBER, r, None)).collect();
            d.cross = made.try_into().ok();
        } else if !want.cross {
            for w in d.cross.take().into_iter().flatten() {
                let _ = c.destroy_window(w);
            }
        }
        if (want.ring || want.spot) && d.ring.is_none() {
            d.ring = ring_at(x, AMBER, at, RING);
        } else if !(want.ring || want.spot) {
            if let Some(w) = d.ring.take() {
                let _ = c.destroy_window(w);
            }
        }
        if want.spot && !d.want.spot {
            d.spot_since = Some(Instant::now());
            // Without a compositor nothing can be half see-through: only the ring then.
            if d.dim.is_none() && linux::composited() {
                let (w, h) = (i32::from(d.size.0), i32::from(d.size.1));
                d.dim = mark(x, 0, (0, 0, w, h), Some(&around_hole(w, h, at, HOLE_FROM)));
                if let Some(w) = d.dim {
                    c.change_property32(PropMode::REPLACE, w, atom(c, "_NET_WM_WINDOW_OPACITY")?, AtomEnum::CARDINAL, &[(f64::from(u32::MAX) * 0.62) as u32]).ok()?;
                    c.map_window(w).ok()?;
                }
            }
        } else if !want.spot {
            d.spot_since = None;
            if let Some(w) = d.dim.take() {
                let _ = c.destroy_window(w);
            }
        }
        d.want = want;
        follow(x, d);
        raise_all(x, d);
        Some(())
    });
}

fn follow(x: &X, d: &Drawn) {
    for (w, (px, py, wide, high)) in d.cross.iter().flatten().zip(cross_rects(d.size, d.at)) {
        // Nothing left of the line at the screen's edge.
        if wide < 1 || high < 1 {
            let _ = x.conn.unmap_window(*w);
        } else {
            let _ = x.conn.configure_window(*w, &ConfigureWindowAux::new().x(px).y(py).width(wide as u32).height(high as u32));
            let _ = x.conn.map_window(*w);
        }
    }
    if let Some(w) = d.ring {
        put(x, w, (d.at.0 - RING, d.at.1 - RING));
    }
    if let Some((w, _)) = d.held {
        put(x, w, (d.at.0 - HELD, d.at.1 - HELD));
    }
}

fn raise_all(x: &X, d: &Drawn) {
    let marks = d.dim.iter().chain(d.cross.iter().flatten()).chain(d.ring.iter()).chain(d.held.iter().map(|(w, _)| w));
    for w in marks {
        let _ = x.conn.configure_window(*w, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    }
}

/// Above windows opened since.
pub fn marks_on_top() {
    drawn(|x, d| {
        raise_all(x, d);
        Some(())
    });
}

/// The pointer moved.
pub fn marks_follow(at: (i32, i32)) {
    drawn(|x, d| {
        if d.at != at {
            d.at = at;
            follow(x, d);
        }
        Some(())
    });
}

/// A button went down or up: a ring while it's held that grows and goes.
pub fn marks_click(at: (i32, i32), left: bool, right: bool) {
    drawn(|x, d| {
        d.at = at;
        let colour = if left { Some(AMBER) } else { right.then_some(RED) };
        if d.held.map(|(_, c)| c) == colour {
            return Some(());
        }
        if let Some((w, _)) = d.held.take() {
            d.bursts.push((w, at, Instant::now()));
        }
        if let Some(c) = colour {
            d.held = ring_at(x, c, at, HELD).map(|w| (w, c));
        }
        Some(())
    });
}

/// The next step of what is moving by itself. False: nothing is.
pub fn marks_step() -> bool {
    drawn(|x, d| {
        let c = &x.conn;
        d.bursts.retain(|(w, at, since)| {
            let t = since.elapsed().as_secs_f64() / BURST_FOR.as_secs_f64();
            if t >= 1.0 {
                let _ = c.destroy_window(*w);
                return false;
            }
            let r = HELD + (f64::from(BURST - HELD) * t) as i32;
            let size = (2 * r + 1) as u32;
            let _ = c.configure_window(*w, &ConfigureWindowAux::new().x(at.0 - r).y(at.1 - r).width(size).height(size));
            let _ = c.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, *w, 0, 0, &ring_rows(r, (4.0 * (1.0 - t)).ceil() as i32));
            true
        });
        if let (Some(w), Some(since)) = (d.dim, d.spot_since) {
            let t = (since.elapsed().as_secs_f64() / CLOSES_IN.as_secs_f64()).min(1.0);
            let r = HOLE_FROM - (f64::from(HOLE_FROM - HOLE) * t) as i32;
            let _ = c.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, w, 0, 0, &around_hole(d.size.0.into(), d.size.1.into(), d.at, r));
        }
        Some(!d.bursts.is_empty() || d.dim.is_some())
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_pixel_as_the_screen_keeps_it() {
        let usual = Layout { masks: [0xff0000, 0xff00, 0xff], bytes: 4, big_endian: false };
        assert_eq!(usual.rgb(&[0x3F, 0xB2, 0xFF, 0]), [0xFF, 0xB2, 0x3F]);
        // 16 bits: 5, 6 and 5 of them.
        let small = Layout { masks: [0xf800, 0x07e0, 0x001f], bytes: 2, big_endian: false };
        assert_eq!(small.rgb(&[0x1f, 0xf8]), [255, 0, 255]);
        let other = Layout { big_endian: true, ..usual };
        assert_eq!(other.rgb(&[0, 0xFF, 0xB2, 0x3F]), [0xFF, 0xB2, 0x3F]);
    }

    #[test]
    fn tiling_window_managers_place_their_own_windows() {
        let all = |_: &str| true;
        assert_eq!(from_manager("Openbox", all), (true, true, true));
        assert_eq!(from_manager("bspwm", all), (true, true, false));
        assert_eq!(from_manager("i3", |a| a != "_NET_WM_STATE_ABOVE"), (true, false, false));
        assert_eq!(from_manager("", |_| false), (false, false, false));
    }

    #[test]
    fn a_modifier_alone_is_not_another_key() {
        let mut map = [0u8; 32];
        map[37 / 8] |= 1 << (37 % 8);
        assert!(!held_but(&map, &[37, 105]) && held_but(&map, &[50]));
    }

    #[test]
    fn rings_are_hollow_and_the_hole_stays_open() {
        let covers = |rows: &[Rectangle], x: i32, y: i32| rows.iter().any(|r| x >= r.x.into() && x < i32::from(r.x) + i32::from(r.width) && y >= r.y.into() && y < i32::from(r.y) + i32::from(r.height));
        let ring = ring_rows(20, 4);
        assert!(covers(&ring, 0, 20) && covers(&ring, 40, 20) && covers(&ring, 20, 0) && !covers(&ring, 20, 20) && !covers(&ring, 8, 20));
        let dim = around_hole(800, 600, (10, 300), 70);
        assert!(!covers(&dim, 10, 300) && !covers(&dim, 0, 300) && covers(&dim, 90, 300) && covers(&dim, 400, 0) && covers(&dim, 799, 599));
    }

    #[test]
    fn crosshairs_leave_the_pointer_free() {
        let r = cross_rects((800, 600), (100, 5));
        assert_eq!(r[0], (0, 4, 88, 2));
        assert_eq!(r[1], (112, 4, 688, 2));
        assert!(r[2].3 < 1, "no room above the pointer");
    }
}
