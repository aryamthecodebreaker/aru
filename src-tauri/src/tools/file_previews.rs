//! File previews: a folder shown as a gallery, with real thumbnails for
//! images and SVGs and the first lines of text, code, Markdown and CSV files,
//! so you can see what's in a folder without opening each file. Done inside
//! Aru (no Explorer or Finder add-ons are installed); a click opens the
//! file in Quick look.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::quick_look::{camera_thumbnail, classify, read_text, thumbnail};

#[derive(Serialize, Clone, Debug)]
pub struct Card {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub modified_ms: i64,
    /// Quick look kind: image, svg, pdf, video, audio, markdown, code, text, json, csv, font, "" (other).
    pub kind: String,
    pub lang: String,
    pub ext: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Gallery {
    pub path: String,
    pub parent: Option<String>,
    pub cards: Vec<Card>,
    pub total: u64,
}

/// The most cards in a folder.
const MOST: usize = 2000;

pub fn gallery(path: &str, show_hidden: bool) -> Result<Gallery, String> {
    let p = Path::new(path);
    if !p.is_dir() {
        return Err("Pick a folder".into());
    }
    let (entries, total, _) = super::quick_look::folder(p, MOST, |name| show_hidden || !name.starts_with('.'));
    let cards = entries
        .into_iter()
        .map(|e| {
            let (kind, _, lang) = if e.dir { ("folder", "", "") } else { classify(&e.name) };
            Card {
                ext: Path::new(&e.name).extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_default(),
                name: e.name,
                path: e.path,
                dir: e.dir,
                size: e.size,
                modified_ms: e.modified_ms,
                kind: kind.to_string(),
                lang: lang.to_string(),
            }
        })
        .collect();
    Ok(Gallery { path: path.to_string(), parent: p.parent().map(|x| x.to_string_lossy().into_owned()), cards, total })
}

/// The first `lines` lines of a text file, for a card.
pub fn snippet(path: &str, lines: usize) -> Option<String> {
    let (text, _) = read_text(Path::new(path), 4096)?;
    let mut s: String = text.lines().take(lines).map(|l| l.chars().take(120).collect::<String>()).collect::<Vec<_>>().join("\n");
    if s.trim().is_empty() {
        s = String::new();
    }
    Some(s)
}

#[derive(Serialize, Default)]
pub struct Faces {
    /// path -> data URL
    pub thumbs: HashMap<String, String>,
    /// path -> first lines
    pub snippets: HashMap<String, String>,
    /// Pictures still to unpack: ask again without `quick`.
    pub later: Vec<String>,
}

/// Thumbnails and snippets for a batch of paths (the cards on screen).
/// `quick`, the size of a card's picture in screen pixels: only what takes
/// next to no work. The other pictures are named in `later`, and so is one
/// whose stored thumbnail would look soft at that size.
pub fn faces(paths: &[String], size: u32, quick: Option<(u32, u32)>) -> Faces {
    let mut f = Faces::default();
    for p in paths.iter().take(60) {
        let name = Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match (classify(&name).0, quick) {
            ("image", Some((cw, ch))) => {
                let mut sharp = false;
                if let Some((t, w, h)) = camera_thumbnail(p, size) {
                    // Stretched by a fifth at most, as a full one already is on a 2x screen.
                    sharp = w.max(h) >= size || (w * 6 >= cw.saturating_mul(5) && h * 6 >= ch.saturating_mul(5));
                    f.thumbs.insert(p.clone(), t);
                }
                if !sharp {
                    f.later.push(p.clone());
                }
            }
            ("image" | "svg", _) => {
                if let Ok(t) = thumbnail(p, size) {
                    f.thumbs.insert(p.clone(), t);
                }
            }
            ("pdf" | "video" | "audio" | "font", _) => {}
            _ => {
                if let Some(s) = snippet(p, 10) {
                    f.snippets.insert(p.clone(), s);
                }
            }
        }
    }
    f
}

// ------------------------------------------------------------------ UI calls

fn arg<T: serde::de::DeserializeOwned>(args: &serde_json::Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(serde_json::Value::Null)).map_err(|e| format!("{key}: {e}"))
}

fn json<T: serde::Serialize>(v: T) -> Result<serde_json::Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

pub fn call(_app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match action {
        "gallery" => {
            let path: String = arg(&args, "path")?;
            crate::picked::check(&path)?;
            json(gallery(&path, arg::<Option<bool>>(&args, "hidden")?.unwrap_or(false))?)
        }
        "faces" => {
            let paths: Vec<String> = arg(&args, "paths")?;
            paths.iter().try_for_each(|p| crate::picked::check(p))?;
            json(faces(&paths, arg::<Option<u32>>(&args, "size")?.unwrap_or(160), arg(&args, "quick")?))
        }
        "home" => json(home_folders()),
        _ => Err(super::unknown("file-previews", action)),
    }
}

/// Handy starting folders: Pictures, Downloads, Documents, Desktop.
fn home_folders() -> Vec<(String, String)> {
    ["Pictures", "Downloads", "Documents", "Desktop"]
        .iter()
        .filter_map(|n| Some((n.to_string(), crate::system::controls::user_folder(n)?)))
        .filter(|(_, p)| p.is_dir())
        .map(|(n, p)| (n, p.to_string_lossy().into_owned()))
        .collect()
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_and_faces() {
        let dir = std::env::temp_dir().join(format!("aru-gallery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::write(dir.join("readme.md"), "# Title\nline 2\n").unwrap();
        std::fs::write(dir.join(".hidden"), "x").unwrap();
        std::fs::write(dir.join("pic.svg"), "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        image::RgbImage::from_pixel(400, 300, image::Rgb([200, 0, 0])).save(dir.join("red.png")).unwrap();
        let g = gallery(&dir.to_string_lossy(), false).unwrap();
        assert_eq!(g.cards[0].kind, "folder");
        assert!(g.cards.iter().all(|c| c.name != ".hidden"));
        assert_eq!(gallery(&dir.to_string_lossy(), true).unwrap().cards.len(), 5);
        let paths: Vec<String> = g.cards.iter().map(|c| c.path.clone()).collect();
        let f = faces(&paths, 96, None);
        let s = |n: &str| dir.join(n).to_string_lossy().into_owned();
        assert!(f.thumbs[&s("red.png")].starts_with("data:image/"));
        assert!(f.thumbs[&s("pic.svg")].starts_with("data:image/svg+xml"));
        assert_eq!(f.snippets[&s("readme.md")], "# Title\nline 2");
        // The quick look leaves the one that has to be unpacked for later.
        let q = faces(&paths, 96, Some((120, 96)));
        assert_eq!(q.later, [s("red.png")]);
        assert_eq!((q.thumbs.len(), q.snippets), (1, f.snippets));
        assert!(gallery(&s("readme.md"), false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
