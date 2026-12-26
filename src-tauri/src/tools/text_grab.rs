//! Text grab: pick part of the screen with the system's own snipping tool,
//! then read its text with the OCR built into the OS (Windows.Media.Ocr on
//! Windows, the Vision framework on macOS). Linux has neither: Aru shows its
//! own box to drag, and Tesseract reads it if it's installed. Nothing leaves
//! the computer. The text goes on the clipboard.
//!
//! Actions: `grab` -> {text} or {cancelled: true}; `file` ({path}) -> {text};
//! `needs` -> null, or how to install what's missing.
//! `aru --ocr <image>` prints what it reads (debug builds), for CI.

use serde_json::{json, Value};
use tauri::AppHandle;

pub fn call(_app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "grab" => match imp::grab()? {
            None => Ok(json!({ "cancelled": true })),
            Some(text) => {
                let text = tidy(&text);
                if !text.is_empty() {
                    crate::system::clipboard::native::write_text(&text)?;
                }
                Ok(json!({ "text": text }))
            }
        },
        "needs" => Ok(json!(needs())),
        "file" => {
            let path = args.get("path").and_then(Value::as_str).ok_or("Which image?")?;
            Ok(json!({ "text": tidy(&imp::ocr_file(std::path::Path::new(path))?) }))
        }
        _ => Err(super::unknown("text-grab", action)),
    }
}

pub fn start(_app: &AppHandle) {}

/// How to install what reads the text, if it isn't there.
fn needs() -> Option<String> {
    #[cfg(target_os = "linux")]
    if !crate::system::linux::has("tesseract") {
        use super::command_helper::{here, suggestion};
        return Some(here().and_then(|m| suggestion("tesseract", m)).unwrap_or_else(|| "tesseract".into()));
    }
    None
}

/// `aru --ocr <image>`.
pub fn cli(path: &str) {
    match imp::ocr_file(std::path::Path::new(path)) {
        Ok(t) => println!("{}", tidy(&t)),
        Err(e) => println!("ERROR: {e}"),
    }
}

/// Trim each line and drop empty ones at the ends.
pub fn tidy(s: &str) -> String {
    s.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string()
}

/// A clipboard CF_DIB (BITMAPINFO + pixels) as a .bmp file, so the image
/// crate can read it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes([dib[i], dib[i + 1], dib[i + 2], dib[i + 3]]);
    let header = u32_at(0) as usize;
    if !(40..=dib.len()).contains(&header) {
        return None;
    }
    let bits = u16::from_le_bytes([dib[14], dib[15]]) as u32;
    if !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }
    let compression = u32_at(16);
    let used = u32_at(32);
    let colors = if used > 0 { used } else if bits <= 8 { 1 << bits } else { 0 } as usize;
    if colors > 256 {
        return None;
    }
    // BI_BITFIELDS with a plain 40-byte header: three masks follow it.
    let masks = if compression == 3 && header == 40 { 12 } else { 0 };
    let offset = 14 + header + masks + colors * 4;
    let mut out = Vec::with_capacity(14 + dib.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&u32::try_from(14 + dib.len()).ok()?.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&u32::try_from(offset).ok()?.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

#[cfg(windows)]
mod imp {
    use std::path::Path;
    use std::time::{Duration, Instant};

    use image::RgbaImage;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};

    const CF_DIB: u32 = 8;

    fn engine() -> Result<OcrEngine, String> {
        OcrEngine::TryCreateFromUserProfileLanguages()
            .ok()
            .or_else(|| {
                let langs = OcrEngine::AvailableRecognizerLanguages().ok()?;
                OcrEngine::TryCreateFromLanguage(&langs.GetAt(0).ok()?).ok()
            })
            .ok_or_else(|| "Windows has no text recognition language. Add one under Settings > Time & language > Language & region.".to_string())
    }

    pub fn ocr(img: &RgbaImage) -> Result<String, String> {
        let engine = engine()?;
        let max = OcrEngine::MaxImageDimension().unwrap_or(10_000).max(100);
        let (w, h) = img.dimensions();
        // Small snips read better bigger; huge ones must fit the engine.
        let scale = if w.max(h) < 1200 && w.max(h) * 2 <= max {
            2.0
        } else if w.max(h) > max {
            max as f32 / w.max(h) as f32
        } else {
            1.0
        };
        let img = if scale == 1.0 {
            img.clone()
        } else {
            let (nw, nh) = (((w as f32) * scale).max(1.0) as u32, ((h as f32) * scale).max(1.0) as u32);
            image::imageops::resize(img, nw, nh, image::imageops::FilterType::Triangle)
        };
        let (w, h) = img.dimensions();
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for p in img.pixels() {
            bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
        let run = || -> windows::core::Result<String> {
            let writer = DataWriter::new()?;
            writer.WriteBytes(&bgra)?;
            let buf = writer.DetachBuffer()?;
            let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(&buf, BitmapPixelFormat::Bgra8, w as i32, h as i32, BitmapAlphaMode::Premultiplied)?;
            let result = engine.RecognizeAsync(&bmp)?.get()?;
            let mut lines = Vec::new();
            for line in result.Lines()? {
                lines.push(line.Text()?.to_string());
            }
            Ok(lines.join("\n"))
        };
        run().map_err(|e| format!("Windows couldn't read the text ({})", e.message()))
    }

    pub fn ocr_file(path: &Path) -> Result<String, String> {
        let img = image::open(path).map_err(|e| format!("Can't open that image ({e})"))?.to_rgba8();
        ocr(&img)
    }

    fn clipboard_image() -> Option<RgbaImage> {
        let dib = unsafe {
            IsClipboardFormatAvailable(CF_DIB).ok()?;
            let mut opened = false;
            for _ in 0..10 {
                if OpenClipboard(None).is_ok() {
                    opened = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            if !opened {
                return None;
            }
            let bytes = (|| {
                let h = GetClipboardData(CF_DIB).ok()?;
                let g = HGLOBAL(h.0);
                let n = GlobalSize(g);
                let p = GlobalLock(g) as *const u8;
                if p.is_null() || n == 0 {
                    return None;
                }
                let v = std::slice::from_raw_parts(p, n).to_vec();
                let _ = GlobalUnlock(g);
                Some(v)
            })();
            let _ = CloseClipboard();
            bytes?
        };
        let bmp = super::dib_to_bmp(&dib)?;
        Some(image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).ok()?.to_rgba8())
    }

    /// Opens Windows' snip overlay and waits for the snip to land on the
    /// clipboard. `None` when cancelled (Esc) or after a minute of nothing.
    pub fn grab() -> Result<Option<String>, String> {
        let seq = unsafe { GetClipboardSequenceNumber() };
        std::process::Command::new("explorer.exe")
            .arg("ms-screenclip:")
            .spawn()
            .map_err(|e| format!("Couldn't open the snipping tool ({e})"))?;
        let start = Instant::now();
        // Clear a stale "was pressed" bit before watching Esc.
        unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) };
        while start.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(120));
            if unsafe { GetClipboardSequenceNumber() } != seq {
                // The snip can take a moment to render onto the clipboard.
                for _ in 0..20 {
                    if let Some(img) = clipboard_image() {
                        return ocr(&img).map(Some);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                return Err("Something other than a picture was copied. Try again.".into());
            }
            if (unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } as u16) & 0x8000 != 0 {
                return Ok(None);
            }
        }
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;
    use std::process::Command;

    /// Vision through JavaScript for Automation: no extra framework bindings.
    const VISION: &str = r#"
ObjC.import('Foundation'); ObjC.import('Vision');
function run(argv) {
  const url = $.NSURL.fileURLWithPath(argv[0]);
  const req = $.VNRecognizeTextRequest.alloc.init;
  req.recognitionLevel = 0;
  req.usesLanguageCorrection = true;
  try { req.automaticallyDetectsLanguage = true; } catch (e) {}
  const handler = $.VNImageRequestHandler.alloc.initWithURLOptions(url, $.NSDictionary.dictionary);
  if (!handler.performRequestsError($.NSArray.arrayWithObject(req), null)) throw new Error('Vision could not read the image');
  const res = req.results; const out = [];
  for (let i = 0; i < res.count; i++) {
    const c = res.objectAtIndex(i).topCandidates(1);
    if (c.count) out.push(c.objectAtIndex(0).string.js);
  }
  return out.join('\n');
}"#;

    pub fn ocr_file(path: &Path) -> Result<String, String> {
        if !path.exists() {
            return Err("That image doesn't exist.".into());
        }
        let out = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", VISION])
            .arg(path)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
        } else {
            Err(format!("macOS couldn't read the text ({})", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }

    /// macOS's own crosshair (Command-Shift-4 style). `None` when cancelled.
    pub fn grab() -> Result<Option<String>, String> {
        let path = std::env::temp_dir().join(format!("aru-text-grab-{}.png", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Command::new("/usr/sbin/screencapture")
            .args(["-i", "-x"])
            .arg(&path)
            .status()
            .map_err(|e| format!("Couldn't start the screen capture ({e})"))?;
        if !path.exists() {
            return Ok(None);
        }
        let text = ocr_file(&path);
        let _ = std::fs::remove_file(&path);
        text.map(Some)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use crate::system::linux::command;
    use image::RgbaImage;
    use std::path::Path;

    /// The language of the desktop and English, as far as they're installed.
    /// All of them at once would be slow and read worse.
    pub fn languages(installed: &str, desktop: &str) -> Option<String> {
        let have: Vec<&str> = installed.lines().map(str::trim).filter(|l| !l.is_empty() && !l.contains(' ') && *l != "osd" && *l != "equ").collect();
        let two = desktop.get(..2).unwrap_or("en");
        // Tesseract's names have three letters.
        const NAMES: &[(&str, &str)] = &[
            ("ar", "ara"), ("bg", "bul"), ("bn", "ben"), ("cs", "ces"), ("da", "dan"), ("de", "deu"), ("el", "ell"), ("es", "spa"), ("et", "est"),
            ("fa", "fas"), ("fi", "fin"), ("fr", "fra"), ("he", "heb"), ("hi", "hin"), ("hr", "hrv"), ("hu", "hun"), ("id", "ind"), ("it", "ita"),
            ("ja", "jpn"), ("ko", "kor"), ("lt", "lit"), ("lv", "lav"), ("nb", "nor"), ("nl", "nld"), ("no", "nor"), ("pl", "pol"), ("pt", "por"),
            ("ro", "ron"), ("ru", "rus"), ("sk", "slk"), ("sl", "slv"), ("sr", "srp"), ("sv", "swe"), ("ta", "tam"), ("te", "tel"), ("th", "tha"),
            ("tr", "tur"), ("uk", "ukr"), ("vi", "vie"),
        ];
        let zh = if desktop.starts_with("zh_TW") || desktop.starts_with("zh_HK") { "chi_tra" } else { "chi_sim" };
        let own = if two == "zh" { Some(zh) } else { NAMES.iter().find(|n| n.0 == two).map(|n| n.1) };
        let mut use_: Vec<&str> = own.into_iter().chain(["eng"]).filter(|l| have.contains(l)).collect();
        use_.dedup();
        if use_.is_empty() {
            use_.extend(have.first());
        }
        (!use_.is_empty()).then(|| use_.join("+"))
    }

    pub fn ocr(img: &RgbaImage) -> Result<String, String> {
        if let Some(how) = super::needs() {
            return Err(format!("Text grab reads with Tesseract. To get it: {how}"));
        }
        let list = command("tesseract").arg("--list-langs").output().map_err(|e| e.to_string())?;
        // Older versions print the list as if it were an error.
        let list = String::from_utf8_lossy(if list.stdout.is_empty() { &list.stderr } else { &list.stdout }).into_owned();
        let desktop = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|v| !v.is_empty())).unwrap_or_default();
        let langs = languages(&list, &desktop).ok_or("Tesseract has no languages installed. Add its English data (often called tesseract-data-eng).")?;
        // It is made for scanned paper: words on a screen are three times smaller.
        let (w, h) = img.dimensions();
        let grey = image::imageops::grayscale(img);
        let times = if w.max(h) <= 1300 { 3 } else if w.max(h) <= 2600 { 2 } else { 1 };
        let mut big = image::imageops::resize(&grey, w * times, h * times, image::imageops::FilterType::CatmullRom);
        // And for dark words on a light page.
        let light = big.pixels().map(|p| p[0] as u64).sum::<u64>() / big.pixels().len().max(1) as u64;
        if light < 128 {
            image::imageops::invert(&mut big);
        }
        let file = super::super::temp_path("text-grab", "png");
        big.save(&file).map_err(|e| e.to_string())?;
        // 6: one block of text, which is what people drag a box around.
        let out = command("tesseract").arg(&file).args(["stdout", "--psm", "6", "--dpi", "300", "-l", &langs]).output();
        let _ = std::fs::remove_file(&file);
        let out = out.map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!("Tesseract couldn't read the text ({})", String::from_utf8_lossy(&out.stderr).trim()));
        }
        // It guesses empty lines from the space between two; the others don't.
        Ok(String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n"))
    }

    pub fn ocr_file(path: &Path) -> Result<String, String> {
        ocr(&image::open(path).map_err(|e| format!("Can't open that image ({e})"))?.to_rgba8())
    }

    pub fn grab() -> Result<Option<String>, String> {
        // Say so before anyone drags a box for nothing.
        if let Some(how) = super::needs() {
            return Err(format!("It reads with Tesseract. To get it: {how}"));
        }
        crate::tools::mouse_helpers::kit::text_box()?.map(|img| ocr(&img)).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_becomes_a_readable_bmp() {
        // 2x1, 24-bit, bottom-up: blue pixel then red, rows padded to 4 bytes.
        let mut dib = Vec::new();
        for v in [40u32, 2, 1] {
            dib.extend_from_slice(&v.to_le_bytes());
        }
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[0u8; 24]);
        dib.extend_from_slice(&[255, 0, 0, 0, 0, 255, 0, 0]);
        let bmp = dib_to_bmp(&dib).unwrap();
        let img = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [255, 0, 0, 255]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn picks_tesseract_languages() {
        let list = "List of available languages in \"/usr/share/tessdata/\" (3):\ndeu\neng\nosd\n";
        assert_eq!(imp::languages(list, "de_DE.UTF-8").as_deref(), Some("deu+eng"));
        assert_eq!(imp::languages(list, "fr_FR.UTF-8").as_deref(), Some("eng"));
        assert_eq!(imp::languages(list, "").as_deref(), Some("eng"));
        assert_eq!(imp::languages("osd\nfra\n", "C").as_deref(), Some("fra"));
        assert_eq!(imp::languages("osd\n", "en_US"), None);
    }

    #[test]
    fn tidies_lines() {
        assert_eq!(tidy("\n  Hello  \nworld \n\n"), "Hello\nworld");
    }
}
