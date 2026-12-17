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
    if args.get(1).map(String::as_str) == Some("--aru-hook") {
        aru_lib::agents::run_hook();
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
    aru_lib::run()
}
