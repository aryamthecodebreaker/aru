//! Features and trackers the user switched off (Settings, Features).
//!
//! Everything is on unless its id is in the `features.off` setting, a JSON
//! list such as `["track.clipboard", "panel.weather", "tool.share-mouse"]`.
//! Nothing writes that setting except the user's own switches, so a restart
//! or an update never turns a feature back on (or off).
//!
//! Ids: `track.<name>` for background work that reads something
//! (clipboard history, screen time, now playing, money from mail, coding
//! agents, AI usage), `panel.<id>` for notch panels and `tool.<id>` for
//! tools. The UI hides panels and tools; Rust stops the trackers.

use tauri::{AppHandle, Manager};

pub const KEY: &str = "features.off";

pub const CLIPBOARD: &str = "track.clipboard";
pub const SCREENTIME: &str = "track.screentime";
pub const MEDIA: &str = "track.media";
pub const MONEY: &str = "track.money";
pub const AI_USAGE: &str = "track.ai_usage";
pub const CLAUDE: &str = "track.agents.claude";
pub const CODEX: &str = "track.agents.codex";
pub const ANTIGRAVITY: &str = "track.agents.antigravity";
pub const T3CODE: &str = "track.agents.t3code";
pub const ZCODE: &str = "track.agents.zcode";
pub const COPILOT: &str = "track.agents.copilot";
pub const OPENCODE: &str = "track.agents.opencode";

/// Whether `id` is on, given the saved `features.off` value. Missing or
/// unreadable means everything is on: a broken setting never hides anything.
pub fn on_in(off: Option<&str>, id: &str) -> bool {
    off.and_then(|v| serde_json::from_str::<Vec<String>>(v).ok()).is_none_or(|list| !list.iter().any(|x| x == id))
}

/// Whether the user has `id` on.
pub fn on(app: &AppHandle, id: &str) -> bool {
    let st = app.state::<crate::AppState>();
    let db = st.db.lock().unwrap_or_else(|e| e.into_inner());
    on_in(crate::db::get_setting(&db, KEY).as_deref(), id)
}

/// The tracker id of a coding agent app ("claude", "codex", "antigravity",
/// "t3code", "zcode", "copilot", "opencode").
pub fn agent(tool: &str) -> String {
    format!("track.agents.{tool}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_on_until_switched_off() {
        assert!(on_in(None, CLIPBOARD), "nothing saved: all on");
        assert!(on_in(Some("[]"), CODEX));
        assert!(!on_in(Some(r#"["track.agents.codex"]"#), CODEX));
        assert!(on_in(Some(r#"["track.agents.codex"]"#), CLAUDE));
        assert!(on_in(Some("not json"), MONEY), "a broken setting never hides anything");
        assert_eq!(agent("claude"), CLAUDE);
    }

    #[test]
    fn switched_off_features_survive_a_restart_and_an_update() {
        // A real file, opened again the way a restart (or the first start
        // after an update) does: open runs every migration again.
        let dir = std::env::temp_dir().join(format!("aru-features-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("aru.db");
        let _ = std::fs::remove_file(&path);
        {
            let db = crate::db::open(&path).unwrap();
            crate::db::set_setting(&db, KEY, r#"["panel.weather","track.clipboard"]"#).unwrap();
        }
        for _ in 0..2 {
            let db = crate::db::open(&path).unwrap();
            let saved = crate::db::get_setting(&db, KEY);
            assert!(!on_in(saved.as_deref(), CLIPBOARD), "clipboard stays off");
            assert!(!on_in(saved.as_deref(), "panel.weather"), "weather panel stays off");
            assert!(on_in(saved.as_deref(), MEDIA), "everything else stays on");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
