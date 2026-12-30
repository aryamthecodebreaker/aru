//! The notch's window on Linux, where every window manager treats a strip at
//! the top of the screen differently.
//!
//! GNOME, KDE and others like them get a dock window: they keep it where it is
//! put, above other windows, and hand it the keyboard when asked. Tiling
//! window managers (i3, bspwm, dwm, Sway...) reserve room for docks or tile
//! them, and Openbox puts them in a frame that picom then draws a shadow for.
//! There the notch is a window they don't manage at all, as many bars are, and
//! Aru does what a window manager would: stay above windows opened later and
//! give the keyboard back.
//!
//! See-through windows need a compositor. Without one, the window is cut to
//! the notch's outline, or it would be a black block. Compositors like picom
//! can also blur or shade behind the whole window, see-through parts and all,
//! so it is cut there too: `soft_edges` names the desktops that never do.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

use gtk::gdk::WindowTypeHint;
use gtk::prelude::*;
use tauri::{Manager, WebviewWindow};

use crate::notch::{PILL_H, PILL_SLACK};
use crate::system::{hyprland, linux as x11};

/// How far around the visible area clicks still count as on it.
const EDGE: f64 = 6.0;
/// The board's lower corners, in CSS px, and the pill's.
const CORNER: f64 = 14.0;
const PILL_CORNER: f64 = 12.0;

/// The notch's X11 window, 0 until it is on screen.
static XID: AtomicU32 = AtomicU32::new(0);

pub fn xid() -> Option<u32> {
    Some(XID.load(Ordering::Relaxed)).filter(|x| *x != 0)
}

static SHOWN: AtomicBool = AtomicBool::new(false);
static SCALE: AtomicU32 = AtomicU32::new(1);

pub fn on_show() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

pub fn scale() -> f64 {
    SCALE.load(Ordering::Relaxed) as f64
}

fn follow(gw: &gtk::ApplicationWindow) {
    static FOLLOWED: OnceLock<()> = OnceLock::new();
    if FOLLOWED.set(()).is_err() {
        return;
    }
    let shown = |gw: &gtk::ApplicationWindow| SHOWN.store(gw.is_visible(), Ordering::Relaxed);
    let scale = |gw: &gtk::ApplicationWindow| SCALE.store(gw.scale_factor().max(1) as u32, Ordering::Relaxed);
    shown(gw);
    scale(gw);
    gw.connect_visible_notify(shown);
    gw.connect_scale_factor_notify(scale);
}

/// Window managers that place a dock where it asks to be.
fn keeps_docks(wm: &str) -> bool {
    let wm = wm.to_lowercase();
    ["gnome shell", "mutter", "muffin", "kwin", "marco", "metacity", "compiz", "gala", "budgie"].iter().any(|k| wm.contains(k))
}

/// Desktops that draw nothing of their own around or behind the notch's
/// window, so its page can fade out softly at the edges.
fn soft_edges(wm: &str) -> bool {
    let wm = wm.to_lowercase();
    ["gnome shell", "mutter", "muffin", "kwin", "gala", "budgie"].iter().any(|k| wm.contains(k))
}

/// The notch stands outside the window manager (see the top of this file).
pub fn on_its_own() -> bool {
    static OWN: OnceLock<bool> = OnceLock::new();
    *OWN.get_or_init(|| {
        let wm = x11::window_manager().unwrap_or_default();
        let own = !keeps_docks(&wm);
        let looks = if own { "placed by Aru" } else { "a dock" };
        crate::life::log(&format!("window manager: {}, notch is {looks}", if wm.is_empty() { "none named" } else { &wm }));
        own
    })
}

/// Sway, Hyprland and other Wayland desktops without docks. They hand the
/// keyboard to a window they don't manage when it appears, unless it calls
/// itself a kind that never types, and don't take it back until it goes.
/// So the notch is such a window, and appears anew as another kind to type.
pub fn sway_like() -> bool {
    x11::wayland_session() && on_its_own()
}

/// What the notch calls itself there while it isn't typed into. Hyprland lets
/// the pointer through windows of the kinds that never type, and hands the
/// keyboard over only when asked, so there it can stay the kind that types.
fn resting_kind() -> WindowTypeHint {
    if hyprland::here() { WindowTypeHint::Dock } else { WindowTypeHint::Utility }
}

/// Is it the kind that types, on those?
static TYPES: AtomicBool = AtomicBool::new(false);

pub fn holds_keys() -> bool {
    TYPES.load(Ordering::Relaxed)
}

/// Take the notch off the screen for an instant and show it as `kind`.
fn appear_as(gw: &gtk::ApplicationWindow, kind: WindowTypeHint) {
    gw.hide();
    if let Some(gdk) = gw.window() {
        gdk.set_type_hint(kind);
    }
    if !crate::notch::hidden() {
        gw.show();
    }
    hyprland::forget_pointer();
    if hyprland::here() {
        come_back(gw, &[400, 800, 1500]);
    }
}

/// Now and then Hyprland misses that a window hidden for an instant is shown
/// again: Aru runs, and no notch is left. So look a few times, and show it once
/// more, with a pause it can't miss.
fn come_back(gw: &gtk::ApplicationWindow, look_after: &'static [u64]) {
    let after = |ms, f: Box<dyn FnOnce()>| gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(ms), f);
    let Some((&wait, later)) = look_after.split_first() else { return };
    let gw = gw.clone();
    after(wait, Box::new(move || {
        if !gw.is_visible() || !hyprland::notch_missing() {
            return come_back(&gw, later);
        }
        crate::life::log("notch: Hyprland lost it, showing it again");
        gw.hide();
        after(100, Box::new(move || {
            if !crate::notch::hidden() {
                gw.show();
            }
            hyprland::forget_pointer();
            come_back(&gw, later);
        }));
    }));
}

/// Under X11's rules a window like this only gets keys by grabbing them,
/// which works once it's on screen.
fn hold_keys(gw: &gtk::ApplicationWindow, tries: u32) {
    let held = gw.window().zip(gw.display().default_seat()).is_some_and(|(win, seat)| {
        seat.grab(&win, gtk::gdk::SeatCapabilities::KEYBOARD, true, None, None, None) == gtk::gdk::GrabStatus::Success
    });
    if !held && tries > 0 {
        let gw = gw.clone();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || hold_keys(&gw, tries - 1));
    }
}

/// GNOME's top bar is drawn over every window, so the notch hangs from the
/// bar's lower edge there.
pub fn under_top_bar() -> bool {
    static UNDER: OnceLock<bool> = OnceLock::new();
    *UNDER.get_or_init(|| {
        let wm = x11::window_manager().unwrap_or_default().to_lowercase();
        ["gnome shell", "mutter", "gala", "budgie"].iter().any(|k| wm.contains(k)) && !wm.contains("muffin")
    })
}

/// The notch is standing over a full-screen app. (On GNOME it stays at the
/// height of the bar, now hidden: only docks may go higher.)
static OVER: AtomicBool = AtomicBool::new(false);

/// Where "Stay on top of full screen" has been seen to work. MATE keeps even
/// urgent notifications under the full-screen app in use, and Wayland desktops
/// don't all tell when there is one.
pub fn can_stay_over() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    *CAN.get_or_init(|| !x11::wayland_session() && !x11::window_manager().is_some_and(|wm| wm.contains("Marco")))
}

/// Desktops put docks under a full-screen app and urgent notifications over
/// it, so there the notch becomes one while it stands over such an app.
/// Called once a second; it steps down only when told twice, as closing the
/// board leaves no app in front for a moment. A window the desktop doesn't
/// manage is above everything already.
pub fn stand_over(w: &WebviewWindow, on: bool) {
    static NOT_ASKED: AtomicU32 = AtomicU32::new(0);
    if on_its_own() || !can_stay_over() {
        return;
    }
    let not_asked = if on { 0 } else { NOT_ASKED.load(Ordering::Relaxed).saturating_add(1) };
    NOT_ASKED.store(not_asked, Ordering::Relaxed);
    if OVER.load(Ordering::Relaxed) == on || not_asked == 1 {
        return;
    }
    OVER.store(on, Ordering::Relaxed);
    let w = w.clone();
    let _ = w.clone().run_on_main_thread(move || {
        let Ok(gw) = w.gtk_window() else { return };
        // Desktops only look at a window's kind when it appears.
        gw.hide();
        if let Some(gdk) = gw.window() {
            gdk.set_type_hint(if on { WindowTypeHint::Notification } else { WindowTypeHint::Dock });
            gw.display().sync();
        }
        if let Some(x) = xid().filter(|_| on) {
            x11::urgent(x);
        }
        // The app keeps the keyboard.
        gw.set_focus_on_map(false);
        if !crate::notch::hidden() {
            gw.show();
        }
        gw.set_focus_on_map(true);
    });
}

/// The desktop's text size in hundredths of a dot per inch: 9600 is usual.
static TEXT_DPI: AtomicU32 = AtomicU32::new(9600);

/// How much larger than usual the desktop has text: 1.5 with `Xft.dpi: 144`
/// or with KDE at 150%, 1.25 with GNOME's Large Text, half with
/// `GDK_DPI_SCALE=0.5`. WebKit zooms its whole page by it, so a window has to
/// grow as much for the page to fit.
pub fn text_scale() -> f64 {
    TEXT_DPI.load(Ordering::Relaxed) as f64 / 9600.0
}

fn read_text_size(screen: &gtk::gdk::Screen) {
    // Below zero: nobody has set it.
    let dpi = Some(screen.resolution()).filter(|d| *d > 0.0).unwrap_or(96.0);
    TEXT_DPI.store((dpi * 100.0).round() as u32, Ordering::Relaxed);
}

/// Read the text size now and whenever it changes; `notch::check_screen`
/// places the notch again then. On the main thread, before any window.
pub fn watch_text_size() {
    // Reading GTK's settings is what gives the screen its text size.
    let settings = gtk::Settings::default();
    // The way of drawing without OpenGL ES (main.rs) leaves every step of an
    // animation on screen, so have none: the pages see "reduce motion".
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_some() {
        if let Some(s) = &settings {
            s.set_gtk_enable_animations(false);
        }
    }
    let Some(screen) = gtk::gdk::Screen::default() else { return };
    read_text_size(&screen);
    screen.connect_resolution_notify(read_text_size);
}

/// Set the window up: out of the taskbar and Alt+Tab, on every workspace,
/// above other windows. Its kind can only be chosen before it's on screen.
/// On the main thread.
pub fn prepare(w: &WebviewWindow) {
    let Ok(gw) = w.gtk_window() else { return };
    follow(&gw);
    gw.set_keep_above(true);
    gw.set_skip_taskbar_hint(true);
    gw.set_skip_pager_hint(true);
    gw.set_accept_focus(true);
    gw.stick();
    if !gw.is_visible() {
        gw.set_type_hint(if sway_like() { resting_kind() } else { WindowTypeHint::Dock });
        if hyprland::here() {
            hyprland::leave_notch_plain();
        }
        // Makes its X11 window now: `place` shows it a moment later.
        gw.realize();
        if on_its_own() {
            if let Some(gdk) = gw.window() {
                gdk.set_override_redirect(true);
            }
        }
    }
    if let Some(x) = gw.window().and_then(|g| g.downcast::<gdkx11::X11Window>().ok()) {
        XID.store(x.xid() as u32, Ordering::Relaxed);
        x11::no_shadow(x.xid() as u32);
    }
}

/// A rectangle with its two lower corners rounded, as rows.
fn outline(x: i32, y: i32, w: i32, h: i32, r: i32) -> Vec<(i32, i32, i32, i32)> {
    let r = r.clamp(0, h.min(w / 2).max(0));
    let mut rows = vec![(x, y, w, h - r)];
    for i in 0..r {
        let up = (i + 1) as f64;
        let cut = r - ((r * r) as f64 - up * up).max(0.0).sqrt().round() as i32;
        rows.push((x + cut, y + h - r + i, w - 2 * cut, 1));
    }
    rows
}

/// Clicks land on the notch only where it is visible (`rect`, in CSS px of
/// `px` window units each) and fall through everywhere else. On Wayland this
/// is also how Aru learns that the pointer left the notch.
pub fn shape(w: &WebviewWindow, rect: crate::notch::Rect, px: f64) {
    let w2 = w.clone();
    let _ = w.run_on_main_thread(move || {
        let Some(gdk) = w2.gtk_window().ok().and_then(|g| g.window()) else { return };
        // GTK's units, then the screen's pixels.
        let u = |v: f64| (v * px).round() as i32;
        let d = |v: f64| (v * px * gdk.scale_factor() as f64).round() as i32;
        let shown = rect.w > 0.0 && rect.h > 0.0;
        let clicks = if shown {
            gtk::cairo::RectangleInt::new(u(rect.x - EDGE), 0, u(rect.w + 2.0 * EDGE), u(rect.h + EDGE))
        } else {
            gtk::cairo::RectangleInt::new(0, 0, 0, 0)
        };
        gdk.input_shape_combine_region(&gtk::cairo::Region::create_rectangle(&clicks), 0, 0);
        // The pill itself ends above the area where the pointer counts.
        let (tall, corner) = if rect.h == PILL_H + PILL_SLACK { (PILL_H, PILL_CORNER) } else { (rect.h, CORNER) };
        // Straight to X11: GTK stops drawing the page in a window it knows
        // to have an outline.
        if let Some(x) = xid() {
            // Never on Wayland: Sway and others show the parts cut away, with
            // whatever was last drawn there.
            static SOFT: OnceLock<bool> = OnceLock::new();
            let soft = *SOFT.get_or_init(|| x11::wayland_session() || soft_edges(&x11::window_manager().unwrap_or_default()));
            let rows = match (soft && gdk.screen().is_composited(), shown) {
                (true, _) => None,
                (false, true) => Some(outline(d(rect.x), d(rect.y), d(rect.w), d(tall), d(corner))),
                (false, false) => Some(Vec::new()),
            };
            let cut = rows.is_some();
            x11::set_outline(x, rows);
            // Aru's own window doesn't draw again what the notch covered:
            // GTK misses it when it's another window of its own.
            let main = w2.app_handle().get_webview_window(crate::MAIN).filter(|m| cut && m.is_visible().unwrap_or(false));
            if let Some(main) = main.and_then(|m| m.gtk_window().ok()) {
                gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || main.queue_draw());
            }
        }
    });
}

/// Is a compositor drawing the screen? It can be started or stopped later.
pub fn composited() -> bool {
    x11::composited()
}

/// Put the notch back above app windows opened or raised since. Not above
/// menus, tooltips or a lock screen, which aren't app windows. MATE's panel is
/// a dock like the notch, and comes up over it whenever the pointer touches it.
pub fn stay_on_top() {
    static ALONE: OnceLock<bool> = OnceLock::new();
    let alone = || on_its_own() || x11::window_manager().is_some_and(|wm| wm.contains("Marco"));
    if let Some(x) = xid().filter(|_| *ALONE.get_or_init(alone)) {
        if x11::app_window_above(x) {
            x11::raise(x);
        }
    }
}

/// How often the notch has taken the keyboard, so that a hand-back still on
/// its way knows it's out of date.
static TAKEN: AtomicU32 = AtomicU32::new(0);

/// Give the notch the keyboard.
pub fn take_keyboard(w: &WebviewWindow) {
    TAKEN.fetch_add(1, Ordering::SeqCst);
    if !on_its_own() {
        let _ = w.set_focus();
    }
    let w2 = w.clone();
    // After whatever shows or raises the window, which goes through there too.
    let _ = w.run_on_main_thread(move || match xid() {
        Some(_) if sway_like() => {
            let Ok(gw) = w2.gtk_window() else { return };
            let typed = TYPES.swap(true, Ordering::Relaxed);
            if hyprland::here() {
                hyprland::focus_notch(holds_keys);
            } else if !typed {
                appear_as(&gw, WindowTypeHint::Dock);
            }
            hold_keys(&gw, 10);
        }
        Some(x) if on_its_own() => x11::focus(x),
        Some(x) => x11::activate(x),
        None => {}
    });
}

/// Make sure a window the user asked for came to the front: GNOME and KDE
/// can leave it behind the app in use, with only a note in the dock.
pub fn bring_forward(w: &WebviewWindow) {
    let w = w.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        let w2 = w.clone();
        let _ = w.run_on_main_thread(move || {
            let behind = w2.gtk_window().ok().filter(|g| g.is_visible() && !g.is_active());
            if let Some(x) = behind.and_then(|g| g.window()).and_then(|g| g.downcast::<gdkx11::X11Window>().ok()) {
                x11::activate(x.xid() as u32);
            }
        });
    });
}

/// Hand the keyboard back to a window X11 can't name: on Wayland, any app
/// that isn't an X11 one. A desktop does that by itself when the window with
/// the keyboard goes away, so the notch does for a moment, once folded.
pub fn let_go_of_keyboard(w: &WebviewWindow) {
    if !x11::wayland_session() {
        return;
    }
    let w = w.clone();
    let taken = TAKEN.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        // Appearing again would show the tooltip of whatever it was last over.
        let _ = w.with_webview(|v| v.inner().set_tooltip_text(None));
        let w2 = w.clone();
        let _ = w.run_on_main_thread(move || {
            // Opened again meanwhile: the keyboard is the notch's.
            if TAKEN.load(Ordering::SeqCst) != taken {
                return;
            }
            let Ok(gw) = w2.gtk_window() else { return };
            if sway_like() {
                if TYPES.swap(false, Ordering::Relaxed) {
                    if let Some(seat) = gw.display().default_seat() {
                        seat.ungrab();
                    }
                    appear_as(&gw, resting_kind());
                }
            } else if gw.is_active() && gw.is_visible() {
                gw.hide();
                // Without asking for the keyboard, or it would get it straight back.
                gw.set_focus_on_map(false);
                if !crate::notch::hidden() {
                    gw.show();
                }
                gw.set_focus_on_map(true);
            }
        });
    });
}

/// When the desktop's scale changes, GTK goes on drawing into a picture of the
/// notch's old size, so half of the board is missing. The notch's window can't
/// be resized by anyone, so nothing puts that right: resize it and back.
fn draw_whole(view: &webkit2gtk::WebView) {
    let view = view.clone();
    // Once the notch has been placed for the new scale.
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || {
        let Some(top) = view.window().map(|w| w.toplevel()) else { return };
        let (w, h) = (top.width(), top.height());
        top.resize(w, h + 1);
        top.resize(w, h);
    });
}

/// Stops this far apart have nothing to do with each other.
const CALM: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// How often a page has stopped in a row, this time included. Counted anew
/// after a calm while: Aru runs for weeks, and five stops in a month are no
/// reason to leave a window blank.
fn stops(before: u32, since_last: Option<std::time::Duration>) -> u32 {
    if since_last.is_some_and(|t| t < CALM) { before + 1 } else { 1 }
}

/// WebKit draws nothing at all without a working OpenGL (EGL): its page stops
/// each time it's loaded. Aru would run with no sign of itself, so say so.
fn cannot_draw(app: &tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    if let Some(w) = app.get_webview_window(crate::notch::LABEL) {
        let _ = w.hide();
    }
    let text = "Aru's notch stopped five times in a row. This nearly always means this system's graphics (OpenGL) aren't working.\n\nInstall or update the graphics driver (Mesa, or NVIDIA's), restart the computer, then open Aru again.";
    app.dialog().message(text).title("Aru can't draw its notch").kind(MessageDialogKind::Warning).show(|_| {});
}

/// A page's process can be ended by the system (short of memory) or crash,
/// which leaves its window blank for good. Load the page again, a few times.
pub fn revive(w: &WebviewWindow) {
    let label = w.label().to_string();
    let app = w.app_handle().clone();
    let _ = w.with_webview(move |v| {
        use webkit2gtk::WebViewExt;
        if label == crate::notch::LABEL {
            v.inner().connect_scale_factor_notify(draw_whole);
        }
        let tries = std::cell::Cell::new(0);
        let last = std::cell::Cell::new(None::<std::time::Instant>);
        v.inner().connect_web_process_terminated(move |view, why| {
            tries.set(stops(tries.get(), last.replace(Some(std::time::Instant::now())).map(|t| t.elapsed())));
            let again = tries.get() <= 5;
            crate::life::log(&format!("{label} window: its page stopped ({why:?}), {}", if again { "loading it again" } else { "leaving it" }));
            if again {
                let view = view.clone();
                gtk::glib::timeout_add_seconds_local_once(tries.get(), move || view.reload());
            } else if label == crate::notch::LABEL {
                cannot_draw(&app);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_stops_close_together_leave_a_window_blank() {
        let soon = Some(std::time::Duration::from_secs(5));
        assert_eq!((stops(0, None), stops(1, soon), stops(5, soon)), (1, 2, 6));
        assert_eq!(stops(5, Some(CALM)), 1);
    }

    #[test]
    fn tiling_window_managers_leave_the_notch_alone() {
        for wm in ["GNOME Shell", "Mutter (Muffin)", "KWin", "Metacity (Marco)"] {
            assert!(keeps_docks(wm), "{wm}");
        }
        for wm in ["Xfwm4", "Openbox", "i3", "bspwm", "awesome", "wlroots wm", "dwm", "LG3D", ""] {
            assert!(!keeps_docks(wm) && !soft_edges(wm), "{wm}");
        }
    }

    #[test]
    fn outline_rounds_only_the_lower_corners() {
        let rows = outline(10, 0, 100, 40, 8);
        assert_eq!(rows[0], (10, 0, 100, 32));
        assert_eq!(rows.iter().map(|r| r.3).sum::<i32>(), 40);
        assert!(rows.windows(2).all(|r| r[1].2 <= r[0].2 && r[1].0 >= r[0].0));
        assert_eq!(outline(0, 0, 10, 4, 14).iter().map(|r| r.3).sum::<i32>(), 4);
    }
}
