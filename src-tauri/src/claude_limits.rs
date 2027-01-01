//! Claude's plan limits from every Claude Code session, not just terminals.
//!
//! Claude Code runs a status line only in a terminal, so someone who uses it in
//! the Claude app or VS Code never got a reading (seen on a real laptop, 1 Jan:
//! used daily, last reading ten days old). A small mod gets the same figures in
//! all of them (`session.measure`, code.claude.com/docs/en/plugins/mods) and
//! leaves them in its own folder, where usage.rs looks.
//!
//! It comes and goes with Settings > Claude Code > Connect, and loads in
//! sessions started after that. Checked against Claude Code 2.1.358; one
//! without mods (before 2.1.287) ignores the folder.

use std::fs;
use std::path::{Path, PathBuf};

use crate::terminal_cat::{put, take_away};

const READING: &str = "limits.json";
const FILES: [(&str, &str); 3] = [
    (".claude-plugin/plugin.json", include_str!("claude_limits/plugin.json")),
    ("hooks/hooks.json", include_str!("claude_limits/hooks.json")),
    ("hooks/limits.js", include_str!("claude_limits/limits.js")),
];

fn folder(claude: &Path) -> PathBuf {
    claude.join("skills").join("aru-limits")
}

/// What the mod last heard, in the shape of Claude Code's status-line JSON.
pub fn reading(claude: &Path) -> PathBuf {
    folder(claude).join(READING)
}

/// Puts it there, or brings it up to this version of Aru. Connecting works
/// without it, so a failure is only noted.
pub fn on(claude: &Path) {
    let dir = folder(claude);
    if let Err(e) = FILES.iter().try_for_each(|(place, text)| put(&dir.join(place), text)) {
        crate::life::log(&format!("Claude's limits can't be read outside a terminal: {e}"));
    }
}

/// Takes away what Aru put there, and what a session left half written.
pub fn off(claude: &Path) -> Result<(), String> {
    let dir = folder(claude);
    let left: Vec<String> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|n| n.starts_with("limits."))
        .collect();
    // The mod's own files first: without them an open session writes no more.
    take_away(&dir, FILES.iter().map(|f| f.0).chain(left.iter().map(String::as_str)))
}
