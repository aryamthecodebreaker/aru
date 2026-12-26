//! Other apps' windows on X11, asked for the way taskbars do (the EWMH
//! standard), so it works with any window manager that follows it. Which
//! tools that is enough for is decided in `system/x11.rs` (`can`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, Window};
use x11rb::rust_connection::RustConnection;

use super::geom::{self, Rect};
use crate::system::linux::{self, atom, with_x, DesktopEntry};

#[derive(Clone, Debug)]
pub struct Win {
    pub id: u32,
    pub pid: u32,
    /// "firefox", "code": the program, or what the window says it belongs to.
    pub app: String,
    /// The two halves of its WM_CLASS.
    pub class: [String; 2],
    pub title: String,
    pub min: bool,
    pub max: bool,
    pub above: bool,
}

fn list(conn: &RustConnection, win: Window, name: &str) -> Vec<u32> {
    let read = || Some(conn.get_property(false, win, atom(conn, name)?, AtomEnum::ANY, 0, 4096).ok()?.reply().ok()?.value32()?.collect());
    read().unwrap_or_default()
}

fn ask(conn: &RustConnection, root: Window, win: Window, what: &str, data: [u32; 5]) -> Option<()> {
    let ev = ClientMessageEvent::new(32, win, atom(conn, what)?, data);
    conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev).ok()?;
    conn.flush().ok()
}

fn has(conn: &RustConnection, among: &[u32], name: &str) -> bool {
    atom(conn, name).is_some_and(|a| among.contains(&a))
}

/// The windows a person would call windows, front first. Not Aru's own.
pub fn app_windows() -> Vec<Win> {
    let all = linux::windows();
    all.into_iter()
        .filter(|(_, pid, _)| *pid != std::process::id())
        .filter_map(|(id, pid, title)| {
            let (states, class) = with_x(|conn, _| {
                let kinds = list(conn, id, "_NET_WM_WINDOW_TYPE");
                let states = list(conn, id, "_NET_WM_STATE");
                let ordinary = kinds.is_empty() || has(conn, &kinds, "_NET_WM_WINDOW_TYPE_NORMAL") || has(conn, &kinds, "_NET_WM_WINDOW_TYPE_DIALOG");
                if !ordinary || has(conn, &states, "_NET_WM_STATE_SKIP_TASKBAR") {
                    return None;
                }
                let on = |s: &str| has(conn, &states, &format!("_NET_WM_STATE_{s}"));
                let states = [on("HIDDEN"), on("MAXIMIZED_VERT") && on("MAXIMIZED_HORZ"), on("ABOVE")];
                let r = conn.get_property(false, id, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 128).ok()?.reply().ok()?;
                let text = String::from_utf8_lossy(&r.value).into_owned();
                let mut halves = text.split('\0').map(str::to_string);
                Some((states, [halves.next().unwrap_or_default(), halves.next().unwrap_or_default()]))
            })?;
            let app = linux::app_name(pid, &class[1])?;
            Some(Win { id, pid, app, class, title, min: states[0], max: states[1], above: states[2] })
        })
        .collect()
}

/// The window you're using, or used last if that is Aru.
pub fn target() -> Option<Win> {
    let front = linux::active_window_not_ours();
    let all = app_windows();
    all.iter().find(|w| w.id == front).or_else(|| all.iter().find(|w| !w.min)).cloned()
}

pub fn is_open(id: u32) -> bool {
    with_x(|conn, _| conn.get_window_attributes(id).ok()?.reply().ok().map(|_| ())).is_some()
}

pub fn is_above(id: u32) -> bool {
    with_x(|conn, _| Some(has(conn, &list(conn, id, "_NET_WM_STATE"), "_NET_WM_STATE_ABOVE"))).unwrap_or(false)
}

fn set_state(id: u32, on: bool, names: [&str; 2]) {
    with_x(|conn, root| {
        let second = if names[1].is_empty() { 0 } else { atom(conn, names[1])? };
        // From a taskbar (2): window managers don't second-guess that.
        ask(conn, root, id, "_NET_WM_STATE", [on.into(), atom(conn, names[0])?, second, 2, 0])
    });
}

pub fn keep_above(id: u32, on: bool) {
    set_state(id, on, ["_NET_WM_STATE_ABOVE", ""]);
}

pub fn maximise(id: u32, on: bool) {
    set_state(id, on, ["_NET_WM_STATE_MAXIMIZED_VERT", "_NET_WM_STATE_MAXIMIZED_HORZ"]);
}

pub fn minimise(id: u32) {
    const ICONIC: u32 = 3;
    with_x(|conn, root| ask(conn, root, id, "WM_CHANGE_STATE", [ICONIC, 0, 0, 0, 0]));
}

/// Left, right, top and bottom: what the window manager adds around a
/// window, and the shadow an app draws around itself.
fn borders(conn: &RustConnection, id: u32) -> ([i32; 4], [i32; 4]) {
    let four = |name: &str| <[u32; 4]>::try_from(list(conn, id, name)).map(|v| v.map(|n| n.min(500) as i32)).unwrap_or_default();
    (four("_NET_FRAME_EXTENTS"), four("_GTK_FRAME_EXTENTS"))
}

/// A window as you see it: with its title bar, without its shadow.
pub fn frame(id: u32) -> Option<Rect> {
    with_x(|conn, root| {
        let g = conn.get_geometry(id).ok()?.reply().ok()?;
        let at = conn.translate_coordinates(id, root, 0, 0).ok()?.reply().ok()?;
        let (add, shadow) = borders(conn, id);
        let d = |i: usize| add[i] - shadow[i];
        Some(Rect { x: i32::from(at.dst_x) - d(0), y: i32::from(at.dst_y) - d(2), w: i32::from(g.width) + d(0) + d(1), h: i32::from(g.height) + d(2) + d(3) })
    })
}

fn ask_place(id: u32, r: &Rect) {
    with_x(|conn, root| {
        let (add, shadow) = borders(conn, id);
        // x and y are the frame's corner, width and height the app's part.
        let (x, y) = (r.x - shadow[0], r.y - shadow[2]);
        let w = r.w - add[0] - add[1] + shadow[0] + shadow[1];
        let h = r.h - add[2] - add[3] + shadow[2] + shadow[3];
        const NORTH_WEST: u32 = 1;
        const ALL_FOUR: u32 = 0xF << 8;
        const FROM_TASKBAR: u32 = 2 << 12;
        ask(conn, root, id, "_NET_MOVERESIZE_WINDOW", [NORTH_WEST | ALL_FOUR | FROM_TASKBAR, x as u32, y as u32, w.max(50) as u32, h.max(50) as u32])
    });
}

/// Move a window so what you see of it fills `r`. False: it stayed put.
pub fn move_to(id: u32, r: &Rect) -> bool {
    let Some(was) = frame(id) else { return false };
    let front = app_windows().into_iter().find(|w| w.id == id);
    if front.is_some_and(|w| w.max) {
        maximise(id, false);
        std::thread::sleep(Duration::from_millis(120));
    }
    ask_place(id, r);
    std::thread::sleep(Duration::from_millis(120));
    let Some(mut now) = frame(id) else { return false };
    // Window managers don't agree on what the corner is of: once more, by
    // what it's off.
    let off = (r.x - now.x, r.y - now.y);
    if off != (0, 0) && off.0.abs() < 200 && off.1.abs() < 200 {
        ask_place(id, &Rect { x: r.x + off.0, y: r.y + off.1, ..*r });
        std::thread::sleep(Duration::from_millis(80));
        now = frame(id).unwrap_or(now);
    }
    now != was || (now.x - r.x).abs() + (now.y - r.y).abs() < 40
}

/// Each screen without its panels, the main one first.
pub fn screens() -> Vec<Rect> {
    with_x(|conn, root| {
        let found = conn.randr_get_monitors(root, true).ok().and_then(|c| c.reply().ok());
        let mut mons: Vec<_> = found.map(|m| m.monitors).unwrap_or_default();
        mons.sort_by_key(|m| !m.primary);
        let mut all: Vec<Rect> = mons.iter().map(|m| Rect { x: m.x.into(), y: m.y.into(), w: m.width.into(), h: m.height.into() }).collect();
        if all.is_empty() {
            let g = conn.get_geometry(root).ok()?.reply().ok()?;
            all.push(Rect { x: 0, y: 0, w: g.width.into(), h: g.height.into() });
        }
        let desk = list(conn, root, "_NET_CURRENT_DESKTOP").first().copied().unwrap_or(0) as usize;
        let work = list(conn, root, "_NET_WORKAREA");
        let free = work.as_chunks::<4>().0.get(desk).map(|w| Rect { x: w[0] as i32, y: w[1] as i32, w: w[2] as i32, h: w[3] as i32 });
        Some(all.into_iter().map(|m| free.map_or(m, |f| overlap(&m, &f))).collect())
    })
    .unwrap_or_default()
}

/// The part of a screen no panel covers. The whole of it when they don't meet.
fn overlap(screen: &Rect, free: &Rect) -> Rect {
    let (x, y) = (screen.x.max(free.x), screen.y.max(free.y));
    let (w, h) = (screen.right().min(free.right()) - x, screen.bottom().min(free.bottom()) - y);
    if w > 0 && h > 0 { Rect { x, y, w, h } } else { *screen }
}

pub fn work_of(id: u32) -> Option<Rect> {
    let f = frame(id)?;
    let s = screens();
    (!s.is_empty()).then(|| s[geom::best_screen(&f, &s)])
}

// ------------------------------------------------ starting an app again

/// How to start a window's app again: its menu entry, else its program.
/// None when neither would do, such as a script without a menu entry.
pub fn starts_with(w: &Win, entries: &[DesktopEntry]) -> Option<(String, PathBuf)> {
    if let Some(e) = entry_for(w, entries) {
        return Some((e.name.clone(), e.path.clone()));
    }
    let exe = std::fs::read_link(format!("/proc/{}/exe", w.pid)).ok()?;
    let exe = PathBuf::from(linux::not_deleted(&exe.to_string_lossy()));
    let name = exe.file_name()?.to_string_lossy().into_owned();
    // (A Flatpak's program is only there inside its sandbox.)
    (!linux::runs_others(&name) && exe.is_file()).then_some((name, exe))
}

fn entry_for<'a>(w: &Win, entries: &'a [DesktopEntry]) -> Option<&'a DesktopEntry> {
    let same = |a: &str, b: &str| !b.is_empty() && a.eq_ignore_ascii_case(b);
    let stem = |e: &DesktopEntry| e.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Surest first: the file is named after the window, then what else the
    // app goes by, then the program.
    let [inst, class] = &w.class;
    entries
        .iter()
        .find(|e| same(&stem(e), class) || same(&stem(e), inst))
        .or_else(|| entries.iter().find(|e| e.also.iter().any(|n| same(n, class) || same(n, inst)) || same(&e.name, class)))
        .or_else(|| entries.iter().find(|e| e.also.iter().any(|n| same(n, &w.app))))
}

pub fn launch(path: &Path) -> Result<(), String> {
    if path.extension().is_some_and(|e| e == "desktop") {
        return linux::launch_desktop(path);
    }
    let mut c = linux::command(path);
    if let Some(h) = linux::home() {
        c.current_dir(h);
    }
    linux::start(&mut c).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(app: &str, inst: &str, class: &str) -> Win {
        Win { id: 1, pid: 0, app: app.into(), class: [inst.into(), class.into()], title: String::new(), min: false, max: false, above: false }
    }

    #[test]
    fn a_window_finds_its_menu_entry() {
        let e = |file: &str, name: &str, also: &[&str]| DesktopEntry { path: format!("/usr/share/applications/{file}.desktop").into(), name: name.into(), icon: None, exec: None, also: also.iter().map(|s| s.to_string()).collect() };
        let all = [e("org.gnome.Nautilus", "Files", &["Nautilus", "nautilus"]), e("firefox", "Firefox", &["firefox"]), e("com.spotify.Client", "Spotify", &["Client"])];
        let name = |w: Win| entry_for(&w, &all).map(|e| e.name.clone());
        assert_eq!(name(win("nautilus", "org.gnome.Nautilus", "org.gnome.Nautilus")).as_deref(), Some("Files"));
        assert_eq!(name(win("firefox-bin", "Navigator", "firefox")).as_deref(), Some("Firefox"));
        assert_eq!(name(win("spotify", "spotify", "Spotify")).as_deref(), Some("Spotify"));
        assert_eq!(name(win("xterm", "", "")), None);
    }

    #[test]
    fn panels_are_left_out_of_a_screen() {
        let s = Rect { x: 1920, y: 0, w: 1920, h: 1080 };
        assert_eq!(overlap(&s, &Rect { x: 0, y: 30, w: 3840, h: 1000 }), Rect { x: 1920, y: 30, w: 1920, h: 1000 });
        assert_eq!(overlap(&s, &Rect { x: 0, y: 0, w: 1920, h: 1080 }), s);
    }
}
