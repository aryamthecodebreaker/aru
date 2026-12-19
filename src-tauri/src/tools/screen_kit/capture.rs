//! Screenshots of one screen, for the ruler, zoom, window crop and cursor
//! jump. Windows reads the screen with GDI; macOS uses the system
//! `screencapture` tool (needs Screen Recording permission for windows to
//! show, otherwise only the wallpaper comes back).

use super::geom::Mon;
use image::RgbaImage;

/// Capture a rectangle in global units. On a Retina Mac the image is
/// larger than the rectangle (pixels, not points).
pub fn grab(m: &Mon) -> Result<RgbaImage, String> {
    imp::grab(m.x, m.y, m.w, m.h)
}

/// PNG, quick to encode (the overlay decodes it once).
pub fn png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    let mut out = Vec::with_capacity(img.as_raw().len() / 4);
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };

    pub fn grab(x: i32, y: i32, w: i32, h: i32) -> Result<RgbaImage, String> {
        if w <= 0 || h <= 0 {
            return Err("empty screen".into());
        }
        // SAFETY: plain GDI calls on handles created and freed here.
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp.into());
            // No CAPTUREBLT: Aru's own see-through overlay stays out of it.
            let blt = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                Some(buf.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            blt.map_err(|e| format!("screen capture failed: {e}"))?;
            if lines == 0 {
                return Err("screen capture failed".into());
            }
            // BGRA -> RGBA, opaque.
            for px in buf.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
                px[3] = 255;
            }
            RgbaImage::from_raw(w as u32, h as u32, buf)
                .ok_or_else(|| "screen capture failed".into())
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    pub fn grab(x: i32, y: i32, w: i32, h: i32) -> Result<RgbaImage, String> {
        let path = std::env::temp_dir().join(format!("aru-cap-{}.png", std::process::id()));
        let out = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-x", "-t", "png", &format!("-R{x},{y},{w},{h}")])
            .arg(&path)
            .output()
            .map_err(|e| e.to_string())?;
        let bytes = std::fs::read(&path).map_err(|_| {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if err.is_empty() {
                "Aru needs Screen Recording permission (System Settings → Privacy & Security)"
                    .to_string()
            } else {
                err
            }
        })?;
        let _ = std::fs::remove_file(&path);
        image::load_from_memory(&bytes)
            .map(|i| i.to_rgba8())
            .map_err(|e| e.to_string())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    pub fn grab(_x: i32, _y: i32, _w: i32, _h: i32) -> Result<RgbaImage, String> {
        Err("not supported on this system".into())
    }
}
