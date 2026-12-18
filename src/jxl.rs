//! Pictures as JPEG XL. When a page's picture is a JPEG to begin with (a JPEG file, a JPEG in
//! a ZIP, or a PDF page made of one JPEG scan), its JPEG data is repacked into JPEG XL without
//! losing anything (libjxl's cjxl; the original JPEG can be rebuilt bit for bit, about 20%
//! smaller). A split or cropped page is first cut from the JPEG losslessly (jpegtran, on the
//! JPEG's 8/16-pixel blocks). Anything else is encoded from its pixels.

use crate::model::{BBox, Page, PageSource};
use anyhow::{anyhow, Context, Result};
use image::RgbImage;
use std::io::Read;
use std::path::{Path, PathBuf};

/// How a picture was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JxlHow {
    /// The original JPEG repacked without loss.
    JpegTranscoded,
    /// Encoded from pixels.
    FromPixels,
}

fn tmp(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    crate::sources::cache_dir().join(format!("jxl-{}-{n}-{name}", std::process::id()))
}

pub fn cjxl_available() -> bool {
    crate::paths::command("cjxl").arg("--version").output().is_ok_and(|o| o.status.success())
}

fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 3 && b[0] == 0xFF && b[1] == 0xD8 && b[2] == 0xFF
}

/// The only image of a PDF page, when it is a JPEG (`pdfimages -list`).
fn pdf_page_jpeg(file: &Path, page: u32) -> Option<Vec<u8>> {
    let out = crate::paths::command("pdfimages").args(["-f", &page.to_string(), "-l", &page.to_string(), "-list"]).arg(file).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let rows: Vec<Vec<&str>> = text.lines().skip(2).map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|c| c.len() > 8 && c[2] == "image").collect();
    if rows.len() != 1 || rows[0][8] != "jpeg" {
        return None;
    }
    let prefix = tmp("pdf");
    let st = crate::paths::command("pdfimages").args(["-f", &page.to_string(), "-l", &page.to_string(), "-j"]).arg(file).arg(&prefix).status().ok()?;
    if !st.success() {
        return None;
    }
    let dir = prefix.parent()?;
    let stem = prefix.file_name()?.to_string_lossy().to_string();
    let found = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&stem) && n.to_string_lossy().ends_with(".jpg")))?;
    let bytes = std::fs::read(&found).ok();
    let _ = std::fs::remove_file(&found);
    bytes.filter(|b| is_jpeg(b))
}

/// The JPEG a page source is made of, and the part of it (0..1) the page shows.
fn source_jpeg(src: &PageSource) -> Option<(Vec<u8>, BBox)> {
    let whole = BBox::new(0.0, 0.0, 1.0, 1.0);
    match src {
        PageSource::File(p) => std::fs::read(p).ok().filter(|b| is_jpeg(b)).map(|b| (b, whole)),
        PageSource::Zip { archive, entry } => {
            let f = std::fs::File::open(archive).ok()?;
            let mut z = zip::ZipArchive::new(f).ok()?;
            let mut e = z.by_name(entry).ok()?;
            let mut buf = vec![];
            e.read_to_end(&mut buf).ok()?;
            is_jpeg(&buf).then_some((buf, whole))
        }
        PageSource::Pdf { file, page } => pdf_page_jpeg(file, *page).map(|b| (b, whole)),
        PageSource::Part { of, rect, .. } => source_jpeg(of).map(|(b, _)| (b, *rect)),
        PageSource::Sample(_) => None,
    }
}

fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()
}

/// Cut part of a JPEG without decoding it (jpegtran). The cut starts on the JPEG's block
/// grid, so it may begin a few pixels earlier than asked.
fn jpeg_crop(bytes: &[u8], x: u32, y: u32, w: u32, h: u32) -> Result<Vec<u8>> {
    let src = tmp("in.jpg");
    let dst = tmp("crop.jpg");
    std::fs::write(&src, bytes)?;
    let st = crate::paths::command("jpegtran").args(["-copy", "all", "-crop", &format!("{w}x{h}+{x}+{y}"), "-outfile"]).arg(&dst).arg(&src).status();
    let _ = std::fs::remove_file(&src);
    let ok = matches!(st, Ok(s) if s.success());
    let out = std::fs::read(&dst);
    let _ = std::fs::remove_file(&dst);
    match (ok, out) {
        (true, Ok(b)) if is_jpeg(&b) => Ok(b),
        _ => Err(anyhow!("jpegtran could not cut the picture (install libjpeg-turbo's jpegtran)")),
    }
}

fn cjxl(input: &Path, extra: &[&str]) -> Result<Vec<u8>> {
    let out = tmp("out.jxl");
    let o = crate::paths::command("cjxl").arg(input).arg(&out).args(extra).arg("--quiet").output().context("JPEG XL needs libjxl's cjxl program")?;
    let bytes = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);
    if !o.status.success() {
        return Err(anyhow!("cjxl failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(bytes?)
}

/// The page's picture as its scan's own JPEG, when it has one: the whole JPEG, or the page's
/// part of it cut without decoding (jpegtran) for split or cropped pages. None when the page
/// is turned, shows its JPEG at another shape, or is larger than `max_side`.
pub fn original_jpeg(page: &Page, max_side: u32) -> Option<(Vec<u8>, u32, u32)> {
    // a turned page is no longer its original JPEG
    if page.angle.abs() >= crate::skew::MIN_ANGLE {
        return None;
    }
    let (bytes, part) = source_jpeg(&page.source)?;
    // the JPEG must be the page as shown: a PDF can show only part of its picture, or
    // place it on a larger page; then its pixels are used instead
    let same_shape = |w: u32, h: u32| {
        let (_, _, pw, ph) = crate::sources::part_px(w, h, &part);
        page.size.is_some_and(|(sw, sh)| {
            let (a, b) = (pw as f32 / ph.max(1) as f32, sw as f32 / sh.max(1) as f32);
            (a - b).abs() / b < 0.02
        })
    };
    let (w, h) = jpeg_size(&bytes).filter(|(w, h)| same_shape(*w, *h))?;
    // the page's part of the scan, then its crop inside that part
    let r = match &page.crop {
        Some(c) => BBox::new(part.x0 + c.x0 * part.w(), part.y0 + c.y0 * part.h(), part.x0 + c.x1 * part.w(), part.y0 + c.y1 * part.h()),
        None => part,
    };
    let (x, y, cw, ch) = crate::sources::part_px(w, h, &r);
    if cw.max(ch) > max_side.max(1) {
        return None;
    }
    let whole = x == 0 && y == 0 && cw == w && ch == h;
    let jpeg = if whole { bytes } else { jpeg_crop(&bytes, x, y, cw, ch).ok()? };
    let (jw, jh) = jpeg_size(&jpeg).unwrap_or((cw, ch));
    Some((jpeg, jw, jh))
}

/// Pixels as JPEG XL: losslessly, or at `quality`; `effort` 1 (fast) to 9 (smallest).
pub fn encode_pixels(img: &RgbImage, lossless: bool, quality: u8, effort: u8) -> Result<Vec<u8>> {
    let src = tmp("src.png");
    img.save(&src)?;
    let q = quality.clamp(50, 100).to_string();
    let e = effort.clamp(1, 9).to_string();
    let res = if lossless { cjxl(&src, &["-d", "0", "-e", &e]) } else { cjxl(&src, &["-q", &q, "-e", &e]) };
    let _ = std::fs::remove_file(&src);
    res
}

/// A page's picture as JPEG XL: the original JPEG repacked without loss when there is one
/// (and `repack` is on, and the picture isn't scaled down), else encoded from `load`'s pixels
/// — losslessly when `lossless`, else at `quality`. Returns the file, its size and how it was made.
pub fn page_to_jxl(page: &Page, load: &dyn Fn() -> Result<RgbImage>, lossless: bool, quality: u8, max_side: u32, effort: u8, repack: bool) -> Result<(Vec<u8>, u32, u32, JxlHow)> {
    if repack {
        if let Some((jpeg, w, h)) = original_jpeg(page, max_side) {
            let src = tmp("src.jpg");
            std::fs::write(&src, &jpeg)?;
            let res = cjxl(&src, &["--lossless_jpeg=1"]);
            let _ = std::fs::remove_file(&src);
            return Ok((res?, w, h, JxlHow::JpegTranscoded));
        }
    }
    let img = load()?;
    let (w, h) = img.dimensions();
    let s = (max_side as f32 / w.max(h) as f32).min(1.0);
    let img = if s < 1.0 { image::imageops::resize(&img, (w as f32 * s) as u32, (h as f32 * s) as u32, image::imageops::FilterType::Lanczos3) } else { img };
    let bytes = encode_pixels(&img, lossless, quality, effort)?;
    Ok((bytes, img.width(), img.height(), JxlHow::FromPixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_jpeg_page_is_repacked_without_loss() {
        if !cjxl_available() || crate::paths::command("jpegtran").arg("-v").stdin(std::process::Stdio::null()).output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("utsushi-jxl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = image::RgbImage::from_fn(640, 400, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        let jpg = dir.join("spread.jpg");
        img.save(&jpg).unwrap();
        // the right half of a spread, as "Split pages" makes it
        let mut page = Page::new(1, PageSource::Part { of: Box::new(PageSource::File(jpg.clone())), rect: BBox::new(0.5, 0.0, 1.0, 1.0), label: "right".into() });
        page.size = Some((320, 400));
        let load = || crate::sources::load_page(&page.source, 300);
        let (bytes, w, h, how) = page_to_jxl(&page, &load, false, 90, 4000, 7, true).unwrap();
        assert_eq!(how, JxlHow::JpegTranscoded);
        assert!(bytes.len() > 20);
        assert!((320..=336).contains(&w) && h == 400, "{w}x{h}");
        // a page shown at another shape than its JPEG is made from its pixels
        page.size = Some((400, 400));
        let (_, _, _, how) = page_to_jxl(&page, &load, false, 90, 4000, 7, true).unwrap();
        assert_eq!(how, JxlHow::FromPixels);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
