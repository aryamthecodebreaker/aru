//! Quick look: a preview of any file (images, PDFs, video/audio, text and
//! code, Markdown, JSON, CSV, SVG, fonts, folders) plus the details, and small
//! thumbnails for file lists. Previews are built here and rendered by the UI;
//! nothing is installed into Explorer or Finder.

use std::io::Read;
use std::path::Path;

use base64::Engine;
use serde::Serialize;

pub const TEXT_LIMIT: usize = 512 * 1024;
/// The rows of a table that are shown.
const ROWS: usize = 200;
pub const EMBED_LIMIT: u64 = 50 * 1024 * 1024;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub modified_ms: i64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Preview {
    pub path: String,
    pub name: String,
    /// image, svg, pdf, video, audio, markdown, code, text, json, csv, font, folder, binary
    pub kind: String,
    pub mime: String,
    /// For code: a language hint from the extension.
    pub lang: String,
    pub size: u64,
    pub modified_ms: i64,
    pub created_ms: i64,
    pub readonly: bool,
    pub hidden: bool,
    /// Text content (text kinds) — cut at 512 KB.
    pub text: Option<String>,
    pub truncated: bool,
    /// base64 bytes for image/pdf/video/audio/font (or a downscaled PNG/JPEG for big images).
    pub data: Option<String>,
    /// Image width/height (original).
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// CSV rows (first 200).
    pub rows: Option<Vec<Vec<String>>>,
    /// The table has more rows than that.
    pub more_rows: bool,
    /// Folder contents (first 500) and totals.
    pub entries: Option<Vec<Entry>>,
    pub item_count: Option<u64>,
    /// Binary files: first 512 bytes as a hex dump.
    pub hex: Option<String>,
    /// Why there's no preview (too big etc.).
    pub note: Option<String>,
}

pub fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// (kind, mime, lang)
pub fn classify(name: &str) -> (&'static str, &'static str, &'static str) {
    let e = Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let lower = name.to_lowercase();
    match e.as_str() {
        "png" => ("image", "image/png", ""),
        "jpg" | "jpeg" | "jfif" => ("image", "image/jpeg", ""),
        "gif" => ("image", "image/gif", ""),
        "webp" => ("image", "image/webp", ""),
        "bmp" => ("image", "image/bmp", ""),
        "ico" => ("image", "image/x-icon", ""),
        "tif" | "tiff" => ("image", "image/tiff", ""),
        "avif" => ("image", "image/avif", ""),
        "svg" => ("svg", "image/svg+xml", "xml"),
        "pdf" => ("pdf", "application/pdf", ""),
        "mp4" | "m4v" => ("video", "video/mp4", ""),
        "webm" => ("video", "video/webm", ""),
        "mov" => ("video", "video/quicktime", ""),
        "mp3" => ("audio", "audio/mpeg", ""),
        "wav" => ("audio", "audio/wav", ""),
        "ogg" | "oga" => ("audio", "audio/ogg", ""),
        "m4a" | "aac" => ("audio", "audio/mp4", ""),
        "flac" => ("audio", "audio/flac", ""),
        "ttf" => ("font", "font/ttf", ""),
        "otf" => ("font", "font/otf", ""),
        "woff" => ("font", "font/woff", ""),
        "woff2" => ("font", "font/woff2", ""),
        "md" | "markdown" | "mdx" => ("markdown", "text/markdown", "markdown"),
        "json" | "jsonc" | "geojson" => ("json", "application/json", "json"),
        "csv" => ("csv", "text/csv", ""),
        "tsv" => ("csv", "text/tab-separated-values", ""),
        "rs" => ("code", "text/plain", "rust"),
        "ts" | "tsx" => ("code", "text/plain", "typescript"),
        "js" | "jsx" | "mjs" | "cjs" => ("code", "text/plain", "javascript"),
        "py" | "pyw" => ("code", "text/plain", "python"),
        "c" | "h" => ("code", "text/plain", "c"),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => ("code", "text/plain", "cpp"),
        "cs" => ("code", "text/plain", "csharp"),
        "java" | "kt" | "kts" => ("code", "text/plain", "java"),
        "go" => ("code", "text/plain", "go"),
        "rb" => ("code", "text/plain", "ruby"),
        "php" => ("code", "text/plain", "php"),
        "swift" => ("code", "text/plain", "swift"),
        "sh" | "bash" | "zsh" | "fish" => ("code", "text/plain", "shell"),
        "ps1" | "psm1" | "bat" | "cmd" => ("code", "text/plain", "shell"),
        "html" | "htm" | "xml" | "xaml" | "csproj" | "plist" | "vue" | "svelte" => ("code", "text/plain", "markup"),
        "css" | "scss" | "less" => ("code", "text/plain", "css"),
        "sql" => ("code", "text/plain", "sql"),
        "yaml" | "yml" | "toml" | "ini" | "cfg" | "conf" | "reg" | "gcode" | "nc" => ("code", "text/plain", "config"),
        "txt" | "log" | "text" | "nfo" | "srt" | "vtt" | "env" | "gitignore" | "editorconfig" => ("text", "text/plain", ""),
        _ => {
            if ["dockerfile", "makefile", "license", "readme", "hosts", ".gitignore", ".env"].contains(&lower.as_str()) {
                ("text", "text/plain", "")
            } else {
                ("", "application/octet-stream", "")
            }
        }
    }
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Read up to `limit` bytes as UTF-8 (or UTF-16 with a BOM). None if it
/// looks binary.
pub fn read_text(path: &Path, limit: usize) -> Option<(String, bool)> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::with_capacity(limit.min(1 << 20));
    f.by_ref().take(limit as u64 + 1).read_to_end(&mut buf).ok()?;
    let truncated = buf.len() > limit;
    buf.truncate(limit);
    if buf.starts_with(&[0xFF, 0xFE]) || buf.starts_with(&[0xFE, 0xFF]) {
        let le = buf[0] == 0xFF;
        let words: Vec<u16> = buf[2..].as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        return Some((String::from_utf16_lossy(&words), truncated));
    }
    let body = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&buf);
    if looks_binary(body) {
        return None;
    }
    // A cut may land inside a multi-byte character: lossy keeps the rest.
    Some((String::from_utf8_lossy(body).into_owned(), truncated))
}

pub fn looks_binary(b: &[u8]) -> bool {
    let sample = &b[..b.len().min(8192)];
    if sample.contains(&0) {
        return true;
    }
    let odd = sample.iter().filter(|&&c| c < 9 || (c > 13 && c < 32)).count();
    !sample.is_empty() && odd * 100 / sample.len() > 10
}

pub fn hex_dump(b: &[u8]) -> String {
    let mut s = String::new();
    for (i, row) in b.chunks(16).enumerate() {
        s.push_str(&format!("{:08x}  ", i * 16));
        for j in 0..16 {
            match row.get(j) {
                Some(x) => s.push_str(&format!("{x:02x} ")),
                None => s.push_str("   "),
            }
        }
        s.push(' ');
        s.extend(row.iter().map(|&c| if (32..127).contains(&c) { c as char } else { '.' }));
        s.push('\n');
    }
    s
}

pub fn parse_csv(text: &str, sep: char, max_rows: usize) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    // A cell with quotes around nothing is still a cell.
    let mut began = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.is_empty() {
            quoted = true;
            began = true;
        } else if c == sep {
            began = false;
            row.push(std::mem::take(&mut cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            began = false;
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
            if rows.len() >= max_rows {
                return rows;
            }
        } else {
            cell.push(c);
        }
    }
    if began || !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Comma or semicolon: whichever cuts the first rows into the same number of
/// cells, more than one. One inside quotes is just text.
fn separator(text: &str) -> char {
    let score = |sep| {
        let rows = parse_csv(text, sep, 20);
        let cells = rows.first().map_or(0, Vec::len);
        let same = rows.iter().filter(|r| r.len() == cells).count();
        if cells > 1 { (same, cells) } else { (0, 0) }
    };
    if score(';') > score(',') { ';' } else { ',' }
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// How much one picture may take: its file, what goes to the page as it is,
/// and the memory to unpack it (a tiny file can unpack to hundreds of MB).
struct Room {
    file: u64,
    whole: usize,
    unpacked: u64,
}
const MB: u64 = 1024 * 1024;
/// One picture, opened on purpose. Fits a 100-megapixel photo.
const PREVIEW: Room = Room { file: 200 * MB, whole: 8 * MB as usize, unpacked: 384 * MB };
/// One of up to 60 cards, all kept by the page.
const THUMB: Room = Room { file: 64 * MB, whole: 2 * MB as usize, unpacked: 192 * MB };

/// An image for the webview: the file as-is when the webview can show it
/// and it's small enough, otherwise decoded and re-encoded at most `max` px.
/// `moving`: a GIF goes whole, to keep it moving; the caller limits its size.
fn image_data(path: &Path, mime: &str, max: u32, room: &Room, moving: bool, p: &mut Preview) -> Result<(), String> {
    const TOO_BIG: &str = "This image is too big to preview";
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > room.file {
        return Err(TOO_BIG.into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let shown_natively = matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp" | "image/x-icon" | "image/avif");
    let dims = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    if let Some((w, h)) = dims {
        p.width = Some(w);
        p.height = Some(h);
    }
    let small = dims.map(|(w, h)| w <= max * 2 && h <= max * 2).unwrap_or(true);
    if shown_natively && (bytes.len() < room.whole && small || (moving && mime == "image/gif")) {
        p.data = Some(b64(&bytes));
        p.mime = mime.to_string();
        return Ok(());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(room.unpacked);
    reader.limits(limits);
    let mut img = reader.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => TOO_BIG.to_string(),
        e => format!("Couldn't read this image: {e}"),
    })?;
    img = img.thumbnail(max, max);
    if let Ok(r) = image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format() {
        img.apply_orientation(crate::system::convert::turn_of(r));
    }
    let mut out = std::io::Cursor::new(Vec::new());
    if img.color().has_alpha() {
        img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        p.mime = "image/png".into();
    } else {
        img.to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
        p.mime = "image/jpeg".into();
    }
    p.data = Some(b64(&out.into_inner()));
    Ok(())
}

pub fn preview(path_str: &str) -> Result<Preview, String> {
    let path = Path::new(path_str);
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "That file isn't there any more".to_string(),
        _ => e.to_string(),
    })?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path_str.to_string());
    let mut p = Preview {
        path: path_str.to_string(),
        name: name.clone(),
        size: meta.len(),
        modified_ms: ms(meta.modified()),
        created_ms: ms(meta.created()),
        readonly: meta.permissions().readonly(),
        hidden: is_hidden(path, &name),
        ..Default::default()
    };
    if meta.is_dir() {
        p.kind = "folder".into();
        p.mime = "inode/directory".into();
        let (entries, count, total) = folder(path, 500, |_| true);
        p.entries = Some(entries);
        p.item_count = Some(count);
        p.size = total;
        return Ok(p);
    }
    let (kind, mime, lang) = classify(&name);
    p.kind = kind.to_string();
    p.mime = mime.to_string();
    p.lang = lang.to_string();
    match kind {
        "image" => {
            // A GIF past the limit for whole files shows its first picture.
            if let Err(e) = image_data(path, mime, 1600, &PREVIEW, meta.len() <= EMBED_LIMIT, &mut p) {
                p.note = Some(e);
            }
        }
        "pdf" | "video" | "audio" | "font" => {
            if meta.len() > EMBED_LIMIT {
                p.note = Some(format!("Files over {} MB open in their own app", EMBED_LIMIT / 1024 / 1024));
            } else {
                p.data = Some(b64(&std::fs::read(path).map_err(|e| e.to_string())?));
            }
        }
        _ => {
            match read_text(path, TEXT_LIMIT) {
                Some((text, truncated)) => {
                    p.truncated = truncated;
                    if p.kind.is_empty() {
                        p.kind = "text".into();
                        p.mime = "text/plain".into();
                    }
                    if p.kind == "json" && !truncated {
                        p.text = tidy_json(&text);
                    }
                    if p.kind == "csv" {
                        let sep = if mime == "text/tab-separated-values" { '\t' } else { separator(&text) };
                        let mut rows = parse_csv(&text, sep, ROWS + 1);
                        p.more_rows = rows.len() > ROWS;
                        rows.truncate(ROWS);
                        p.rows = Some(rows);
                    }
                    if p.text.is_none() {
                        p.text = Some(text);
                    }
                }
                None => {
                    p.kind = "binary".into();
                    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
                    let mut buf = vec![0u8; 512];
                    let n = f.read(&mut buf).unwrap_or(0);
                    p.hex = Some(hex_dump(&buf[..n]));
                }
            }
        }
    }
    Ok(p)
}

fn is_hidden(_path: &Path, name: &str) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(m) = std::fs::metadata(_path) {
            return m.file_attributes() & 0x2 != 0;
        }
    }
    name.starts_with('.')
}

/// Folder listing (folders first, then by name), the item count and the size
/// of the files directly inside. Only names that `keep` says yes to count.
pub fn folder(path: &Path, limit: usize, keep: impl Fn(&str) -> bool) -> (Vec<Entry>, u64, u64) {
    let mut v = Vec::new();
    let mut count = 0u64;
    let mut total = 0u64;
    for e in std::fs::read_dir(path).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !keep(&name) {
            continue;
        }
        count += 1;
        let m = e.metadata().ok();
        let dir = m.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = if dir { 0 } else { m.as_ref().map(|m| m.len()).unwrap_or(0) };
        total += size;
        if v.len() < limit * 4 {
            v.push(Entry {
                name,
                path: e.path().to_string_lossy().into_owned(),
                dir,
                size,
                modified_ms: m.map(|m| ms(m.modified())).unwrap_or(0),
            });
        }
    }
    v.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    v.truncate(limit);
    (v, count, total)
}

/// A small PNG/JPEG data URL for an image file (lists, rename preview).
pub fn thumbnail(path_str: &str, size: u32) -> Result<String, String> {
    let path = Path::new(path_str);
    let (kind, mime, _) = classify(&path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    if kind == "svg" {
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        if meta.len() > 2 * 1024 * 1024 {
            return Err("too big".into());
        }
        return Ok(format!("data:image/svg+xml;base64,{}", b64(&std::fs::read(path).map_err(|e| e.to_string())?)));
    }
    if kind != "image" {
        return Err("no thumbnail".into());
    }
    let mut p = Preview::default();
    image_data(path, mime, size.clamp(16, 512), &THUMB, false, &mut p)?;
    // image_data passes small native images through untouched; that's fine.
    Ok(format!("data:{};base64,{}", p.mime, p.data.unwrap_or_default()))
}

/// The most of a photo that is read to find the small picture inside it. The
/// notes a camera writes come first and take at most 64 KB.
const CAMERA_HEAD: u64 = 128 * 1024;

/// The small picture a camera or phone stores inside each JPEG, as a data URL,
/// and its size: a card without reading or unpacking the photo itself. None,
/// and so a job for `thumbnail`, when there isn't one, it is damaged, it has
/// another shape than the photo (black bars, or cropped since), or the photo
/// is small enough to be shown as it is.
pub fn camera_thumbnail(path_str: &str, size: u32) -> Option<(String, u32, u32)> {
    use image::ImageDecoder;
    let path = Path::new(path_str);
    if classify(&path.file_name()?.to_string_lossy()).1 != "image/jpeg" || std::fs::metadata(path).ok()?.len() > THUMB.file {
        return None;
    }
    let size = size.clamp(16, 512);
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(CAMERA_HEAD).read_to_end(&mut head).ok()?;
    let mut photo = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(&head)).ok()?;
    let (w, h) = photo.dimensions();
    if w <= size * 2 && h <= size * 2 {
        return None;
    }
    let exif = photo.exif_metadata().ok()??;
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(exif_thumbnail(&exif)?), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(1024), Some(1024));
    reader.limits(limits);
    let img = reader.decode().ok()?;
    // The same shape, give or take a rounded pixel.
    let (a, b) = (img.width() as u64 * h as u64, img.height() as u64 * w as u64);
    if img.width().max(img.height()) < 100 || a.abs_diff(b) * 50 > a.max(b) {
        return None;
    }
    let mut img = if img.width() > size || img.height() > size { img.thumbnail(size, size) } else { img };
    img.apply_orientation(photo.orientation().unwrap_or(image::metadata::Orientation::NoTransforms));
    let mut out = std::io::Cursor::new(Vec::new());
    img.to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg).ok()?;
    Some((format!("data:image/jpeg;base64,{}", b64(&out.into_inner())), img.width(), img.height()))
}

/// The JPEG that a photo's EXIF block points at from its second list of
/// notes (IFD1). Every offset comes from the file, so each one is checked.
fn exif_thumbnail(tiff: &[u8]) -> Option<&[u8]> {
    let le = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let num = |at: usize, len: usize| -> Option<usize> {
        let b = tiff.get(at..at.checked_add(len)?)?;
        let add = |n: usize, x: &u8| n << 8 | *x as usize;
        Some(if le { b.iter().rev().fold(0, add) } else { b.iter().fold(0, add) })
    };
    let first = num(4, 4)?;
    let second = num(first.checked_add(2 + 12 * num(first, 2)?)?, 4)?;
    if second == 0 {
        return None;
    }
    let (mut at, mut len) = (None, None);
    for i in 0..num(second, 2)? {
        let entry = second.checked_add(2 + 12 * i)?;
        match num(entry, 2)? {
            0x201 => at = num(entry.checked_add(8)?, 4),
            0x202 => len = num(entry.checked_add(8)?, 4),
            _ => {}
        }
    }
    let jpeg = tiff.get(at?..at?.checked_add(len?)?)?;
    // Some cameras pad it with zeros. One that was cut short has no end mark.
    let end = jpeg.iter().rposition(|&b| b != 0)? + 1;
    (jpeg.starts_with(&[0xFF, 0xD8]) && jpeg[..end].ends_with(&[0xFF, 0xD9])).then_some(jpeg)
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
        "preview" => {
            let path: String = arg(&args, "path")?;
            crate::picked::check(&path)?;
            json(preview(&path)?)
        },
        "thumb" => {
            let path: String = arg(&args, "path")?;
            crate::picked::check(&path)?;
            json(thumbnail(&path, arg::<Option<u32>>(&args, "size")?.unwrap_or(96))?)
        }
        _ => Err(super::unknown("quick-look", action)),
    }
}

/// Background work started once at launch. None for this tool.
pub fn start(_app: &tauri::AppHandle) {}

/// JSON laid out in lines, from its own words: the order of the keys, a key
/// that's there twice and every digit stay as they are in the file.
fn tidy_json(text: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(text).ok()?;
    let mut out = String::with_capacity(text.len() * 2);
    let mut depth = 0;
    let line = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    let (mut quoted, mut escaped) = (false, false);
    let mut chars = text.trim().chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            quoted = escaped || c != '"';
            escaped = c == '\\' && !escaped;
            continue;
        }
        match c {
            '{' | '[' => {
                out.push(c);
                while chars.next_if(|c| c.is_whitespace()).is_some() {}
                if let Some(end) = chars.next_if(|c| matches!(c, '}' | ']')) {
                    out.push(end);
                } else {
                    depth += 1;
                    line(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth -= 1;
                line(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                line(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => {
                out.push(c);
                quoted = c == '"';
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_keeps_its_own_words() {
        let text = r#" {"name":"x: {\"y\", \\","id" : 1,"price":1.50,"big":123456789012345678901234567890,"a":[],"a":[1,{ }]} "#;
        let want = "{\n  \"name\": \"x: {\\\"y\\\", \\\\\",\n  \"id\": 1,\n  \"price\": 1.50,\n  \"big\": 123456789012345678901234567890,\n  \"a\": [],\n  \"a\": [\n    1,\n    {}\n  ]\n}";
        assert_eq!(tidy_json(text).as_deref(), Some(want));
        assert_eq!(tidy_json("{a: 1}"), None);
    }

    #[test]
    fn classify_and_detect() {
        assert_eq!(classify("a.PNG").0, "image");
        assert_eq!(classify("main.rs").2, "rust");
        assert_eq!(classify("Dockerfile").0, "text");
        assert_eq!(classify("x.unknown").0, "");
        assert!(looks_binary(&[0, 1, 2, 3]));
        assert!(!looks_binary(b"hello\nworld\t!"));
    }

    #[test]
    fn csv_quotes() {
        let rows = parse_csv("a,b\n\"x, y\",\"he said \"\"hi\"\"\"\r\n1,2", ',', 10);
        assert_eq!(rows, vec![vec!["a", "b"], vec!["x, y", "he said \"hi\""], vec!["1", "2"]]);
        assert_eq!(parse_csv("a\nb\nc\n", ',', 2).len(), 2);
    }

    #[test]
    fn csv_edges() {
        let text = "\"A;B;C\",Count\nx,2";
        assert_eq!(separator(text), ',');
        assert_eq!(parse_csv(text, ',', 9)[0], ["A;B;C", "Count"]);
        assert_eq!(separator("price;name\n1,5;tea\n2,5;milk"), ';');
        assert_eq!(separator("a, b;c\n1;2\n3;4"), ';');
        assert_eq!(separator("just text"), ',');
        for end in ["", "\n"] {
            assert_eq!(parse_csv(&format!("one\n\"\"{end}"), ',', 200), [["one"], [""]]);
        }
        let dir = std::env::temp_dir().join(format!("aru-peek-rows-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let of = |n: usize| {
            std::fs::write(dir.join("t.csv"), "a,b\n".repeat(n)).unwrap();
            let p = preview(&dir.join("t.csv").to_string_lossy()).unwrap();
            (p.rows.unwrap().len(), p.more_rows, p.truncated)
        };
        assert_eq!((of(200), of(201)), ((200, false, false), (200, true, false)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pictures_that_need_too_much_memory_are_left_out() {
        let dir = std::env::temp_dir().join(format!("aru-peek-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The header alone claims 484 MB of pixels.
        let header = |w: u32, h: u32| {
            let mut d = b"IHDR".to_vec();
            d.extend(w.to_be_bytes());
            d.extend(h.to_be_bytes());
            d.extend([8, 6, 0, 0, 0]);
            let mut crc = !0u32;
            for b in &d {
                crc ^= *b as u32;
                for _ in 0..8 {
                    crc = if crc & 1 == 1 { crc >> 1 ^ 0xEDB8_8320 } else { crc >> 1 };
                }
            }
            [&b"\x89PNG\r\n\x1a\n\0\0\0\x0d"[..], &d, &(!crc).to_be_bytes(), b"\0\0\0\0IDAT\x35\xaf\x06\x1e"].concat()
        };
        let bomb = dir.join("bomb.png").to_string_lossy().into_owned();
        std::fs::write(&bomb, header(11000, 11000)).unwrap();
        assert_eq!(preview(&bomb).unwrap().note.as_deref(), Some("This image is too big to preview"));
        assert_eq!(thumbnail(&bomb, 64).unwrap_err(), "This image is too big to preview");
        // A file too long to read for a card isn't read (sparse: no disk used).
        let long = dir.join("long.gif");
        std::fs::File::create(&long).unwrap().set_len(THUMB.file + 1).unwrap();
        assert_eq!(thumbnail(&long.to_string_lossy(), 64).unwrap_err(), "This image is too big to preview");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A JPEG of w x h whose EXIF block holds `thumb`. `cut`: only its first
    /// part is there, so nothing can come from the photo itself.
    fn photo(w: u32, h: u32, thumb: &[u8], le: bool, cut: bool) -> Vec<u8> {
        let n16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let n32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
        let mut t = if le { b"II*\0".to_vec() } else { b"MM\0*".to_vec() };
        t.extend(n32(8));
        t.extend(n16(0));
        t.extend(n32(14));
        t.extend(n16(2));
        for (tag, v) in [(0x201, 44), (0x202, thumb.len() as u32)] {
            t.extend([&n16(tag)[..], &n16(4), &n32(1), &n32(v)].concat());
        }
        t.extend(n32(0));
        assert_eq!(t.len(), 44);
        t.extend(thumb);
        let mut jpg = jpeg(w, h, [0, 0, 200]);
        if cut {
            let scan = jpg.windows(2).position(|m| m == [0xFF, 0xDA]).unwrap();
            jpg.truncate(scan + 20);
        }
        [&jpg[..2], &[0xFF, 0xE1], &(t.len() as u16 + 8).to_be_bytes(), b"Exif\0\0", &t, &jpg[2..]].concat()
    }

    fn jpeg(w: u32, h: u32, color: [u8; 3]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(w, h, image::Rgb(color)).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_photo_shows_the_small_picture_its_camera_stored() {
        let dir = std::env::temp_dir().join(format!("aru-camera-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let take = |bytes: &[u8]| {
            let p = dir.join("p.jpg");
            std::fs::write(&p, bytes).unwrap();
            camera_thumbnail(&p.to_string_lossy(), 220)
        };
        let thumb = jpeg(160, 120, [200, 0, 0]);
        for le in [true, false] {
            // The photo itself is missing: only the small picture can have been used.
            let (url, w, h) = take(&photo(1600, 1200, &thumb, le, true)).unwrap();
            assert_eq!((w, h), (160, 120));
            let jpg = base64::engine::general_purpose::STANDARD.decode(url.strip_prefix("data:image/jpeg;base64,").unwrap()).unwrap();
            let px = *image::load_from_memory(&jpg).unwrap().to_rgb8().get_pixel(80, 60);
            assert!(px[0] > 180 && px[2] < 20, "{px:?}");
        }
        // Enough for a card on an ordinary screen. On a 2x one it shows at
        // once, and the sharper one is still to come.
        std::fs::write(dir.join("p.jpg"), photo(1600, 1200, &thumb, true, false)).unwrap();
        let path = [dir.join("p.jpg").to_string_lossy().into_owned()];
        for (card, later) in [((110, 96), 0), ((220, 192), 1)] {
            let f = super::super::file_previews::faces(&path, 220, Some(card));
            assert_eq!((f.thumbs.len(), f.later.len()), (1, later), "{card:?}");
        }
        // A large one is made as small as any other card.
        assert_eq!(take(&photo(1600, 1200, &jpeg(512, 384, [9; 3]), true, false)).unwrap().1, 220);
        // Each of these is left to the photo itself.
        assert!(take(&jpeg(1600, 1200, [0; 3])).is_none(), "nothing stored");
        assert!(take(&photo(1600, 900, &thumb, true, false)).is_none(), "black bars");
        assert!(take(&photo(1200, 1600, &thumb, true, false)).is_none(), "turned since");
        assert!(take(&photo(400, 300, &thumb, true, false)).is_none(), "small enough to show as it is");
        assert!(take(&photo(1600, 1200, &jpeg(40, 30, [0; 3]), true, false)).is_none(), "too small to use");
        assert!(take(&photo(1600, 1200, &thumb[..thumb.len() / 2], true, false)).is_none(), "cut short");
        assert!(take(b"not a photo").is_none());
        assert!(camera_thumbnail(&dir.join("gone.jpg").to_string_lossy(), 220).is_none());
        // It says it is 60000 x 60000: refused before any memory is taken.
        let mut bomb = thumb.clone();
        let sof = bomb.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        bomb[sof + 5..sof + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
        assert!(take(&photo(1600, 1200, &bomb, true, false)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_exif_never_breaks_a_card() {
        for le in [true, false] {
            let whole = photo(1600, 1200, &jpeg(100, 75, [1, 2, 3]), le, true);
            let len = u16::from_be_bytes([whole[4], whole[5]]) as usize;
            let tiff = &whole[12..4 + len];
            assert!(exif_thumbnail(tiff).is_some());
            for cut in 0..tiff.len() {
                assert_eq!(exif_thumbnail(&tiff[..cut]), None, "cut at {cut}");
            }
            // Any byte of the lists wrong, and any number in them huge or
            // pointing back at itself: an answer or none, never a crash.
            for at in 0..44 {
                for v in [0, 1, 8, 14, 0x7F, 0xFF] {
                    let mut bad = tiff.to_vec();
                    bad[at] = v;
                    let _ = exif_thumbnail(&bad);
                    let end = (at + 4).min(44);
                    bad[at..end].fill(v);
                    let _ = exif_thumbnail(&bad);
                }
            }
        }
    }

    #[test]
    fn previews_on_disk() {
        let dir = std::env::temp_dir().join(format!("aru-peek-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let s = |n: &str| dir.join(n).to_string_lossy().into_owned();
        std::fs::write(dir.join("a.json"), r#"{"b":[1,2]}"#).unwrap();
        std::fs::write(dir.join("notes.md"), "# Hi").unwrap();
        std::fs::write(dir.join("blob.dat"), [0u8, 159, 146, 150, 1, 2]).unwrap();
        std::fs::write(dir.join("u16.txt"), [0xFF, 0xFE, b'h', 0, b'i', 0]).unwrap();
        std::fs::write(dir.join("t.csv"), "x;y\n1;2\n").unwrap();
        let img = image::RgbImage::from_pixel(4000, 2500, image::Rgb([10, 20, 30]));
        img.save(dir.join("big.png")).unwrap();

        let p = preview(&s("a.json")).unwrap();
        assert_eq!(p.kind, "json");
        assert!(p.text.unwrap().contains("\n"));
        assert_eq!(preview(&s("notes.md")).unwrap().kind, "markdown");
        let p = preview(&s("blob.dat")).unwrap();
        assert_eq!(p.kind, "binary");
        assert!(p.hex.unwrap().starts_with("00000000  00 9f"));
        assert_eq!(preview(&s("u16.txt")).unwrap().text.as_deref(), Some("hi"));
        assert_eq!(preview(&s("t.csv")).unwrap().rows.unwrap()[1], vec!["1", "2"]);
        let p = preview(&s("big.png")).unwrap();
        assert_eq!((p.width, p.height), (Some(4000), Some(2500)));
        assert_eq!(p.mime, "image/jpeg", "big images are downscaled");
        let t = thumbnail(&s("big.png"), 64).unwrap();
        assert!(t.starts_with("data:image/jpeg;base64,"));
        // A big GIF moves in the preview; its card is one small picture.
        image::RgbaImage::from_fn(400, 300, |x, y| image::Rgba([(x * y) as u8, x as u8, y as u8, 255])).save(dir.join("big.gif")).unwrap();
        assert_eq!(preview(&s("big.gif")).unwrap().mime, "image/gif");
        assert_ne!(preview(&s("big.gif")).unwrap().data, None);
        assert!(!thumbnail(&s("big.gif"), 64).unwrap().starts_with("data:image/gif"));
        std::fs::remove_file(dir.join("big.gif")).unwrap();
        let p = preview(&dir.to_string_lossy()).unwrap();
        assert_eq!(p.kind, "folder");
        assert_eq!(p.entries.as_ref().unwrap()[0].name, "sub");
        assert_eq!(p.item_count, Some(7));
        assert!(preview(&s("missing")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
