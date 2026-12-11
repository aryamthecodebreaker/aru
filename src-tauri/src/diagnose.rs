//! `aru --diagnose`: read every platform integration once, outside the app,
//! and print what came back as JSON. Used by the Mac smoke test in CI and
//! handy for bug reports. Reads only; the one write is a throwaway secret
//! that is deleted again straight away.

use serde_json::{json, Value};

use crate::system::{audio, controls, media, screentime, stats};

fn secret_roundtrip() -> Value {
    let name = "diagnose-check";
    let r = crate::secrets::write(name, "ok").and_then(|_| {
        let back = crate::secrets::read(name);
        crate::secrets::delete(name)?;
        Ok(back)
    });
    match r {
        Ok(Some(v)) if v == "ok" => json!("ok"),
        Ok(other) => json!(format!("read back {other:?}")),
        Err(e) => json!(format!("error: {e}")),
    }
}

pub fn report() -> Value {
    // CPU and network are rates: take two readings a second apart.
    let _ = stats::read();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    let s = stats::read();
    #[cfg(any(windows, target_os = "macos"))]
    let clipboard = json!({ "sequence": crate::system::clipboard::native::sequence(), "text": crate::system::clipboard::native::read_text().map(|t| t.chars().take(40).collect::<String>()) });
    #[cfg(not(any(windows, target_os = "macos")))]
    let clipboard = Value::Null;
    let apps = crate::launcher::apps();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "stats": s,
        "foreground_app": screentime::foreground_app(),
        "idle_secs": screentime::idle_secs(),
        "now_playing": media::now_playing(false),
        "mixer": audio::mixer().map_err(|e| e.to_string()).map(|m| json!({ "volume": m.volume, "muted": m.muted, "mic_muted": m.mic_muted, "apps": m.apps.len() })),
        "dark_mode": controls::dark_mode(),
        "downloads_dir": controls::downloads_dir(),
        "clipboard": clipboard,
        "apps": { "count": apps.len(), "first": apps.iter().take(5).map(|a| a.name.clone()).collect::<Vec<_>>() },
        "app_icon": apps.first().and_then(|a| crate::launcher::icon(&a.id)).map(|u| u.len()),
        "secret_store": secret_roundtrip(),
    })
}

pub fn run() {
    println!("{}", serde_json::to_string_pretty(&report()).unwrap_or_default());
}

/// `aru --font-at X Y`: what the font finder reads at one screen point.
pub fn font_at(x: i32, y: i32) {
    println!("{}", serde_json::to_string_pretty(&crate::system::font::at(x, y)).unwrap_or_default());
}
