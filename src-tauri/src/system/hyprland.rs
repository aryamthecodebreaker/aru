//! What only Hyprland itself can do for the notch: it blurs what is behind a
//! see-through window, all of it, and doesn't hand the keyboard to a window it
//! doesn't manage. Both are asked for over its own socket (what `hyprctl`
//! uses), in the words of each version: Lua since its config is in Lua, and
//! the older keywords before.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

const NOTCH: &str = "^(Aru notch)$";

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

/// Draw nothing of Hyprland's around or behind the notch, now and whenever
/// its config is read again, which forgets it.
pub fn leave_notch_plain() {
    fn rule() {
        let known = say(&[
            format!("eval hl.window_rule({{ name = \"aru-notch\", match = {{ title = \"{NOTCH}\" }}, no_blur = true, no_shadow = true, no_anim = true }})"),
            format!("keyword windowrule no_blur on, no_shadow on, no_anim on, match:title {NOTCH}"),
        ]);
        if !known {
            for r in ["noblur", "noshadow", "noanim"] {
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
                Ok(l) if l.starts_with("configreloaded") => rule(),
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
}

/// Hand the notch the keyboard, once it is on screen.
pub fn focus_notch(wanted: fn() -> bool) {
    std::thread::spawn(move || {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(40));
            if !wanted() || ask("activewindow").is_some_and(|a| a.contains("title: Aru notch")) {
                return;
            }
            say(&[format!("dispatch hl.dsp.focus({{ window = \"title:{NOTCH}\" }})"), format!("dispatch focuswindow title:{NOTCH}")]);
        }
    });
}
