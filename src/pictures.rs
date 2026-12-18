//! Page pictures in the format the person chose for the book: JPEG, PNG, WebP, AVIF, JPEG XL,
//! or the scan's own file kept as it is. What the image library can't write is made by helper
//! programs: lossy WebP with cwebp (or ImageMagick), AVIF with avifenc (or ImageMagick),
//! JPEG XL with cjxl.

use crate::model::{BookInfo, Page, PageSource, PicFormat};
use anyhow::{anyhow, Context, Result};
use image::RgbImage;
use std::io::Read;
use std::path::PathBuf;

/// A picture ready for the book.
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// File extension without the dot.
    pub ext: &'static str,
    /// The scan's own data, kept without any loss (the original file, a JPEG cut without
    /// decoding it, or a JPEG repacked into JPEG XL).
    pub kept: bool,
}

/// Whether a helper program is on this computer (asked once per program).
pub fn has_tool(name: &'static str) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static SEEN: Mutex<Option<HashMap<&'static str, bool>>> = Mutex::new(None);
    if let Some(v) = SEEN.lock().ok().and_then(|m| m.as_ref().and_then(|m| m.get(name).copied())) {
        return v;
    }
    let arg = match name {
        "jpegtran" => "-v",
        "magick" => "-version",
        "cwebp" => "-version",
        _ => "--version",
    };
    let ok = crate::paths::command(name).arg(arg).stdin(std::process::Stdio::null()).output().is_ok();
    if let Ok(mut m) = SEEN.lock() {
        m.get_or_insert_with(Default::default).insert(name, ok);
    }
    ok
}

/// What a format needs that is missing on this computer, in plain words (None = all there).
pub fn missing_tools(info: &BookInfo, f: PicFormat) -> Option<String> {
    match f {
        PicFormat::WebP if !info.lossless_images && !has_tool("cwebp") && !has_tool("magick") => Some("Lossy WebP needs cwebp (libwebp) or ImageMagick.".into()),
        PicFormat::Avif if !has_tool("avifenc") && !has_tool("magick") => Some("AVIF needs avifenc (libavif) or ImageMagick.".into()),
        PicFormat::Jxl if !has_tool("cjxl") => Some("JPEG XL needs cjxl (libjxl).".into()),
        PicFormat::Original if !has_tool("jpegtran") => Some("Split or cropped JPEG pages are cut without loss with jpegtran (libjpeg-turbo); without it they use the fallback format.".into()),
        _ => None,
    }
}

fn tmp(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    crate::sources::cache_dir().join(format!("pic-{}-{n}-{name}", std::process::id()))
}

fn scaled(img: &RgbImage, max_side: u32) -> RgbImage {
    let (w, h) = img.dimensions();
    let s = (max_side.max(1) as f32 / w.max(h) as f32).min(1.0);
    if s < 1.0 {
        image::imageops::resize(img, ((w as f32 * s) as u32).max(1), ((h as f32 * s) as u32).max(1), image::imageops::FilterType::Lanczos3)
    } else {
        img.clone()
    }
}

/// Run a helper program that turns the PNG `input` into `out`, and read the result.
fn run(name: &str, args: &[String]) -> Result<Vec<u8>> {
    let out = args.last().cloned().unwrap_or_default();
    let o = crate::paths::command(name).args(args).output().with_context(|| format!("{name} is needed for this picture format"))?;
    let bytes = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);
    if !o.status.success() {
        return Err(anyhow!("{name} failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(bytes?)
}

/// A page's picture in the book's format (see `BookInfo::picture_format`).
pub fn encode_page(info: &BookInfo, page: &Page, load: &dyn Fn() -> Result<RgbImage>) -> Result<Encoded> {
    match info.picture_format() {
        PicFormat::Original => match original(info, page) {
            Some(e) => Ok(e),
            None => encode_pixels(info, info.original_fallback.or_jpeg(), &load()?),
        },
        PicFormat::Jxl => {
            let (bytes, w, h, how) = crate::jxl::page_to_jxl(page, load, info.lossless_images, info.jxl_quality, info.image_max, info.jxl_effort, info.jxl_repack_jpeg)?;
            Ok(Encoded { bytes, w, h, ext: "jxl", kept: how == crate::jxl::JxlHow::JpegTranscoded })
        }
        f => encode_pixels(info, f, &load()?),
    }
}

/// Pixels in a format, with that format's settings; scaled down to the largest side first.
pub fn encode_pixels(info: &BookInfo, f: PicFormat, img: &RgbImage) -> Result<Encoded> {
    use image::ImageEncoder;
    let img = scaled(img, info.image_max);
    let (w, h) = img.dimensions();
    let done = |bytes: Vec<u8>, ext: &'static str| Ok(Encoded { bytes, w, h, ext, kept: false });
    let png_file = |img: &RgbImage| -> Result<String> {
        let p = tmp("src.png");
        img.save(&p)?;
        Ok(p.display().to_string())
    };
    match f {
        PicFormat::Jpeg | PicFormat::Original => {
            let mut buf = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, info.image_quality.clamp(40, 100)).encode_image(&img)?;
            done(buf, "jpg")
        }
        PicFormat::Png => {
            let mut buf = vec![];
            let c = match info.png_compression {
                0 => image::codecs::png::CompressionType::Fast,
                1 => image::codecs::png::CompressionType::Default,
                _ => image::codecs::png::CompressionType::Best,
            };
            image::codecs::png::PngEncoder::new_with_quality(&mut buf, c, image::codecs::png::FilterType::Adaptive).write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
            done(buf, "png")
        }
        PicFormat::WebP if info.lossless_images => {
            let mut buf = vec![];
            image::codecs::webp::WebPEncoder::new_lossless(&mut buf).write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
            done(buf, "webp")
        }
        PicFormat::WebP => {
            let src = png_file(&img)?;
            let out = tmp("out.webp").display().to_string();
            let q = info.webp_quality.clamp(1, 100).to_string();
            let r = if has_tool("cwebp") { run("cwebp", &["-quiet".into(), "-q".into(), q, src.clone(), "-o".into(), out]) } else { run("magick", &[src.clone(), "-quality".into(), q, out]) };
            let _ = std::fs::remove_file(&src);
            done(r?, "webp")
        }
        PicFormat::Avif => {
            let src = png_file(&img)?;
            let out = tmp("out.avif").display().to_string();
            let speed = info.avif_speed.min(10).to_string();
            let r = if has_tool("avifenc") {
                let mut a: Vec<String> = vec!["-s".into(), speed];
                if info.lossless_images {
                    a.push("--lossless".into());
                } else {
                    a.extend(["-q".into(), info.avif_quality.clamp(1, 100).to_string()]);
                }
                a.extend([src.clone(), out]);
                run("avifenc", &a)
            } else {
                let q = if info.lossless_images { "100".to_string() } else { info.avif_quality.clamp(1, 100).to_string() };
                run("magick", &[src.clone(), "-quality".into(), q, out])
            };
            let _ = std::fs::remove_file(&src);
            done(r?, "avif")
        }
        PicFormat::Jxl => done(crate::jxl::encode_pixels(&img, info.lossless_images, info.jxl_quality, info.jxl_effort)?, "jxl"),
    }
}

/// The bytes of a picture file or a picture inside a ZIP.
fn source_bytes(src: &PageSource) -> Option<Vec<u8>> {
    match src {
        PageSource::File(p) => std::fs::read(p).ok(),
        PageSource::Zip { archive, entry } => {
            let mut z = zip::ZipArchive::new(std::fs::File::open(archive).ok()?).ok()?;
            let mut e = z.by_name(entry).ok()?;
            let mut buf = vec![];
            e.read_to_end(&mut buf).ok()?;
            Some(buf)
        }
        _ => None,
    }
}

/// The scan's own file, when the page shows all of it unchanged (not turned, not cropped,
/// not larger than the largest side) and readers can show its format; a JPEG page that is
/// split or cropped is cut without loss. None: it has to be made from pixels.
fn original(info: &BookInfo, page: &Page) -> Option<Encoded> {
    if page.angle.abs() >= crate::skew::MIN_ANGLE {
        return None;
    }
    if page.crop.is_none() {
        if let Some(bytes) = source_bytes(&page.source) {
            let ext = if crate::sources::is_jxl(&bytes) {
                Some("jxl")
            } else {
                match image::guess_format(&bytes).ok() {
                    Some(image::ImageFormat::Jpeg) => Some("jpg"),
                    Some(image::ImageFormat::Png) => Some("png"),
                    Some(image::ImageFormat::Gif) => Some("gif"),
                    Some(image::ImageFormat::WebP) => Some("webp"),
                    Some(image::ImageFormat::Avif) => Some("avif"),
                    _ => None,
                }
            };
            let size = || -> Option<(u32, u32)> {
                match image::ImageReader::new(std::io::Cursor::new(&bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()) {
                    Some(s) => Some(s),
                    None => crate::sources::decode(&bytes).ok().map(|i| (i.width(), i.height())),
                }
            };
            if let (Some(ext), Some((w, h))) = (ext, size()) {
                if w.max(h) <= info.image_max.max(1) {
                    return Some(Encoded { bytes, w, h, ext, kept: true });
                }
                return None;
            }
        }
    }
    // split pages, crops and PDF pages made of one JPEG: the JPEG cut without decoding it
    crate::jxl::original_jpeg(page, info.image_max).map(|(bytes, w, h)| Encoded { bytes, w, h, ext: "jpg", kept: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_come_out_in_the_chosen_format() {
        let dir = std::env::temp_dir().join(format!("utsushi-pics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbImage::from_fn(120, 80, |x, y| image::Rgb([(x * 2) as u8, (y * 3) as u8, 90]));
        let mut info = BookInfo::default();
        info.image_max = 100;
        // each format its own file, scaled to the largest side
        for (f, ext, sig) in [(PicFormat::Jpeg, "jpg", &[0xFF, 0xD8][..]), (PicFormat::Png, "png", &[0x89, b'P'][..])] {
            let e = encode_pixels(&info, f, &img).unwrap();
            assert_eq!((e.ext, e.w, e.h), (ext, 100, 66));
            assert!(e.bytes.starts_with(sig));
        }
        info.lossless_images = true;
        let e = encode_pixels(&info, PicFormat::WebP, &img).unwrap();
        assert!(e.bytes.starts_with(b"RIFF") && e.ext == "webp");
        info.lossless_images = false;
        if has_tool("avifenc") || has_tool("magick") {
            let e = encode_pixels(&info, PicFormat::Avif, &img).unwrap();
            assert_eq!(&e.bytes[4..8], b"ftyp");
        }
        // "same as the original": a PNG scan is kept as it is, byte for byte
        let png = dir.join("scan.png");
        img.save(&png).unwrap();
        let page = Page::new(1, PageSource::File(png.clone()));
        info.pic_format = Some(PicFormat::Original);
        info.image_max = 4000;
        let load = || crate::sources::load_page(&page.source, 300);
        let e = encode_page(&info, &page, &load).unwrap();
        assert!(e.kept && e.ext == "png");
        assert_eq!(e.bytes, std::fs::read(&png).unwrap());
        // larger than the largest side: made again in the fallback format
        info.image_max = 60;
        info.original_fallback = PicFormat::Png;
        let e = encode_page(&info, &page, &load).unwrap();
        assert!(!e.kept && e.ext == "png" && e.w == 60);
        // old projects: JPEG XL and lossless flags still pick their format
        let old = BookInfo { lossless_images: true, ..BookInfo::default() };
        assert_eq!(old.picture_format(), PicFormat::Png);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
