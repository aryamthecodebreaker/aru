//! Linux helpers shared by the system readers: X11 queries (Aru runs as an
//! X11 client, through XWayland on Wayland desktops; see main.rs), desktop
//! entries for the app list, icon lookup, and running small commands.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

/// The environment Aru was started in, without what its AppImage added. That
/// points programs at Aru's own copies of system libraries, settings and even
/// Python: other programs started with it fail or look wrong.
fn outside_env() -> &'static Vec<(std::ffi::OsString, std::ffi::OsString)> {
    use std::os::unix::ffi::OsStringExt;
    static ENV: OnceLock<Vec<(std::ffi::OsString, std::ffi::OsString)>> = OnceLock::new();
    ENV.get_or_init(|| {
        let text = |b: &[u8]| std::ffi::OsString::from_vec(b.to_vec());
        // As it was at the start: Aru sets a few for itself (main.rs).
        let raw = std::fs::read("/proc/self/environ").unwrap_or_default();
        let vars = raw.split(|b| *b == 0).filter_map(|l| {
            let at = l.iter().position(|b| *b == b'=').filter(|at| *at > 0)?;
            Some((text(&l[..at]), text(&l[at + 1..])))
        });
        let appdir = std::env::var("APPDIR").ok().filter(|d| !d.is_empty());
        vars.filter_map(|(k, v)| match (&appdir, k.to_str(), v.to_str()) {
            (Some(dir), Some(name), Some(value)) => without_appdir(name, value, dir).map(|v| (k, v.into())),
            _ => Some((k, v)),
        })
        .collect()
    })
}

/// What a variable was before the AppImage at `dir` changed it. None: it
/// wasn't there.
fn without_appdir(name: &str, value: &str, dir: &str) -> Option<String> {
    // The AppImage's own, and a theme it forces on GTK apps.
    if ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GTK_THEME"].contains(&name) {
        return None;
    }
    // Whole folders: /app2 isn't in /app, and a link that mentions it isn't a path.
    let own = |p: &&str| Path::new(p).starts_with(dir);
    if !value.split(':').any(|p| own(&p)) {
        return Some(value.to_string());
    }
    // An empty entry can mean something (in MANPATH), but not all by itself:
    // that's what is left when the AppImage added to a variable that wasn't there.
    let kept: Vec<&str> = value.split(':').filter(|p| !own(p)).collect();
    kept.iter().any(|p| !p.is_empty()).then(|| kept.join(":"))
}

/// Put this process' environment back to that, just before Aru starts itself
/// again after an update. The new copy would take what Aru set for itself
/// (GDK_BACKEND, GST_REGISTRY...) for the desktop's own and hand it to every
/// app it opens.
pub fn restore_env() {
    let was = outside_env();
    for (k, _) in std::env::vars_os() {
        if !was.iter().any(|(name, _)| *name == k) && k != "APPIMAGE" {
            std::env::remove_var(k);
        }
    }
    was.iter().for_each(|(k, v)| std::env::set_var(k, v));
}

/// Can Aru put a new version in its own place? Not when a package manager or
/// an administrator put it where the user can't write.
pub fn can_replace_itself() -> bool {
    if matches!(tauri::utils::platform::bundle_type(), Some(tauri::utils::config::BundleType::Deb)) {
        return has("dpkg");
    }
    let image = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()).map(PathBuf::from);
    image.or_else(|| std::env::current_exe().ok()).is_some_and(|f| replaceable(&f))
}

fn replaceable(file: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    // Its folder: the old file is moved out of it and a new one made.
    let Some(dir) = file.parent().and_then(|d| std::ffi::CString::new(d.as_os_str().as_bytes()).ok()) else { return false };
    // SAFETY: a terminated string that outlives the call.
    unsafe { libc::access(dir.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

/// A command for another program, to run as if started from the desktop.
/// Use this instead of `Command::new` for anything that isn't Aru itself.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.env_clear().envs(outside_env().iter().map(|(k, v)| (k, v)));
    c
}

/// Run a command and return its stdout, or an error string. Never waits
/// for more than about five seconds.
pub fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    finish(cmd, command(cmd).args(args))
}

/// `run`, for output whose words are read: not in the user's language.
pub fn run_in_english(cmd: &str, args: &[&str]) -> Result<String, String> {
    finish(cmd, command(cmd).args(args).env("LC_ALL", "C"))
}

/// Start a program and leave it be. Nobody waiting for it would keep it in
/// the process list as a zombie after it ends.
pub fn start(cmd: &mut Command) -> std::io::Result<()> {
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn finish(cmd: &str, c: &mut Command) -> Result<String, String> {
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { format!("{cmd} not found") } else { e.to_string() })?;
    // Read while it runs: a full pipe (64 KB) would stop it from finishing.
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let start = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > Duration::from_secs(5) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{cmd} timed out"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => return Err(e.to_string()),
        }
    };
    // Something it started may still hold the pipe open, so don't wait for long.
    let text = |rx: std::sync::mpsc::Receiver<Vec<u8>>| String::from_utf8_lossy(&rx.recv_timeout(Duration::from_secs(1)).unwrap_or_default()).to_string();
    if status.success() {
        Ok(text(stdout))
    } else {
        let err = text(stderr).trim().to_string();
        Err(if err.is_empty() { format!("{cmd} failed") } else { err })
    }
}

/// Read a pipe to its end on its own thread.
fn drain(pipe: Option<impl std::io::Read + Send + 'static>) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });
    rx
}

/// Is a command on PATH? (A whole path works too.)
pub fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| runnable(&d.join(cmd))))
}

/// A file this user may run.
fn runnable(file: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(name) = std::ffi::CString::new(file.as_os_str().as_bytes()) else { return false };
    // SAFETY: a terminated string that outlives the call.
    file.is_file() && unsafe { libc::access(name.as_ptr(), libc::X_OK) == 0 }
}

/// A Wayland session (Aru itself still talks X11 through XWayland).
pub fn wayland_session() -> bool {
    // (Some scripts empty it to start a program under X11.)
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty()) || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

/// Is a desktop entry (or startup entry) meant for this desktop? Both lists
/// are of names like "GNOME;KDE;"; "Budgie:GNOME" counts as either.
pub fn for_this_desktop(only: Option<&str>, not: Option<&str>) -> bool {
    shown_on(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(), only, not)
}

fn shown_on(desktops: &str, only: Option<&str>, not: Option<&str>) -> bool {
    let here: Vec<&str> = desktops.split(':').filter(|d| !d.is_empty()).collect();
    let listed = |list: &str| list.split(';').any(|x| here.iter().any(|d| d.eq_ignore_ascii_case(x.trim())));
    only.is_none_or(listed) && !not.is_some_and(listed)
}

/// The desktop, lowercased: "kde", or all its names, as in "ubuntu:gnome" and
/// "gnome:custom". Ask whether it contains one.
pub fn desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase()
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

// ------------------------------------------------------------------ X11

struct X {
    conn: RustConnection,
    root: Window,
}

static X11: OnceLock<Option<Mutex<X>>> = OnceLock::new();

pub(crate) fn with_x<T>(f: impl FnOnce(&RustConnection, Window) -> Option<T>) -> Option<T> {
    let x = X11.get_or_init(|| {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        Some(Mutex::new(X { conn, root }))
    });
    let g = x.as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
    f(&g.conn, g.root)
}

/// Is there an X server (or XWayland) to talk to?
pub fn x_answers() -> bool {
    with_x(|_, _| Some(())).is_some()
}

pub(crate) fn atom(conn: &RustConnection, name: &str) -> Option<u32> {
    Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom)
}

fn prop_u32(conn: &RustConnection, win: Window, name: &str) -> Option<u32> {
    let a = atom(conn, name)?;
    let r = conn.get_property(false, win, a, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?;
    let v = r.value32()?.next();
    v
}

/// The pid of the focused window's program (X11 windows only: on Wayland a
/// native window in front reads as none).
pub fn active_pid() -> Option<u32> {
    with_x(|conn, root| {
        let win = prop_u32(conn, root, "_NET_ACTIVE_WINDOW").filter(|w| *w != 0)?;
        window_pid(conn, win)
    })
}

/// The pid of the program behind a window. The X server knows it best: an app
/// in a sandbox (Flatpak) writes down the number it has in there, "2" or so.
fn window_pid(conn: &RustConnection, win: Window) -> Option<u32> {
    use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
    let spec = ClientIdSpec { client: win, mask: ClientIdMask::LOCAL_CLIENT_PID };
    let known = conn.res_query_client_ids(&[spec]).ok().and_then(|c| c.reply().ok()).and_then(|r| r.ids.first()?.value.first().copied());
    known.or_else(|| prop_u32(conn, win, "_NET_WM_PID")).filter(|p| *p != 0)
}

/// The focused X11 window, or 0 when it's one of Aru's own (or none).
pub fn active_window_not_ours() -> u32 {
    with_x(|conn, root| {
        let win = prop_u32(conn, root, "_NET_ACTIVE_WINDOW").filter(|w| *w != 0)?;
        let pid = prop_u32(conn, win, "_NET_WM_PID");
        (pid != Some(std::process::id())).then_some(win)
    })
    .unwrap_or(0)
}

/// Every app window the window manager lists, front first: its id, its
/// program's pid (0 when it doesn't say) and its title.
pub fn windows() -> Vec<(u32, u32, String)> {
    with_x(|conn, root| {
        let read = |win: Window, name: &str, len: u32| conn.get_property(false, win, atom(conn, name)?, AtomEnum::ANY, 0, len).ok()?.reply().ok();
        let list = read(root, "_NET_CLIENT_LIST_STACKING", 4096).filter(|r| r.value_len > 0).or_else(|| read(root, "_NET_CLIENT_LIST", 4096))?;
        let mut ids: Vec<u32> = list.value32()?.collect();
        ids.reverse();
        // (Older apps, such as xterm, only set the older name.)
        let named = |w: u32, name: &str| read(w, name, 256).map(|r| String::from_utf8_lossy(&r.value).into_owned()).filter(|t| !t.is_empty());
        let title = |w: u32| named(w, "_NET_WM_NAME").or_else(|| named(w, "WM_NAME")).unwrap_or_default();
        Some(ids.into_iter().map(|w| (w, window_pid(conn, w).unwrap_or(0), title(w))).collect())
    })
    .unwrap_or_default()
}

/// The app window that `win` is, or is a part of.
pub fn app_window_of(win: u32, is_app: impl Fn(u32) -> bool) -> Option<u32> {
    with_x(|conn, root| {
        let mut w = win;
        while w != root && w != 0 {
            if is_app(w) {
                return Some(w);
            }
            w = conn.query_tree(w).ok()?.reply().ok()?.parent;
        }
        None
    })
}

/// Give the keyboard back to a window (EWMH _NET_ACTIVE_WINDOW request,
/// sent as a pager so window managers don't refuse it as focus stealing).
pub fn activate_window(win: u32) {
    if win == 0 {
        return;
    }
    with_x(|conn, root| {
        use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
        let a = atom(conn, "_NET_ACTIVE_WINDOW")?;
        let ev = ClientMessageEvent::new(32, win, a, [2u32, 0, 0, 0, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev).ok()?;
        conn.flush().ok()
    });
}

/// Ask a window to close, as its X button does.
pub fn close_window(win: u32) {
    with_x(|conn, root| {
        use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
        let ev = ClientMessageEvent::new(32, win, atom(conn, "_NET_CLOSE_WINDOW")?, [0u32, 2, 0, 0, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev).ok()?;
        conn.flush().ok()
    });
}

/// The window manager's name, as it gives it ("GNOME Shell", "bspwm").
pub fn window_manager() -> Option<String> {
    with_x(|conn, root| {
        let win = prop_u32(conn, root, "_NET_SUPPORTING_WM_CHECK").filter(|w| *w != 0)?;
        let r = conn.get_property(false, win, atom(conn, "_NET_WM_NAME")?, AtomEnum::ANY, 0, 64).ok()?.reply().ok()?;
        Some(String::from_utf8_lossy(&r.value).trim().to_string()).filter(|n| !n.is_empty())
    })
}

/// Is a compositor running? It owns this selection while it does.
pub fn composited() -> bool {
    with_x(|conn, _| Some(conn.get_selection_owner(atom(conn, "_NET_WM_CM_S0")?).ok()?.reply().ok()?.owner != 0)).unwrap_or(false)
}

/// The pointer on the whole desktop. On Wayland it's only known while it's
/// over an X11 window; anywhere else the X server repeats the last spot it
/// saw, so that reads as `Pointer::Elsewhere`. Hyprland says it itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    At(i32, i32),
    Elsewhere,
}

pub fn pointer() -> Option<Pointer> {
    if super::hyprland::here() {
        return super::hyprland::pointer(screen).map(|(x, y)| Pointer::At(x, y));
    }
    let wayland = wayland_session();
    with_x(|conn, root| {
        let r = conn.query_pointer(root).ok()?.reply().ok()?;
        Some(if wayland && r.child == 0 { Pointer::Elsewhere } else { Pointer::At(r.root_x.into(), r.root_y.into()) })
    })
}

/// Where a screen is on the desktop, by the name of its socket (`DP-1`).
fn screen(name: &str) -> Option<[f64; 4]> {
    use x11rb::protocol::randr::ConnectionExt;
    with_x(|conn, root| {
        let list = conn.randr_get_monitors(root, true).ok()?.reply().ok()?.monitors;
        let name = atom(conn, name)?;
        let m = list.iter().find(|m| m.name == name)?;
        Some([m.x.into(), m.y.into(), m.width.into(), m.height.into()])
    })
}

/// A window's top left corner on the desktop.
pub fn corner(win: u32) -> Option<(i32, i32)> {
    with_x(|conn, root| {
        let r = conn.translate_coordinates(win, root, 0, 0).ok()?.reply().ok()?;
        Some((r.dst_x.into(), r.dst_y.into()))
    })
}

/// The window the keyboard goes to, unless it is one of Aru's own.
pub fn focus_not_ours() -> u32 {
    with_x(|conn, _| {
        // 0 and 1 mean "none" and "whatever the pointer is over".
        let win = conn.get_input_focus().ok()?.reply().ok()?.focus;
        (win > 1 && prop_u32(conn, win, "_NET_WM_PID") != Some(std::process::id())).then_some(win)
    })
    .unwrap_or(0)
}

/// Ask the window manager for the keyboard as a taskbar would, on the user's
/// behalf: KDE ignores apps that ask for themselves while another is in use.
pub fn activate(win: u32) {
    with_x(|conn, root| {
        use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
        const FROM_USER: u32 = 2;
        let ask = ClientMessageEvent::new(32, win, atom(conn, "_NET_ACTIVE_WINDOW")?, [FROM_USER, x11rb::CURRENT_TIME, 0, 0, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ask).ok()?;
        conn.flush().ok()
    });
}

/// Send the keyboard to a window directly, without the window manager.
pub fn focus(win: u32) {
    with_x(|conn, _| {
        use x11rb::protocol::xproto::{InputFocus, MapState};
        // Asking for a window that isn't on screen is an error.
        if conn.get_window_attributes(win).ok()?.reply().ok()?.map_state != MapState::VIEWABLE {
            return None;
        }
        conn.set_input_focus(InputFocus::POINTER_ROOT, win, x11rb::CURRENT_TIME).ok()?.check().ok()
    });
}

/// Call a window an urgent notification. KDE keeps ordinary ones under
/// full-screen apps and has its own name for these.
pub fn urgent(win: u32) {
    with_x(|conn, _| {
        use x11rb::protocol::xproto::PropMode;
        use x11rb::wrapper::ConnectionExt as _;
        let kinds = [atom(conn, "_KDE_NET_WM_WINDOW_TYPE_CRITICAL_NOTIFICATION")?, atom(conn, "_NET_WM_WINDOW_TYPE_NOTIFICATION")?];
        conn.change_property32(PropMode::REPLACE, win, atom(conn, "_NET_WM_WINDOW_TYPE")?, AtomEnum::ATOM, &kinds).ok()?.check().ok()
    });
}

pub fn raise(win: u32) {
    with_x(|conn, _| {
        use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};
        conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)).ok()?;
        conn.flush().ok()
    });
}

/// Stop X11's own screen saver and power saving, until told otherwise or
/// until Aru ends.
pub fn hold_screen_saver(on: bool) -> bool {
    with_x(|conn, _| {
        use x11rb::protocol::screensaver::ConnectionExt as _;
        conn.screensaver_query_version(1, 1).ok()?.reply().ok()?;
        conn.screensaver_suspend(on.into()).ok()?.check().ok()
    })
    .is_some()
}

/// Ask picom and compton not to draw a shadow for a window. Theirs is for the
/// whole window, see-through parts too.
pub fn no_shadow(win: u32) {
    with_x(|conn, _| {
        use x11rb::protocol::xproto::{AtomEnum, PropMode};
        use x11rb::wrapper::ConnectionExt as _;
        let name = atom(conn, "_COMPTON_SHADOW")?;
        conn.change_property32(PropMode::REPLACE, win, name, AtomEnum::CARDINAL, &[0]).ok()?;
        conn.flush().ok()
    });
}

/// Cut a window to these rectangles (x, y, width, height), or make it whole
/// again with None.
pub fn set_outline(win: u32, rows: Option<Vec<(i32, i32, i32, i32)>>) {
    with_x(|conn, _| {
        use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
        use x11rb::protocol::xproto::{ClipOrdering, Rectangle};
        match rows {
            Some(rows) => {
                let size = |v: i32| v.clamp(0, u16::MAX.into()) as u16;
                let rects: Vec<Rectangle> = rows.iter().map(|r| Rectangle { x: r.0 as i16, y: r.1 as i16, width: size(r.2), height: size(r.3) }).collect();
                conn.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, win, 0, 0, &rects).ok()?;
            }
            None => {
                conn.shape_mask(SO::SET, SK::BOUNDING, win, 0, 0, x11rb::NONE).ok()?;
            }
        }
        conn.flush().ok()
    });
}

/// Is an app's window stacked above `win`? Window managers wrap app windows
/// in frames, so it's the outermost ones that are compared.
pub fn app_window_above(win: u32) -> bool {
    with_x(|conn, root| {
        let order = conn.query_tree(root).ok()?.reply().ok()?.children;
        let above: Vec<Window> = order.into_iter().skip_while(|w| *w != win).skip(1).collect();
        if above.is_empty() {
            return Some(false);
        }
        let r = conn.get_property(false, root, atom(conn, "_NET_CLIENT_LIST")?, AtomEnum::WINDOW, 0, 4096).ok()?.reply().ok()?;
        let apps: Vec<Window> = r.value32()?.collect();
        let shown = |w: Window| {
            use x11rb::protocol::xproto::MapState;
            conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE)
        };
        Some(apps.into_iter().filter(|w| *w != win && shown(*w)).any(|app| {
            let mut w = app;
            loop {
                match conn.query_tree(w).ok().and_then(|c| c.reply().ok()).map(|t| t.parent) {
                    Some(p) if p == root => return above.contains(&w),
                    Some(p) if p != 0 => w = p,
                    _ => return false,
                }
            }
        }))
    })
    .unwrap_or(false)
}

/// Is the window in front full screen, on the screen at (x, y, width, height)?
/// On Wayland that's X11 windows, and all of them where the desktop tells.
pub fn fullscreen_on(screen: (i32, i32, i32, i32)) -> bool {
    if wayland_session() && super::wayland::fullscreen_on((screen.0, screen.1)) {
        return true;
    }
    with_x(|conn, root| {
        let win = prop_u32(conn, root, "_NET_ACTIVE_WINDOW").filter(|w| *w != 0)?;
        if prop_u32(conn, win, "_NET_WM_PID") == Some(std::process::id()) {
            return None;
        }
        let full = atom(conn, "_NET_WM_STATE_FULLSCREEN")?;
        let r = conn.get_property(false, win, atom(conn, "_NET_WM_STATE")?, AtomEnum::ATOM, 0, 64).ok()?.reply().ok()?;
        if !r.value32()?.any(|a| a == full) {
            return Some(false);
        }
        let g = conn.get_geometry(win).ok()?.reply().ok()?;
        let at = conn.translate_coordinates(win, root, 0, 0).ok()?.reply().ok()?;
        // Its border, which some (xterm on i3) keep in full screen, counts too.
        let edge = i32::from(g.border_width);
        let (l, t) = (i32::from(at.dst_x), i32::from(at.dst_y));
        Some(crate::notch::covers((l - edge, t - edge, l + i32::from(g.width) + edge, t + i32::from(g.height) + edge), screen))
    })
    .unwrap_or(false)
}

/// The name of the focused app ("firefox", "code"...).
pub fn frontmost() -> Option<String> {
    if let Some(n) = active_pid().and_then(|pid| app_name(pid, &active_class().unwrap_or_default())) {
        return Some(n);
    }
    if wayland_session() { super::wayland::front_app() } else { None }
}

/// What to call the app of a window, by its program or, where that says
/// nothing, by the window's class.
pub fn app_name(pid: u32, class: &str) -> Option<String> {
    let class = Some(class.to_string()).filter(|c| !c.is_empty());
    match process_name(pid) {
        Some(n) if runs_others(&n) => class.or(Some(n)),
        n => n.or(class),
    }
}

/// Programs that run other apps, whose own name says nothing: "python3.12",
/// "java", "electron39", "wine64-preloader".
pub fn runs_others(program: &str) -> bool {
    let name = program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    matches!(name, "python" | "java" | "electron" | "node" | "gjs-console" | "perl" | "ruby" | "mono" | "mono-sgen") || name.starts_with("wine")
}

/// The app the focused window says it belongs to (the second half of its WM_CLASS).
fn active_class() -> Option<String> {
    with_x(|conn, root| {
        let win = prop_u32(conn, root, "_NET_ACTIVE_WINDOW").filter(|w| *w != 0)?;
        let r = conn.get_property(false, win, AtomEnum::WM_CLASS, AtomEnum::ANY, 0, 64).ok()?.reply().ok()?;
        let text = String::from_utf8_lossy(&r.value).into_owned();
        text.split('\0').nth(1).filter(|c| !c.is_empty()).map(str::to_string)
    })
}

/// Linux adds " (deleted)" to a running program's path once an update has
/// replaced its file. It's still the same app.
pub fn not_deleted(exe: &str) -> &str {
    exe.strip_suffix(" (deleted)").unwrap_or(exe)
}

/// The program's short name, from its executable (not the 15-char comm).
pub fn process_name(pid: u32) -> Option<String> {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    let from_exe = exe.as_ref().and_then(|p| p.file_name()).map(|n| not_deleted(&n.to_string_lossy()).to_string());
    let name = from_exe.or_else(|| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|s| s.trim().to_string()))?;
    (!name.is_empty()).then_some(name)
}

/// Seconds since the last key press or mouse move. X11 screen saver
/// extension; on Wayland, what the desktop tells, or GNOME's idle monitor.
pub fn idle_secs() -> u64 {
    if !wayland_session() {
        let ms = with_x(|conn, root| {
            use x11rb::protocol::screensaver::ConnectionExt as _;
            Some(conn.screensaver_query_info(root).ok()?.reply().ok()?.ms_since_user_input)
        });
        if let Some(ms) = ms {
            return ms as u64 / 1000;
        }
    } else if let Some(secs) = super::wayland::idle_secs() {
        return secs;
    }
    run(
        "gdbus",
        &["call", "--session", "--dest", "org.gnome.Mutter.IdleMonitor", "--object-path", "/org/gnome/Mutter/IdleMonitor/Core", "--method", "org.gnome.Mutter.IdleMonitor.GetIdletime"],
    )
    .ok()
    .and_then(|s| parse_gdbus_u64(&s))
    .map(|ms| ms / 1000)
    .unwrap_or(0)
}

/// "(uint64 1234,)" -> 1234
pub fn parse_gdbus_u64(s: &str) -> Option<u64> {
    s.split(|c: char| !c.is_ascii_digit()).filter(|t| !t.is_empty()).nth(1).and_then(|t| t.parse().ok())
}

/// Is the left mouse button held? (X11 pointer state; XWayland only knows
/// while the pointer is over an X11 window such as the notch.)
pub fn left_button_down() -> bool {
    with_x(|conn, root| {
        let r = conn.query_pointer(root).ok()?.reply().ok()?;
        Some(u16::from(r.mask) & u16::from(x11rb::protocol::xproto::KeyButMask::BUTTON1) != 0)
    })
    .unwrap_or(false)
}

/// Pids that own a normal top-level window (the task manager's "Apps").
pub fn windowed_pids() -> std::collections::HashSet<u32> {
    with_x(|conn, root| {
        let list = atom(conn, "_NET_CLIENT_LIST")?;
        let r = conn.get_property(false, root, list, AtomEnum::WINDOW, 0, 4096).ok()?.reply().ok()?;
        let wins: Vec<u32> = r.value32()?.collect();
        Some(wins.into_iter().filter_map(|w| window_pid(conn, w)).collect())
    })
    .unwrap_or_default()
}

/// The clipboard's formats (TARGETS), so copies that a password manager
/// marks private can stay out of history. None when it can't be read.
pub fn clipboard_targets() -> Option<Vec<String>> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let win = conn.generate_id().ok()?;
    use x11rb::protocol::xproto::{CreateWindowAux, WindowClass};
    conn.create_window(0, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new()).ok()?;
    let clip = atom(&conn, "CLIPBOARD")?;
    let targets = atom(&conn, "TARGETS")?;
    let dest = atom(&conn, "ARU_TARGETS")?;
    conn.convert_selection(win, clip, targets, dest, x11rb::CURRENT_TIME).ok()?;
    conn.flush().ok()?;
    let start = std::time::Instant::now();
    let got = loop {
        if start.elapsed() > Duration::from_millis(400) {
            break false;
        }
        match conn.poll_for_event() {
            Ok(Some(x11rb::protocol::Event::SelectionNotify(e))) => break e.property != 0,
            Ok(Some(_)) => {}
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => break false,
        }
    };
    if !got {
        return None;
    }
    let r = conn.get_property(true, win, dest, AtomEnum::ATOM, 0, 1024).ok()?.reply().ok()?;
    let atoms: Vec<u32> = r.value32()?.collect();
    let names = atoms.iter().filter_map(|a| Some(String::from_utf8_lossy(&conn.get_atom_name(*a).ok()?.reply().ok()?.name).to_string())).collect();
    Some(names)
}

// ------------------------------------------------------- desktop entries

#[derive(Debug, Clone, PartialEq)]
pub struct DesktopEntry {
    pub path: PathBuf,
    pub name: String,
    pub icon: Option<String>,
    pub exec: Option<String>,
    /// Other names people know it by: in English, and its program's.
    pub also: Vec<String>,
    /// What its windows call themselves (StartupWMClass), if it says.
    pub wm_class: Option<String>,
}

/// What the `[Desktop Entry]` group of a .desktop file says.
pub fn desktop_keys(text: &str) -> HashMap<String, String> {
    let mut in_main = false;
    let mut kv = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
        } else if in_main && !line.starts_with('#') {
            if let Some((k, v)) = line.split_once('=') {
                kv.entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
            }
        }
    }
    kv
}

/// A name in the user's language, as people should read it. `locale` is like
/// "pt_BR" or "ca_ES@valencia".
pub fn name_in(kv: &HashMap<String, String>, locale: Option<&str>) -> Option<String> {
    let named = |l: &String| kv.get(&format!("Name[{l}]")).filter(|n| !n.is_empty());
    locale.and_then(|l| locale_names(l).iter().find_map(named)).or_else(|| kv.get("Name")).map(|n| unescaped(n))
}

/// Whether a desktop file starts a program: with a command, or over D-Bus.
pub fn runs(kv: &HashMap<String, String>) -> bool {
    let is = |k: &str, v: &str| kv.get(k).is_some_and(|x| x.eq_ignore_ascii_case(v));
    kv.get("Type").is_some_and(|t| t == "Application") && (kv.get("Exec").is_some_and(|e| !e.is_empty()) || is("DBusActivatable", "true"))
}

/// The program in a desktop file's command, without the quotes it may need.
pub fn first_word(exec: &str) -> Option<String> {
    let exec = exec.trim();
    let Some(quoted) = exec.strip_prefix('"') else { return exec.split_whitespace().next().map(str::to_string) };
    // Inside quotes a backslash is written twice in the file, and keeps the next one.
    let quoted = quoted.replace("\\\\", "\\");
    let mut out = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next().filter(|c| *c != '"') {
        out.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    Some(out).filter(|w| !w.is_empty())
}

/// The user's language as desktop files write it.
pub fn locale() -> Option<String> {
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    set("LC_ALL").or_else(|| set("LC_MESSAGES")).or_else(|| set("LANG"))
}

/// The names to look for, best first: lang_COUNTRY@MODIFIER, lang_COUNTRY,
/// lang@MODIFIER, lang.
fn locale_names(locale: &str) -> Vec<String> {
    let (rest, modifier) = locale.split_once('@').map_or((locale, None), |(r, m)| (r, Some(m)));
    let whole = rest.split('.').next().unwrap_or(rest);
    let lang = whole.split('_').next().unwrap_or(whole);
    let mut out: Vec<String> = Vec::new();
    for l in [whole, lang] {
        let with = modifier.map(|m| format!("{l}@{m}"));
        for name in with.into_iter().chain([l.to_string()]) {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// `\s`, `\n`, `\t`, `\r` and `\\` in a desktop file's text. A name is one line.
fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, if c == '\\' { chars.next() } else { None }) {
            ('\\', Some('s' | 'n' | 't' | 'r')) => out.push(' '),
            ('\\', Some('\\') | None) => out.push('\\'),
            ('\\', Some(other)) => out.extend(['\\', other]),
            _ => out.push(c),
        }
    }
    out
}

/// "Files" is also "Nautilus": from `org.gnome.Nautilus.desktop`, or from the
/// program it runs. Not from what only starts another program.
fn known_as(path: &Path, exec: Option<&str>) -> Vec<String> {
    const STARTERS: &[&str] = &["env", "sh", "bash", "flatpak", "snap", "gtk-launch", "gapplication", "xdg-open", "pkexec", "steam", "wine"];
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let first = exec.and_then(first_word);
    let program = first.as_deref().and_then(|p| p.rsplit('/').next()).filter(|p| !STARTERS.contains(p) && !runs_others(p));
    [stem.rsplit('.').next().map(str::to_string), program.map(str::to_string)].into_iter().flatten().collect()
}

/// The `[Desktop Entry]` group of a .desktop file, for apps meant to show
/// in menus. `locale` like "pt_BR" picks Name[pt_BR], else Name[pt].
pub fn parse_desktop(text: &str, locale: Option<&str>) -> Option<(String, Option<String>, Option<String>)> {
    let kv = desktop_keys(text);
    if !runs(&kv) {
        return None;
    }
    let yes = |k: &str| kv.get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if yes("NoDisplay") || yes("Hidden") || yes("Terminal") && !kv.contains_key("Categories") {
        return None;
    }
    let list = |k: &str| kv.get(k).map(String::as_str);
    if !for_this_desktop(list("OnlyShowIn"), list("NotShowIn")) {
        return None;
    }
    // An entry can outlive its program, or come before it.
    if list("TryExec").is_some_and(|p| !p.is_empty() && !has(p)) {
        return None;
    }
    let name = name_in(&kv, locale)?;
    Some((name, kv.get("Icon").cloned(), kv.get("Exec").cloned()))
}

fn data_dirs() -> Vec<PathBuf> {
    let set = |k: &str| std::env::var(k).ok();
    let mut v = data_dirs_from(set("XDG_DATA_HOME").as_deref(), set("XDG_DATA_DIRS").as_deref(), home());
    if let Some(h) = home() {
        v.push(h.join(".local/share/flatpak/exports/share"));
    }
    v.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    v.push(PathBuf::from("/var/lib/snapd/desktop"));
    let mut seen = std::collections::HashSet::new();
    v.retain(|d| seen.insert(d.clone()));
    v
}

/// The specification's folders. A path that isn't whole has to be ignored.
fn data_dirs_from(own: Option<&str>, shared: Option<&str>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let own = own.map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| Some(home?.join(".local/share")));
    let shared = shared.filter(|s| !s.is_empty()).unwrap_or("/usr/local/share:/usr/share");
    own.into_iter().chain(shared.split(':').map(PathBuf::from).filter(|d| d.is_absolute())).collect()
}

/// A .desktop file's id: its place in its applications folder, with dashes.
fn desktop_id(path: &Path, dirs: &[PathBuf]) -> Option<String> {
    let inside = dirs.iter().find_map(|d| path.strip_prefix(d.join("applications")).ok());
    Some(inside.or_else(|| path.file_name().map(Path::new))?.to_string_lossy().replace('/', "-"))
}

/// Apps from every applications folder; the first file with a given id wins
/// (the user's own copy beats the system one), like menus do.
pub fn desktop_entries() -> Vec<DesktopEntry> {
    let locale = locale();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for d in data_dirs() {
        let dir = d.join("applications");
        // (Wine makes a folder in a folder for each part of its Start menu.)
        for e in walkdir::WalkDir::new(&dir).max_depth(16).into_iter().flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("desktop") {
                continue;
            }
            let id = desktop_id(p, std::slice::from_ref(&d)).unwrap_or_default();
            if !seen.insert(id) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(p) else { continue };
            if let Some((name, icon, exec)) = parse_desktop(&text, locale.as_deref()) {
                let also = parse_desktop(&text, None).map(|(plain, ..)| plain).into_iter().chain(known_as(p, exec.as_deref())).collect();
                out.push(DesktopEntry { path: p.to_path_buf(), name, icon, exec, also, wm_class: desktop_keys(&text).remove("StartupWMClass").filter(|c| !c.is_empty()) });
            }
        }
    }
    out
}

/// The file GTK would show for an icon name: from the user's own icon theme
/// and all it builds on, mostly SVG. GTK may only be asked on the main thread.
pub fn themed_icon(app: &tauri::AppHandle, name: &str, px: i32) -> Option<Vec<u8>> {
    use gtk::prelude::*;
    let (tx, rx) = std::sync::mpsc::channel();
    let name = name.to_string();
    app.run_on_main_thread(move || {
        let file = gtk::IconTheme::default().and_then(|t| t.lookup_icon(&name, px, gtk::IconLookupFlags::empty())).and_then(|i| i.filename());
        let _ = tx.send(file);
    })
    .ok()?;
    let file = rx.recv_timeout(Duration::from_secs(2)).ok()??;
    picture(&file)
}

/// An icon file's bytes, if it's one a page can show.
fn picture(file: &Path) -> Option<Vec<u8>> {
    let shown = file.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("png") || x.eq_ignore_ascii_case("svg"));
    (shown && file.metadata().ok()?.len() < 1_000_000).then(|| std::fs::read(file).ok()).flatten()
}

/// A PNG (or the SVG at an absolute path) for an icon name, from the usual
/// icon folders, for when GTK can't be asked.
pub fn icon_png(icon: &str) -> Option<Vec<u8>> {
    let p = Path::new(icon);
    if p.is_absolute() {
        return picture(p);
    }
    let themes = ["hicolor", "Adwaita", "breeze", "Papirus", "Yaru", "elementary"];
    let sizes = ["64x64", "48x48", "96x96", "128x128", "256x256", "32x32", "512x512"];
    for d in data_dirs() {
        for t in themes {
            for s in sizes {
                let f = d.join("icons").join(t).join(s).join("apps").join(format!("{icon}.png"));
                if let Some(b) = picture(&f) {
                    return Some(b);
                }
            }
        }
        if let Some(b) = picture(&d.join("pixmaps").join(format!("{icon}.png"))) {
            return Some(b);
        }
    }
    picture(Path::new(&format!("/usr/share/pixmaps/{icon}.png")))
}

/// Open a .desktop file the way the app menu does.
pub fn launch_desktop(path: &Path) -> Result<(), String> {
    // Before GLib 2.67, gio had no `launch` and says so.
    if has("gio") {
        let mut gio = command("gio");
        let mut child = gio.arg("launch").arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        // It may last as long as the app does. Failing, it's done at once.
        std::thread::sleep(Duration::from_millis(150));
        if !matches!(child.try_wait(), Ok(Some(s)) if !s.success()) {
            std::thread::spawn(move || child.wait());
            return Ok(());
        }
    }
    let id = desktop_id(path, &data_dirs()).ok_or("bad app")?;
    start(command("gtk-launch").arg(id)).map_err(|e| e.to_string())
}

/// Open a file, folder or link with its default app.
pub fn xdg_open(target: &str) -> Result<(), String> {
    // (xdg-open can last as long as the app it opened.)
    start(command("xdg-open").arg(target)).map_err(|e| e.to_string())
}

/// The page's `openUrl`, in place of the opener plugin's own, which starts
/// the browser with the AppImage's environment (see `outside_env`). It keeps
/// the plugin's name, so its permissions, and the kinds of link it allows.
#[tauri::command]
pub async fn open_url(url: String) -> Result<(), String> {
    if !opens(&url) {
        return Err(format!("Not allowed to open {url}"));
    }
    xdg_open(&url)
}

fn opens(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    ["https://", "http://", "mailto:", "tel:"].iter().any(|s| url.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_updated_app_keeps_its_name() {
        assert_eq!(not_deleted("/usr/bin/aru (deleted)"), "/usr/bin/aru");
        assert_eq!(not_deleted("/usr/bin/aru"), "/usr/bin/aru");
    }

    #[test]
    fn programs_that_run_other_apps() {
        assert!(["python3.12", "java", "electron39", "wine64-preloader"].iter().all(|p| runs_others(p)));
        assert!(!["firefox", "code", "nodepad", "gnome-terminal-server"].iter().any(|p| runs_others(p)));
    }

    #[test]
    fn pages_can_only_open_links() {
        assert!(opens("https://tryaru.app") && opens("mailto:a@example.com"));
        assert!(!opens("file:///etc/passwd") && !opens("/usr/bin/true") && !opens("-h"));
    }

    #[test]
    fn other_programs_dont_get_the_appimages_libraries() {
        let d = "/tmp/.mount_AruXyz";
        assert_eq!(without_appdir("LD_LIBRARY_PATH", "/tmp/.mount_AruXyz/usr/lib/:/tmp/.mount_AruXyz/lib/:", d), None);
        assert_eq!(without_appdir("PATH", "/tmp/.mount_AruXyz/usr/bin:/usr/bin:/bin", d).as_deref(), Some("/usr/bin:/bin"));
        assert_eq!(without_appdir("PATH", "/app/bin:/app2/bin:/usr/bin", "/app").as_deref(), Some("/app2/bin:/usr/bin"));
        assert_eq!(without_appdir("OTHER", "https://example.org/app::name", "/app").as_deref(), Some("https://example.org/app::name"));
        assert_eq!(without_appdir("MANPATH", "/app/man:/local:", "/app").as_deref(), Some("/local:"));
        assert_eq!(without_appdir("PYTHONHOME", "/tmp/.mount_AruXyz/usr/", d), None);
        assert_eq!(without_appdir("GTK_THEME", "Adwaita:dark", d), None);
        assert_eq!(without_appdir("LANG", "en_IN.UTF-8", d).as_deref(), Some("en_IN.UTF-8"));
    }

    #[test]
    fn reads_desktop_entries() {
        let t = "[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\nIcon=org.gnome.Nautilus\nExec=nautilus --new-window %U\n\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(parse_desktop(t, None), Some(("Files".into(), Some("org.gnome.Nautilus".into()), Some("nautilus --new-window %U".into()))));
        assert_eq!(parse_desktop(t, Some("de")).unwrap().0, "Dateien");
        assert_eq!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\nNoDisplay=true\n", None), None);
        assert_eq!(parse_desktop("[Desktop Entry]\nType=Link\nName=X\n", None), None);
    }

    #[test]
    fn apps_are_known_by_their_program_too() {
        assert_eq!(known_as(Path::new("/usr/share/applications/org.gnome.Nautilus.desktop"), Some("nautilus --new-window %U")), ["Nautilus", "nautilus"]);
        assert_eq!(known_as(Path::new("/x/com.spotify.Client.desktop"), Some("/usr/bin/flatpak run com.spotify.Client")), ["Client"]);
    }

    #[test]
    fn a_copy_in_a_read_only_place_is_not_replaced() {
        assert!(!replaceable(Path::new("/proc/self/exe")), "not even an administrator can write there");
        assert!(replaceable(&std::env::temp_dir().join("Aru.AppImage")));
    }

    #[test]
    fn entries_for_other_desktops_stay_out() {
        assert!(shown_on("Budgie:GNOME", Some("GNOME;Unity;"), None));
        assert!(shown_on("ubuntu:GNOME", Some("ubuntu;"), None));
        assert!(!shown_on("KDE", Some("GNOME;"), None) && !shown_on("KDE", None, Some("kde;")));
        assert!(shown_on("i3", None, Some("KDE;")) && shown_on("", None, Some("GNOME;")));
        assert!(!shown_on("", Some("GNOME;"), None), "nobody says this is GNOME");
        let t = "[Desktop Entry]\nType=Application\nExec=x\nName=X\nName[pt]=P\nName[pt_BR]=B\n";
        assert_eq!(parse_desktop(t, Some("pt_BR")).unwrap().0, "B");
        assert_eq!(parse_desktop(t, Some("pt_PT")).unwrap().0, "P");
        assert_eq!(parse_desktop(&format!("{t}TryExec=not-a-program-here\n"), None), None);
        assert!(parse_desktop(&format!("{t}TryExec=/bin/sh\n"), None).is_some());
    }

    #[test]
    fn names_as_people_read_them() {
        assert_eq!(locale_names("ca_ES.UTF-8@valencia"), ["ca_ES@valencia", "ca_ES", "ca@valencia", "ca"]);
        assert_eq!(locale_names("de"), ["de"]);
        let t = "[Desktop Entry]\nType = Application\nExec=x\nName=Tom\\sand\\\\Jo\nName[sr]=\u{441}\nName[sr@latin]=s\n";
        assert_eq!(parse_desktop(t, None).unwrap().0, "Tom and\\Jo");
        assert_eq!(parse_desktop(t, Some("sr_RS@latin")).unwrap().0, "s");
        assert_eq!(parse_desktop(t, Some("sr_RS.UTF-8")).unwrap().0, "\u{441}");
    }

    #[test]
    fn where_apps_are_and_what_their_files_are_called() {
        let home = || Some(PathBuf::from("/home/jo"));
        let usual = ["/home/jo/.local/share", "/usr/local/share", "/usr/share"].map(PathBuf::from);
        assert_eq!(data_dirs_from(Some(""), Some(""), home()), usual);
        assert_eq!(data_dirs_from(Some("mine"), Some("/a::b"), home()), ["/home/jo/.local/share", "/a"].map(PathBuf::from));
        let dirs = [PathBuf::from("/usr/share")];
        assert_eq!(desktop_id(Path::new("/usr/share/applications/wine/Programs/A.desktop"), &dirs).as_deref(), Some("wine-Programs-A.desktop"));
        assert_eq!(desktop_id(Path::new("/else/A.desktop"), &dirs).as_deref(), Some("A.desktop"));
    }

    #[test]
    fn a_program_that_cant_run_isnt_there() {
        use std::os::unix::fs::PermissionsExt;
        let f = std::env::temp_dir().join(format!("aru-runnable-{}", std::process::id()));
        std::fs::write(&f, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!has(f.to_str().unwrap()));
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(has(f.to_str().unwrap()) && has("sh"));
        std::fs::remove_file(&f).unwrap();
    }

    #[test]
    fn long_output_doesnt_block_the_command() {
        let out = run("sh", &["-c", "head -c 300000 /dev/zero | tr '\\0' e >&2; head -c 300000 /dev/zero | tr '\\0' o"]).unwrap();
        assert_eq!(out.len(), 300_000);
        assert_eq!(run("sh", &["-c", "echo no >&2; exit 1"]), Err("no".into()));
    }

    #[test]
    fn reads_gdbus_numbers() {
        assert_eq!(parse_gdbus_u64("(uint64 5321,)\n"), Some(5321));
    }

    #[test]
    fn entries_that_start_something() {
        let entry = |more: &str| format!("[Desktop Entry]\nType=Application\nName=Demo\n{more}\n");
        assert_eq!(parse_desktop(&entry(""), None), None);
        assert!(parse_desktop(&entry("DBusActivatable=true"), None).is_some());
        // A translation left empty doesn't take the app away.
        assert_eq!(parse_desktop(&entry("Exec=demo\nName[de]="), Some("de_DE.UTF-8")).unwrap().0, "Demo");
        assert!(!runs(&desktop_keys("")) && !runs(&desktop_keys("[Desktop Entry]\nType=Link\nURL=https://example.org")));
        assert_eq!(first_word(r#""/opt/My App/editor" -f"#).as_deref(), Some("/opt/My App/editor"));
        assert_eq!(first_word(r#""/opt/5\\$ \\"x\\"/run""#).as_deref(), Some(r#"/opt/5$ "x"/run"#));
        assert_eq!(first_word("firefox %u").as_deref(), Some("firefox"));
        assert_eq!(first_word(" "), None);
    }
}
