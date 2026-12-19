//! Auto dark mode: switch the system theme to dark and back at set times.
//! Settings `tool.auto-dark.on` ("1"), `.dark` and `.light` ("HH:MM").
//! It only acts when the wanted theme changes (at a set time, at start,
//! or when turned on), so flipping the theme by hand in between sticks
//! until the next set time.

use std::time::Duration;

use chrono::Timelike;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::system::controls;
use crate::{db, AppState};

pub const DEFAULT_DARK: &str = "19:00";
pub const DEFAULT_LIGHT: &str = "07:00";

fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let st = app.state::<AppState>();
    let db = st.db.lock().ok()?;
    db::get_setting(&db, key)
}

/// "19:30" -> 1170 minutes after midnight.
pub fn minutes(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Whether it should be dark at `now` (minutes after midnight).
pub fn dark_wanted(now: u32, dark_at: u32, light_at: u32) -> bool {
    match dark_at.cmp(&light_at) {
        std::cmp::Ordering::Equal => false,
        // Evening to morning: dark across midnight.
        std::cmp::Ordering::Greater => now >= dark_at || now < light_at,
        std::cmp::Ordering::Less => now >= dark_at && now < light_at,
    }
}

struct Plan {
    on: bool,
    dark_at: u32,
    light_at: u32,
}

fn plan(app: &AppHandle) -> Plan {
    let t = |k: &str, d: &str| {
        setting(app, k)
            .and_then(|v| minutes(&v))
            .unwrap_or_else(|| minutes(d).unwrap_or(0))
    };
    Plan {
        on: setting(app, "tool.auto-dark.on").as_deref() == Some("1"),
        dark_at: t("tool.auto-dark.dark", DEFAULT_DARK),
        light_at: t("tool.auto-dark.light", DEFAULT_LIGHT),
    }
}

fn now_minutes() -> u32 {
    let n = chrono::Local::now();
    n.hour() * 60 + n.minute()
}

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        // What the screen shows: is it dark now, and what's next.
        "status" => {
            let p = plan(app);
            Ok(
                json!({ "dark": controls::dark_mode(), "wanted": dark_wanted(now_minutes(), p.dark_at, p.light_at), "on": p.on }),
            )
        }
        _ => Err(super::unknown("auto-dark", action)),
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("aru-auto-dark".into())
        .spawn(move || {
            let mut last: Option<(bool, u32, u32)> = None;
            loop {
                crate::life::guarded(|| {
                    let p = plan(&app);
                    if !p.on {
                        last = None;
                        return;
                    }
                    let want = dark_wanted(now_minutes(), p.dark_at, p.light_at);
                    let key = (want, p.dark_at, p.light_at);
                    if last != Some(key) {
                        last = Some(key);
                        if controls::dark_mode() != want {
                            if let Err(e) = controls::set_dark_mode(want) {
                                crate::life::log(&format!("auto dark mode: {e}"));
                            }
                        }
                    }
                });
                std::thread::sleep(Duration::from_secs(20));
            }
        })
        .expect("spawn auto dark thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_times() {
        assert_eq!(minutes("19:30"), Some(1170));
        assert_eq!(minutes("7:05"), Some(425));
        assert_eq!(minutes("24:00"), None);
        assert_eq!(minutes("nope"), None);
    }

    #[test]
    fn dark_across_midnight_and_within_a_day() {
        let (d, l) = (19 * 60, 7 * 60);
        assert!(dark_wanted(20 * 60, d, l));
        assert!(dark_wanted(2 * 60, d, l));
        assert!(!dark_wanted(7 * 60, d, l));
        assert!(!dark_wanted(12 * 60, d, l));
        assert!(dark_wanted(19 * 60, d, l));
        // Dark 01:00 to 09:00.
        assert!(dark_wanted(3 * 60, 60, 540));
        assert!(!dark_wanted(10 * 60, 60, 540));
        assert!(!dark_wanted(600, 600, 600));
    }
}
