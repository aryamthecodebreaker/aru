//! What only Hyprland itself can do for the notch. It blurs what is behind a
//! see-through window, all of it; it gives the empty part of an X11 window the
//! pointer too; and it doesn't hand the keyboard to a window it doesn't
//! manage. All are asked for over its own socket (what `hyprctl` uses), in the
//! words of each version: Lua since its config is in Lua, and the older
//! keywords before.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The notch by its title, without a space: some requests are split at those.
const NOTCH: &str = "^(Aru.notch)$";

fn socket(name: &str) -> Option<PathBuf> {
    let id = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").filter(|i| !i.is_empty())?;
    Some(PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("hypr").join(id).join(name)).filter(|p| p.exists())
}

pub fn here() -> bool {
    socket(".socket.sock").is_some()
}

fn ask(request: &str) -> Option<String> {
    let mut s = UnixStream::connect(socket(".socket.sock")?).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    s.write_all(request.as_bytes()).ok()?;
    let mut answer = String::new();
    s.read_to_string(&mut answer).ok()?;
    Some(answer)
}

/// The first way of saying it that this version understands.
fn say(ways: &[String]) -> bool {
    ways.iter().any(|w| ask(w).is_some_and(|a| a.trim() == "ok"))
}

/// Set one of the notch window's own switches. Hyprland says "ok" even while
/// the window isn't up. Before 0.53 their names had no underscores.
fn set(prop: &str, on: bool) -> bool {
    let (value, old) = (on as u8, prop.replace('_', ""));
    say(&[
        format!("dispatch hl.dsp.window.set_prop({{ prop = \"{prop}\", value = \"{value}\", window = \"title:{NOTCH}\" }})"),
        format!("dispatch setprop title:{NOTCH} {prop} {value}"),
        format!("dispatch setprop title:{NOTCH} {old} {value}"),
    ])
}

/// Draw nothing of Hyprland's around or behind the notch, now and whenever
/// its config is read again, which forgets it.
pub fn leave_notch_plain() {
    fn rule() {
        let known = say(&[
            format!("eval hl.window_rule({{ name = \"aru-notch\", match = {{ title = \"{NOTCH}\" }}, no_blur = true, no_shadow = true }})"),
            format!("keyword windowrule no_blur on, no_shadow on, match:title {NOTCH}"),
        ]);
        if !known {
            for r in ["noblur", "noshadow"] {
                say(&[format!("keyword windowrulev2 {r},title:{NOTCH}")]);
            }
        }
    }
    rule();
    let news = socket(".socket2.sock").and_then(|p| UnixStream::connect(p).ok());
    let Some(news) = news else { return };
    std::thread::spawn(move || {
        for line in BufReader::new(news).lines() {
            match line {
                Ok(l) if l.starts_with("configreloaded") => {
                    rule();
                    // Versions before Lua look at a new rule only for new windows.
                    set("no_blur", true);
                    set("no_shadow", true);
                    forget_pointer();
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
}

/// What Hyprland was last told: 0 nothing, 1 to pass the notch by, 2 not to.
static TOLD: AtomicU8 = AtomicU8::new(0);

/// Let the notch have the pointer, or everything under its whole window. Only
/// while the pointer is on the part that shows: Hyprland goes by the window's
/// full size, and an app under the empty part would get no clicks or keys.
///
/// True when the window has only just appeared, or its config was read again.
pub fn take_pointer(on: bool) -> bool {
    let now = 1 + on as u8;
    let was = TOLD.swap(now, Ordering::SeqCst);
    if was == now {
        return false;
    }
    let known = set("no_focus", !on);
    // Look whether it was heard. If not, it's told again at the next look at
    // the pointer.
    let wrong = if on { "true" } else { "false" };
    let missed = ["no_focus", "nofocus"].iter().any(|prop| {
        let heard = ask(&format!("getprop title:{NOTCH} {prop}")).unwrap_or_default();
        heard.trim() == wrong || heard.contains("window not found")
    });
    if !known || missed {
        forget_pointer();
        return false;
    }
    was == 0
}

/// A window that appears anew has forgotten it.
pub fn forget_pointer() {
    TOLD.store(0, Ordering::SeqCst);
}

/// A screen as Hyprland lays it out: its name and its place.
type Screen = (String, [f64; 4]);

fn screens() -> Option<Vec<Screen>> {
    static SEEN: Mutex<Option<(Instant, Vec<Screen>)>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, list)) = seen.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(2)) {
        return Some(list.clone());
    }
    let list = read_screens(&ask("j/monitors")?)?;
    *seen = Some((Instant::now(), list.clone()));
    Some(list)
}

fn read_screens(json: &str) -> Option<Vec<Screen>> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    let screen = |m: &serde_json::Value| {
        let n = |k: &str| m[k].as_f64();
        let (w, h, scale) = (n("width")?, n("height")?, n("scale").filter(|s| *s > 0.0)?);
        // On its side: the size is given as if it weren't.
        let (w, h) = if n("transform")? as i64 % 2 == 1 { (h, w) } else { (w, h) };
        Some((m["name"].as_str()?.to_string(), [n("x")?, n("y")?, w / scale, h / scale]))
    };
    Some(list.iter().filter_map(screen).collect())
}

/// The pointer, in the coordinates X11 apps see. Those are Hyprland's own,
/// unless it lets X11 apps draw their own scale: then each screen is as large
/// as its pixels, and `x11` says where it went.
pub fn pointer(x11: impl Fn(&str) -> Option<[f64; 4]>) -> Option<(i32, i32)> {
    let at = ask("cursorpos")?;
    let (x, y) = at.trim().split_once(", ")?;
    let (x, y): (f64, f64) = (x.parse().ok()?, y.parse().ok()?);
    Some(on_x11(x, y, &screens().unwrap_or_default(), x11))
}

fn on_x11(x: f64, y: f64, screens: &[Screen], x11: impl Fn(&str) -> Option<[f64; 4]>) -> (i32, i32) {
    let on = screens.iter().find(|(_, [l, t, w, h])| x >= *l && x < l + w && y >= *t && y < t + h);
    let (x, y) = match on.and_then(|(name, from)| Some((from, x11(name)?))) {
        Some(([l, t, w, h], [xl, xt, xw, xh])) => (xl + (x - l) * xw / w, xt + (y - t) * xh / h),
        None => (x, y),
    };
    (x.round() as i32, y.round() as i32)
}

/// Hand the notch the keyboard, once it is on screen.
pub fn focus_notch(wanted: fn() -> bool) {
    std::thread::spawn(move || {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(40));
            if !wanted() || ask("activewindow").is_some_and(|a| a.contains("title: Aru notch")) {
                return;
            }
            take_pointer(true); // Without the pointer it can't have the keys.
            say(&[format!("dispatch hl.dsp.focus({{ window = \"title:{NOTCH}\" }})"), format!("dispatch focuswindow title:{NOTCH}")]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_is_where_x11_apps_see_it() {
        let json = r#"[{"name":"DP-1","x":0,"y":0,"width":2880,"height":1800,"scale":2.0,"transform":0},
                       {"name":"DP-2","x":1440,"y":0,"width":1920,"height":1080,"scale":1.0,"transform":1}]"#;
        let screens = read_screens(json).unwrap();
        assert_eq!(screens[1].1, [1440.0, 0.0, 1080.0, 1920.0]);
        // X11 apps see the same sizes, or each screen's own pixels.
        let same = |n: &str| screens.iter().find(|s| s.0 == n).map(|s| s.1);
        let pixels = |n: &str| Some(if n == "DP-1" { [0.0, 0.0, 2880.0, 1800.0] } else { [2880.0, 0.0, 1080.0, 1920.0] });
        assert_eq!(on_x11(700.0, 14.0, &screens, same), (700, 14));
        assert_eq!(on_x11(700.0, 14.0, &screens, pixels), (1400, 28));
        assert_eq!(on_x11(1500.0, 100.0, &screens, pixels), (2940, 100));
        assert_eq!(on_x11(1500.0, 100.0, &screens, |_| None), (1500, 100));
    }
}
