//! Image converter: change format, JPEG quality and the longest side. The
//! result is saved next to the original; nothing is overwritten.

use std::path::{Path, PathBuf};

use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageFormat};

pub fn format_of(name: &str) -> Option<(ImageFormat, &'static str)> {
    match name.to_lowercase().as_str() {
        "jpeg" | "jpg" => Some((ImageFormat::Jpeg, "jpg")),
        "png" => Some((ImageFormat::Png, "png")),
        "bmp" => Some((ImageFormat::Bmp, "bmp")),
        "tiff" | "tif" => Some((ImageFormat::Tiff, "tiff")),
        "gif" => Some((ImageFormat::Gif, "gif")),
        "webp" => Some((ImageFormat::WebP, "webp")),
        _ => None,
    }
}

/// `photo.png` -> `photo.jpg`, or `photo (1).jpg` if that exists.
pub fn free_path(src: &Path, ext: &str) -> PathBuf {
    let dir = src.parent().unwrap_or(Path::new("."));
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "image".into());
    let mut p = dir.join(format!("{stem}.{ext}"));
    let mut n = 1;
    while p.exists() {
        p = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    p
}

/// Scale so the longest side is at most `max_side` (0 = keep size).
pub fn fit(img: DynamicImage, max_side: u32) -> DynamicImage {
    if max_side == 0 || img.width().max(img.height()) <= max_side {
        return img;
    }
    img.resize(max_side, max_side, FilterType::Lanczos3)
}

/// How to turn a picture so it's the way up it is meant to be seen. Phones save
/// a photo as the sensor saw it plus a note saying how to turn it; the note is
/// lost when the photo is saved again, so the turn has to be made.
pub fn turn_of<R: std::io::BufRead + std::io::Seek>(reader: image::ImageReader<R>) -> image::metadata::Orientation {
    use image::ImageDecoder;
    reader.into_decoder().and_then(|mut d| d.orientation()).unwrap_or(image::metadata::Orientation::NoTransforms)
}

pub fn convert(src: &str, format: &str, quality: u8, max_side: u32) -> Result<String, String> {
    let (fmt, ext) = format_of(format).ok_or("Pick JPEG, PNG, BMP, TIFF, GIF or WebP.")?;
    let src_path = Path::new(src);
    let mut img = image::open(src_path).map_err(|e| format!("Can't read {}: {e}", src_path.display()))?;
    if let Ok(r) = image::ImageReader::open(src_path) {
        img.apply_orientation(turn_of(r));
    }
    let img = fit(img, max_side);
    let out = free_path(src_path, ext);
    match fmt {
        ImageFormat::Jpeg => {
            let f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            let mut enc = JpegEncoder::new_with_quality(std::io::BufWriter::new(f), quality.clamp(1, 100));
            enc.encode_image(&img.to_rgb8()).map_err(|e| e.to_string())?;
        }
        // WebP encoding in the image crate is lossless only, from RGBA8.
        ImageFormat::WebP => DynamicImage::ImageRgba8(img.to_rgba8()).save_with_format(&out, fmt).map_err(|e| e.to_string())?,
        _ => img.save_with_format(&out, fmt).map_err(|e| e.to_string())?,
    }
    Ok(out.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_photo_stays_the_right_way_up() {
        let dir = std::env::temp_dir().join(format!("aru-turn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut jpg = std::io::Cursor::new(vec![]);
        image::RgbImage::new(40, 20).write_to(&mut jpg, ImageFormat::Jpeg).unwrap();
        // The camera's note, right after the start of the file: orientation 6, "turn it right".
        let mut photo = jpg.into_inner();
        let note = b"\xFF\xE1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        photo.splice(2..2, *note);
        let src = dir.join("photo.jpg");
        std::fs::write(&src, photo).unwrap();
        let got = image::open(convert(src.to_str().unwrap(), "png", 80, 0).unwrap()).unwrap();
        assert_eq!((got.width(), got.height()), (20, 40));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn converts_png_to_smaller_jpeg_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("aru-conv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("pic.png");
        image::RgbImage::from_pixel(400, 200, image::Rgb([255, 178, 63])).save(&src).unwrap();
        std::fs::write(dir.join("pic.jpg"), b"existing").unwrap();
        let out = convert(src.to_str().unwrap(), "jpeg", 80, 100).unwrap();
        assert!(out.ends_with("pic (1).jpg"), "{out}");
        let got = image::open(&out).unwrap();
        assert_eq!((got.width(), got.height()), (100, 50));
        assert_eq!(std::fs::read(dir.join("pic.jpg")).unwrap(), b"existing");
        assert!(convert(src.to_str().unwrap(), "psd", 80, 0).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
