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
        // (A folder's name may end in a space outside Windows.)
        if !p.trim().is_empty() && !out.iter().any(|o| same_root(o, &p)) {
            out.push(p);
        }
    }
    out
}

/// One vault, written two ways? Windows doesn't mind the case. Elsewhere the
/// disk decides: some hold both "Work" and "work".
pub fn same_root(a: &str, b: &str) -> bool {
    a == b || (a.to_lowercase() == b.to_lowercase() && (cfg!(windows) || a.as_bytes().get(1) == Some(&b':') || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if one_folder(&a, &b))))
}

#[cfg(unix)]
fn one_folder(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    id(a).is_some_and(|i| id(b) == Some(i))
}

#[cfg(not(unix))]
fn one_folder(a: &Path, b: &Path) -> bool {
    a == b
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

/// How many folders deep notes are looked for.
const DEEP: usize = 10;

/// Where a note is inside the vault, with "/" between folders everywhere. A
/// "\\" is only that on Windows; elsewhere it can be part of a name.
fn rel_of(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
    if cfg!(windows) { rel.replace('\\', "/") } else { rel.into_owned() }
}

fn skip(name: &str) -> bool {
    name.starts_with('.') || name == "node_modules"
}

/// The folder listing already says which entries are plain files, so only the
/// rest (folders, links) are looked up on disk. On Windows each look opens the
/// file, which made big vaults slow to list.
fn is_dir(e: &fs::DirEntry) -> bool {
    if e.file_type().is_ok_and(|t| t.is_file()) {
        return false;
    }
    #[cfg(test)]
    tests::LOOKS.with(|n| n.set(n.get() + 1));
    e.path().is_dir()
}

fn walk(root: &Path, dir: &Path, depth: usize, budget: &mut usize) -> Vec<Node> {
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    // Folders first, then by name; each entry is looked at once, not once per comparison.
    let mut entries: Vec<_> = rd
        .filter_map(Result::ok)
        .map(|e| ((!is_dir(&e), e.file_name().to_string_lossy().into_owned()), e))
        .collect();
    entries.sort_by(|a, b| a.0.0.cmp(&b.0.0).then_with(|| crate::natural::cmp(&a.0.1, &b.0.1)));
    let mut out = vec![];
    for ((not_dir, _), e) in entries {
        if *budget == 0 {
            break;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if skip(&name) {
            continue;
        }
        let path = e.path();
        let rel = rel_of(root, &path);
        if !not_dir {
            if depth >= DEEP {
                continue;
            }
            *budget -= 1;
            out.push(Node { name, rel, dir: true, children: walk(root, &path, depth + 1, budget) });
        } else if name.to_lowercase().ends_with(".md") {
            *budget -= 1;
            out.push(Node { name: name[..name.len() - 3].to_string(), rel, dir: false, children: vec![] });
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

/// What `write` says when the note is no longer as Aru read it (Vault.tsx knows it).
const CHANGED: &str = "CHANGED_ELSEWHERE";

/// Save a note. `was` is the text Aru last read or saved: if the file holds
/// something else by now, Obsidian or a sync wrote to it, and that must not
/// be lost. None saves whatever is there.
pub fn write(root: &Path, rel: &str, body: &str, was: Option<&str>) -> Result<(), String> {
    use std::io::Write;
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
    // Read as bytes: something that is no longer text has changed too. A note
    // that is gone holds nothing to lose; one that can't be read might.
    if let Some(was) = was {
        match fs::read(&path) {
            Ok(now) if now != was.as_bytes() && now != body.as_bytes() => return Err(CHANGED.into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("Could not save note: {e}")),
            _ => {}
        }
    }
    // Under a name of its own, so nothing that is already there is written over.
    let tmp = path.with_file_name(format!(".aru-{:016x}.tmp", rand::random::<u64>()));
    let mut new = fs::OpenOptions::new();
    new.write(true).create_new(true);
    // The new file takes the note's place, so it takes its permissions too,
    // and nobody else can read it before it has them.
    #[cfg(unix)]
    let old = fs::metadata(&path).ok().map(|m| m.permissions());
    #[cfg(unix)]
    if old.is_some() {
        std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    }
    let saved = new.open(&tmp).map_err(|e| e.to_string()).and_then(|mut f| {
        let done = f.write_all(body.as_bytes());
        // Some drives have no permissions to set; the note is saved all the same.
        #[cfg(unix)]
        if let Some(old) = old {
            let _ = f.set_permissions(old);
        }
        let done = done.and_then(|_| fs::rename(&tmp, &path));
        if done.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        done.map_err(|e| e.to_string())
    });
    saved
}

/// Why a note can't have this name on Windows: with a ":" it would end up in a
/// hidden part of another file, where nothing finds it.
fn bad_name(rel: &str) -> Option<String> {
    rel.split(['/', '\\']).find_map(crate::tools::bulk_rename::name_problem)
}

/// Why Aru wouldn't show a note with this name: `skip` leaves out dot names and
/// node_modules, and "Ideas/" would become a note called ".md".
fn hidden_name(rel: &str) -> Option<&'static str> {
    rel.split(|c| c == '/' || (cfg!(windows) && c == '\\')).find_map(|part| {
        if part.trim().is_empty() || part.eq_ignore_ascii_case(".md") {
            Some("Type a name for the note and for each folder.")
        } else if part.starts_with('.') {
            Some("Names can't start with a dot. Aru and Obsidian hide those.")
        } else {
            skip(part).then_some("Aru doesn't show notes in node_modules. Pick another folder name.")
        }
    })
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
    if let Some(why) = hidden_name(rel) {
        return Err(why.into());
    }
    if let Some(why) = bad_name(rel).filter(|_| cfg!(windows)) {
        return Err(why);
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

/// The part of a line around the first `needle` (in lower case): the list has
/// room for two short lines, so a match far along starts near the front.
fn excerpt(line: &str, needle: &str) -> String {
    const BEFORE: usize = 24;
    // Where each character starts in the lower-case line, which can be longer.
    let (mut lower, mut starts) = (String::new(), Vec::new());
    for c in line.chars() {
        starts.push(lower.len());
        lower.extend(c.to_lowercase());
    }
    let at = lower.find(needle).map_or(0, |b| starts.partition_point(|s| *s <= b) - 1);
    let from = if at > 2 * BEFORE { at - BEFORE } else { 0 };
    let cut = if from > 0 { "…" } else { "" };
    cut.chars().chain(line.chars().skip(from).take(160)).collect()
}

pub fn search(root: &Path, q: &str) -> Vec<Hit> {
    let needle = q.trim().to_lowercase();
    if needle.len() < 2 {
        return vec![];
    }
    let mut hits = vec![];
    for e in walkdir::WalkDir::new(root)
        .max_depth(DEEP + 1)
        .into_iter()
        .filter_entry(|e| !skip(&e.file_name().to_string_lossy()) || e.depth() == 0)
        .filter_map(Result::ok)
    {
        if !e.file_type().is_file() || !e.file_name().to_string_lossy().to_lowercase().ends_with(".md") {
            continue;
        }
        let rel = rel_of(root, e.path());
        if rel.to_lowercase().contains(&needle) {
            hits.push(Hit { rel: rel.clone(), line: String::new() });
        } else if let Ok(text) = fs::read_to_string(e.path()) {
            if let Some(line) = text.lines().find(|l| l.to_lowercase().contains(&needle)) {
                hits.push(Hit { rel, line: excerpt(line, &needle) });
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

    thread_local! {
        /// How often `is_dir` had to ask the disk on this thread.
        pub static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn names_windows_would_hide_or_lose() {
        for rel in ["Meeting: Q4 plan.md", "Work/con.md", "a?.md", "Work /x.md"] {
            assert!(bad_name(rel).is_some(), "{rel}");
        }
        assert_eq!(bad_name("Work/2026/Q4 plan, für José.md"), None);
        let dir = std::env::temp_dir().join(format!("aru-vault-names-{}", rand::random::<u64>()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(create(&dir, "Meeting: Q4 plan.md", "x").is_err(), cfg!(windows));
        assert!(!dir.join("Meeting").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn listing_a_vault_asks_the_disk_once_per_folder_not_per_note() {
        let dir = std::env::temp_dir().join(format!("aru-vault-looks-{}", rand::random::<u64>()));
        fs::create_dir_all(dir.join("zeta")).unwrap();
        fs::create_dir_all(dir.join("Ärger")).unwrap();
        for i in 0..200 {
            fs::write(dir.join(format!("Note {i:03}.md")), "").unwrap();
        }
        for name in ["apple.md", "Banana.MD", "заметка.md", "メモ.md", "picture.png"] {
            fs::write(dir.join(name), "").unwrap();
        }
        LOOKS.with(|n| n.set(0));
        let t = tree(&dir);
        assert_eq!(LOOKS.with(|n| n.get()), 2);
        let names: Vec<_> = t.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names[..5], ["Ärger", "zeta", "apple", "Banana", "Note 000"]);
        assert_eq!(names[names.len() - 2..], ["заметка", "メモ"]);
        assert_eq!(t.len(), 206);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn numbers_sort_by_value_and_accents_sort_with_their_letters() {
        let dir = std::env::temp_dir().join(format!("aru-vault-natural-{}", rand::random::<u64>()));
        fs::create_dir_all(dir.join("Zoo")).unwrap();
        fs::create_dir_all(dir.join("Ärger")).unwrap();
        for i in [1, 10, 2] {
            fs::write(dir.join(format!("Lecture {i}.md")), "").unwrap();
        }
        let t = tree(&dir);
        let names: Vec<_> = t.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Ärger", "Zoo", "Lecture 1", "Lecture 2", "Lecture 10"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn links_in_the_tree_are_followed() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("aru-vault-links-{}", rand::random::<u64>()));
        let vault = base.join("vault");
        fs::create_dir_all(&vault).unwrap();
        fs::create_dir_all(base.join("real")).unwrap();
        fs::write(base.join("real/inside.md"), "").unwrap();
        symlink(base.join("real"), vault.join("z folder")).unwrap();
        symlink(base.join("real/inside.md"), vault.join("note.md")).unwrap();
        symlink(base.join("gone"), vault.join("broken.md")).unwrap();
        let t = tree(&vault);
        let seen: Vec<_> = t.iter().map(|n| (n.name.as_str(), n.dir, n.children.len())).collect();
        assert_eq!(seen, [("z folder", true, 1), ("broken", false, 0), ("note", false, 0)]);
        fs::remove_dir_all(&base).unwrap();
    }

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

    #[cfg(unix)]
    #[test]
    fn vault_folders_keep_their_exact_names() {
        let base = std::env::temp_dir().join(format!("aru-vault-roots-{:016x}", rand::random::<u64>()));
        let s = |n: &str| base.join(n).to_string_lossy().into_owned();
        for n in ["Work", "work", "Real "] {
            fs::create_dir_all(base.join(n)).unwrap();
        }
        let list = [s("Work"), s("work"), s("Real "), s("Work")];
        // A Mac's disk usually has one folder for both.
        let one = cfg!(target_os = "macos") && fs::read_dir(&base).unwrap().count() == 2;
        let want: Vec<String> = if one { vec![s("Work"), s("Real ")] } else { vec![s("Work"), s("work"), s("Real ")] };
        assert_eq!(parse_roots(Some(&serde_json::to_string(&list).unwrap()), None), want);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn every_note_has_its_own_name_and_can_be_found() {
        let dir = std::env::temp_dir().join(format!("aru-vault-names-{:016x}", rand::random::<u64>()));
        let deep = "a/".repeat(10);
        for n in ["Plan.md", "Plan.md.md", "Name.MD", &format!("{deep}lost.md"), &format!("{deep}a/deeper.md")] {
            fs::create_dir_all(dir.join(n).parent().unwrap()).unwrap();
            fs::write(dir.join(n), format!("{} needle {}", "ẞ".repeat(200), "y".repeat(300))).unwrap();
        }
        fn notes(nodes: &[Node]) -> Vec<(String, String)> {
            nodes.iter().flat_map(|n| if n.dir { notes(&n.children) } else { vec![(n.name.clone(), n.rel.clone())] }).collect()
        }
        let seen = notes(&tree(&dir));
        let mut names: Vec<_> = seen.iter().map(|n| n.0.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Name", "Plan", "Plan.md", "lost"]);
        let hits = search(&dir, "Needle");
        let (mut found, mut listed): (Vec<_>, Vec<_>) = (hits.iter().map(|h| h.rel.clone()).collect(), seen.iter().map(|n| n.1.clone()).collect());
        found.sort();
        listed.sort();
        assert_eq!(found, listed);
        assert!(hits.iter().all(|h| h.line.starts_with("…ẞ") && h.line.chars().take(40).collect::<String>().contains("needle")), "{}", hits[0].line);
        #[cfg(unix)]
        {
            fs::write(dir.join("Team\\Plan.md"), "backslash").unwrap();
            assert!(tree(&dir).iter().any(|n| n.rel == "Team\\Plan.md"));
            assert_eq!(read(&dir, &search(&dir, "backslash")[0].rel).unwrap(), "backslash");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_leaves_the_files_beside_it_alone() {
        let dir = std::env::temp_dir().join(format!("aru-vault-tmp-{:016x}", rand::random::<u64>()));
        create(&dir, "Plan.md", "one").unwrap();
        fs::write(dir.join("Plan.md.aru-tmp"), "previous").unwrap();
        write(&dir, "Plan.md", "two", Some("one")).unwrap();
        assert_eq!(fs::read_to_string(dir.join("Plan.md.aru-tmp")).unwrap(), "previous");
        // One that can't be saved leaves nothing behind.
        fs::create_dir_all(dir.join("folder.md/x")).unwrap();
        assert!(write(&dir, "folder.md", "x", None).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        fs::remove_dir_all(&dir).unwrap();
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
        write(&vault, "linked.md", "new", None).unwrap();
        assert_eq!(fs::read_to_string(base.join("real.md")).unwrap(), "new");
        assert!(vault.join("linked.md").is_symlink());
        fs::remove_dir_all(&base).unwrap();
    }

    /// A note only you may read stays that way, and one that can't be read is left alone.
    #[cfg(unix)]
    #[test]
    fn saving_keeps_permissions_and_never_replaces_what_it_cannot_read() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("aru-vault-mode-{:016x}", rand::random::<u64>()));
        fs::create_dir_all(&dir).unwrap();
        let note = dir.join("n.md");
        let mode = || fs::metadata(&note).unwrap().permissions().mode() & 0o777;
        fs::write(&note, "a").unwrap();
        for m in [0o600, 0o644, 0o664] {
            fs::set_permissions(&note, fs::Permissions::from_mode(m)).unwrap();
            write(&dir, "n.md", &format!("{m}"), None).unwrap();
            assert_eq!((mode(), read(&dir, "n.md").unwrap()), (m, format!("{m}")));
        }
        // A folder in the note's place can't be read either, also not by root.
        fs::remove_file(&note).unwrap();
        fs::create_dir(&note).unwrap();
        assert!(write(&dir, "n.md", "mine", Some("a")).unwrap_err().starts_with("Could not save note"));
        fs::remove_dir(&note).unwrap();
        // Gone: nothing to lose.
        write(&dir, "n.md", "mine", Some("a")).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_note_changed_by_another_app_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("aru-vault-changed-{}", rand::random::<u64>()));
        create(&dir, "a.md", "one").unwrap();
        write(&dir, "a.md", "two", Some("one")).unwrap();
        fs::write(dir.join("a.md"), "from Obsidian").unwrap();
        assert_eq!(write(&dir, "a.md", "three", Some("two")).unwrap_err(), CHANGED);
        assert_eq!(read(&dir, "a.md").unwrap(), "from Obsidian");
        // The same text on both sides is no clash, and "keep mine" still saves.
        write(&dir, "a.md", "from Obsidian", Some("two")).unwrap();
        write(&dir, "a.md", "three", None).unwrap();
        assert_eq!(read(&dir, "a.md").unwrap(), "three");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_note_never_gets_a_hidden_name() {
        let dir = std::env::temp_dir().join(format!("aru-vault-hidden-{}", rand::random::<u64>()));
        fs::create_dir_all(&dir).unwrap();
        for (rel, why) in [
            ("Ideas/.md", "Type a name"), ("Ideas/.MD", "Type a name"), ("Ideas//Plan.md", "Type a name"), ("Ideas/ /Plan.md", "Type a name"),
            (".plan.md", "dot"), ("Work/.drafts/todo.md", "dot"), ("node_modules/Plan.md", "node_modules"),
        ] {
            let err = create(&dir, rel, "x").unwrap_err();
            assert!(err.contains(why), "{rel}: {err}");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing is left behind");
        for rel in ["Plan v1.2.md", "Ideas/a.b/Plan.md"] {
            create(&dir, rel, "x").unwrap();
            assert_eq!(read(&dir, rel).unwrap(), "x");
        }
        assert_eq!(tree(&dir).len(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_read_search_tree() {
        let dir = std::env::temp_dir().join(format!("aru-vault-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".obsidian")).unwrap();
        write(&dir, "Daily/2026-12-03.md", "# Today\nbuy milk", None).unwrap();
        assert!(write(&dir, "x.txt", "no", None).is_err());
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
