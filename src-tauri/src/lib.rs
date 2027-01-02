//! Aru: a hover notch (Numa-style) plus mail, calendar, money, AI usage and
//! an Obsidian vault. All logic lives in Rust; the UI calls `commands`.

pub mod agent_line;
pub mod agents;
pub mod agent_apps;
pub mod claude_limits;
pub mod claude_sessions;
mod always;
pub mod judge;
mod bg;
pub mod antigravity;
pub mod antigravity_ask;
mod claude_stats;
mod commands;
pub mod copilot;
mod db;
mod db_copy;
mod drag_out;
pub mod features;
pub mod diagnose;
pub mod hang;
mod google;
pub mod goodbye;
mod chrome;
mod launcher;
#[cfg(target_os = "linux")]
mod linux_notch;
pub mod leftovers;
pub mod life;
mod lyrics;
mod mail;
mod money;
mod mycal;
mod natural;
mod news;
mod notch;
mod notifs;
mod picked;
#[cfg(target_os = "linux")]
mod only_one;
pub mod opencode;
mod screens;
pub mod secrets;
#[cfg(any(target_os = "macos", test))]
mod signins;
mod share;
pub mod soak;
mod snippets;
mod start;
mod startup;
#[cfg(windows)]
mod store_update;
mod updater;
mod system;
mod timers;
pub mod terminal;
pub mod terminal_cat;
pub mod tools;
pub mod usage;
mod vault;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use rusqlite::Connection;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, WindowEvent,
};

#[derive(Default)]
pub struct Cache {
    pub weather: Option<system::weather::Weather>,
    pub events: Vec<google::calendar::Event>,
    pub cal_status: commands::CalStatus,
    pub mail: mail::kept::Kept,
}

pub struct AppState {
    pub db: Mutex<Connection>,
    pub data_dir: PathBuf,
    pub http: reqwest::Client,
    /// email -> (access token, expiry unix secs)
    pub tokens: Mutex<HashMap<String, (String, i64)>>,
    pub timers: Mutex<timers::Timers>,
    pub media: Mutex<Option<system::media::NowPlaying>>,
    pub cache: Mutex<Cache>,
}

pub fn show_main(app: &tauri::AppHandle) {
    notch::restore(app);
    show_main_at(app, None);
}

/// The main window is made when it is first opened, not at start, and let
/// go a minute after it is closed (see `hide_main`): Aru spends most of the
/// day as just the notch, and a hidden window still holds a whole page in
/// memory. `view` is where to open it ("calendar", "inbox:you@x.com", ...).
pub fn show_main_at(app: &tauri::AppHandle, view: Option<&str>) {
    if app.try_state::<AppState>().is_none() {
        return; // `cannot_start` is telling why
    }
    // On a Mac, Aru lives in the menu bar; it gets a Dock icon (and Cmd-Tab
    // entry) only while its window is open.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    MAIN_GEN.fetch_add(1, Ordering::SeqCst);
    let w = match app.get_webview_window(MAIN) {
        Some(w) => {
            if let Some(v) = view {
                let _ = app.emit_to(MAIN, "navigate", v);
            }
            w
        }
        None => match build_main(app, view) {
            Some(w) => w,
            None => return,
        },
    };
    let _ = w.unminimize();
    fit_on_screen(&w);
    let _ = w.show();
    let _ = w.set_focus();
    #[cfg(target_os = "linux")]
    linux_notch::bring_forward(&w);
}

const MAIN: &str = "main";
/// Bumped on every show and hide, so a pending release only fires if the
/// window has stayed hidden since.
static MAIN_GEN: AtomicU64 = AtomicU64::new(0);
/// How long a closed main window is kept, so closing and reopening it
/// straight away stays instant.
const MAIN_KEEP: std::time::Duration = std::time::Duration::from_secs(60);

/// One of the windows in tauri.conf.json (and tauri.macos.conf.json). Both are
/// marked `"create": false` there, so each is made when Aru says.
fn window_config(app: &tauri::AppHandle, label: &str) -> Option<tauri::utils::config::WindowConfig> {
    app.config().app.windows.iter().find(|w| w.label == label).cloned()
}

/// Both windows' pages live in one WebView2; handing over the one the other
/// window has saves finding it and connecting to it again.
#[cfg(windows)]
fn beside<'a>(app: &tauri::AppHandle, other: &str, b: WindowBuilder<'a>) -> WindowBuilder<'a> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment as Environment;
    // Not a type that may change threads: on the main thread the closure runs
    // at once and leaves it here. Called elsewhere, this stays empty and the
    // window finds WebView2 by itself.
    thread_local!(static SHARED: std::cell::RefCell<Option<Environment>> = const { std::cell::RefCell::new(None) });
    if let Some(w) = app.get_webview_window(other) {
        let _ = w.with_webview(|v| SHARED.set(Some(v.environment())));
    }
    match SHARED.take() {
        Some(env) => b.with_environment(env),
        None => b,
    }
}

#[cfg(not(windows))]
fn beside<'a>(_app: &tauri::AppHandle, _other: &str, b: WindowBuilder<'a>) -> WindowBuilder<'a> {
    b
}

type WindowBuilder<'a> = tauri::WebviewWindowBuilder<'a, tauri::Wry, tauri::AppHandle>;

fn build_notch(app: &tauri::AppHandle) -> tauri::Result<()> {
    let cfg = window_config(app, notch::LABEL).ok_or(tauri::Error::WindowNotFound)?;
    let w = beside(app, MAIN, WindowBuilder::from_config(app, &cfg)?).build()?;
    #[cfg(target_os = "linux")]
    linux_notch::revive(&w);
    #[cfg(not(target_os = "linux"))]
    let _ = w;
    Ok(())
}

fn build_main(app: &tauri::AppHandle, view: Option<&str>) -> Option<tauri::WebviewWindow> {
    let mut cfg = window_config(app, MAIN)?;
    if let Some(v) = view {
        cfg.url = tauri::WebviewUrl::App(format!("index.html?view={}", url_encode(v)).into());
    }
    // On Windows the page takes a while to get going (a second or more after
    // the PC was off), so the empty window is shown first, in its own dark:
    // the click is answered at once. It has to fit from the start, then.
    if cfg!(windows) {
        cfg.visible = true;
        if let Ok(Some(m)) = app.primary_monitor() {
            let room = m.work_area().size.to_logical::<f64>(m.scale_factor());
            cfg.width = cfg.width.min((room.width * FILL).floor());
            cfg.height = cfg.height.min((room.height * FILL).floor());
        }
    }
    // Text set larger makes the page larger, and the window with it.
    #[cfg(target_os = "linux")]
    {
        let more = linux_notch::text_scale().max(1.0);
        cfg.width *= more;
        cfg.height *= more;
    }
    let built = WindowBuilder::from_config(app, &cfg)
        .map(|b| b.background_color(tauri::window::Color(11, 11, 12, 255)))
        .map(|b| beside(app, notch::LABEL, b))
        .and_then(|b| b.build());
    match built {
        Ok(w) => {
            share::apply_to(app, &w);
            #[cfg(target_os = "linux")]
            linux_notch::revive(&w);
            Some(w)
        }
        Err(e) => {
            life::log(&format!("main window: {e}"));
            None
        }
    }
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// How much of a screen the main window takes when it has to shrink.
const FILL: f64 = 0.94;

/// Shrink and centre the main window when it doesn't fit the screen it is
/// on (a 13" laptop, or a screen that went away), so its title bar and
/// buttons are never off the edge.
fn fit_on_screen(w: &tauri::WebviewWindow) {
    let its = |w: &tauri::WebviewWindow| w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten());
    #[cfg(target_os = "linux")]
    let w2 = w.clone();
    #[cfg(target_os = "linux")]
    let monitor = screens::on_main(w.app_handle(), move |_| its(&w2)).flatten();
    #[cfg(not(target_os = "linux"))]
    let monitor = its(w);
    let (Some(m), Ok(pos), Ok(size)) = (monitor, w.outer_position(), w.outer_size()) else { return };
    let area = m.work_area();
    let (ax, ay, aw, ah) = (area.position.x, area.position.y, area.size.width as i32, area.size.height as i32);
    let (x, y, sw, sh) = (pos.x, pos.y, size.width as i32, size.height as i32);
    if x >= ax && y >= ay && x + sw <= ax + aw && y + sh <= ay + ah {
        return;
    }
    let (nw, nh) = (sw.min((aw as f64 * FILL) as i32), sh.min((ah as f64 * FILL) as i32));
    if (nw, nh) != (sw, sh) {
        // outer_size includes the title bar; set_size takes the inner size.
        let inner = w.inner_size().map(|i| (i.width as i32, i.height as i32)).unwrap_or((sw, sh));
        let _ = w.set_size(tauri::PhysicalSize::new((inner.0 - (sw - nw)).max(1) as u32, (inner.1 - (sh - nh)).max(1) as u32));
    }
    let _ = w.set_position(tauri::PhysicalPosition::new(ax + (aw - nw) / 2, ay + (ah - nh) / 2));
}

/// Hide the main window; Aru and its notch keep running. On a Mac the Dock
/// icon goes too.
pub fn hide_main(app: &tauri::AppHandle) {
    // Hidden in full screen, a Mac window comes back the wrong size and
    // without its buttons, so it leaves full screen first.
    #[cfg(target_os = "macos")]
    if let Some(w) = app.get_webview_window(MAIN).filter(|w| w.is_fullscreen().unwrap_or(false)) {
        let gen = MAIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        std::thread::spawn(move || {
            system::macos::leave_full_screen(&w);
            if MAIN_GEN.load(Ordering::SeqCst) == gen {
                hide_main_now(&app);
            }
        });
        return;
    }
    hide_main_now(app);
}

fn hide_main_now(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.hide();
        let gen = MAIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(MAIN_KEEP);
            if MAIN_GEN.load(Ordering::SeqCst) != gen {
                return; // opened again since
            }
            if let Some(w) = app.get_webview_window(MAIN) {
                if !w.is_visible().unwrap_or(true) {
                    let _ = w.destroy();
                }
            }
        });
    }
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Aru", true, None::<&str>)?;
    let notch = MenuItem::with_id(app, "notch", "Show / hide notch", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Aru", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &notch, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("Aru")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "notch" => notch::toggle_hidden(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    }
    tray.build(app)?;
    Ok(())
}

/// How Aru talks to the web.
pub fn http_client() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(25))
        // A shared HTTP/2 connection can die quietly (sleep, a new Wi-Fi):
        // ping it while a request waits, so that fails in seconds, not 25.
        .http2_keep_alive_interval(std::time::Duration::from_secs(5))
        .http2_keep_alive_timeout(std::time::Duration::from_secs(5))
        .user_agent("Aru/0.2 (desktop)")
}

/// Without its data Aru can do nothing. Say why, instead of just not appearing.
fn cannot_start(app: &tauri::AppHandle, why: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    life::log(&format!("can't start: {why}"));
    let text = format!("Aru can't open its data ({why}).\n\nIf your disk is full, free some space and start Aru again.");
    let done = app.clone();
    app.dialog().message(text).title("Aru can't start").kind(MessageDialogKind::Error).show(move |_| done.exit(1));
}

#[cfg(unix)]
fn private_data_folder(path: &std::path::Path) {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let folder = std::fs::File::options().read(true).custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW).open(path);
    if let Err(e) = folder.and_then(|dir| dir.set_permissions(std::fs::Permissions::from_mode(0o700))) {
        eprintln!("Aru folder permissions: {e}");
    }
}

fn init_state(app: &tauri::App) -> Result<AppState, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    private_data_folder(&data_dir);
    let conn = db_copy::open(&data_dir).map_err(|e| e.to_string())?;
    match money::forget_removed(&conn) {
        Ok(true) => db_copy::refresh(&data_dir),
        Ok(false) => {}
        Err(e) => life::log(&format!("money of removed accounts: {e}")),
    }
    if db::get_setting(&conn, "weather.place").is_none() {
        if let Some(p) = system::weather::place_from_numa() {
            let _ = db::set_setting(&conn, "weather.place", &serde_json::to_string(&p).unwrap_or_default());
        }
    }
    // 0.2.4 added the coding-agents reading; show it to people who had
    // already picked their ticker readings.
    if db::get_setting(&conn, "ticker.agents_added").is_none() {
        if let Some(mut keys) = db::get_setting(&conn, "ticker.items").and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()) {
            if !keys.iter().any(|k| k == "agents") {
                let at = keys.iter().position(|k| k == "time").map_or(0, |i| i + 1);
                keys.insert(at, "agents".into());
                let _ = db::set_setting(&conn, "ticker.items", &serde_json::to_string(&keys).unwrap_or_default());
            }
        }
        let _ = db::set_setting(&conn, "ticker.agents_added", "1");
    }
    // 0.3.4 added News (off until turned on). People who picked their own
    // dock get it next to Home, where it's meant to be found.
    if db::get_setting(&conn, "dock.news_added").is_none() {
        if let Some(mut pins) = db::get_setting(&conn, "dock.pins").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
            if let Some(ids) = pins.get_mut("ids").and_then(|v| v.as_array_mut()) {
                if !ids.iter().any(|v| v == "news") {
                    let at = ids.iter().position(|v| v == "home").map_or(0, |i| i + 1);
                    ids.insert(at, "news".into());
                    let _ = db::set_setting(&conn, "dock.pins", &pins.to_string());
                }
            }
        }
        let _ = db::set_setting(&conn, "dock.news_added", "1");
    }
    picked::remember(&conn);
    let http = http_client().build().map_err(|e| e.to_string())?;
    Ok(AppState {
        db: Mutex::new(conn),
        data_dir,
        http,
        tokens: Mutex::new(HashMap::new()),
        timers: Mutex::new(timers::Timers::default()),
        media: Mutex::new(None),
        cache: Mutex::new(Cache::default()),
    })
}

/// Start with Windows unless the user switched it off. Checked on every
/// start, a little later and off the main thread (it runs schtasks, and at
/// sign-in the PC has enough to do). Dev builds skip it,
/// since their exe can't run without the dev server.
fn repair_startup(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(10));
        life::guarded(|| {
            // Read only now: it may have been switched off since the start.
            let off = app.state::<AppState>().db.lock().ok().and_then(|db| db::get_setting(&db, "autostart.off")).as_deref() == Some("1");
            startup::repair(&app, off);
        });
    });
}

/// The rest of Aru, which nothing on screen waits for. Off the main thread:
/// loading what these need, starting a process and reading other apps'
/// settings files took over a second on a PC that had just been switched on,
/// and the notch's page can't draw while the main thread is busy.
fn after_start(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        life::guarded(|| db_copy::start(&app));
        life::guarded(|| tools::start(&app));
        #[cfg(target_os = "linux")]
        life::guarded(|| follow_window_manager(&app));
        life::guarded(|| agents::start(&app));
        life::guarded(|| system::levels::start(&app));
        life::guarded(|| system::devices::start(&app));
        life::guarded(|| news::start(&app));
        life::guarded(|| notifs::start(&app));
        life::guarded(|| updater::start(&app));
        life::guarded(life::start_watchdog);
        life::guarded(|| commands::refresh_claude_hooks(&app));
        life::guarded(|| commands::refresh_codex_hooks(&app));
        life::guarded(|| commands::refresh_agent_links(&app));
    });
}

/// `openUrl` for the pages. Linux has its own: see `system::linux::open_url`.
fn opener() -> impl tauri::plugin::Plugin<tauri::Wry> {
    // Still a dependency here: the permissions for the name come from it.
    #[cfg(target_os = "linux")]
    use tauri_plugin_opener as _;
    #[cfg(target_os = "linux")]
    return tauri::plugin::Builder::<tauri::Wry>::new("opener").invoke_handler(tauri::generate_handler![system::linux::open_url]).build();
    #[cfg(not(target_os = "linux"))]
    tauri_plugin_opener::init()
}

/// Aru was started while it runs.
fn launched_again(app: &tauri::AppHandle, args: &[String]) {
    // `aru --command-bar`: open or close the command bar (Linux
    // desktops bind their own shortcut to this; see launcher.rs).
    if args.iter().any(|a| a == "--command-bar") {
        notch::command_toggle(app);
    } else if !args.iter().any(|a| a == "--background") {
        show_main(app);
    }
}

/// On Wayland the notch needs XWayland (see main.rs). Without it there would
/// be a window in the middle of the screen that never opens, so say so.
#[cfg(target_os = "linux")]
fn no_room_for_the_notch(app: &tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    life::log("no X server answers, so there is no notch");
    let text = "The notch needs XWayland, and it isn't running on this desktop.\n\nOn niri, install xwayland-satellite. On Sway, Hyprland and others, install XWayland and leave it switched on. Then log in again.\n\nAru's own window works without it.";
    app.dialog().message(text).title("Aru can't show its notch").kind(MessageDialogKind::Warning).show(|_| {});
}

/// The window tools follow what the window manager allows, also when it
/// starts after Aru or takes another's place.
#[cfg(target_os = "linux")]
fn follow_window_manager(app: &tauri::AppHandle) {
    let app = app.clone();
    system::x11::watch_can(move || {
        for page in app.webview_windows().values() {
            let _ = page.eval(system::x11::page_update());
        }
        tools::wk::zones::reload_keys(&app);
        tools::window_hopper::start(&app);
    });
}

/// Tells the pages which tools this desktop can run (Linux only).
fn this_desktop() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let b = tauri::plugin::Builder::<tauri::Wry>::new("this-desktop");
    #[cfg(target_os = "linux")]
    let b = b.js_init_script(system::x11::page_script()).on_page_load(|page, load| {
        // It may have changed since Aru started.
        if load.event() == tauri::webview::PageLoadEvent::Finished {
            let _ = page.eval(system::x11::page_update());
        }
    });
    b.build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    start::begin();
    life::install_panic_log();
    #[cfg(target_os = "linux")]
    let later_copies = match only_one::turn(&std::env::args().collect::<Vec<_>>()) {
        Some(only_one::Turn::Told) => return,
        Some(only_one::Turn::First(listener)) => listener,
        None => None,
    };
    if !leftovers::settle() {
        return;
    }
    let app = tauri::Builder::default()
        // A second launch shows the window, unless it's a background start
        // (login, or the watchdog) finding Aru already running.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| launched_again(app, &args)))
        .plugin(opener())
        .plugin(this_desktop())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--background"])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(notch::NotchState::default())
        .manage(updater::Pending::default())
        .setup(move |app| {
            // Logged here, not before the builder: a second copy (from the
            // sign-in or unlock task) exits in the single-instance plugin.
            life::log(&format!("Aru {} starting {:?}", env!("CARGO_PKG_VERSION"), std::env::args().skip(1).collect::<Vec<_>>()));
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                system::macos::keep_running_on_quit(app.handle());
            }
            #[cfg(target_os = "linux")]
            linux_notch::watch_text_size();
            let state = match init_state(app) {
                Ok(s) => s,
                Err(e) => {
                    cannot_start(app.handle(), &e);
                    return Ok(());
                }
            };
            start::mark("settings");
            let after_update = updater::take_quiet_relaunch(&state.data_dir);
            commands::apply_snippets(&state);
            app.manage(state);
            google::warm_up(app.handle());
            repair_startup(app.handle());
            // Opened by hand, the window is what's being waited for, so it goes
            // first; at sign-in there is only the notch.
            let background = std::env::args().any(|a| a == "--background" || a == "--command-bar") || startup::launched_at_startup() || after_update;
            if !background {
                show_main(app.handle());
                start::mark("main window");
            }
            #[cfg(target_os = "linux")]
            if let Some(l) = later_copies {
                let handle = app.handle().clone();
                only_one::listen(l, move |args| launched_again(&handle, &args));
            }
            #[cfg(target_os = "linux")]
            let room = system::linux::x_answers();
            #[cfg(not(target_os = "linux"))]
            let room = true;
            if room {
                build_notch(app.handle())?;
            }
            #[cfg(target_os = "linux")]
            if !room {
                no_room_for_the_notch(app.handle());
            }
            start::mark("notch window");
            if let Err(e) = notch::place(app.handle()) {
                eprintln!("notch: {e}");
            }
            start::mark("place notch");
            if let Err(e) = build_tray(app) {
                eprintln!("tray unavailable: {e}");
            }
            start::mark("tray");
            notch::start_hover_loop(app.handle().clone());
            launcher::start_hotkey(app.handle());
            bg::start(app.handle());
            hang::start(app.handle().clone());
            start::mark("background work");
            after_start(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                picked::chosen(paths);
            }
            // Closing the main window hides it; Aru keeps running in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == MAIN {
                    api.prevent_close();
                    hide_main(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings_all,
            commands::settings_set,
            commands::notch_shortcut,
            commands::waiting_alerts,
            commands::screens_info,
            commands::snippets_access,
            commands::autostart_set,
            commands::autostart_get,
            commands::update_status,
            commands::update_check,
            commands::update_install,
            commands::google_client_ready,
            commands::google_client_save,
            commands::google_client_find,
            commands::google_client_use,
            commands::google_apis_off,
            commands::accounts_list,
            commands::account_add,
            commands::account_add_cancel,
            commands::account_remove,
            commands::mail_guess,
            commands::imap_account_add,
            commands::account_set_calendar,
            commands::clipboard_app_password,
            commands::clipboard_calendar_link,
            commands::mail_list,
            commands::mail_last,
            commands::mail_get,
            commands::mail_modify,
            commands::mail_unread,
            commands::mail_open,
            commands::mail_ahead,
            commands::calendar_events,
            commands::calendar_upcoming,
            commands::calendar_status,
            commands::my_event_get,
            commands::my_event_save,
            commands::my_events_export,
            commands::gcal_event_create,
            commands::my_event_delete,
            commands::money_sync,
            commands::money_summary,
            commands::money_list,
            commands::money_recent,
            commands::money_override,
            commands::subs_list,
            commands::usage_snapshot,
            commands::claude_connect,
            commands::judge_status,
            commands::judge_configure,
            commands::judge_clear,
            commands::agents_list,
            commands::agents_here,
            commands::agents_decide,
            commands::agents_always,
            commands::agents_hand_off,
            commands::agents_answer,
            commands::agents_answer_plan,
            commands::agents_show,
            commands::codex_connect,
            commands::codex_disconnect,
            commands::terminal_cat,
            commands::terminal_cat_set,
            commands::agent_connect,
            commands::agent_disconnect,
            commands::agents_set_approve,
            commands::claude_disconnect,
            commands::clip_history,
            commands::clip_copy,
            commands::clip_clean,
            commands::clip_delete,
            commands::clip_pin,
            commands::clip_clear,
            commands::media_now,
            commands::media_control,
            commands::media_seek,
            lyrics::lyrics_now,
            commands::screentime_clear,
            commands::screentime_day,
            commands::weather_get,
            commands::weather_search,
            commands::weather_set_place,
            commands::fx_rates,
            commands::notes_list,
            commands::note_save,
            commands::note_delete,
            commands::timers_list,
            commands::timer_start,
            commands::timer_action,
            commands::water_get,
            commands::water_add,
            commands::notch_set_hit,
            commands::notch_hover_ack,
            commands::notch_drawn,
            commands::notch_panel,
            commands::open_main,
            commands::notch_test_alert,
            commands::notch_arranging,
            commands::file_drag_out,
            commands::notch_drag_start,
            commands::notch_open,
            commands::notch_typing,
            commands::command_open,
            commands::command_close,
            commands::command_status,
            commands::launcher_apps,
            commands::launcher_icon,
            commands::launcher_open,
            commands::chrome_profiles,
            commands::chrome_open,
            commands::vault_list,
            commands::vault_add,
            commands::vault_remove,
            commands::vault_tree,
            commands::vault_read,
            commands::vault_write,
            commands::vault_create,
            commands::vault_search,
            commands::app_quit,
            commands::screentime_week,
            commands::stats_now,
            commands::procs_snapshot,
            commands::procs_end,
            commands::procs_restart,
            commands::procs_restart_answer,
            commands::procs_restart_now,
            commands::startup_apps_list,
            commands::startup_app_set,
            commands::startup_apps_settings,
            commands::running_look,
            commands::running_starters,
            commands::running_security,
            commands::claude_stats,
            commands::bluetooth_devices,
            commands::audio_mixer,
            commands::audio_set_master,
            commands::audio_set_master_mute,
            commands::audio_set_mic_mute,
            commands::audio_set_app,
            commands::audio_set_app_mute,
            commands::awake_set,
            tools::tool_call,
            commands::awake_get,
            commands::dark_mode_get,
            commands::dark_mode_set,
            commands::lock_pc,
            commands::downloads_list,
            commands::show_in_folder,
            commands::ticket_save,
            commands::file_open,
            picked::pick_files,
            commands::image_convert,
            commands::color_pick,
            commands::font_pick,
            news::news_state,
            news::news_set_on,
            news::news_add_source,
            news::news_remove_source,
            news::news_set_local,
            news::news_refresh,
            notifs::notifs_state,
            notifs::notifs_set_on,
            notifs::notifs_set_app,
            notifs::notifs_dismiss,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Aru");
    start::mark("plugins");
    app.run(|_app, _event| {
        // Opening Aru again from Finder, Launchpad, Spotlight or the Dock
        // while it runs doesn't start a second copy on a Mac; AppKit sends
        // the running one a reopen instead. Show the window for it.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            show_main(_app);
        }
        // Quit, or restart from another thread (an update).
        if let tauri::RunEvent::Exit = _event {
            if let Some(state) = _app.try_state::<AppState>() {
                commands::write_screentime(&state);
            }
            #[cfg(target_os = "linux")]
            only_one::done();
        }
    });
}
