// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `aru.exe --watchdog <pid>`: the keep-alive helper (see life.rs).
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--watchdog") {
        if let Some(pid) = args.get(2).and_then(|p| p.parse().ok()) {
            aru_lib::life::run_watchdog(pid);
        }
        return;
    }
    // `aru.exe --aru-hook`: a Claude Code hook event on stdin (agents.rs).
    // Claude Code before it knew "args" in a hook starts just `aru.exe`, and so
    // may others that read its settings: that must not open Aru's window.
    if args.get(1).map(String::as_str) == Some("--aru-hook") || (args.len() == 1 && aru_lib::agents::started_as_hook()) {
        aru_lib::agents::run_hook();
        return;
    }
    // `aru.exe --aru-codex-hook`: the same for Codex.
    if args.get(1).map(String::as_str) == Some("--aru-codex-hook") {
        aru_lib::agents::run_codex_hook();
        return;
    }
    // `aru.exe --aru-copilot-hook`: the same for Copilot CLI (copilot.rs).
    if args.get(1).map(String::as_str) == Some(aru_lib::copilot::HOOK_FLAG) {
        aru_lib::agents::run_copilot_hook();
        return;
    }
    // `aru.exe --aru-antigravity-hook`: the same for Antigravity (antigravity_ask.rs).
    if args.get(1).map(String::as_str) == Some(aru_lib::antigravity_ask::HOOK_FLAG) {
        aru_lib::agents::run_antigravity_hook();
        return;
    }
    // `aru.exe --aru-console <pid> [title]`: which window a console is in (terminal.rs).
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some("--aru-console") {
        if let Some(pid) = args.get(2).and_then(|p| p.parse().ok()) {
            aru_lib::terminal::run_console_helper(pid, args.get(3).map(String::as_str));
        }
        return;
    }
    // `aru.exe --aru-statusline`: Claude Code's status line on Windows (usage.rs).
    if args.get(1).map(String::as_str) == Some("--aru-statusline") {
        aru_lib::usage::run_statusline();
        return;
    }
    // `aru.exe --aru-goodbye`: the Windows uninstaller, before it deletes Aru (goodbye.rs).
    // With `--replaced`: an installer is putting another version in its place.
    if args.get(1).map(String::as_str) == Some("--aru-goodbye") {
        aru_lib::goodbye::run(args.get(2).map(String::as_str) != Some("--replaced"));
        return;
    }
    // `aru --adopt-signins`: an update taking over the saved sign-ins (signins.rs).
    #[cfg(target_os = "macos")]
    if args.get(1).map(String::as_str) == Some("--adopt-signins") {
        if let Err(e) = aru_lib::secrets::adopt() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    // `aru --diagnose`: print what each platform integration reads, as JSON.
    if args.get(1).map(String::as_str) == Some("--diagnose") {
        // `--check-clipboard <marker>`: report only whether the clipboard holds it.
        let marker = match args.get(2).map(String::as_str) {
            Some("--check-clipboard") => args.get(3).map(String::as_str),
            _ => None,
        };
        aru_lib::diagnose::run(marker);
        return;
    }
    // `aru --soak [rounds] [name]`: call each all-day poller many times and
    // report how much memory and how many handles it leaves behind.
    if args.get(1).map(String::as_str) == Some("--soak") {
        aru_lib::soak::run(args.get(2).and_then(|r| r.parse().ok()), args.get(3).map(String::as_str));
        return;
    }
    // `aru --font-at X Y`: the font the app at that screen point reports.
    if args.get(1).map(String::as_str) == Some("--font-at") {
        let n = |i: usize| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(0);
        aru_lib::diagnose::font_at(n(2), n(3));
        return;
    }
    // `aru --ocr <image>`: the text Text grab reads in an image.
    if args.get(1).map(String::as_str) == Some("--ocr") {
        aru_lib::tools::text_grab::cli(args.get(2).map(String::as_str).unwrap_or(""));
        return;
    }
    #[cfg(target_os = "linux")]
    linux_env();
    aru_lib::run()
}

/// Linux: the notch is a borderless, always-on-top window pinned to the top
/// of the screen and it follows the pointer. Wayland lets no app place its
/// own windows or read the pointer, so on Wayland desktops Aru runs as an
/// X11 app through XWayland (on by default in GNOME and KDE).
///
/// WebKitGTK draws in one of three ways. Sharing the graphics card's memory
/// (DMA-BUF) shows blank windows on some cards (NVIDIA). With that off
/// altogether it paints each new picture over the last without clearing it,
/// so in the see-through notch every step of an animation stays on screen
/// (0.3.3 to 0.3.31). Its third way, handing pictures over through ordinary
/// memory, has neither problem, but Aru ends at once without the OpenGL ES
/// library that nearly every desktop comes with. (Bringing our own fails next
/// to a newer system's OpenGL.) Without it, linux_notch.rs turns animations off.
///
/// Guides for NVIDIA cards tell people to turn DMA-BUF or compositing off for
/// every app. The third way has no need of that, so Aru drops those settings
/// for itself: with either, a second board shows behind the one that opens.
///
/// That third way also paints each picture through OpenGL, which without a
/// graphics card kept about 200 MB more memory for a window this small.
/// WebKit paints it on the processor instead, which looks the same and is no
/// slower here; OpenGL then only puts the finished layers together.
#[cfg(target_os = "linux")]
fn linux_env() {
    // Several threads talk to the X server (the notch's hover loop, the
    // global shortcut, the clipboard). Xlib needs to be told before anything
    // opens a display, or it aborts with "XInitThreads has not been called".
    #[link(name = "X11")]
    extern "C" {
        fn XInitThreads() -> i32;
    }
    // SAFETY: called first thing in main, before any thread or display exists.
    unsafe {
        XInitThreads();
    }
    let set = |k: &str, v: &str| {
        if std::env::var_os(k).is_none() {
            std::env::set_var(k, v);
        }
    };
    // Guides for Sway and Hyprland set GDK_BACKEND=wayland for every app, which
    // makes the notch an ordinary window (and on X11 Aru couldn't start). So
    // whenever an X server answers, it's X11, whatever was asked.
    if x11rb::connect(None).is_ok() {
        std::env::set_var("GDK_BACKEND", "x11");
    }
    // The AppImage brings its own sound parts (tauri.linux.conf.json). Their
    // list of what there is would otherwise take the place of the system's,
    // and every other app would have to make it again.
    if let (Some(_), Some(home)) = (std::env::var_os("APPDIR"), std::env::var_os("HOME")) {
        let cache = std::env::var_os("XDG_CACHE_HOME").filter(|d| !d.is_empty()).map_or_else(|| std::path::Path::new(&home).join(".cache"), Into::into);
        set("GST_REGISTRY", &cache.join("dev.aru.app/gstreamer.bin").to_string_lossy());
    }
    // SAFETY: loads a system library that WebKit is about to load anyway.
    let there = |lib: &std::ffi::CStr| unsafe { !libc::dlopen(lib.as_ptr(), libc::RTLD_LAZY).is_null() };
    if there(c"libEGL.so.1") && there(c"libGLESv2.so.2") {
        std::env::remove_var("WEBKIT_DISABLE_DMABUF_RENDERER");
        std::env::remove_var("WEBKIT_DISABLE_COMPOSITING_MODE");
        set("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1");
        set("WEBKIT_SKIA_ENABLE_CPU_RENDERING", "1");
    } else {
        set("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}
