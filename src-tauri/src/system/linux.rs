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

/// Run a command and return its stdout, or an error string. Never waits
/// for more than about five seconds.
pub fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new(cmd)
        .args(args)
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

/// Is a command on PATH?
pub fn has(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// A Wayland session (Aru itself still talks X11 through XWayland).
pub fn wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

/// The desktop: "gnome", "kde", "xfce", ... lowercased, first entry.
pub fn desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').next_back().unwrap_or("").to_lowercase()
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

fn with_x<T>(f: impl FnOnce(&RustConnection, Window) -> Option<T>) -> Option<T> {
    let x = X11.get_or_init(|| {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        Some(Mutex::new(X { conn, root }))
    });
    let g = x.as_ref()?.lock().unwrap_or_else(|e| e.into_inner());
    f(&g.conn, g.root)
}

fn atom(conn: &RustConnection, name: &str) -> Option<u32> {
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
        prop_u32(conn, win, "_NET_WM_PID").filter(|p| *p != 0)
    })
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
        let title = |w: u32| read(w, "_NET_WM_NAME", 256).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default();
        Some(ids.into_iter().map(|w| (w, prop_u32(conn, w, "_NET_WM_PID").unwrap_or(0), title(w))).collect())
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

/// The name of the focused app ("firefox", "code"...).
pub fn frontmost() -> Option<String> {
    if let Some(pid) = active_pid() {
        if let Some(n) = process_name(pid) {
            return Some(n);
        }
    }
    None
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
/// extension first, then GNOME's idle monitor (works on Wayland too).
pub fn idle_secs() -> u64 {
    if !wayland_session() {
        let ms = with_x(|conn, root| {
            use x11rb::protocol::screensaver::ConnectionExt as _;
            Some(conn.screensaver_query_info(root).ok()?.reply().ok()?.ms_since_user_input)
        });
        if let Some(ms) = ms {
            return ms as u64 / 1000;
        }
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
        Some(wins.into_iter().filter_map(|w| prop_u32(conn, w, "_NET_WM_PID")).collect())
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
}

/// The `[Desktop Entry]` group of a .desktop file, for apps meant to show
/// in menus. `locale` like "de" picks Name[de] when present.
pub fn parse_desktop(text: &str, locale: Option<&str>) -> Option<(String, Option<String>, Option<String>)> {
    let mut in_main = false;
    let mut kv: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            kv.entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
        }
    }
    if kv.get("Type").map(String::as_str) != Some("Application") {
        return None;
    }
    let yes = |k: &str| kv.get(k).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    if yes("NoDisplay") || yes("Hidden") || yes("Terminal") && !kv.contains_key("Categories") {
        return None;
    }
    if let Some(only) = kv.get("OnlyShowIn") {
        let d = desktop();
        if !d.is_empty() && !only.to_lowercase().split(';').any(|x| x == d) {
            return None;
        }
    }
    let name = locale.and_then(|l| kv.get(&format!("Name[{l}]")).cloned()).or_else(|| kv.get("Name").cloned())?;
    Some((name, kv.get("Icon").cloned(), kv.get("Exec").cloned()))
}

fn data_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) => v.push(PathBuf::from(d)),
        None => {
            if let Some(h) = home() {
                v.push(h.join(".local/share"));
            }
        }
    }
    let sys = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    v.extend(sys.split(':').map(PathBuf::from));
    if let Some(h) = home() {
        v.push(h.join(".local/share/flatpak/exports/share"));
    }
    v.push(PathBuf::from("/var/lib/flatpak/exports/share"));
    v.push(PathBuf::from("/var/lib/snapd/desktop"));
    let mut seen = std::collections::HashSet::new();
    v.retain(|d| seen.insert(d.clone()));
    v
}

/// Apps from every applications folder; the first file with a given id wins
/// (the user's own copy beats the system one), like menus do.
pub fn desktop_entries() -> Vec<DesktopEntry> {
    let locale = std::env::var("LANG").ok().and_then(|l| l.split(['_', '.']).next().map(str::to_string));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for d in data_dirs() {
        let dir = d.join("applications");
        for e in walkdir::WalkDir::new(&dir).max_depth(2).into_iter().flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("desktop") {
                continue;
            }
            let id = p.strip_prefix(&dir).map(|r| r.to_string_lossy().replace('/', "-")).unwrap_or_default();
            if !seen.insert(id) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(p) else { continue };
            if let Some((name, icon, exec)) = parse_desktop(&text, locale.as_deref()) {
                out.push(DesktopEntry { path: p.to_path_buf(), name, icon, exec });
            }
        }
    }
    out
}

/// A PNG for an icon name (or an absolute path), from the icon themes.
/// SVG-only icons are rasterised by nothing here and come back None.
pub fn icon_png(icon: &str) -> Option<Vec<u8>> {
    let p = Path::new(icon);
    if p.is_absolute() {
        return (p.extension().and_then(|x| x.to_str()) == Some("png")).then(|| std::fs::read(p).ok()).flatten();
    }
    let themes = ["hicolor", "Adwaita", "breeze", "Papirus", "Yaru", "elementary"];
    let sizes = ["64x64", "48x48", "96x96", "128x128", "256x256", "32x32", "512x512"];
    for d in data_dirs() {
        for t in themes {
            for s in sizes {
                let f = d.join("icons").join(t).join(s).join("apps").join(format!("{icon}.png"));
                if let Ok(b) = std::fs::read(&f) {
                    return Some(b);
                }
            }
        }
        if let Ok(b) = std::fs::read(d.join("pixmaps").join(format!("{icon}.png"))) {
            return Some(b);
        }
    }
    std::fs::read(format!("/usr/share/pixmaps/{icon}.png")).ok()
}

/// Open a .desktop file the way the app menu does.
pub fn launch_desktop(path: &Path) -> Result<(), String> {
    if has("gio") && Command::new("gio").arg("launch").arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() {
        return Ok(());
    }
    let id = path.file_stem().map(|s| s.to_string_lossy().to_string()).ok_or("bad app")?;
    Command::new("gtk-launch").arg(id).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Open a file, folder or link with its default app.
pub fn xdg_open(target: &str) -> Result<(), String> {
    Command::new("xdg-open").arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// The XDG Downloads folder (localised names like ~/Téléchargements).
pub fn downloads_dir() -> Option<PathBuf> {
    let h = home()?;
    let cfg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| h.join(".config"));
    if let Ok(text) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("XDG_DOWNLOAD_DIR=") {
                let v = v.trim().trim_matches('"').replace("$HOME", &h.to_string_lossy());
                let p = PathBuf::from(v);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    Some(h.join("Downloads"))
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
    fn reads_desktop_entries() {
        let t = "[Desktop Entry]\nType=Application\nName=Files\nName[de]=Dateien\nIcon=org.gnome.Nautilus\nExec=nautilus --new-window %U\n\n[Desktop Action new]\nName=New Window\n";
        assert_eq!(parse_desktop(t, None), Some(("Files".into(), Some("org.gnome.Nautilus".into()), Some("nautilus --new-window %U".into()))));
        assert_eq!(parse_desktop(t, Some("de")).unwrap().0, "Dateien");
        assert_eq!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\nNoDisplay=true\n", None), None);
        assert_eq!(parse_desktop("[Desktop Entry]\nType=Link\nName=X\n", None), None);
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
}
