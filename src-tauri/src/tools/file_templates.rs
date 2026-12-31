//! New from template: keep files and folders in Aru's templates folder and
//! make a copy of any of them in a folder you pick, with date placeholders in
//! names filled in. A few starters are added the first time.

use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Template {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub size: u64,
}

const STARTERS: &[(&str, &str)] = &[
    ("Text file.txt", ""),
    ("Note $YYYY-$MM-$DD.md", "# Note\n\n"),
    ("Web page.html", "<!doctype html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"utf-8\">\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n  <title>New page</title>\n</head>\n<body>\n\n</body>\n</html>\n"),
    ("Script.py", "def main():\n    pass\n\n\nif __name__ == \"__main__\":\n    main()\n"),
    ("Project $YYYY-$MM-$DD/README.md", "# Project\n"),
    ("Project $YYYY-$MM-$DD/notes/.keep", ""),
];

pub fn dir(base: &Path) -> PathBuf {
    base.join("templates")
}

/// Create the folder with starters if it doesn't exist yet.
pub fn ensure(base: &Path) -> Result<PathBuf, String> {
    let d = dir(base);
    if !d.exists() {
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        for (rel, body) in STARTERS {
            let p = d.join(rel);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&p, body).map_err(|e| e.to_string())?;
        }
    }
    Ok(d)
}

fn size_of(p: &Path) -> u64 {
    if p.is_dir() {
        walkdir::WalkDir::new(p).into_iter().flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
    } else {
        std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
    }
}

/// Files the system leaves in folders. Any other whose name starts with a dot,
/// such as .env, was put there on purpose.
const JUNK: &[&str] = &["desktop.ini", "Thumbs.db", ".DS_Store", ".localized", ".directory"];

pub fn list(base: &Path) -> Result<Vec<Template>, String> {
    let d = ensure(base)?;
    let mut v: Vec<Template> = std::fs::read_dir(&d)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter(|e| !JUNK.iter().any(|j| e.file_name() == *j))
        .map(|e| {
            let p = e.path();
            Template { name: e.file_name().to_string_lossy().into_owned(), dir: p.is_dir(), size: size_of(&p), path: p.to_string_lossy().into_owned() }
        })
        .collect();
    v.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(v)
}

/// Fill `$YYYY $YY $MM $DD $hh $mm $ss $USER` in a name.
pub fn fill(name: &str, now: chrono::DateTime<chrono::Local>) -> String {
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    name.replace("$YYYY", &now.format("%Y").to_string())
        .replace("$YY", &now.format("%y").to_string())
        .replace("$MM", &now.format("%m").to_string())
        .replace("$DD", &now.format("%d").to_string())
        .replace("$hh", &now.format("%H").to_string())
        .replace("$mm", &now.format("%M").to_string())
        .replace("$ss", &now.format("%S").to_string())
        .replace("$USER", &user)
}

/// `name` or `name (2)`, `name (3)`... whichever is free in `dir`.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 2..10_000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem} ({}){ext}", chrono::Utc::now().timestamp_millis()))
}

/// Copy a file or folder, naming each child with `rename`. Links inside a
/// folder are left out: they can point outside it, or back at a parent.
fn copy_tree(from: &Path, to: &Path, rename: &dyn Fn(&std::ffi::OsStr) -> std::ffi::OsString) -> Result<(), String> {
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
            if e.file_type().map_err(|e| e.to_string())?.is_symlink() {
                continue;
            }
            copy_tree(&e.path(), &to.join(rename(&e.file_name())), rename)?;
        }
        Ok(())
    } else if to.exists() {
        Err(format!("There would be two files called {}", to.file_name().unwrap_or_default().to_string_lossy()))
    } else {
        std::fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Two things in one folder that would get the same name ("$YYYY.md" beside
/// "2026.md"), found before anything is made. Only Linux tells "a" from "A".
fn same_name_twice(from: &Path, rename: &dyn Fn(&std::ffi::OsStr) -> std::ffi::OsString) -> Option<String> {
    let mut names: std::collections::HashMap<String, std::ffi::OsString> = Default::default();
    for e in std::fs::read_dir(from).ok()?.flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink())) {
        let new = rename(&e.file_name()).to_string_lossy().into_owned();
        let key = if cfg!(target_os = "linux") { new.clone() } else { new.to_lowercase() };
        if let Some(other) = names.insert(key, e.file_name()) {
            let mut two = [other, e.file_name()].map(|n| n.to_string_lossy().into_owned());
            two.sort();
            return Some(format!("{} and {} in this template would both be called {new}. Rename one of them", two[0], two[1]));
        }
        if let Some(p) = e.file_type().is_ok_and(|t| t.is_dir()).then(|| same_name_twice(&e.path(), rename)).flatten() {
            return Some(p);
        }
    }
    None
}

/// Make a copy of `template` inside `target_dir`. `name` overrides the
/// template's name. Returns the new path.
pub fn create(base: &Path, template: &str, target_dir: &str, name: Option<&str>) -> Result<String, String> {
    let tdir = dir(base);
    let src = PathBuf::from(template);
    // Only things inside the templates folder.
    let canon_src = src.canonicalize().map_err(|_| "That template isn't there any more".to_string())?;
    let canon_dir = tdir.canonicalize().map_err(|e| e.to_string())?;
    if !canon_src.starts_with(&canon_dir) || canon_src == canon_dir {
        return Err("That isn't one of your templates".into());
    }
    let target = Path::new(target_dir);
    if !target.is_dir() {
        return Err("Pick a folder to create it in".into());
    }
    // The copy would keep finding itself.
    if target.canonicalize().is_ok_and(|t| t.starts_with(&canon_src)) {
        return Err("That folder is inside the template itself. Pick another one".into());
    }
    let now = chrono::Local::now();
    let raw = name.map(str::trim).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| src.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let filled = fill(&raw, now);
    if let Some(p) = super::bulk_rename::name_problem(&filled) {
        return Err(p);
    }
    let dest = free_name(target, &filled);
    if let Some(p) = super::bulk_rename::too_long(&dest) {
        return Err(p);
    }
    let rename = |n: &std::ffi::OsStr| fill(&n.to_string_lossy(), now).into();
    if let Some(p) = same_name_twice(&canon_src, &rename) {
        return Err(p);
    }
    copy_tree(&canon_src, &dest, &rename)?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Copy a file or folder into the templates folder.
pub fn add(base: &Path, from: &str) -> Result<String, String> {
    let d = ensure(base)?;
    let src = Path::new(from);
    let name = src.file_name().ok_or("Pick a file or folder")?.to_string_lossy().into_owned();
    let dest = free_name(&d, &name);
    if src.is_dir() {
        let count = walkdir::WalkDir::new(src).into_iter().count();
        if count > 5000 {
            return Err("That folder has too many files for a template (over 5,000)".into());
        }
        // The copy would keep finding itself.
        if d.canonicalize().ok().zip(src.canonicalize().ok()).is_some_and(|(d, s)| d.starts_with(s)) {
            return Err("That folder holds Aru's templates, so it can't be one".into());
        }
        copy_tree(src, &dest, &|n| n.to_owned())?;
    } else {
        std::fs::copy(src, &dest).map_err(|e| e.to_string())?;
    }
    Ok(dest.to_string_lossy().into_owned())
}

pub fn remove(base: &Path, template: &str) -> Result<(), String> {
    let p = PathBuf::from(template).canonicalize().map_err(|_| "That template isn't there any more".to_string())?;
    let d = dir(base).canonicalize().map_err(|e| e.to_string())?;
    if !p.starts_with(&d) || p == d {
        return Err("That isn't one of your templates".into());
    }
    if p.is_dir() {
        std::fs::remove_dir_all(&p)
    } else {
        std::fs::remove_file(&p)
    }
    .map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ UI calls

fn arg<T: serde::de::DeserializeOwned>(args: &serde_json::Value, key: &str) -> Result<T, String> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(serde_json::Value::Null)).map_err(|e| format!("{key}: {e}"))
}

fn json<T: serde::Serialize>(v: T) -> Result<serde_json::Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

#[allow(dead_code)]
fn data_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    use tauri::Manager;
    app.state::<crate::AppState>().data_dir.clone()
}

#[derive(Serialize)]
struct TemplateList {
    folder: String,
    items: Vec<Template>,
}

pub fn call(app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    let base = data_dir(app);
    match action {
        "list" => {
            let items = list(&base)?;
            crate::picked::ours(dir(&base));
            json(TemplateList { folder: dir(&base).to_string_lossy().into_owned(), items })
        }
        "create" => json(create(&base, &arg::<String>(&args, "template")?, &arg::<String>(&args, "target")?, arg::<Option<String>>(&args, "name")?.as_deref())?),
        "add" => {
            let from: String = arg(&args, "from")?;
            crate::picked::check(&from)?;
            json(add(&base, &from)?)
        }
        "remove" => json(remove(&base, &arg::<String>(&args, "template")?)?),
        _ => Err(super::unknown("file-templates", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn placeholders() {
        let t = chrono::Local.with_ymd_and_hms(2026, 12, 19, 9, 5, 0).unwrap();
        assert_eq!(fill("Report $YYYY-$MM-$DD $hh.$mm", t), "Report 2026-12-19 09.05");
        assert_eq!(fill("$YY", t), "26");
    }

    #[test]
    fn a_template_is_copied_whole_or_not_at_all() {
        let base = std::env::temp_dir().join(format!("aru-tpl-whole-{:016x}", rand::random::<u64>()));
        let (tpl, out) = (dir(&base).join("Project"), base.join("out"));
        std::fs::create_dir_all(tpl.join("notes")).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        // Into itself, or a folder inside it.
        for into in [&tpl, &tpl.join("notes")] {
            assert!(create(&base, &s(&tpl), &s(into), None).unwrap_err().contains("inside the template"));
        }
        let year = chrono::Local::now().format("%Y").to_string();
        std::fs::write(tpl.join("notes/$YYYY.md"), "one").unwrap();
        std::fs::write(tpl.join(format!("notes/{year}.md")), "two").unwrap();
        let why = create(&base, &s(&tpl), &s(&out), None).unwrap_err();
        assert!(why.contains("$YYYY.md") && why.contains(&format!("{year}.md")), "{why}");
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&tpl).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_dotfile_can_be_a_template() {
        let base = std::env::temp_dir().join(format!("aru-tpl-dot-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(base.join(".config")).unwrap();
        std::fs::write(base.join(".env"), "A=1").unwrap();
        let from = |n: &str| base.join(n).to_string_lossy().into_owned();
        let env = add(&base, &from(".env")).unwrap();
        add(&base, &from(".config")).unwrap();
        std::fs::write(dir(&base).join(".DS_Store"), "").unwrap();
        let names: Vec<String> = list(&base).unwrap().into_iter().map(|t| t.name).filter(|n| n.starts_with('.')).collect();
        assert_eq!(names, [".config", ".env"]);
        assert!(create(&base, &env, &base.join(".config").to_string_lossy(), None).unwrap().ends_with(".env"));
        remove(&base, &env).unwrap();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn links_inside_a_template_are_left_out() {
        let base = std::env::temp_dir().join(format!("aru-tpl-link-{}", rand::random::<u64>()));
        let (src, out) = (base.join("My project"), base.join("out"));
        std::fs::create_dir_all(src.join("docs")).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(base.join("private.txt"), "secret").unwrap();
        std::fs::write(src.join("docs/a.txt"), "a").unwrap();
        std::os::unix::fs::symlink(base.join("private.txt"), src.join("docs/leak.txt")).unwrap();
        // A link back to its own parent used to recurse until the disk filled.
        std::os::unix::fs::symlink(&src, src.join("docs/loop")).unwrap();
        let added = add(&base, &src.to_string_lossy()).unwrap();
        // One placed in the templates folder by hand is left out too.
        std::os::unix::fs::symlink(base.join("private.txt"), Path::new(&added).join("leak.txt")).unwrap();
        let made = PathBuf::from(create(&base, &added, &out.to_string_lossy(), None).unwrap());
        assert_eq!(std::fs::read_to_string(made.join("docs/a.txt")).unwrap(), "a");
        assert!(!made.join("docs/leak.txt").exists() && !made.join("docs/loop").exists() && !made.join("leak.txt").exists());
        assert!(add(&base, &base.to_string_lossy()).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn starters_create_add_remove() {
        let base = std::env::temp_dir().join(format!("aru-tpl-{}", std::process::id()));
        let out = base.join("out");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&out).unwrap();
        let list1 = list(&base).unwrap();
        assert!(list1.iter().any(|t| t.dir && t.name.starts_with("Project")));
        let txt = list1.iter().find(|t| t.name == "Text file.txt").unwrap();
        let a = create(&base, &txt.path, &out.to_string_lossy(), None).unwrap();
        let b = create(&base, &txt.path, &out.to_string_lossy(), None).unwrap();
        assert!(a.ends_with("Text file.txt"));
        assert!(b.ends_with("Text file (2).txt"));
        let proj = list1.iter().find(|t| t.dir).unwrap();
        let p = create(&base, &proj.path, &out.to_string_lossy(), None).unwrap();
        assert!(!p.contains("$YYYY"));
        assert!(Path::new(&p).join("README.md").exists());
        assert!(Path::new(&p).join("notes").is_dir());
        assert!(create(&base, &txt.path, &out.to_string_lossy(), Some("bad:name")).is_err());
        // Paths outside the templates folder are refused.
        assert!(create(&base, &a, &out.to_string_lossy(), None).is_err());
        assert!(remove(&base, &a).is_err());
        let added = add(&base, &a).unwrap();
        assert!(list(&base).unwrap().len() == list1.len() + 1);
        remove(&base, &added).unwrap();
        assert_eq!(list(&base).unwrap().len(), list1.len());
        let _ = std::fs::remove_dir_all(&base);
    }
}
