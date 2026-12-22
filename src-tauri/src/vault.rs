//! Obsidian vaults: browse, read, write, search Markdown notes. Aru keeps a
//! list of vault folders; every path is resolved inside one of them and
//! anything that escapes is refused.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

#[derive(Serialize, Debug)]
pub struct VaultInfo {
    pub path: String,
    pub name: String,
    pub exists: bool,
}

/// The saved vault list: `vault.roots` (a JSON array), or the single
/// `vault.root` from before Aru supported several vaults. Blank and repeated
/// entries are dropped.
pub fn parse_roots(roots_json: Option<&str>, legacy: Option<&str>) -> Vec<String> {
    let list: Vec<String> = match roots_json {
        Some(j) => serde_json::from_str(j).unwrap_or_default(),
        None => legacy.map(|l| vec![l.to_string()]).unwrap_or_default(),
    };
    let mut out: Vec<String> = Vec::new();
    for p in list {
        let p = p.trim().to_string();
        if !p.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
            out.push(p);
        }
    }
    out
}

pub fn info(path: &str) -> VaultInfo {
    let p = Path::new(path);
    VaultInfo {
        path: path.to_string(),
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string()),
        exists: p.is_dir(),
    }
}

#[derive(Serialize, Debug)]
pub struct Node {
    pub name: String,
    pub rel: String,
    pub dir: bool,
    pub children: Vec<Node>,
}

#[derive(Serialize)]
pub struct Hit {
    pub rel: String,
    pub line: String,
}

/// `rel` must be a plain relative path: no `..`, no drive letters, no root.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel_path = Path::new(rel);
    if rel.is_empty() || rel_path.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("That path is outside the vault.".into());
    }
    Ok(root.join(rel_path))
}

fn skip(name: &str) -> bool {
    name.starts_with('.') || name == "node_modules"
}

fn walk(root: &Path, dir: &Path, depth: usize, budget: &mut usize) -> Vec<Node> {
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| (!e.path().is_dir(), e.file_name().to_string_lossy().to_lowercase()));
    let mut out = vec![];
    for e in entries {
        if *budget == 0 {
            break;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if skip(&name) {
            continue;
        }
        let path = e.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            if depth >= 10 {
                continue;
            }
            *budget -= 1;
            out.push(Node { name, rel, dir: true, children: walk(root, &path, depth + 1, budget) });
        } else if name.to_lowercase().ends_with(".md") {
            *budget -= 1;
            out.push(Node { name: name.trim_end_matches(".md").to_string(), rel, dir: false, children: vec![] });
        }
    }
    out
}

pub fn tree(root: &Path) -> Vec<Node> {
    let mut budget = 8_000;
    walk(root, root, 0, &mut budget)
}

pub fn read(root: &Path, rel: &str) -> Result<String, String> {
    fs::read_to_string(resolve(root, rel)?).map_err(|e| format!("Could not open note: {e}"))
}

pub fn write(root: &Path, rel: &str, body: &str) -> Result<(), String> {
    let path = resolve(root, rel)?;
    if !rel.to_lowercase().ends_with(".md") {
        return Err("Only .md notes can be saved.".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // A linked note (Obsidian allows them) is saved where it points: renaming
    // over the link would swap it for a copy and leave the real note behind.
    let path = if path.is_symlink() { path.canonicalize().map_err(|e| format!("Could not save note: {e}"))? } else { path };
    let tmp = path.with_extension("md.aru-tmp");
    fs::write(&tmp, body).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Make a new note. Refuses if a note with that name already exists, so New
/// note can never overwrite one (create_new is atomic, and case-insensitive on
/// Windows like the file system itself).
pub fn create(root: &Path, rel: &str, body: &str) -> Result<(), String> {
    use std::io::Write;
    let path = resolve(root, rel)?;
    if !rel.to_lowercase().ends_with(".md") {
        return Err("Only .md notes can be saved.".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "A note with that name already exists.".to_string()
        } else {
            format!("Could not create note: {e}")
        }
    })?;
    f.write_all(body.as_bytes()).map_err(|e| e.to_string())
}

pub fn search(root: &Path, q: &str) -> Vec<Hit> {
    let needle = q.trim().to_lowercase();
    if needle.len() < 2 {
        return vec![];
    }
    let mut hits = vec![];
    for e in walkdir::WalkDir::new(root)
        .max_depth(10)
        .into_iter()
        .filter_entry(|e| !skip(&e.file_name().to_string_lossy()) || e.depth() == 0)
        .filter_map(Result::ok)
    {
        if !e.file_type().is_file() || !e.file_name().to_string_lossy().to_lowercase().ends_with(".md") {
            continue;
        }
        let rel = e.path().strip_prefix(root).unwrap_or(e.path()).to_string_lossy().replace('\\', "/");
        if rel.to_lowercase().contains(&needle) {
            hits.push(Hit { rel: rel.clone(), line: String::new() });
        } else if let Ok(text) = fs::read_to_string(e.path()) {
            if let Some(line) = text.lines().find(|l| l.to_lowercase().contains(&needle)) {
                hits.push(Hit { rel, line: line.chars().take(160).collect() });
            }
        }
        if hits.len() >= 60 {
            break;
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_list_migrates_and_dedupes() {
        // Before multi-vault: the single root becomes a one-item list.
        assert_eq!(parse_roots(None, Some("C:/Notes")), vec!["C:/Notes"]);
        assert!(parse_roots(None, None).is_empty());
        // The list wins over the legacy key, even when it is empty.
        assert!(parse_roots(Some("[]"), Some("C:/Notes")).is_empty());
        assert_eq!(
            parse_roots(Some(r#"["C:/A", " ", "c:/a", "D:/B"]"#), None),
            vec!["C:/A", "D:/B"]
        );
        assert!(parse_roots(Some("not json"), None).is_empty());
        assert_eq!(info("C:/Users/me/My notes").name, "My notes");
    }

    #[test]
    fn refuses_escapes() {
        let root = Path::new("C:/vault");
        assert!(resolve(root, "notes/a.md").is_ok());
        assert!(resolve(root, "../secret.md").is_err());
        // A drive letter only means "elsewhere" on Windows; on a Mac "C:" is
        // just a folder name inside the vault.
        if cfg!(windows) {
            assert!(resolve(root, "C:/Windows/x.md").is_err());
        }
        assert!(resolve(root, "/etc/x.md").is_err());
        assert!(resolve(root, "").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn saving_a_linked_note_keeps_the_link() {
        let base = std::env::temp_dir().join(format!("aru-vault-link-{}", rand::random::<u64>()));
        let vault = base.join("vault");
        fs::create_dir_all(&vault).unwrap();
        fs::write(base.join("real.md"), "old").unwrap();
        std::os::unix::fs::symlink(base.join("real.md"), vault.join("linked.md")).unwrap();
        write(&vault, "linked.md", "new").unwrap();
        assert_eq!(fs::read_to_string(base.join("real.md")).unwrap(), "new");
        assert!(vault.join("linked.md").is_symlink());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn write_read_search_tree() {
        let dir = std::env::temp_dir().join(format!("aru-vault-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".obsidian")).unwrap();
        write(&dir, "Daily/2026-12-03.md", "# Today\nbuy milk").unwrap();
        assert!(write(&dir, "x.txt", "no").is_err());
        let err = create(&dir, "Daily/2026-12-03.md", "# new").unwrap_err();
        assert!(err.contains("already exists"));
        assert!(create(&dir, "x.txt", "no").is_err());
        create(&dir, "Fresh.md", "# Fresh\n").unwrap();
        assert_eq!(read(&dir, "Fresh.md").unwrap(), "# Fresh\n");
        assert_eq!(read(&dir, "Daily/2026-12-03.md").unwrap(), "# Today\nbuy milk");
        let t = tree(&dir);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].children[0].name, "2026-12-03");
        assert_eq!(t[1].name, "Fresh");
        let hits = search(&dir, "MILK");
        assert_eq!(hits[0].line, "buy milk");
        fs::remove_dir_all(&dir).unwrap();
    }
}
