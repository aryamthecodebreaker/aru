//! Dot in the terminal: a small Claude Code mod that draws the notch's cat
//! above the prompt (code.claude.com/docs/en/plugins/mods/interface).
//!
//! Claude Code loads any plugin folder in `~/.claude/skills` when a session
//! starts, so the switch is that folder: no change to Claude Code's settings,
//! and nothing of Aru's runs or listens for it. The mod draws what `dot.json`
//! says, and looks at it again with each message: without it, it draws nothing,
//! which is how switching off reaches the sessions that are open.
//!
//! Needs Claude Code 2.1.287 or later; an older one ignores the folder.
//! Checked against 2.1.358.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const NAME: &str = "aru-cat";
const DRAWING: &str = "dot.json";
/// The mod itself, by its place in the folder.
const FILES: [(&str, &str); 3] = [
    (".claude-plugin/plugin.json", include_str!("terminal_cat/plugin.json")),
    ("hooks/hooks.json", include_str!("terminal_cat/hooks.json")),
    ("hooks/cat.js", include_str!("terminal_cat/cat.js")),
];

type Picture = [String; 7];

/// What the person made of Dot in Settings, ready to draw.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawing {
    pub name: String,
    /// "", "rainbow" or "#rrggbb".
    pub color: String,
    pub poses: Poses,
}

/// Seven rows of nine lights each, "#" for lit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Poses {
    pub stand: Picture,
    pub step: Picture,
    pub blink: Picture,
    pub crouch: Picture,
    pub nap: Picture,
}

fn folder(claude: &Path) -> PathBuf {
    claude.join("skills").join(NAME)
}

pub fn on() -> bool {
    crate::usage::claude_dir().is_some_and(|c| on_in(&c))
}

fn on_in(claude: &Path) -> bool {
    folder(claude).join(DRAWING).is_file()
}

/// Whole or not at all: a session may be reading it.
pub(crate) fn put(file: &Path, text: &str) -> std::io::Result<()> {
    if fs::read_to_string(file).is_ok_and(|t| t == text) {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("aru-tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, file).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn put_mod(claude: &Path) -> std::io::Result<()> {
    FILES.iter().try_for_each(|(place, text)| put(&folder(claude).join(place), text))
}

/// Switch it on, or change how it looks.
pub fn draw(drawing: &Drawing) -> Result<(), String> {
    draw_in(&crate::usage::claude_dir().ok_or("home folder not found")?, drawing)
}

fn draw_in(claude: &Path, drawing: &Drawing) -> Result<(), String> {
    if !claude.is_dir() {
        return Err("Claude Code isn't set up on this computer yet. Install it, run `claude` once, then try again.".into());
    }
    let text = serde_json::to_string(drawing).map_err(|e| e.to_string())?;
    // The drawing last: it is what says the switch is on.
    put_mod(claude).and_then(|()| put(&folder(claude).join(DRAWING), &text)).map_err(|e| format!("could not write to Claude Code's folder: {e}"))
}

pub fn off() -> Result<(), String> {
    crate::usage::claude_dir().map_or(Ok(()), |c| off_in(&c))
}

fn off_in(claude: &Path) -> Result<(), String> {
    take_away(&folder(claude), std::iter::once(DRAWING).chain(FILES.iter().map(|f| f.0)))
}

/// Takes away what Aru put in a mod's folder, and the folders only if nothing
/// else is in them.
pub(crate) fn take_away<'a>(dir: &Path, places: impl Iterator<Item = &'a str>) -> Result<(), String> {
    for place in places {
        match fs::remove_file(dir.join(place)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(format!("could not remove {}: {e}", dir.join(place).display())),
            _ => {}
        }
    }
    for d in [dir.join("hooks"), dir.join(".claude-plugin"), dir.to_path_buf()] {
        let _ = fs::remove_dir(d);
    }
    Ok(())
}

/// At start: bring the mod up to this version of Aru, where it's on.
pub fn refresh() {
    if let Some(claude) = crate::usage::claude_dir().filter(|c| on_in(c)) {
        if let Err(e) = put_mod(&claude) {
            crate::life::log(&format!("the terminal cat was not updated: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_adds_and_removes_only_its_own_folder() {
        let claude = std::env::temp_dir().join(format!("aru-cat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&claude);
        let row = || std::array::from_fn(|_| "#.......#".to_string());
        let dot = |name: &str| Drawing { name: name.into(), color: String::new(), poses: Poses { stand: row(), step: row(), blink: row(), crouch: row(), nap: row() } };
        assert!(draw_in(&claude, &dot("")).is_err(), "no Claude Code here");
        assert!(!claude.exists());

        fs::create_dir_all(claude.join("skills/mine")).unwrap();
        fs::write(claude.join("settings.json"), "{}").unwrap();
        draw_in(&claude, &dot("Mochi")).unwrap();
        assert!(on_in(&claude));
        assert!(fs::read_to_string(folder(&claude).join(DRAWING)).unwrap().contains("Mochi"));
        for (place, text) in FILES {
            assert_eq!(fs::read_to_string(folder(&claude).join(place)).unwrap(), text);
        }

        // Someone's own file in there stays theirs.
        fs::write(folder(&claude).join("note.txt"), "mine").unwrap();
        off_in(&claude).unwrap();
        assert!(!on_in(&claude));
        assert!(folder(&claude).join("note.txt").exists());
        fs::remove_file(folder(&claude).join("note.txt")).unwrap();
        off_in(&claude).unwrap();
        assert!(!folder(&claude).exists() && claude.join("skills/mine").exists());
        assert_eq!(fs::read_to_string(claude.join("settings.json")).unwrap(), "{}");
        fs::remove_dir_all(&claude).unwrap();
    }
}
