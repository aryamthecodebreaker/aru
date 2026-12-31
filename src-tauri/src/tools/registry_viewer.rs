//! .reg file preview: parse a registry export into keys and typed values,
//! show what each would change (on Windows, next to what is there now), and
//! import it with `reg import` (as administrator when it touches
//! machine-wide keys). Also writes small .reg files for the environment
//! variable editor.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Value {
    /// "" is the key's (Default) value.
    pub name: String,
    /// REG_SZ, REG_EXPAND_SZ, REG_MULTI_SZ, REG_DWORD, REG_QWORD, REG_BINARY, REG_NONE, hex(n)...
    pub kind: String,
    /// Human-readable data.
    pub data: String,
    /// `"name"=-`: remove this value.
    pub delete: bool,
    /// What's in the registry now (Windows only; None = no such value or not checked).
    pub current: Option<String>,
    /// Some(true) when the current data already matches.
    pub same: Option<bool>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Key {
    pub path: String,
    /// `[-HKEY_...]`: remove the key and everything under it.
    pub delete: bool,
    pub values: Vec<Value>,
    /// Whether the key exists now (Windows only).
    pub exists: Option<bool>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub line: usize,
    pub message: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct Parsed {
    pub version: String,
    pub keys: Vec<Key>,
    pub problems: Vec<Problem>,
    /// Touches HKEY_LOCAL_MACHINE / HKEY_CLASSES_ROOT / HKEY_USERS: needs an administrator.
    pub needs_admin: bool,
}

const ROOTS: [(&str, &str); 10] = [
    ("HKEY_LOCAL_MACHINE", "HKEY_LOCAL_MACHINE"),
    ("HKLM", "HKEY_LOCAL_MACHINE"),
    ("HKEY_CURRENT_USER", "HKEY_CURRENT_USER"),
    ("HKCU", "HKEY_CURRENT_USER"),
    ("HKEY_CLASSES_ROOT", "HKEY_CLASSES_ROOT"),
    ("HKCR", "HKEY_CLASSES_ROOT"),
    ("HKEY_USERS", "HKEY_USERS"),
    ("HKU", "HKEY_USERS"),
    ("HKEY_CURRENT_CONFIG", "HKEY_CURRENT_CONFIG"),
    ("HKCC", "HKEY_CURRENT_CONFIG"),
];

/// Normalise the root of a key path ("HKLM\x" -> "HKEY_LOCAL_MACHINE\x"); None if unknown.
pub fn normalise_key(path: &str) -> Option<String> {
    let (root, rest) = match path.find('\\') {
        Some(i) => (&path[..i], &path[i..]),
        None => (path, ""),
    };
    let up = root.to_ascii_uppercase();
    ROOTS.iter().find(|(a, _)| *a == up).map(|(_, full)| format!("{full}{rest}"))
}

/// Read a quoted .reg string starting after the opening quote. Returns the
/// text and the rest after the closing quote.
fn read_quoted(s: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                let (_, n) = chars.next()?;
                match n {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '0' => out.push('\0'),
                    other => out.push(other),
                }
            }
            '"' => return Some((out, &s[i + 1..])),
            other => out.push(other),
        }
    }
    None
}

fn hex_bytes(s: &str) -> Result<Vec<u8>, String> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if s.is_empty() {
        return Ok(vec![]);
    }
    s.trim_end_matches(',')
        .split(',')
        .map(|b| u8::from_str_radix(b, 16).map_err(|_| format!("\"{b}\" isn't a hex byte")))
        .collect()
}

pub fn utf16_text(b: &[u8]) -> String {
    let words: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
    String::from_utf16_lossy(&words)
}

fn bytes_preview(b: &[u8]) -> String {
    let shown: Vec<String> = b.iter().take(64).map(|x| format!("{x:02X}")).collect();
    let mut s = shown.join(" ");
    if b.len() > 64 {
        s.push_str(&format!(" … ({} bytes)", b.len()));
    }
    if s.is_empty() {
        s = "(empty)".into();
    }
    s
}

/// Decode one value's data (the text after `=`).
pub fn decode(data: &str, wide: bool) -> Result<(String, String), String> {
    let d = data.trim();
    if let Some(rest) = d.strip_prefix('"') {
        let (text, after) = read_quoted(rest).ok_or("A string value is missing its closing quote")?;
        if !after.trim().is_empty() && !after.trim().starts_with(';') {
            return Err("Unexpected text after a string value".into());
        }
        return Ok(("REG_SZ".into(), text));
    }
    let lower = d.to_ascii_lowercase();
    if let Some(v) = lower.strip_prefix("dword:") {
        let n = u32::from_str_radix(v.trim(), 16).map_err(|_| "A dword must be 8 hex digits, like dword:0000000a")?;
        return Ok(("REG_DWORD".into(), format!("{n} (0x{n:08x})")));
    }
    if let Some(rest) = lower.strip_prefix("hex") {
        let (kind_no, bytes_txt) = if let Some(r) = rest.strip_prefix(':') {
            (3u32, r)
        } else if let Some(r) = rest.strip_prefix('(') {
            let close = r.find(')').ok_or("hex( needs a closing )")?;
            let n = u32::from_str_radix(&r[..close], 16).map_err(|_| "Unknown hex(...) type")?;
            let r = r[close + 1..].strip_prefix(':').ok_or("Missing : after hex(...)")?;
            (n, r)
        } else {
            return Err("Couldn't read this value".into());
        };
        let b = hex_bytes(bytes_txt)?;
        let trim_nul = |s: String| s.trim_end_matches('\0').to_string();
        return Ok(match kind_no {
            0 => ("REG_NONE".into(), bytes_preview(&b)),
            1 => ("REG_SZ".into(), trim_nul(if wide { utf16_text(&b) } else { String::from_utf8_lossy(&b).into_owned() })),
            2 => ("REG_EXPAND_SZ".into(), trim_nul(if wide { utf16_text(&b) } else { String::from_utf8_lossy(&b).into_owned() })),
            3 => ("REG_BINARY".into(), bytes_preview(&b)),
            4 if b.len() == 4 => {
                let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                ("REG_DWORD".into(), format!("{n} (0x{n:08x})"))
            }
            7 => {
                let t = if wide { utf16_text(&b) } else { String::from_utf8_lossy(&b).into_owned() };
                let parts: Vec<&str> = t.split('\0').filter(|s| !s.is_empty()).collect();
                ("REG_MULTI_SZ".into(), parts.join("\n"))
            }
            0xb if b.len() == 8 => {
                let n = u64::from_le_bytes(b[..8].try_into().unwrap());
                ("REG_QWORD".into(), format!("{n} (0x{n:016x})"))
            }
            n => (format!("hex({n:x})"), bytes_preview(&b)),
        });
    }
    Err("Couldn't read this value".into())
}

/// Whether the text after an unquoted `=` starts a hex value (`hex:` or
/// `hex(2):`). Strings and comments that happen to contain `=hex` must not
/// trigger line joining.
fn is_hex_value(line: &str) -> bool {
    #[cfg(test)]
    tests::READ.with(|n| n.set(n.get() + line.len()));
    if line.trim_start().starts_with(';') {
        return false;
    }
    let mut quoted = false;
    let mut escaped = false;
    let mut value = None;
    for (i, c) in line.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
        } else if c == '=' {
            value = Some(line[i + 1..].trim_start().to_ascii_lowercase());
            break;
        }
    }
    let Some(value) = value else { return false };
    let Some(rest) = value.strip_prefix("hex") else { return false };
    if let Some(rest) = rest.strip_prefix(':') {
        return !rest.trim().is_empty();
    }
    let Some(rest) = rest.strip_prefix('(') else { return false };
    let Some((kind, after)) = rest.split_once("):") else { return false };
    !kind.is_empty() && kind.chars().all(|c| c.is_ascii_hexdigit()) && !after.trim().is_empty()
}

/// The file's lines, each with the number it starts on, and with the lines a
/// trailing backslash continues (hex data) joined into one.
fn join_lines(text: &str) -> Vec<(usize, String)> {
    let mut logical: Vec<(usize, String)> = Vec::new();
    let mut pending: Option<(usize, String)> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_end();
        let (start, mut buf) = pending.take().unwrap_or((i + 1, String::new()));
        let piece = if buf.is_empty() { line } else { line.trim_start() };
        if let Some(stripped) = piece.strip_suffix('\\') {
            // Only unquoted hex values continue on the next line. A string or
            // comment that merely contains "=hex" does not. Text already
            // joined is such a value, so it isn't read through again.
            if !buf.is_empty() || is_hex_value(stripped) {
                buf.push_str(stripped);
                pending = Some((start, buf));
                continue;
            }
        }
        buf.push_str(piece);
        logical.push((start, buf));
    }
    if let Some(l) = pending {
        logical.push(l);
    }
    logical
}

pub fn parse(text: &str) -> Parsed {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut p = Parsed::default();
    let mut wide = true;
    for (no, line) in join_lines(text) {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') {
            continue;
        }
        if p.version.is_empty() {
            if t == "Windows Registry Editor Version 5.00" {
                p.version = "5.00".into();
                continue;
            }
            if t == "REGEDIT4" {
                p.version = "REGEDIT4".into();
                wide = false;
                continue;
            }
            p.problems.push(Problem { line: no, message: "The first line should be \"Windows Registry Editor Version 5.00\"".into() });
            p.version = "?".into();
        }
        if let Some(inner) = t.strip_prefix('[') {
            let Some(inner) = inner.strip_suffix(']') else {
                p.problems.push(Problem { line: no, message: "A key line must end with ]".into() });
                continue;
            };
            let (delete, path) = match inner.strip_prefix('-') {
                Some(r) => (true, r),
                None => (false, inner),
            };
            match normalise_key(path.trim()) {
                Some(full) => {
                    if !full.starts_with("HKEY_CURRENT_USER") {
                        p.needs_admin = true;
                    }
                    p.keys.push(Key { path: full, delete, values: vec![], exists: None });
                }
                None => p.problems.push(Problem { line: no, message: format!("\"{path}\" doesn't start with a registry root like HKEY_CURRENT_USER") }),
            }
            continue;
        }
        let Some(key) = p.keys.last_mut() else {
            p.problems.push(Problem { line: no, message: "A value before any [key] line".into() });
            continue;
        };
        let (name, rest) = if let Some(r) = t.strip_prefix('@') {
            (String::new(), r)
        } else if let Some(r) = t.strip_prefix('"') {
            match read_quoted(r) {
                Some((n, after)) => (n, after),
                None => {
                    p.problems.push(Problem { line: no, message: "A value name is missing its closing quote".into() });
                    continue;
                }
            }
        } else {
            p.problems.push(Problem { line: no, message: "Couldn't read this line".into() });
            continue;
        };
        let Some(data) = rest.trim_start().strip_prefix('=') else {
            p.problems.push(Problem { line: no, message: "Missing = after the value name".into() });
            continue;
        };
        if data.trim() == "-" {
            key.values.push(Value { name, kind: String::new(), data: String::new(), delete: true, current: None, same: None });
            continue;
        }
        match decode(data, wide) {
            Ok((kind, d)) => key.values.push(Value { name, kind, data: d, delete: false, current: None, same: None }),
            Err(m) => p.problems.push(Problem { line: no, message: m }),
        }
    }
    p
}

// ------------------------------------------------------------- writing

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn hex_line(prefix: &str, bytes: &[u8]) -> String {
    let body: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{prefix}{}", body.join(","))
}

/// One value line for a .reg file. `expand` writes REG_EXPAND_SZ; None deletes.
pub fn value_line(name: &str, value: Option<&str>, expand: bool) -> String {
    let lhs = if name.is_empty() { "@".to_string() } else { format!("\"{}\"", esc(name)) };
    match value {
        None => format!("{lhs}=-"),
        // Hex, not text, for a value with a line break too: written as text the
        // rest of it would be read as more lines of the file.
        Some(v) if expand || v.chars().any(char::is_control) => {
            let mut b: Vec<u8> = v.encode_utf16().flat_map(|w| w.to_le_bytes()).collect();
            b.extend([0, 0]);
            hex_line(&format!("{lhs}=hex({}):", if expand { 2 } else { 1 }), &b)
        }
        Some(v) => format!("{lhs}=\"{}\"", esc(v)),
    }
}

pub fn file(key: &str, lines: &[String]) -> String {
    let mut s = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    s.push_str(&format!("[{key}]\r\n"));
    for l in lines {
        s.push_str(l);
        s.push_str("\r\n");
    }
    s
}

// ------------------------------------------------------------- the OS side

/// Fill in `exists` / `current` / `same` from the live registry.
#[cfg(windows)]
pub fn compare(p: &mut Parsed) {
    for k in &mut p.keys {
        let live = win::read_key(&k.path);
        k.exists = Some(live.is_some());
        if let Some(values) = live {
            for v in &mut k.values {
                let cur = values.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(&v.name));
                v.current = cur.map(|(_, _, d)| d.clone());
                v.same = Some(match cur {
                    None => v.delete,
                    Some((_, kind, d)) => !v.delete && *kind == v.kind && *d == v.data,
                });
            }
        }
    }
}

#[cfg(not(windows))]
pub fn compare(_p: &mut Parsed) {}

/// Import .reg text into the registry, by way of a file nothing else can
/// change until it's done.
#[cfg(windows)]
pub fn import(text: &str, needs_admin: bool) -> Result<(), String> {
    let tmp = super::temp_path("import", "reg");
    let bytes = utf16_bytes(text);
    let r = std::fs::write(&tmp, &bytes)
        .map_err(|e| e.to_string())
        .and_then(|_| super::hosts_file::elevate::hold(&tmp, &bytes))
        .and_then(|held| import_file(&held.path.to_string_lossy(), needs_admin));
    let _ = std::fs::remove_file(&tmp);
    r
}

#[cfg(windows)]
fn import_file(path: &str, needs_admin: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if !needs_admin {
        let out = std::process::Command::new(super::hosts_file::elevate::system("reg.exe"))
            .args(["import", path])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if msg.is_empty() { "reg import failed".into() } else { msg });
    }
    super::hosts_file::elevate::run("reg.exe", &format!("import {}", super::hosts_file::elevate::quote_win(path)))
}

#[cfg(not(windows))]
pub fn import(_text: &str, _needs_admin: bool) -> Result<(), String> {
    Err("Registry files only work on Windows".into())
}

#[cfg(windows)]
pub mod win {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn root(path: &str) -> Option<(HKEY, &str)> {
        let (r, rest) = match path.find('\\') {
            Some(i) => (&path[..i], &path[i + 1..]),
            None => (path, ""),
        };
        let h = match r {
            "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
            "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
            "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
            "HKEY_USERS" => HKEY_USERS,
            "HKEY_CURRENT_CONFIG" => HKEY_CURRENT_CONFIG,
            _ => return None,
        };
        Some((h, rest))
    }

    pub fn display(kind: REG_VALUE_TYPE, data: &[u8]) -> (String, String) {
        let text = |b: &[u8]| super::utf16_text(b).trim_end_matches('\0').to_string();
        match kind {
            REG_SZ => ("REG_SZ".into(), text(data)),
            REG_EXPAND_SZ => ("REG_EXPAND_SZ".into(), text(data)),
            REG_MULTI_SZ => ("REG_MULTI_SZ".into(), super::utf16_text(data).split('\0').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")),
            REG_DWORD if data.len() >= 4 => {
                let n = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                ("REG_DWORD".into(), format!("{n} (0x{n:08x})"))
            }
            REG_QWORD if data.len() >= 8 => {
                let n = u64::from_le_bytes(data[..8].try_into().unwrap());
                ("REG_QWORD".into(), format!("{n} (0x{n:016x})"))
            }
            REG_NONE => ("REG_NONE".into(), super::bytes_preview(data)),
            REG_BINARY => ("REG_BINARY".into(), super::bytes_preview(data)),
            other => (format!("hex({:x})", other.0), super::bytes_preview(data)),
        }
    }

    /// Every value of a key as (name, kind, display data); None if the key isn't there.
    pub fn read_key(path: &str) -> Option<Vec<(String, String, String)>> {
        read_raw(path).map(|vals| {
            vals.into_iter()
                .map(|(n, k, d)| {
                    let (kind, data) = display(k, &d);
                    (n, kind, data)
                })
                .collect()
        })
    }

    pub fn read_raw(path: &str) -> Option<Vec<(String, REG_VALUE_TYPE, Vec<u8>)>> {
        let (h, sub) = root(path)?;
        let sub_w = wide(sub);
        let mut key = HKEY::default();
        unsafe {
            if RegOpenKeyExW(h, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut key) != ERROR_SUCCESS {
                return None;
            }
            let mut out = Vec::new();
            let mut i = 0u32;
            loop {
                let mut name = vec![0u16; 16_384];
                let mut name_len = name.len() as u32;
                let mut kind = REG_VALUE_TYPE(0);
                let mut size = 0u32;
                let r = RegEnumValueW(key, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut name_len, None, Some(&mut kind.0), None, Some(&mut size));
                if r != ERROR_SUCCESS {
                    break;
                }
                let mut data = vec![0u8; size as usize + 2];
                let mut name_len2 = name.len() as u32;
                let mut size2 = data.len() as u32;
                let r = RegEnumValueW(key, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut name_len2, None, Some(&mut kind.0), Some(data.as_mut_ptr()), Some(&mut size2));
                if r == ERROR_SUCCESS {
                    data.truncate(size2 as usize);
                    out.push((String::from_utf16_lossy(&name[..name_len2 as usize]), kind, data));
                }
                i += 1;
                if i > 100_000 {
                    break;
                }
            }
            let _ = RegCloseKey(key);
            Some(out)
        }
    }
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
struct RegOpen {
    path: String,
    text: String,
    parsed: Parsed,
}

pub fn call(app: &tauri::AppHandle, action: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    match action {
        "parse" => {
            let mut p = parse(&arg::<String>(&args, "text")?);
            compare(&mut p);
            json(p)
        }
        "open" => {
            let path: String = arg(&args, "path")?;
            crate::picked::check(&path)?;
            let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if meta.len() > 20 * 1024 * 1024 {
                return Err("That file is too big to preview (over 20 MB)".into());
            }
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            // regedit writes UTF-16 LE with a BOM; REGEDIT4 files are ANSI.
            let text = if bytes.starts_with(&[0xFF, 0xFE]) { utf16_text(&bytes[2..]) } else { String::from_utf8_lossy(&bytes).into_owned() };
            let mut parsed = parse(&text);
            compare(&mut parsed);
            json(RegOpen { path, text, parsed })
        }
        "import" => json(import_text(app, &arg::<String>(&args, "text")?)?),
        "jump" => json(jump(&arg::<String>(&args, "key")?)?),
        _ => Err(super::unknown("registry-viewer", action)),
    }
}

/// reg.exe reads .reg files as UTF-16 with a BOM most reliably.
#[cfg(windows)]
fn utf16_bytes(text: &str) -> Vec<u8> {
    [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(|w| w.to_le_bytes())).collect()
}

/// Import the text shown in the editor.
fn import_text(app: &tauri::AppHandle, text: &str) -> Result<(), String> {
    let parsed = parse(text);
    if let Some(p) = parsed.problems.first() {
        return Err(format!("Fix line {} first: {}", p.line, p.message));
    }
    if parsed.keys.is_empty() {
        return Err("There's nothing to import".into());
    }
    if cfg!(windows) {
        let keys: Vec<String> = parsed.keys.iter().map(|k| if k.delete { format!("Delete {}", k.path) } else { k.path.clone() }).collect();
        crate::picked::ask(app, "Import this into the registry? It changes:", &keys, "Import")?;
    }
    import(text, parsed.needs_admin)
}

/// Open Registry Editor at a key.
#[cfg(windows)]
fn jump(key: &str) -> Result<(), String> {
    let full = normalise_key(key).ok_or("That isn't a registry key")?;
    let line = value_line("LastKey", Some(&format!("Computer\\{full}")), false);
    let text = file("HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Applets\\Regedit", &[line]);
    import(&text, false)?;
    // regedit's manifest asks for administrator rights; ShellExecute shows
    // the prompt where a plain spawn would fail. -m allows a second window.
    // Registry Editor stays open, so don't wait for it to exit.
    super::hosts_file::elevate::spawn("regedit.exe", "-m")
}

#[cfg(not(windows))]
fn jump(_key: &str) -> Result<(), String> {
    Err("Registry Editor is part of Windows".into())
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Windows Registry Editor Version 5.00\r\n\r\n; a comment\r\n[HKEY_CURRENT_USER\\Software\\AruTest]\r\n@=\"default \\\"quoted\\\" C:\\\\path\"\r\n\"Count\"=dword:0000000a\r\n\"Bin\"=hex:01,02,ff\r\n\"Path\"=hex(2):25,00,55,00,53,00,45,00,52,00,25,00,00,00\r\n\"Multi\"=hex(7):61,00,00,00,62,00,00,00,00,00\r\n\"Big\"=hex(b):01,00,00,00,\\\r\n  00,00,00,00\r\n\"Gone\"=-\r\n\r\n[-HKEY_LOCAL_MACHINE\\SOFTWARE\\Old]\r\n[HKCU\\Short]\r\n\"Bad\"=dword:zz\r\n";

    #[test]
    fn a_line_break_in_a_value_cant_add_keys() {
        let evil = "x\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Evil]\r\n\"a\"=\"1\"";
        let p = parse(&file("HKEY_CURRENT_USER\\Environment", &[value_line("V", Some(evil), false)]));
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert_eq!(p.keys.len(), 1);
        assert_eq!(p.keys[0].values.len(), 1);
        assert_eq!((p.keys[0].values[0].kind.as_str(), p.keys[0].values[0].data.as_str()), ("REG_SZ", evil));
    }

    #[test]
    fn parses_every_type() {
        let p = parse(SAMPLE);
        assert_eq!(p.version, "5.00");
        assert_eq!(p.keys.len(), 3);
        let k = &p.keys[0];
        assert_eq!(k.path, "HKEY_CURRENT_USER\\Software\\AruTest");
        let v = |n: &str| k.values.iter().find(|v| v.name == n).unwrap().clone();
        assert_eq!(v("").data, "default \"quoted\" C:\\path");
        assert_eq!(v("Count").data, "10 (0x0000000a)");
        assert_eq!(v("Count").kind, "REG_DWORD");
        assert_eq!(v("Bin").data, "01 02 FF");
        assert_eq!(v("Path").kind, "REG_EXPAND_SZ");
        assert_eq!(v("Path").data, "%USER%");
        assert_eq!(v("Multi").data, "a\nb");
        assert_eq!(v("Big").kind, "REG_QWORD");
        assert_eq!(v("Big").data, "1 (0x0000000000000001)");
        assert!(v("Gone").delete);
        assert!(p.keys[1].delete);
        assert!(p.needs_admin);
        assert_eq!(p.keys[2].path, "HKEY_CURRENT_USER\\Short");
        assert_eq!(p.problems.len(), 1);
        assert_eq!(p.problems[0].line, 16);
    }

    #[test]
    fn only_unquoted_hex_values_continue_on_the_next_line() {
        let text = r#"Windows Registry Editor Version 5.00
[HKCU\Software\AruTest]
"note"="contains =hex\
"next"="kept"
"data"=hex:01,\
  02
"#;
        let p = parse(text);
        let values = &p.keys[0].values;
        assert_eq!(values.iter().find(|v| v.name == "next").unwrap().data, "kept");
        assert_eq!(values.iter().find(|v| v.name == "data").unwrap().data, "01 02");
        assert_eq!(p.problems.len(), 1);
    }

    #[test]
    fn writer_round_trips_through_parser() {
        let text = file(
            "HKEY_CURRENT_USER\\Environment",
            &[value_line("A", Some("C:\\x \"y\""), false), value_line("P", Some("%HOME%\\bin"), true), value_line("Z", None, false)],
        );
        let p = parse(&text);
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        let vals = &p.keys[0].values;
        assert_eq!(vals[0].data, "C:\\x \"y\"");
        assert_eq!((vals[1].kind.as_str(), vals[1].data.as_str()), ("REG_EXPAND_SZ", "%HOME%\\bin"));
        assert!(vals[2].delete);
        assert!(!p.needs_admin);
    }

    #[test]
    fn rejects_junk() {
        let p = parse("hello\n[NOPE\\x]\n\"a\"=\"b\"\n");
        assert!(p.problems.len() >= 2);
        // A string value that ends in a backslash isn't a continuation.
        let p = parse("REGEDIT4\n[HKCU\\a]\n\"p\"=\"C:\\\\\"\n\"q\"=\"z\"\n");
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        assert_eq!(p.keys[0].values.len(), 2);
    }

    thread_local! {
        /// How many bytes `is_hex_value` was given.
        pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn a_big_value_is_read_through_once() {
        let mut text = String::from("Windows Registry Editor Version 5.00\r\n[HKCU\\Software\\AruTest]\r\n\"Blob\"=hex:");
        for _ in 0..4000 {
            text.push_str("0a,0b,0c,0d,\\\r\n  ");
        }
        text.push_str("ff\r\n");
        READ.with(|n| n.set(0));
        let p = parse(&text);
        assert!(p.keys[0].values[0].data.ends_with("(16001 bytes)"), "{:?}", p.keys[0].values);
        let read = READ.with(|n| n.get());
        assert!(read <= text.len(), "read {read} bytes to join a file of {}", text.len());
    }

    /// `join_lines` as it was when it checked everything joined so far at
    /// each new line: slow, and what the quick way must agree with.
    fn join_checking_every_line(text: &str) -> Vec<(usize, String)> {
        let mut logical = Vec::new();
        let mut pending: Option<(usize, String)> = None;
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim_end();
            let (start, mut buf) = pending.take().unwrap_or((i + 1, String::new()));
            let piece = if buf.is_empty() { line } else { line.trim_start() };
            if let Some(stripped) = piece.strip_suffix('\\') {
                if is_hex_value(if buf.is_empty() { stripped } else { &buf }) {
                    buf.push_str(stripped);
                    pending = Some((start, buf));
                    continue;
                }
            }
            buf.push_str(piece);
            logical.push((start, buf));
        }
        logical.extend(pending);
        logical
    }

    #[cfg(windows)]
    #[test]
    fn windows_takes_in_an_import() {
        let key = format!("Software\\AruTest{:x}", rand::random::<u64>());
        let reg = |args: &[&str]| std::process::Command::new("reg.exe").args(args).output().unwrap();
        let full = format!("HKCU\\{key}");
        let done = import(&format!("Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\{key}]\r\n\"name\"=\"made up\"\r\n"), false);
        let seen = reg(&["query", &full, "/v", "name"]);
        reg(&["delete", &full, "/f"]);
        done.unwrap();
        assert!(String::from_utf8_lossy(&seen.stdout).contains("made up"));
    }

    #[test]
    fn joins_lines_as_before_whatever_the_file_holds() {
        const BITS: [&str; 40] = [
            "\\", "\\", "\\", "\n", "\n", "\r\n", "\r\n", "\r", " ", "  ", "\t", "\"", "\"", "=", "=", ";", "; note", "hex:", "hex(2):", "hex(7):", "hex(b):", "HEX:", "hex(", "hex(zz):", "):", "01,", "02,ff,",
            "00", "\"a\"=hex:01,\\\r\n", "\"b\"=hex(2):25,\\\n", "@=hex:\\\n", "\"c=hex\"=\"x\\\n", "dword:0000000a", "\"a\"=", "@=", "[HKCU\\a]", "[-HKLM\\b]", "-", "é…", "\u{a0}",
        ];
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 33) as usize % n
        };
        let mut joined = 0;
        for _ in 0..20_000 {
            let mut text = String::from(["Windows Registry Editor Version 5.00\r\n[HKCU\\a]\r\n", "REGEDIT4\n", ""][next(3)]);
            for _ in 0..next(40) {
                text.push_str(BITS[next(BITS.len())]);
            }
            if next(2) == 0 {
                // As regedit saves it: UTF-16, and sometimes cut short mid-letter.
                let mut bytes: Vec<u8> = text.encode_utf16().flat_map(|w| w.to_le_bytes()).collect();
                bytes.truncate(bytes.len() - next(2).min(bytes.len()));
                text = utf16_text(&bytes);
            }
            let old = join_checking_every_line(&text);
            joined += usize::from(old.len() < text.lines().count());
            assert_eq!(join_lines(&text), old, "{text:?}");
        }
        assert!(joined > 5000, "only {joined} files had lines to join");
    }
}
