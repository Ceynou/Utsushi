//! Opening scans: picture files (PNG, JPEG, WebP, AVIF, JPEG XL, TIFF, BMP, GIF), ZIP/CBZ
//! archives of pictures, PDF files (each page rendered with Poppler's pdftoppm) and folders.

use crate::model::PageSource;
use anyhow::{anyhow, Context, Result};
use image::RgbImage;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "jpe", "webp", "avif", "jxl", "tif", "tiff", "bmp", "gif", "heic", "heif", "jp2", "pnm", "pgm", "ppm"];
pub const ALL_EXT: &[&str] = &["png", "jpg", "jpeg", "jpe", "webp", "avif", "jxl", "tif", "tiff", "bmp", "gif", "heic", "heif", "jp2", "pnm", "pgm", "ppm", "zip", "cbz", "pdf"];

fn ext_of(p: &str) -> String {
    Path::new(p).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_image_name(name: &str) -> bool {
    IMAGE_EXT.contains(&ext_of(name).as_str())
}

/// Compare names so that "page2" comes before "page10".
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then(ta.cmp(tb));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// Every page found in the given files and folders, in reading order.
pub fn import_paths(paths: &[PathBuf]) -> (Vec<PageSource>, Vec<String>) {
    let mut out = vec![];
    let mut problems = vec![];
    let mut paths = paths.to_vec();
    paths.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    for p in paths {
        if let Err(e) = import_one(&p, &mut out) {
            problems.push(format!("{}: {e}", p.display()));
        }
    }
    (out, problems)
}

fn import_one(p: &Path, out: &mut Vec<PageSource>) -> Result<()> {
    if p.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(p)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
        for e in entries {
            let name = e.to_string_lossy().to_string();
            if e.is_dir() || ALL_EXT.contains(&ext_of(&name).as_str()) {
                import_one(&e, out)?;
            }
        }
        return Ok(());
    }
    let name = p.to_string_lossy().to_string();
    match ext_of(&name).as_str() {
        "zip" | "cbz" => {
            let f = std::fs::File::open(p)?;
            let mut z = zip::ZipArchive::new(f)?;
            let mut names: Vec<String> = (0..z.len())
                .filter_map(|i| z.by_index(i).ok().filter(|e| e.is_file()).map(|e| e.name().to_string()))
                .filter(|n| is_image_name(n) && !n.starts_with("__MACOSX"))
                .collect();
            names.sort_by(|a, b| natural_cmp(a, b));
            if names.is_empty() {
                return Err(anyhow!("no pictures inside"));
            }
            out.extend(names.into_iter().map(|entry| PageSource::Zip { archive: p.to_path_buf(), entry }));
        }
        "pdf" => {
            let n = pdf_page_count(p)?;
            out.extend((1..=n).map(|page| PageSource::Pdf { file: p.to_path_buf(), page }));
        }
        e if IMAGE_EXT.contains(&e) => out.push(PageSource::File(p.to_path_buf())),
        _ => return Err(anyhow!("not a picture, ZIP or PDF")),
    }
    Ok(())
}

pub fn pdf_page_count(p: &Path) -> Result<u32> {
    let out = Command::new("pdfinfo").arg(p).output().context("pdfinfo (Poppler) is needed to open PDF files")?;
    let s = String::from_utf8_lossy(&out.stdout);
    s.lines()
        .find_map(|l| l.strip_prefix("Pages:").and_then(|v| v.trim().parse().ok()))
        .ok_or_else(|| anyhow!("could not read the number of pages"))
}

pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).unwrap_or_else(std::env::temp_dir);
    let d = base.join("utsushi");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn hash_str(s: &str) -> u64 {
    // FNV-1a: stable across runs, unlike the std hasher
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn is_jxl(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0x0A]) || bytes.starts_with(&[0, 0, 0, 0x0C, b'J', b'X', b'L', b' '])
}

pub fn decode(bytes: &[u8]) -> Result<image::DynamicImage> {
    if is_jxl(bytes) {
        let dec = jxl_oxide::integration::JxlDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| anyhow!("JPEG XL: {e}"))?;
        return image::DynamicImage::from_decoder(dec).map_err(|e| anyhow!("JPEG XL: {e}"));
    }
    match image::load_from_memory(bytes) {
        Ok(i) => Ok(i),
        Err(e) => decode_with_magick(bytes).map_err(|_| anyhow!("{e}")),
    }
}

/// Last resort for formats the built-in decoders don't read (HEIC, JPEG 2000…).
fn decode_with_magick(bytes: &[u8]) -> Result<image::DynamicImage> {
    use std::io::Write;
    let mut child = Command::new("magick").args(["-", "png:-"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    let data = bytes.to_vec();
    let t = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child.wait_with_output()?;
    let _ = t.join();
    Ok(image::load_from_memory(&out.stdout)?)
}

/// Read a page as an RGB picture.
pub fn load_page(src: &PageSource, pdf_dpi: u32) -> Result<RgbImage> {
    let img = match src {
        PageSource::File(p) => decode(&std::fs::read(p).with_context(|| p.display().to_string())?)?,
        PageSource::Zip { archive, entry } => {
            let f = std::fs::File::open(archive)?;
            let mut z = zip::ZipArchive::new(f)?;
            let mut e = z.by_name(entry)?;
            let mut buf = Vec::with_capacity(e.size() as usize);
            e.read_to_end(&mut buf)?;
            decode(&buf)?
        }
        PageSource::Pdf { file, page } => {
            let key = format!("{}#{}#{}#{:?}", file.display(), page, pdf_dpi, std::fs::metadata(file).and_then(|m| m.modified()).ok());
            let out = cache_dir().join(format!("pdf-{:016x}.png", hash_str(&key)));
            if !out.exists() {
                render_pdf_page(file, *page, pdf_dpi, &out)?;
            }
            image::open(&out)?
        }
        PageSource::Sample(n) => image::DynamicImage::ImageRgb8(crate::sample::sample_page(*n)),
        PageSource::Part { of, rect, .. } => {
            let whole = load_page(of, pdf_dpi)?;
            return Ok(crop_part(&whole, rect));
        }
    };
    Ok(img.to_rgb8())
}

/// A page as it goes into the book as a picture: cropped when the person cropped it.
pub fn load_picture(page: &crate::model::Page, pdf_dpi: u32) -> Result<RgbImage> {
    let img = load_page(&page.source, pdf_dpi)?;
    Ok(match &page.crop {
        Some(r) => crop_part(&img, r),
        None => img,
    })
}

/// Where the printed picture lies on a scan (0..1): everything that differs from the colour
/// of the scan's edges, with a little room. None when the whole page is used.
pub fn trim_bounds(img: &RgbImage) -> Option<crate::model::BBox> {
    let (w, h) = img.dimensions();
    if w < 20 || h < 20 {
        return None;
    }
    let luma = |x: u32, y: u32| {
        let p = img.get_pixel(x, y).0;
        (p[0] as i32 * 3 + p[1] as i32 * 6 + p[2] as i32) / 10
    };
    let mut border: Vec<i32> = (0..w).step_by(4).flat_map(|x| [luma(x, 0), luma(x, h - 1)]).chain((0..h).step_by(4).flat_map(|y| [luma(0, y), luma(w - 1, y)])).collect();
    border.sort();
    let bg = border[border.len() / 2];
    let differs = |x: u32, y: u32| (luma(x, y) - bg).abs() > 40;
    let step = (w.max(h) / 800).max(1);
    let col_ink = |x: u32| (0..h).step_by(step as usize).filter(|&y| differs(x, y)).count() as f32 / (h / step) as f32;
    let row_ink = |y: u32| (0..w).step_by(step as usize).filter(|&x| differs(x, y)).count() as f32 / (w / step) as f32;
    let min = 0.004;
    let x0 = (0..w).step_by(step as usize).find(|&x| col_ink(x) > min)?;
    let x1 = (0..w).rev().step_by(step as usize).find(|&x| col_ink(x) > min)?;
    let y0 = (0..h).step_by(step as usize).find(|&y| row_ink(y) > min)?;
    let y1 = (0..h).rev().step_by(step as usize).find(|&y| row_ink(y) > min)?;
    let pad = 0.006;
    let r = crate::model::BBox::new((x0 as f32 / w as f32 - pad).max(0.0), (y0 as f32 / h as f32 - pad).max(0.0), (x1 as f32 / w as f32 + pad).min(1.0), (y1 as f32 / h as f32 + pad).min(1.0));
    (r.w() < 0.98 || r.h() < 0.98).then_some(r).filter(|r| r.w() > 0.2 && r.h() > 0.2)
}

/// The pixels of a page part (`rect` is 0..1 of the whole scan), in whole-scan pixels.
pub fn part_px(w: u32, h: u32, rect: &crate::model::BBox) -> (u32, u32, u32, u32) {
    let x0 = ((rect.x0.clamp(0.0, 1.0) * w as f32).round() as u32).min(w.saturating_sub(1));
    let y0 = ((rect.y0.clamp(0.0, 1.0) * h as f32).round() as u32).min(h.saturating_sub(1));
    let x1 = ((rect.x1.clamp(0.0, 1.0) * w as f32).round() as u32).clamp(x0 + 1, w.max(x0 + 1));
    let y1 = ((rect.y1.clamp(0.0, 1.0) * h as f32).round() as u32).clamp(y0 + 1, h.max(y0 + 1));
    (x0, y0, (x1 - x0).min(w - x0).max(1), (y1 - y0).min(h - y0).max(1))
}

pub fn crop_part(whole: &RgbImage, rect: &crate::model::BBox) -> RgbImage {
    let (x, y, w, h) = part_px(whole.width(), whole.height(), rect);
    image::imageops::crop_imm(whole, x, y, w, h).to_image()
}

/// Render into a private file, then rename it into place: the window and the reader may
/// ask for the same page at the same time and must never see a half-written picture.
fn render_pdf_page(file: &Path, page: u32, dpi: u32, out: &Path) -> Result<()> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = out.with_file_name(format!("part-{}-{}-{}.png", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst), out.file_name().unwrap().to_string_lossy()));
    render_pdf_page_to(file, page, dpi, &tmp)?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}

fn render_pdf_page_to(file: &Path, page: u32, dpi: u32, out: &Path) -> Result<()> {
    let prefix = out.with_extension("");
    let st = Command::new("pdftoppm")
        .args(["-f", &page.to_string(), "-l", &page.to_string(), "-r", &dpi.to_string(), "-png", "-singlefile"])
        .arg(file)
        .arg(&prefix)
        .status();
    if matches!(st, Ok(s) if s.success()) && out.exists() {
        return Ok(());
    }
    let st = Command::new("magick").args(["-density", &dpi.to_string()]).arg(format!("{}[{}]", file.display(), page - 1)).arg(out).status();
    if matches!(st, Ok(s) if s.success()) && out.exists() {
        return Ok(());
    }
    Err(anyhow!("could not render PDF page {page} (install Poppler's pdftoppm)"))
}
