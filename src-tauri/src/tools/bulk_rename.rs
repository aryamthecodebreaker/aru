//! Bulk rename: find/replace (plain or regex), case changes and numbering
//! over a list of files, previewed first, applied in two steps (to temporary
//! names, then to the final names) so swaps like a<->b and case-only changes
//! work, and undoable.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Options {
    pub find: String,
    pub replace: String,
    pub regex: bool,
    pub match_case: bool,
    /// Replace every match, not just the first.
    pub all: bool,
    /// "name" (default), "ext" or "both".
    pub scope: String,
    /// "", "lower", "upper", "title", "sentence".
    pub case: String,
    /// Expand `{n}` in the replacement (and append if `number` is true and no {n}).
    pub number: bool,
    pub number_start: u32,
    pub number_pad: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlanItem {
    pub from: String,
    pub to: String,
    pub name_from: String,
    pub name_to: String,
    pub changed: bool,
    /// Why this one can't be renamed (invalid name, clash...). None = fine.
    pub problem: Option<String>,
}

fn split_ext(name: &str) -> (&str, &str) {
    // ".gitignore" is all name; "a.tar.gz" -> ("a.tar", "gz").
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = c.is_whitespace() || c == '-' || c == '_' || c == '.';
        }
    }
    out
}

fn sentence_case(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn apply_case(s: &str, case: &str) -> String {
    match case {
        "lower" => s.to_lowercase(),
        "upper" => s.to_uppercase(),
        "title" => title_case(s),
        "sentence" => sentence_case(s),
        _ => s.to_string(),
    }
}

/// Characters Windows refuses in file names (also refused on a Mac for
/// portability, apart from what macOS itself refuses: '/' and ':').
pub fn name_problem(name: &str) -> Option<String> {
    if name.trim().is_empty() {
        return Some("The new name is empty".into());
    }
    if name == "." || name == ".." {
        return Some("That name isn't allowed".into());
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (*c as u32) < 32) {
        return Some(format!("Names can't contain {}", if (c as u32) < 32 { "control characters".into() } else { format!("\"{c}\"") }));
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Some("Names can't end with a space or a dot".into());
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"];
    if reserved.contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit())
    {
        return Some(format!("{stem} is a name Windows reserves"));
    }
    if name.chars().count() > 255 {
        return Some("The new name is too long".into());
    }
    None
}

/// `$1_copy` as people mean it: group 1, then "_copy". The regex crate would
/// look for a group called "1_copy" and put nothing. `$$` stays a plain `$`.
fn group_refs(replace: &str) -> String {
    let mut out = String::new();
    let mut rest = replace;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 {
            out.push_str(&format!("{{{}}}", &rest[..digits]));
            rest = &rest[digits..];
        } else if let Some(after) = rest.strip_prefix('$') {
            out.push('$');
            rest = after;
        }
    }
    out + rest
}

/// What "Find" looks for, or an error for a bad pattern. None = nothing to find.
/// Building it costs far more than using it, so once for the whole list.
fn matcher(o: &Options) -> Result<Option<Regex>, String> {
    #[cfg(test)]
    tests::BUILT.set(tests::BUILT.get() + 1);
    if o.find.is_empty() {
        return Ok(None);
    }
    let re = if o.regex {
        RegexBuilder::new(&o.find)
            .case_insensitive(!o.match_case)
            .size_limit(1 << 20)
            .build()
            .map_err(|e| format!("The pattern doesn't work: {}", e.to_string().lines().last().unwrap_or("")))?
    } else {
        RegexBuilder::new(&regex::escape(&o.find))
            .case_insensitive(!o.match_case)
            .build()
            .map_err(|e| e.to_string())?
    };
    Ok(Some(re))
}

/// The new name for one file; `re` is `matcher(o)`.
fn new_name(name: &str, o: &Options, re: Option<&Regex>, index: usize) -> String {
    let (stem, ext) = split_ext(name);
    let scope = if o.scope.is_empty() { "name" } else { o.scope.as_str() };
    let num = format!("{:0width$}", o.number_start as u64 + index as u64, width = o.number_pad.clamp(1, 20) as usize);
    let replacement = if o.regex { group_refs(&o.replace) } else { o.replace.clone() }.replace("{n}", &num);

    let transform = |s: &str| -> String {
        let out = match re {
            None => s.to_string(),
            Some(re) if o.regex => {
                if o.all {
                    re.replace_all(s, replacement.as_str()).into_owned()
                } else {
                    re.replace(s, replacement.as_str()).into_owned()
                }
            }
            Some(re) => {
                let rep = regex::NoExpand(&replacement);
                if o.all {
                    re.replace_all(s, rep).into_owned()
                } else {
                    re.replace(s, rep).into_owned()
                }
            }
        };
        apply_case(&out, &o.case)
    };

    let (mut stem2, ext2) = match scope {
        "ext" => (stem.to_string(), transform(ext)),
        "both" => {
            return add_number(transform(name), o, &num, true);
        }
        _ => (transform(stem), ext.to_string()),
    };
    stem2 = add_number(stem2, o, &num, false);
    if ext2.is_empty() { stem2 } else { format!("{stem2}.{ext2}") }
}

fn add_number(s: String, o: &Options, num: &str, whole: bool) -> String {
    if !o.number || o.replace.contains("{n}") {
        return s;
    }
    if whole {
        let (st, ex) = split_ext(&s);
        if ex.is_empty() {
            return format!("{st} {num}");
        }
        return format!("{st} {num}.{ex}");
    }
    format!("{s} {num}")
}

/// Work out every new name and flag clashes before touching anything.
pub fn plan(paths: &[String], o: &Options) -> Result<Vec<PlanItem>, String> {
    let mut items = Vec::with_capacity(paths.len());
    if paths.is_empty() {
        return Ok(items);
    }
    let re = matcher(o)?;
    for (i, p) in paths.iter().enumerate() {
        let path = Path::new(p);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let to_name = new_name(&name, o, re.as_ref(), i);
        let to = path.with_file_name(&to_name).to_string_lossy().into_owned();
        let changed = to_name != name;
        let problem = if changed { name_problem(&to_name) } else { None };
        items.push(PlanItem { from: p.clone(), to, name_from: name, name_to: to_name, changed, problem });
    }
    // Two files ending up with the same name, or a new name that is taken by
    // a file that isn't moving.
    let taken = |to: &str| {
        #[cfg(test)]
        tests::LOOKED.set(tests::LOOKED.get() + 1);
        Path::new(to).exists()
    };
    // Windows and default macOS volumes ignore case.
    let keys: Vec<(String, String)> = items.iter().map(|i| (i.from.to_lowercase(), i.to.to_lowercase())).collect();
    // The old names that come free, with how many items hold each.
    let mut sources: HashMap<&str, usize> = HashMap::new();
    for (item, (from, _)) in items.iter().zip(&keys) {
        if item.changed && item.problem.is_none() {
            *sources.entry(from).or_default() += 1;
        }
    }
    let mut seen: HashMap<&str, usize> = HashMap::new();
    let mut blocked = Vec::new();
    for (idx, (from, to)) in keys.iter().enumerate() {
        if !items[idx].changed || items[idx].problem.is_some() {
            continue;
        }
        if let Some(&first) = seen.get(to.as_str()) {
            items[idx].problem = Some(format!("Same new name as {}", items[first].name_from));
            blocked.push(idx);
        } else if from != to && !sources.contains_key(to.as_str()) && taken(&items[idx].to) {
            items[idx].problem = Some("A file with that name is already there".into());
            blocked.push(idx);
        } else {
            seen.insert(to, idx);
        }
    }
    // A blocked item stops being a source, which can block the one item that
    // was going to move into its old name, and so on along the chain.
    while let Some(idx) = blocked.pop() {
        let name = keys[idx].0.as_str();
        let Some(left) = sources.get_mut(name) else { continue };
        *left -= 1;
        if *left > 0 {
            continue;
        }
        let Some(&next) = seen.get(name) else { continue };
        if items[next].problem.is_none() && keys[next].0 != keys[next].1 && taken(&items[next].to) {
            items[next].problem = Some("A file with that name is already there".into());
            blocked.push(next);
        }
    }
    Ok(items)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Done {
    pub from: String,
    pub to: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Outcome {
    pub renamed: Vec<Done>,
    pub failed: Vec<(String, String)>,
}

/// Rename every changed, problem-free item. Phase 1 moves each to a unique
/// temporary name next to it, phase 2 to its final name; a failure in phase 2
/// puts that file back under its old name.
pub fn apply(items: &[PlanItem]) -> Outcome {
    let todo: Vec<&PlanItem> = items.iter().filter(|i| i.changed && i.problem.is_none()).collect();
    run(todo.iter().map(|i| (PathBuf::from(&i.from), PathBuf::from(&i.to))).collect())
}

/// Undo: the same two-step move in reverse.
pub fn undo(done: &[Done]) -> Outcome {
    run(done.iter().map(|d| (PathBuf::from(&d.to), PathBuf::from(&d.from))).collect())
}

fn run(moves: Vec<(PathBuf, PathBuf)>) -> Outcome {
    let mut out = Outcome::default();
    let tag = format!(".aru-rename-{:016x}", rand::random::<u64>());
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
    for (k, (from, to)) in moves.into_iter().enumerate() {
        let tmp = from.with_file_name(format!("{tag}-{k}.tmp"));
        match std::fs::rename(&from, &tmp) {
            Ok(()) => staged.push((from, tmp, to)),
            Err(e) => out.failed.push((from.to_string_lossy().into_owned(), friendly(&e))),
        }
    }
    for (from, tmp, to) in staged {
        // Don't overwrite a file that appeared since the preview.
        if to.exists() {
            out.failed.push(put_back(&tmp, &from, "A file with that name is already there".into()));
            continue;
        }
        match std::fs::rename(&tmp, &to) {
            Ok(()) => out.renamed.push(Done { from: from.to_string_lossy().into_owned(), to: to.to_string_lossy().into_owned() }),
            Err(e) => {
                out.failed.push(put_back(&tmp, &from, friendly(&e)));
            }
        }
    }
    out
}

/// Give a file its old name back after a failed rename. If something else has
/// that name by now it isn't overwritten, and the message says where the file is.
fn put_back(tmp: &Path, from: &Path, why: String) -> (String, String) {
    let back = !from.exists() && std::fs::rename(tmp, from).is_ok();
    let why = if back { why } else { format!("{why}. Your file is safe, but is now called {}", tmp.file_name().unwrap_or_default().to_string_lossy()) };
    (from.to_string_lossy().into_owned(), why)
}

pub fn friendly(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "It isn't there any more".into(),
        std::io::ErrorKind::PermissionDenied => "Access denied (it may be open in another app)".into(),
        _ => {
            #[cfg(windows)]
            if e.raw_os_error() == Some(32) {
                return "Another app has it open".into();
            }
            e.to_string()
        }
    }
}

/// Files inside folders, for "rename everything in this folder".
pub fn expand(paths: &[String], into_folders: bool) -> Vec<String> {
    let mut out = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if into_folders && path.is_dir() {
            let mut kids: Vec<String> = std::fs::read_dir(path)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path().to_string_lossy().into_owned())
                .collect();
            kids.sort_by_key(|k| k.to_lowercase());
            out.extend(kids);
        } else {
            out.push(p.clone());
        }
        if out.len() >= 5000 {
            out.truncate(5000);
            break;
        }
    }
    out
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

pub fn call(_app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match action {
        "preview" | "apply" => {
            let paths: Vec<String> = arg(&args, "paths")?;
            let opts: Options = arg(&args, "opts")?;
            let into: bool = arg::<Option<bool>>(&args, "into_folders")?.unwrap_or(false);
            let items = plan(&expand(&paths, into), &opts)?;
            if action == "preview" {
                json(items)
            } else {
                // Planned again here so what's renamed is exactly what the rules say now.
                json(apply(&items))
            }
        }
        "undo" => json(undo(&arg::<Vec<Done>>(&args, "done")?)),
        _ => Err(super::unknown("bulk-rename", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// How many times this test built a pattern.
        pub static BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// How many times it asked the disk whether a new name is taken.
        pub static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn name_for(name: &str, o: &Options, index: usize) -> Result<String, String> {
        Ok(new_name(name, o, matcher(o)?.as_ref(), index))
    }

    fn o() -> Options {
        Options { all: true, ..Default::default() }
    }

    #[test]
    fn replace_plain_keeps_extension() {
        let opts = Options { find: "IMG".into(), replace: "Trip".into(), ..o() };
        assert_eq!(name_for("IMG_001.jpg", &opts, 0).unwrap(), "Trip_001.jpg");
        // Case-insensitive by default.
        assert_eq!(name_for("img_002.JPG", &opts, 0).unwrap(), "Trip_002.JPG");
        // `$1` in a plain replacement is literal.
        let opts = Options { find: "a".into(), replace: "$1".into(), ..o() };
        assert_eq!(name_for("a.txt", &opts, 0).unwrap(), "$1.txt");
    }

    #[test]
    fn regex_groups_and_numbering() {
        let opts = Options { find: r"(\d+)-(\d+)".into(), replace: "$2-$1".into(), regex: true, ..o() };
        assert_eq!(name_for("12-34.txt", &opts, 0).unwrap(), "34-12.txt");
        let opts = Options { find: ".*".into(), replace: "Photo {n}".into(), regex: true, all: false, number_start: 1, number_pad: 3, ..Default::default() };
        assert_eq!(name_for("DSC8812.jpg", &opts, 4).unwrap(), "Photo 005.jpg");
        // Text and the number may follow a group directly.
        for (replace, want) in [("$1_copy", "DSC_copy.jpg"), ("$1{n}", "DSC007.jpg"), ("$$1 $2", "$1 8812.jpg"), ("${2}a", "8812a.jpg")] {
            let opts = Options { find: r"([A-Z]+)(\d+)".into(), replace: replace.into(), regex: true, number_start: 7, number_pad: 3, ..o() };
            assert_eq!(name_for("DSC8812.jpg", &opts, 0).unwrap(), want, "{replace}");
        }
        assert!(name_for("x", &Options { find: "(".into(), regex: true, ..o() }, 0).is_err());
    }

    #[test]
    fn case_and_scope() {
        let opts = Options { case: "title".into(), ..o() };
        assert_eq!(name_for("my holiday-pics.PNG", &opts, 0).unwrap(), "My Holiday-Pics.PNG");
        let opts = Options { case: "lower".into(), scope: "ext".into(), ..o() };
        assert_eq!(name_for("Report.PDF", &opts, 0).unwrap(), "Report.pdf");
        let opts = Options { case: "upper".into(), scope: "both".into(), ..o() };
        assert_eq!(name_for("a.txt", &opts, 0).unwrap(), "A.TXT");
        assert_eq!(name_for(".gitignore", &Options { case: "upper".into(), ..o() }, 0).unwrap(), ".GITIGNORE");
        let opts = Options { number: true, number_start: 1, ..o() };
        assert_eq!(name_for("a.txt", &opts, 1).unwrap(), "a 2.txt");
    }

    #[test]
    fn bad_names() {
        assert!(name_problem("a:b").is_some());
        assert!(name_problem("con.txt").is_some());
        assert!(name_problem("COM1").is_some());
        assert!(name_problem("trailing.").is_some());
        assert!(name_problem("").is_some());
        assert!(name_problem("ok name (1).txt").is_none());
        assert!(name_problem("COMMA.txt").is_none());
    }

    #[test]
    fn huge_padding_is_capped() {
        let opts = Options { number: true, number_start: 1, number_pad: u32::MAX, ..o() };
        assert!(name_for("a.txt", &opts, 0).unwrap().len() < 40);
    }

    #[test]
    fn putting_a_file_back_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("aru-rename-back-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tmp, from) = (dir.join("x.tmp"), dir.join("a.txt"));
        std::fs::write(&tmp, "mine").unwrap();
        std::fs::write(&from, "someone else's").unwrap();
        let (_, why) = put_back(&tmp, &from, "Access denied".into());
        assert!(why.contains("x.tmp"), "{why}");
        assert_eq!(std::fs::read_to_string(&from).unwrap(), "someone else's");
        assert_eq!(std::fs::read_to_string(&tmp).unwrap(), "mine");
        std::fs::remove_file(&from).unwrap();
        assert_eq!(put_back(&tmp, &from, "Access denied".into()).1, "Access denied");
        assert_eq!(std::fs::read_to_string(&from).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renaming_onto_an_unchanged_batch_file_is_a_clash() {
        let dir = std::env::temp_dir().join(format!("aru-rename-clash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        std::fs::write(&a, "A").unwrap();
        std::fs::write(&b, "B").unwrap();
        let s = |p: &PathBuf| p.to_string_lossy().into_owned();

        // b.txt -> a.txt, but a.txt is in the batch and does not move.
        let items = plan(
            &[s(&a), s(&b)],
            &Options { find: "^b$".into(), replace: "a".into(), regex: true, ..o() },
        )
        .unwrap();
        assert!(!items[0].changed);
        assert!(items[1].changed);
        assert!(items[1].problem.as_deref().unwrap().contains("already"), "{:?}", items[1].problem);
        let out = apply(&items);
        assert!(out.renamed.is_empty());
        assert!(out.failed.is_empty());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "B");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_blocked_target_stops_a_later_source_from_moving() {
        let dir = std::env::temp_dir().join(format!("aru-rename-chain-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let one = dir.join("1.txt");
        let two = dir.join("2.txt");
        let three = dir.join("3.txt");
        for (p, text) in [(&one, "one"), (&two, "two"), (&three, "three")] {
            std::fs::write(p, text).unwrap();
        }
        let s = |p: &PathBuf| p.to_string_lossy().into_owned();

        // 1 -> 2 and 2 -> 3; 3 is not in the batch. Once 2 -> 3 is blocked,
        // 1 -> 2 is blocked too because 2.txt stays where it is.
        let items = plan(
            &[s(&one), s(&two)],
            &Options {
                find: r"^\d+$".into(),
                replace: "{n}".into(),
                regex: true,
                number: true,
                number_start: 2,
                ..o()
            },
        )
        .unwrap();
        assert_eq!(items[0].name_to, "2.txt");
        assert_eq!(items[1].name_to, "3.txt");
        assert!(items[0].problem.as_deref().unwrap().contains("already"), "{:?}", items[0].problem);
        assert!(items[1].problem.as_deref().unwrap().contains("already"), "{:?}", items[1].problem);
        let out = apply(&items);
        assert!(out.renamed.is_empty());
        assert!(out.failed.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn swap_case_change_clash_and_undo_on_disk() {
        let dir = std::env::temp_dir().join(format!("aru-rename-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        let c = dir.join("c.txt");
        std::fs::write(&a, "A").unwrap();
        std::fs::write(&b, "B").unwrap();
        std::fs::write(&c, "C").unwrap();
        let s = |p: &PathBuf| p.to_string_lossy().into_owned();

        // Swap a and b with a regex that maps a->b and b->a.
        let mut items = plan(&[s(&a), s(&b)], &Options { find: "^a$".into(), replace: "b".into(), regex: true, ..o() }).unwrap();
        // b -> a manually so it's a real swap. Preview flagged a->b as a clash
        // with the still-unmoved b; both are moving now, so clear both.
        items[0].problem = None;
        items[1].to = s(&a);
        items[1].name_to = "a.txt".into();
        items[1].changed = true;
        items[1].problem = None;
        let out = apply(&items);
        assert_eq!(out.failed, vec![]);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "B");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "A");
        let back = undo(&out.renamed);
        assert!(back.failed.is_empty());
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");

        // Renaming a to c clashes with a file outside the batch.
        let items = plan(&[s(&a)], &Options { find: "a".into(), replace: "c".into(), ..o() }).unwrap();
        assert!(items[0].problem.as_deref().unwrap().contains("already"));
        // Two files to the same name.
        let items = plan(&[s(&a), s(&b)], &Options { find: ".*".into(), replace: "z".into(), regex: true, all: false, ..Default::default() }).unwrap();
        assert!(items[1].problem.is_some());

        // Case-only rename works.
        let items = plan(&[s(&a)], &Options { case: "upper".into(), ..o() }).unwrap();
        assert!(items[0].problem.is_none(), "{:?}", items[0].problem);
        let out = apply(&items);
        assert!(out.failed.is_empty(), "{:?}", out.failed);
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"A.txt".to_string()), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("aru-rename")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_list_builds_the_pattern_once() {
        for (find, regex) in [("img", false), (r"^(\w+)_(\d+)$", true), ("(", true)] {
            let paths: Vec<String> = (0..300).map(|i| format!("/nowhere/IMG_{i}.jpg")).collect();
            BUILT.set(0);
            let _ = plan(&paths, &Options { find: find.into(), regex, ..o() });
            assert_eq!(BUILT.get(), 1, "{find}");
        }
        // No files: a half-typed pattern isn't an error yet.
        assert_eq!(plan(&[], &Options { find: "(".into(), regex: true, ..o() }), Ok(vec![]));
    }

    #[test]
    fn a_blocked_chain_asks_the_disk_once_per_file() {
        let dir = std::env::temp_dir().join(format!("aru-rename-long-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        // 1 -> 2, 2 -> 3 ... 40 -> 41, and 41 is taken by a file left out.
        // After them, 40 files that move to free names.
        let file = |name: String| dir.join(name + ".txt").to_string_lossy().into_owned();
        let paths: Vec<String> = (1..=40).map(|i| file(i.to_string())).chain((1..=40).map(|i| file(format!("p{i}")))).collect();
        for p in paths.iter().chain([&file("41".into())]) {
            std::fs::write(p, "").unwrap();
        }
        LOOKED.set(0);
        let items = plan(&paths, &Options { find: r"^\w+$".into(), replace: "{n}".into(), regex: true, number_start: 2, ..o() }).unwrap();
        assert!(items[..40].iter().all(|i| i.problem.is_some()));
        assert!(items[40..].iter().all(|i| i.problem.is_none()));
        assert_eq!(LOOKED.get(), 80);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
