//! EPUB 3 in the layout Japanese publishers use (the 電書協 / EBPAJ guide): item/standard.opf,
//! navigation-documents.xhtml, toc.ncx, style/book-style.css, xhtml/p-cover, p-titlepage,
//! p-toc, p-001…, picture pages and p-colophon; vertical right-to-left with ruby and 縦中横.

use crate::model::*;
use crate::structure::{Block, Book};
use anyhow::Result;
use image::RgbImage;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;

pub struct Written {
    pub files: usize,
    pub chapters: usize,
    pub pictures: usize,
    pub bytes: u64,
    /// JPEG XL pictures repacked from their original JPEG without loss.
    pub jxl_transcoded: usize,
}

/// Text for the package, contents and navigation files. Many readers (ttsu among them) read
/// those with an XML parser that turns text made only of a number ("15") into a number,
/// and then fail on it ("t.replace is not a function"): such text is written with
/// full-width digits (１５), which every reader keeps as text.
pub fn meta_text(s: &str) -> String {
    let t = s.trim();
    let numeric = !t.is_empty() && (t.parse::<f64>().is_ok() || t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E' | 'x' | 'X')) && t.chars().any(|c| c.is_ascii_digit()) && !t.chars().any(|c| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E' | 'x' | 'X')));
    if !numeric && !matches!(t, "true" | "false") {
        return esc(s);
    }
    let wide: String = s
        .chars()
        .map(|c| match c {
            '!'..='~' => char::from_u32(c as u32 + 0xFEE0).unwrap_or(c),
            o => o,
        })
        .collect();
    esc(&wide)
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Plain text → XHTML, with 縦中横 for short runs of half-width digits/letters and !?.
fn inline_text(s: &str, tcy: bool) -> String {
    if !tcy {
        // half-width ! and ? in Japanese text become full-width, so a vertical book never
        // lays them sideways; after an English word they stay as they are
        let chars: Vec<char> = s.chars().collect();
        let mut t = String::new();
        for (k, &c) in chars.iter().enumerate() {
            let mut back = k;
            while back > 0 && matches!(chars[back - 1], '!' | '?') {
                back -= 1;
            }
            let english = back > 0 && chars[back - 1].is_ascii_alphanumeric();
            t.push(match c {
                '!' if !english => '！',
                '?' if !english => '？',
                o => o,
            });
        }
        return esc(&t);
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphanumeric() {
            let mut j = i;
            while j < chars.len() && chars[j].is_ascii_alphanumeric() {
                j += 1;
            }
            let run: String = chars[i..j].iter().collect();
            let n = j - i;
            // part of a longer code (ISBN, a date written 2025-01-01, a URL): leave it lying
            let joined = |k: Option<&char>| k.is_some_and(|c| c.is_ascii_graphic());
            let in_code = joined(if i > 0 { chars.get(i - 1) } else { None }) || joined(chars.get(j));
            if !in_code && (n == 2 || (n == 1 && c.is_ascii_digit())) {
                out.push_str(&format!("<span class=\"tcy\">{}</span>", esc(&run)));
            } else {
                out.push_str(&esc(&run));
            }
            i = j;
            continue;
        }
        // ! and ?: a pair (!? !! ??) shares one square (縦中横); a lone mark or a longer run
        // is set full-width and explicitly upright, since many vertical EPUB readers turn a
        // half-width ! or ? sideways
        let bang = |c: char| matches!(c, '!' | '?' | '！' | '？');
        if bang(c) {
            let mut j = i;
            while j < chars.len() && bang(chars[j]) {
                j += 1;
            }
            let half = |c: char| match c {
                '！' => '!',
                '？' => '?',
                o => o,
            };
            let full = |c: char| match c {
                '!' => '！',
                '?' => '？',
                o => o,
            };
            if j - i == 2 {
                out.push_str(&format!("<span class=\"tcy\">{}{}</span>", half(c), half(chars[i + 1])));
            } else {
                for &m in &chars[i..j] {
                    out.push_str(&format!("<span class=\"upright\">{}</span>", full(m)));
                }
            }
            i = j;
            continue;
        }
        out.push_str(&esc(&c.to_string()));
        i += 1;
    }
    out
}

/// Ruby notation → XHTML. A reading split with "・" or spaces into one part per base
/// character becomes per-character (mono) ruby, as in the example books.
pub fn inline(text: &str, tcy: bool) -> String {
    let mut out = String::new();
    for seg in parse_ruby(text) {
        match seg {
            Seg::Text(t) => out.push_str(&inline_text(&t, tcy)),
            Seg::Emphasis { text, style } => {
                if let EmphasisStyle::Class(n) = style {
                    if n.is_apart() {
                        // each character on its own: ！？ stay two upright marks
                        for c in text.chars() {
                            out.push_str(&inline_text(&c.to_string(), tcy));
                        }
                        continue;
                    }
                }
                let content = inline_text(&text, tcy);
                if let EmphasisStyle::Class(n) = style {
                    out.push_str(&format!("<span class=\"{}\">{content}</span>", n.as_str()));
                } else if matches!(style, EmphasisStyle::Custom(_)) {
                    let value = esc(&style.css_value());
                    out.push_str(&format!("<span class=\"em-custom\" style=\"-epub-text-emphasis-style: {value}; -webkit-text-emphasis-style: {value}; text-emphasis-style: {value}; text-emphasis-position: over right;\">{content}</span>"));
                } else {
                    out.push_str(&format!("<span class=\"{}\">{content}</span>", style.css_class()));
                }
            }
            Seg::Ruby { base, reading } => {
                let parts: Vec<&str> = reading.split(['・', ' ', '　', '.']).filter(|p| !p.is_empty()).collect();
                let bc: Vec<char> = base.chars().collect();
                out.push_str("<ruby>");
                if parts.len() > 1 && parts.len() == bc.len() {
                    for (c, r) in bc.iter().zip(parts) {
                        out.push_str(&format!("{}<rt>{}</rt>", esc(&c.to_string()), esc(r)));
                    }
                } else {
                    out.push_str(&format!("{}<rt>{}</rt>", esc(&base), esc(&reading)));
                }
                out.push_str("</ruby>");
            }
        }
    }
    out
}

fn xhtml(title: &str, body_class: &str, vertical: bool, body: &str, viewport: Option<(u32, u32)>) -> String {
    let vp = viewport.map(|(w, h)| format!("<meta name=\"viewport\" content=\"width={w}, height={h}\"/>\n")).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"ja\" class=\"{}\">\n<head>\n<meta charset=\"UTF-8\"/>\n{vp}<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"../style/book-style.css\"/>\n</head>\n<body class=\"{body_class}\">\n<div class=\"main\">\n\n{body}\n</div>\n</body>\n</html>\n",
        if vertical { "vrtl" } else { "hltr" },
        meta_text(title)
    )
}

/// The stylesheet that comes with Utsushi (also in the source as `book-style.css`): every
/// book is written with it unless the book names its own stylesheet file.
pub const BASE_CSS: &str = include_str!("book-style.css");

/// A paragraph as the person chose to write its indent, ruby and emphasis: (class, text).
pub fn paragraph(info: &BookInfo, text: &str) -> (&'static str, String) {
    let mut t = strip_marks(info, text);
    let indented = t.starts_with('　');
    if indented && info.indent_style != IndentStyle::Space {
        t = t.trim_start_matches('　').to_string();
    }
    let class = if indented && info.indent_style == IndentStyle::Css { " class=\"indent\"" } else { "" };
    (class, t)
}

/// Drop ruby or emphasis notation the person doesn't want in the book.
pub fn strip_marks(info: &BookInfo, text: &str) -> String {
    if info.keep_ruby && info.keep_emphasis {
        return text.to_string();
    }
    let mut a = Annotated::parse(text);
    if !info.keep_ruby {
        a.ruby.clear();
    }
    if !info.keep_emphasis {
        // style classes are the person's own styling, not emphasis marks: they stay
        a.emph.retain(|e| e.style.is_class());
    }
    a.render()
}

/// Additional editable Dublin Core fields, with standard roles for people and organisations.
fn extra_metadata_xml(info: &BookInfo) -> String {
    let mut meta = String::new();
    for (i, field) in info.extra_metadata.iter().enumerate() {
        if field.value.trim().is_empty() {
            continue;
        }
        let id = format!("extra{:02}", i + 1);
        let tag = field.property.tag();
        meta.push_str(&format!("\n<dc:{tag} id=\"{id}\">{}</dc:{tag}>\n", meta_text(&field.value)));
        if field.property.takes_role() && !field.role.trim().is_empty() {
            meta.push_str(&format!("<meta refines=\"#{id}\" property=\"role\" scheme=\"marc:relators\">{}</meta>\n", esc(field.role.trim())));
        }
    }
    meta
}

/// The stylesheet the book uses: its own file when it names one that can be read, else the
/// one that comes with Utsushi.
pub fn base_stylesheet(info: &BookInfo) -> Result<String, String> {
    if info.stylesheet.trim().is_empty() {
        return Ok(BASE_CSS.to_string());
    }
    std::fs::read_to_string(info.stylesheet.trim()).map_err(|e| format!("{}: {e}", info.stylesheet.trim()))
}

fn css(info: &BookInfo) -> String {
    let mut s = match base_stylesheet(info) {
        Ok(s) => s,
        Err(e) => format!("/* the book's stylesheet could not be read ({e}): Utsushi's own is used */\n{BASE_CSS}"),
    };
    s.push_str(&format!("\n/* chosen in Utsushi */\nbody {{ line-height: {:.2}; }}\np.indent {{ text-indent: 1em; }}\n", info.line_height.clamp(1.2, 2.5)));
    if info.para_spacing == ParaSpacing::Small {
        s.push_str("p + p { margin-block-start: 0.5em; -webkit-margin-before: 0.5em; }\n");
    }
    if !info.custom_css.trim().is_empty() {
        // Like the per-book customization area in the sample publisher stylesheets:
        // user rules come last, so they can deliberately override the safe defaults.
        s.push_str("\n/* Custom book styling (edited in Utsushi) */\n");
        s.push_str(info.custom_css.trim());
        s.push('\n');
    }
    s
}

/// A box of a page as a picture of its ink alone (dark ink, see-through paper), trimmed to
/// the ink, as PNG with its width and height in page pixels.
/// `img` is the page as it goes into the book (`load_picture`, possibly cropped).
pub fn line_picture(img: &RgbImage, page: &Page, b: &BBox) -> Option<(Vec<u8>, f32, f32)> {
    let crop = page.crop.unwrap_or(BBox::new(0.0, 0.0, 1.0, 1.0));
    let (pw, _) = page.size.map(|(w, h)| (w as f32, h as f32)).unwrap_or((img.width() as f32 / crop.w().max(0.01), img.height() as f32 / crop.h().max(0.01)));
    // pixels of the whole page, and where the picture starts on it
    let full_w = img.width() as f32 / crop.w().max(0.01);
    let full_h = img.height() as f32 / crop.h().max(0.01);
    let scale = full_w / pw.max(1.0);
    let (ox, oy) = (crop.x0 * full_w, crop.y0 * full_h);
    let x0 = ((b.x0 * scale - ox).floor().max(0.0) as u32).min(img.width().saturating_sub(1));
    let y0 = ((b.y0 * scale - oy).floor().max(0.0) as u32).min(img.height().saturating_sub(1));
    let x1 = ((b.x1 * scale - ox).ceil().max(0.0) as u32).min(img.width());
    let y1 = ((b.y1 * scale - oy).ceil().max(0.0) as u32).min(img.height());
    if x1 <= x0 + 1 || y1 <= y0 + 1 {
        return None;
    }
    let part = image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image();
    let mut lum: Vec<u8> = part.pixels().map(|p| ((p.0[0] as u32 * 3 + p.0[1] as u32 * 6 + p.0[2] as u32) / 10) as u8).collect();
    let mut sorted = lum.clone();
    sorted.sort_unstable();
    let paper = sorted[sorted.len() * 9 / 10] as f32;
    let ink = (sorted[sorted.len() / 50] as f32).min(paper - 30.0);
    for l in lum.iter_mut() {
        *l = (((paper - *l as f32) / (paper - ink).max(1.0)).clamp(0.0, 1.0) * 255.0) as u8;
    }
    let (w, h) = part.dimensions();
    // trim the clear paper around the ink, keeping a pixel of room
    let inked = |x: u32, y: u32| lum[(y * w + x) as usize] > 60;
    let xs: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| inked(x, y))).collect();
    let ys: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| inked(x, y))).collect();
    let (tx0, tx1) = (xs.first().copied().unwrap_or(0).saturating_sub(1), (xs.last().copied().unwrap_or(w - 1) + 2).min(w));
    let (ty0, ty1) = (ys.first().copied().unwrap_or(0).saturating_sub(1), (ys.last().copied().unwrap_or(h - 1) + 2).min(h));
    let (tw, th) = (tx1 - tx0, ty1 - ty0);
    let rgba = image::RgbaImage::from_fn(tw, th, |x, y| image::Rgba([0, 0, 0, lum[((y + ty0) * w + x + tx0) as usize]]));
    let mut out = std::io::Cursor::new(Vec::new());
    rgba.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some((out.into_inner(), tw as f32 / scale, th as f32 / scale))
}

/// A picture file the person chose for a box, ready for the book: its bytes, its file
/// extension and its width ÷ height (None for SVG). Formats EPUB readers know (PNG, JPEG, GIF,
/// WebP, SVG) are kept as they are; others become PNG.
pub fn chosen_picture(path: &str) -> Result<(Vec<u8>, &'static str, Option<f32>), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if path.to_lowercase().ends_with(".svg") {
        return Ok((bytes, "svg", None));
    }
    let fmt = image::guess_format(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let img = image::load_from_memory_with_format(&bytes, fmt).map_err(|e| format!("{path}: {e}"))?;
    let ratio = Some(img.width() as f32 / img.height().max(1) as f32);
    let ext = match fmt {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Gif => "gif",
        image::ImageFormat::WebP => "webp",
        _ => {
            let mut out = std::io::Cursor::new(Vec::new());
            img.to_rgba8().write_to(&mut out, image::ImageFormat::Png).map_err(|e| format!("{path}: {e}"))?;
            return Ok((out.into_inner(), "png", ratio));
        }
    };
    Ok((bytes, ext, ratio))
}

fn svg_page(img: &str, w: u32, h: u32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"100%\" height=\"100%\" viewBox=\"0 0 {w} {h}\">\n<image width=\"{w}\" height=\"{h}\" xlink:href=\"../image/{img}\"/>\n</svg>\n"
    )
}

fn new_uuid() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let mut x = t as u64 ^ 0x9E37_79B9_7F4A_7C15 ^ std::process::id() as u64;
    let mut b = [0u8; 16];
    for v in b.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *v = x as u8;
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|v| format!("{v:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

const FIXED_CENTER: &str = "rendition:layout-pre-paginated rendition:spread-none rendition:page-spread-center";

struct Doc {
    id: String,
    href: String,
    body: String,
    props: &'static str,
}

pub fn write(pr: &Project, book: &Book, out: &Path, load: &dyn Fn(usize) -> Result<RgbImage>, progress: &dyn Fn(String)) -> Result<Written> {
    let info = &pr.info;
    // every picture of a page goes through here: JPEG (or PNG when lossless), or JPEG XL
    let transcoded = std::cell::Cell::new(0usize);
    // every page picture in the book's chosen format; `name` ends in .jpg and gets the real one
    let encode = |i: usize, name: &str| -> Result<(Vec<u8>, u32, u32, String)> {
        let e = crate::pictures::encode_page(info, &pr.pages[i], &|| load(i))?;
        if e.kept {
            transcoded.set(transcoded.get() + 1);
        }
        let name = format!("{}.{}", name.strip_suffix(".jpg").unwrap_or(name), e.ext);
        Ok((e.bytes, e.w, e.h, name))
    };
    let v = info.vertical;
    let title = if info.title.trim().is_empty() { "無題".to_string() } else { info.title.trim().to_string() };
    let tcy = info.auto_tcy && v;
    let mut docs: Vec<Doc> = vec![];
    let mut images: Vec<(String, Vec<u8>)> = vec![];
    let mut nav: Vec<(String, String)> = vec![];
    let spread = |i: usize| if !v { "" } else if i % 2 == 0 { "page-spread-right" } else { "page-spread-left" };

    // cover
    let mut cover_name: Option<String> = None;
    if let Some(ci) = book.cover {
        progress("Preparing the cover".into());
        let (bytes, w, h, name) = encode(ci, "cover.jpg")?;
        images.push((name.clone(), bytes));
        docs.push(Doc { id: "p-cover".into(), href: "xhtml/p-cover.xhtml".into(), body: xhtml(&title, "p-cover", v, &svg_page(&name, w, h), Some((w, h))), props: FIXED_CENTER });
        cover_name = Some(name);
        nav.push(("表紙".into(), "xhtml/p-cover.xhtml".into()));
    }
    // a page that is only a picture of a scanned page
    let picture = |images: &mut Vec<(String, Vec<u8>)>, page: usize, id: String, name: String, title_attr: Option<(&str, &str)>, props: &'static str| -> Result<Doc> {
        let (bytes, w, h, name) = encode(page, &name)?;
        images.push((name.clone(), bytes));
        let mut body = xhtml(&title, "p-image", v, &svg_page(&name, w, h), Some((w, h)));
        if let Some((anchor, t)) = title_attr {
            body = body.replacen("<div class=\"main\">", &format!("<div class=\"main\" id=\"{anchor}\" title=\"{}\">", esc(t)), 1);
        }
        Ok(Doc { id: id.clone(), href: format!("xhtml/{id}.xhtml"), body, props })
    };
    // colour frontispieces (口絵)
    for (k, &pi) in book.frontis.iter().enumerate() {
        progress(format!("Adding colour page {}", k + 1));
        docs.push(picture(&mut images, pi, format!("p-fmatter-{:03}", k + 1), format!("kuchie-{:03}.jpg", k + 1), None, FIXED_CENTER)?);
    }
    // title page
    let side = |left: bool| if !v { "" } else if left { "page-spread-left" } else { "page-spread-right" };
    if let Some(tp) = book.title_page {
        progress("Adding the title page".into());
        let mut d = picture(&mut images, tp, "p-titlepage".into(), "titlepage.jpg".into(), None, FIXED_CENTER)?;
        d.body = d.body.replace("<body class=\"p-image\">", "<body class=\"p-titlepage\">");
        docs.push(d);
    } else if info.make_titlepage {
        let mut body = format!("<div class=\"book-title gfont\">\n<p>{}</p>\n</div>\n", inline(&title, tcy));
        if !info.author.is_empty() {
            body.push_str(&format!("<div class=\"author\">\n<p>{}</p>\n</div>\n", esc(&info.author)));
        }
        if !info.label.trim().is_empty() {
            body.push_str(&format!("<div class=\"label gfont\">\n<p>{}</p>\n</div>\n", esc(info.label.trim())));
        }
        docs.push(Doc { id: "p-titlepage".into(), href: "xhtml/p-titlepage.xhtml".into(), body: xhtml(&title, "p-titlepage", v, &body, None), props: side(true) });
    }
    // notice (注意書き)
    if info.make_caution && !info.caution_text.trim().is_empty() {
        let body: String = info.caution_text.lines().map(|l| if l.trim().is_empty() { "<p><br/></p>\n".to_string() } else { format!("<p>{}</p>\n", inline(l.trim(), tcy)) }).collect();
        docs.push(Doc { id: "p-caution".into(), href: "xhtml/p-caution.xhtml".into(), body: xhtml(&title, "p-caution", v, &body, None), props: "" });
    }
    // chapters (filled first so the contents page can link them)
    let mut chapter_docs: Vec<Doc> = vec![];
    let mut toc_entries: Vec<(String, String)> = vec![];
    let mut text_n = 0;
    let mut toc_n = 0;
    let mut pic_n = 0;
    let mut line_pic_n = 0;
    let mut opener_n = 0;
    // credits and notes before the story: kept line by line, as on the page
    if !book.front_text.is_empty() {
        text_n += 1;
        let id = format!("p-{:03}", text_n);
        let mut body = String::from("<p><br/></p>\n<p><br/></p>\n");
        for l in &book.front_text {
            if l.trim().is_empty() {
                body.push_str("<p><br/></p>\n");
            } else {
                body.push_str(&format!("<p>{}</p>\n", inline(l, tcy)));
            }
        }
        chapter_docs.push(Doc { id: id.clone(), href: format!("xhtml/{id}.xhtml"), body: xhtml(&title, "p-text", v, &body, None), props: "" });
    }
    for ch in &book.chapters {
        let mut body = String::new();
        let mut entry_done = false;
        let flush_text = |body: &mut String, text_n: &mut usize, chapter_docs: &mut Vec<Doc>| {
            if body.trim().is_empty() {
                body.clear();
                return;
            }
            *text_n += 1;
            let id = format!("p-{:03}", text_n);
            chapter_docs.push(Doc { id: id.clone(), href: format!("xhtml/{id}.xhtml"), body: xhtml(&title, "p-text", v, body, None), props: "" });
            body.clear();
        };
        for b in &ch.blocks {
            match b {
                Block::Heading { level, text, .. } => {
                    if *level == 1 {
                        toc_n += 1;
                        let anchor = format!("toc-{:03}", toc_n);
                        if !body.trim().is_empty() && body.contains("<h") {
                            // a second title line belongs to the same heading
                            body.push_str(&format!("<h1 class=\"midashi-1\">{}</h1>\n", inline(text, tcy)));
                            toc_n -= 1;
                            continue;
                        }
                        flush_text(&mut body, &mut text_n, &mut chapter_docs);
                        let file = format!("xhtml/p-{:03}.xhtml", text_n + 1);
                        if !ch.title.is_empty() && !entry_done {
                            entry_done = true;
                            toc_entries.push((ch.title.clone(), format!("{file}#{anchor}")));
                        }
                        body.push_str(&format!("<p><br/></p>\n<div class=\"start-3em\">\n<h1 class=\"midashi-1\" id=\"{anchor}\">{}</h1>\n</div>\n<p><br/></p>\n", inline(text, tcy)));
                    } else {
                        body.push_str(&format!("<p><br/></p>\n<div class=\"start-2em\">\n<h2 class=\"midashi-2\">{}</h2>\n</div>\n", inline(text, tcy)));
                    }
                }
                Block::Para { text, .. } => {
                    let (class, t) = paragraph(info, text);
                    if info.para_spacing == ParaSpacing::Line && body.trim_end().ends_with("</p>") && !body.trim_end().ends_with("<br/></p>") {
                        body.push_str("<p><br/></p>\n");
                    }
                    body.push_str(&format!("<p{class}>{}</p>\n", inline(&t, tcy)));
                }
                Block::Blank => body.push_str("<p><br/></p>\n"),
                Block::Placed { text, indent, end, .. } => {
                    let t = strip_marks(info, text);
                    let class = if *end { "align-end".to_string() } else { format!("start-{}em", (*indent).clamp(1, 10)) };
                    body.push_str(&format!("<div class=\"{class}\">\n<p>{}</p>\n</div>\n", inline(&t, tcy)));
                }
                Block::Opener { page } => {
                    flush_text(&mut body, &mut text_n, &mut chapter_docs);
                    opener_n += 1;
                    toc_n += 1;
                    progress(format!("Adding chapter picture {opener_n}"));
                    let anchor = format!("toc-{:03}", toc_n);
                    let id = format!("p-tobira-{:03}", opener_n);
                    let t = if ch.title.is_empty() { format!("{opener_n}") } else { ch.title.clone() };
                    let props = if v { "rendition:layout-pre-paginated page-spread-left" } else { "rendition:layout-pre-paginated page-spread-right" };
                    let d = picture(&mut images, *page, id, format!("tobira-{:03}.jpg", opener_n), Some((&anchor, &t)), props)?;
                    if !ch.title.is_empty() && !entry_done {
                        entry_done = true;
                        toc_entries.push((ch.title.clone(), format!("{}#{anchor}", d.href)));
                    }
                    chapter_docs.push(d);
                }
                Block::LinePicture { page, bbox, em, alt, indent, file, size } => {
                    line_pic_n += 1;
                    let scan = load(*page).ok().and_then(|img| line_picture(&img, &pr.pages[*page], bbox));
                    let chosen = file.as_ref().and_then(|f| match chosen_picture(f) {
                        Ok(c) => Some(c),
                        Err(e) => {
                            progress(format!("Couldn't use the chosen picture ({e}); the scan's picture is used"));
                            None
                        }
                    });
                    let pic = match chosen {
                        // the person's picture, fitted into the size of the ink (or the box) on the page
                        Some((bytes, ext, ratio)) => {
                            let (bw, bh) = scan.as_ref().map(|s| (s.1, s.2)).unwrap_or((bbox.w(), bbox.h()));
                            let (w, h) = match ratio {
                                Some(r) if r > 0.0 => {
                                    if r > bw / bh.max(0.01) {
                                        (bw, bw / r)
                                    } else {
                                        (bh * r, bh)
                                    }
                                }
                                _ => (bw, bh),
                            };
                            Some((bytes, ext, w, h))
                        }
                        None => scan.map(|(b, w, h)| (b, "png", w, h)),
                    };
                    match pic {
                        Some((bytes, ext, pw, ph)) => {
                            let name = format!("line-{:03}.{ext}", line_pic_n);
                            images.push((name.clone(), bytes));
                            let (wem, hem) = (pw / em, ph / em);
                            let (class, style) = match size {
                                PictureSize::Box => ("line-picture", format!(" style=\"width: {wem:.2}em; height: {hem:.2}em;\"")),
                                PictureSize::Em(n) => {
                                    let k = n.max(0.1) / wem.max(hem).max(0.01);
                                    ("line-picture", format!(" style=\"width: {:.2}em; height: {:.2}em;\"", wem * k, hem * k))
                                }
                                PictureSize::Own => ("line-picture own-size", String::new()),
                            };
                            let img = format!("<img class=\"{class}\" src=\"../image/{name}\" alt=\"{}\"{style}/>", esc(alt));
                            if *indent > 0 {
                                body.push_str(&format!("<div class=\"start-{}em\">\n<p>{img}</p>\n</div>\n", (*indent).clamp(1, 10)));
                            } else {
                                body.push_str(&format!("<p class=\"line-picture\">{img}</p>\n"));
                            }
                        }
                        // the scan can't be read: the text stands in for the picture
                        None => body.push_str(&format!("<p class=\"line-picture\">{}</p>\n", inline(alt, tcy))),
                    }
                }
                Block::Image { page } => {
                    flush_text(&mut body, &mut text_n, &mut chapter_docs);
                    pic_n += 1;
                    progress(format!("Adding picture {pic_n}"));
                    let (bytes, w, h, name) = encode(*page, &format!("i-{:03}.jpg", pic_n))?;
                    images.push((name.clone(), bytes));
                    let id = format!("p-image-{:03}", pic_n);
                    let props = if w > h { FIXED_CENTER } else { "rendition:layout-pre-paginated" };
                    chapter_docs.push(Doc { id: id.clone(), href: format!("xhtml/{id}.xhtml"), body: xhtml(&title, "p-image", v, &svg_page(&name, w, h), Some((w, h))), props });
                }
            }
        }
        flush_text(&mut body, &mut text_n, &mut chapter_docs);
    }
    // contents page
    if info.make_toc && !toc_entries.is_empty() {
        let mut body = String::from("<p><br/></p>\n<div class=\"start-2em\">\n<p class=\"font-1em20 bold\">目　次</p>\n</div>\n<p><br/></p>\n<div class=\"start-3em h-indent-1em\">\n");
        for (t, href) in &toc_entries {
            body.push_str(&format!("<p><a href=\"{}\">{}</a></p>\n", esc(href.trim_start_matches("xhtml/")), inline(t, tcy)));
        }
        body.push_str("</div>\n");
        docs.push(Doc { id: "p-toc".into(), href: "xhtml/p-toc.xhtml".into(), body: xhtml(&title, "p-toc", v, &body, None), props: "" });
        nav.push(("目次".into(), "xhtml/p-toc.xhtml".into()));
    }
    nav.extend(toc_entries.iter().cloned());
    if toc_entries.is_empty() {
        if let Some(d) = chapter_docs.iter().find(|d| d.id.starts_with("p-0")) {
            nav.push(("本文".into(), d.href.clone()));
        }
    }
    docs.extend(chapter_docs);
    // full jackets and wide spreads (全面カバー)
    for (k, &pi) in book.jackets.iter().enumerate() {
        progress(format!("Adding jacket {}", k + 1));
        docs.push(picture(&mut images, pi, format!("p-allcover-{:03}", k + 1), format!("allcover-{:03}.jpg", k + 1), None, FIXED_CENTER)?);
    }
    // colophon (奥付), laid out as the example books do
    {
        let mut body = format!("<div class=\"book-title gfont\">\n<p>{}</p>\n</div>\n", inline(&title, tcy));
        let div = |class: &str, lines: &[String]| -> String {
            let ls: Vec<&String> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
            if ls.is_empty() {
                return String::new();
            }
            format!("<div class=\"{class}\">\n{}</div>\n", ls.iter().map(|l| format!("<p>{}</p>\n", esc(l.trim()))).collect::<String>())
        };
        body.push_str(&div("author", &[info.author.clone()]));
        body.push_str(&div("label", &[info.label.clone()]));
        body.push_str(&div("release-date", &[if info.release_date.trim().is_empty() { String::new() } else { format!("{}　発行", info.release_date.trim()) }]));
        body.push_str(&div("copyright", &[info.copyright.clone()]));
        if !info.original_edition.trim().is_empty() {
            body.push_str(&div("original-books", &["本電子書籍は下記にもとづいて制作しました".to_string(), info.original_edition.clone()]));
        }
        body.push_str(&div(
            "publisher-data",
            &[
                if info.publish_person.trim().is_empty() { String::new() } else { format!("発行者　{}", info.publish_person.trim()) },
                if info.publisher.trim().is_empty() { String::new() } else { format!("発行　{}", info.publisher.trim()) },
            ],
        ));
        // the scanned colophon's lines, minus what the details above already say
        let said: Vec<String> = [&info.author, &info.publisher, &info.publish_person, &info.copyright, &info.original_edition, &info.label, &title]
            .iter()
            .map(|s| s.chars().filter(|c| !c.is_whitespace()).collect::<String>())
            .filter(|s| s.chars().count() >= 2)
            .collect();
        let rest: Vec<&String> = book
            .colophon
            .iter()
            .filter(|l| {
                let n: String = plain_text(l).chars().filter(|c| !c.is_whitespace()).collect();
                !n.is_empty() && !said.iter().any(|s| n.contains(s.as_str()) || s.contains(n.as_str()))
            })
            .collect();
        if !rest.is_empty() {
            body.push_str("<div class=\"font-0em90\">\n<p><br/></p>\n");
            for l in rest {
                body.push_str(&format!("<p>{}</p>\n", inline(l, tcy)));
            }
            body.push_str("</div>\n");
        }
        if !info.colophon_note.trim().is_empty() {
            body.push_str("<div class=\"font-0em90\">\n<p><br/></p>\n");
            for l in info.colophon_note.lines() {
                body.push_str(&format!("<p>{}</p>\n", inline(l, tcy)));
            }
            body.push_str("</div>\n");
        }
        docs.push(Doc { id: "p-colophon".into(), href: "xhtml/p-colophon.xhtml".into(), body: xhtml(&title, "p-colophon", v, &body, None), props: side(true) });
        nav.push(("奥付".into(), "xhtml/p-colophon.xhtml".into()));
    }
    // advertisements (広告) after the colophon
    for (k, &pi) in book.ads.iter().enumerate() {
        docs.push(picture(&mut images, pi, format!("p-ad-{:03}", k + 1), format!("ad-{:03}.jpg", k + 1), None, FIXED_CENTER)?);
    }

    // navigation document and NCX
    let nav_doc = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"ja\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>Navigation</title>\n</head>\n<body>\n\n<nav epub:type=\"toc\" id=\"toc\">\n<h1>Navigation</h1>\n<ol>\n{}</ol>\n</nav>\n\n<nav epub:type=\"landmarks\" id=\"guide\" hidden=\"\">\n<h1>Guide</h1>\n<ol>\n{}<li><a epub:type=\"bodymatter\" href=\"{}\">本文</a></li>\n</ol>\n</nav>\n\n</body>\n</html>\n",
        nav.iter().map(|(t, h)| format!("<li><a href=\"{}\">{}</a></li>\n", esc(h), meta_text(t))).collect::<String>(),
        if cover_name.is_some() { "<li><a epub:type=\"cover\" href=\"xhtml/p-cover.xhtml\">表紙</a></li>\n" } else { "" },
        docs.iter().find(|d| d.id.starts_with("p-0")).map(|d| d.href.clone()).unwrap_or_else(|| "xhtml/p-colophon.xhtml".into())
    );
    let uuid = if info.identifier.trim().is_empty() { new_uuid() } else { info.identifier.trim().to_string() };
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n<head>\n<meta name=\"dtb:uid\" content=\"urn:uuid:{uuid}\"/>\n<meta name=\"dtb:depth\" content=\"1\"/>\n<meta name=\"dtb:totalPageCount\" content=\"0\"/>\n<meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n</head>\n<docTitle><text>{}</text></docTitle>\n<navMap>\n{}</navMap>\n</ncx>\n",
        meta_text(&title),
        nav.iter().enumerate().map(|(i, (t, h))| format!("<navPoint id=\"nav-{0}\" playOrder=\"{0}\"><navLabel><text>{1}</text></navLabel><content src=\"{2}\"/></navPoint>\n", i + 1, meta_text(t), esc(h))).collect::<String>()
    );
    // package document
    let modified = {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
        let days = secs.div_euclid(86400);
        let (y, m, d) = civil(days);
        let rem = secs.rem_euclid(86400);
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
    };
    let mut meta = format!(
        "<!-- 作品名 -->\n<dc:title id=\"title\">{}</dc:title>\n",
        meta_text(&title)
    );
    if !info.title_kana.is_empty() {
        meta.push_str(&format!("<meta refines=\"#title\" property=\"file-as\">{}</meta>\n", meta_text(&info.title_kana)));
    }
    if !info.author.is_empty() {
        meta.push_str(&format!("\n<!-- 著者名 -->\n<dc:creator id=\"creator01\">{}</dc:creator>\n<meta refines=\"#creator01\" property=\"role\" scheme=\"marc:relators\">aut</meta>\n", meta_text(&info.author)));
        if !info.author_kana.is_empty() {
            meta.push_str(&format!("<meta refines=\"#creator01\" property=\"file-as\">{}</meta>\n", meta_text(&info.author_kana)));
        }
        meta.push_str("<meta refines=\"#creator01\" property=\"display-seq\">1</meta>\n");
    }
    if !info.publisher.is_empty() {
        meta.push_str(&format!("\n<!-- 出版社名 -->\n<dc:publisher id=\"publisher\">{}</dc:publisher>\n", meta_text(&info.publisher)));
    }
    meta.push_str(&extra_metadata_xml(info));
    meta.push_str(&format!(
        "\n<!-- 言語 -->\n<dc:language>{}</dc:language>\n\n<!-- ファイルid -->\n<dc:identifier id=\"unique-id\">urn:uuid:{uuid}</dc:identifier>\n\n<!-- 更新日 -->\n<meta property=\"dcterms:modified\">{modified}</meta>\n\n<!-- レンダリング指定 -->\n<meta property=\"rendition:layout\">reflowable</meta>\n<meta property=\"rendition:orientation\">auto</meta>\n<meta property=\"rendition:spread\">auto</meta>\n\n<!-- etc. -->\n<meta property=\"ebpaj:guide-version\">1.1.3</meta>\n<meta property=\"ibooks:specified-fonts\">true</meta>\n",
        esc(if info.language.is_empty() { "ja" } else { &info.language })
    ));
    if cover_name.is_some() {
        meta.push_str("<meta name=\"cover\" content=\"cover\"/>\n");
    }
    let mut manifest = String::from("<!-- navigation -->\n<item media-type=\"application/xhtml+xml\" id=\"toc\" href=\"navigation-documents.xhtml\" properties=\"nav\"/>\n<item media-type=\"application/x-dtbncx+xml\" id=\"ncx\" href=\"toc.ncx\"/>\n\n<!-- style -->\n<item media-type=\"text/css\" id=\"book-style\" href=\"style/book-style.css\"/>\n\n<!-- image -->\n");
    for (name, _) in &images {
        let id = name.rsplit_once('.').map(|(a, _)| a).unwrap_or(name);
        let props = if id == "cover" { " properties=\"cover-image\"" } else { "" };
        let kind = match name.rsplit_once('.').map(|(_, e)| e).unwrap_or("") {
            "png" => "image/png",
            "jxl" => "image/jxl",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "avif" => "image/avif",
            "svg" => "image/svg+xml",
            _ => "image/jpeg",
        };
        manifest.push_str(&format!("<item media-type=\"{kind}\" id=\"{id}\" href=\"image/{name}\"{props}/>\n"));
    }
    manifest.push_str("\n<!-- xhtml -->\n");
    for d in &docs {
        let svg = if d.body.contains("<svg") { " properties=\"svg\"" } else { "" };
        manifest.push_str(&format!("<item media-type=\"application/xhtml+xml\" id=\"{}\" href=\"{}\"{svg}/>\n", d.id, d.href));
    }
    let mut spine = String::new();
    for (i, d) in docs.iter().enumerate() {
        let props = if !d.props.is_empty() {
            d.props.to_string()
        } else if d.body.contains("<svg") {
            let s = spread(i);
            if s.is_empty() { String::new() } else { s.to_string() }
        } else {
            String::new()
        };
        if props.is_empty() {
            spine.push_str(&format!("<itemref linear=\"yes\" idref=\"{}\"/>\n", d.id));
        } else {
            spine.push_str(&format!("<itemref linear=\"yes\" idref=\"{}\" properties=\"{props}\"/>\n", d.id));
        }
    }
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" xml:lang=\"ja\" unique-identifier=\"unique-id\" prefix=\"rendition: http://www.idpf.org/vocab/rendition/#  ebpaj: http://www.ebpaj.jp/  ibooks: http://vocabulary.itunes.apple.com/rdf/ibooks/vocabulary-extensions-1.0/\">\n\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\n{meta}\n</metadata>\n\n<manifest>\n\n{manifest}\n</manifest>\n\n<spine toc=\"ncx\" page-progression-direction=\"{}\">\n\n{spine}\n</spine>\n\n</package>\n",
        if v { "rtl" } else { "ltr" }
    );

    // the zip: mimetype first and stored
    progress("Writing the EPUB file".into());
    let tmp = out.with_extension("epub.part");
    let f = std::fs::File::create(&tmp)?;
    let mut z = zip::ZipWriter::new(f);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("mimetype", stored)?;
    z.write_all(b"application/epub+zip")?;
    z.start_file("META-INF/container.xml", deflated)?;
    z.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\" version=\"1.0\">\n<rootfiles>\n<rootfile full-path=\"item/standard.opf\" media-type=\"application/oebps-package+xml\"/>\n</rootfiles>\n</container>\n")?;
    z.start_file("item/standard.opf", deflated)?;
    z.write_all(opf.as_bytes())?;
    z.start_file("item/navigation-documents.xhtml", deflated)?;
    z.write_all(nav_doc.as_bytes())?;
    z.start_file("item/toc.ncx", deflated)?;
    z.write_all(ncx.as_bytes())?;
    z.start_file("item/style/book-style.css", deflated)?;
    z.write_all(css(info).as_bytes())?;
    for (name, bytes) in &images {
        z.start_file(format!("item/image/{name}"), stored)?;
        z.write_all(bytes)?;
    }
    for d in &docs {
        z.start_file(format!("item/{}", d.href), deflated)?;
        z.write_all(d.body.as_bytes())?;
    }
    z.finish()?;
    std::fs::rename(&tmp, out)?;
    let bytes = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    Ok(Written { files: docs.len() + images.len() + 6, chapters: book.chapters.len(), pictures: images.len(), bytes, jxl_transcoded: transcoded.get() })
}

/// The whole book as one HTML page: each paragraph a <p>, spoken lines on their own,
/// headings, lines kept in place, ruby and emphasis, in the book's writing direction.
pub fn html(pr: &Project, book: &Book) -> String {
    let info = &pr.info;
    let v = info.vertical;
    let tcy = info.auto_tcy && v;
    let title = if info.title.trim().is_empty() { "無題".to_string() } else { info.title.trim().to_string() };
    let mut body = format!("<header>\n<h1 class=\"book-title\">{}</h1>\n", inline(&title, tcy));
    if !info.author.is_empty() {
        body.push_str(&format!("<p class=\"author\">{}</p>\n", esc(&info.author)));
    }
    body.push_str("</header>\n");
    for ch in &book.chapters {
        body.push_str("<section>\n");
        for b in &ch.blocks {
            match b {
                Block::Heading { level, text, .. } => body.push_str(&format!("<h{0} class=\"midashi-{0}\">{1}</h{0}>\n", level + 1, inline(&strip_marks(info, text), tcy))),
                Block::Para { text, .. } => {
                    let (class, t) = paragraph(info, text);
                    body.push_str(&format!("<p{class}>{}</p>\n", inline(&t, tcy)));
                }
                Block::Placed { text, indent, end, .. } => {
                    let class = if *end { "align-end".to_string() } else { format!("start-{}em", (*indent).clamp(1, 10)) };
                    body.push_str(&format!("<div class=\"{class}\"><p>{}</p></div>\n", inline(&strip_marks(info, text), tcy)));
                }
                Block::Blank => body.push_str("<p><br/></p>\n"),
                Block::Image { page } | Block::Opener { page } => body.push_str(&format!("<p class=\"picture\">［挿絵　p.{}］</p>\n", page + 1)),
                Block::LinePicture { alt, .. } => body.push_str(&format!("<p class=\"line-picture\">{}</p>\n", esc(alt))),
            }
        }
        body.push_str("</section>\n");
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"ja\" class=\"{}\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>{}</title>\n<style>\n{}\nbody {{ margin: 2em; }}\nsection {{ margin-block-end: 3em; }}\n.picture {{ color: #888; }}\n</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        if v { "vrtl" } else { "hltr" },
        esc(&title),
        css(info)
    )
}

/// Days since 1970-01-01 → (year, month, day).
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_markup() {
        assert_eq!(inline("｜鼓膜《こ・まく》だ!?", true), "<ruby>鼓<rt>こ</rt>膜<rt>まく</rt></ruby>だ<span class=\"tcy\">!?</span>");
        assert_eq!(inline("第12話", true), "第<span class=\"tcy\">12</span>話");
        assert_eq!(inline("本当?", true), "本当<span class=\"upright\">？</span>");
        assert_eq!(inline("本当？", true), "本当<span class=\"upright\">？</span>");
        assert_eq!(inline("What?", true), "What<span class=\"upright\">？</span>");
        assert_eq!(inline("そう…!", true), "そう…<span class=\"upright\">！</span>");
        assert_eq!(inline("えっ！？", true), "えっ<span class=\"tcy\">!?</span>");
        assert_eq!(inline("えっ《《#apart｜！？》》", true), "えっ<span class=\"upright\">！</span><span class=\"upright\">？</span>");
        assert_eq!(inline("は《《#ellipsis｜…》》《《#ellipsis-c｜…》》風", true), "は<span class=\"ellipsis\">…</span><span class=\"ellipsis-c\">…</span>風");
        assert_eq!(inline("え!!!", true), "え<span class=\"upright\">！</span><span class=\"upright\">！</span><span class=\"upright\">！</span>");
        assert_eq!(inline("えっ!?　Hello!", false), "えっ！？　Hello!");
        assert_eq!(inline("本当?", false), "本当？");
        assert!(css(&BookInfo::default()).contains("text-orientation: upright"));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(meta_text("15"), "１５");
        assert_eq!(meta_text("1.5"), "１．５");
        assert_eq!(meta_text("第15話"), "第15話");
        assert_eq!(meta_text("雨の図書館"), "雨の図書館");
        assert_eq!(meta_text("true"), "ｔｒｕｅ");
        let mut info = BookInfo::default();
        info.indent_style = IndentStyle::Css;
        assert_eq!(paragraph(&info, "　雨"), (" class=\"indent\"", "雨".to_string()));
        info.keep_ruby = false;
        assert_eq!(paragraph(&info, "「｜鼓膜《こまく》」"), ("", "「鼓膜」".to_string()));
    }

    #[test]
    fn every_emphasis_shape_reaches_xhtml_and_the_book_stylesheet() {
        let style = css(&BookInfo::default());
        for mark in EmphasisStyle::STANDARD {
            let x = inline(&emphasis_markup("強調", mark), true);
            assert!(x.contains(&format!("class=\"{}\"", mark.css_class())), "{x}");
            if mark != EmphasisStyle::Auto {
                assert!(style.contains(&format!(".{} {{", mark.css_class())), "missing CSS for {}", mark.css_class());
                assert!(style.contains(&format!("text-emphasis-style: {};", mark.css_value())));
            }
        }
        let custom = inline(&emphasis_markup("強調", EmphasisStyle::Custom('※')), true);
        assert!(custom.contains("class=\"em-custom\""), "{custom}");
        assert!(custom.contains("text-emphasis-style: &quot;※&quot;"), "{custom}");
        assert_eq!(inline("《《旧い傍点》》", true), "<span class=\"em-sesame\">旧い傍点</span>");
    }

    #[test]
    fn export_preserves_corrected_punctuation_and_uprights_question_marks() {
        let mut pr = Project::default();
        let page_id = pr.new_id();
        let mut page = Page::new(page_id, PageSource::Sample(1));
        page.status = PageStatus::Read;
        let line_id = pr.new_id();
        let mut line = Line::new(line_id, BBox::new(10.0, 10.0, 40.0, 300.0), true);
        line.text = "それは…彼は───走った。本当?".into();
        line.new_paragraph = Some(true);
        page.lines.push(line);
        pr.pages.push(page);

        let book = crate::structure::build(&pr);
        let html = html(&pr, &book);
        assert!(html.contains("それは…彼は───走った。本当<span class=\"upright\">？</span>"), "{html}");
        assert!(!html.contains("それは……"), "{html}");
        assert!(!html.contains("────"), "{html}");
    }

    #[test]
    fn a_box_shown_as_its_picture_reaches_the_epub() {
        let mut pr = crate::sample::sample_project();
        // the sample's last body line stands in for an ornament such as ✽
        let id = pr.pages[0].lines.iter().rev().find(|l| l.kind == LineKind::Body).unwrap().id;
        let l = pr.pages[0].lines.iter_mut().find(|l| l.id == id).unwrap();
        l.as_picture = true;
        let alt = plain_text(&l.text);
        let book = crate::structure::build(&pr);
        assert!(book.chapters.iter().flat_map(|c| &c.blocks).any(|b| matches!(b, crate::structure::Block::LinePicture { .. })));
        let out = std::env::temp_dir().join(format!("utsushi-linepic-{}.epub", std::process::id()));
        let load = |i: usize| crate::sources::load_picture(&pr.pages[i], 300);
        write(&pr, &book, &out, &load, &|_| {}).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.iter().any(|n| n.ends_with("image/line-001.png")), "{names:?}");
        let mut found = false;
        for i in 0..z.len() {
            let mut f = z.by_index(i).unwrap();
            if f.name().ends_with(".xhtml") {
                let mut t = String::new();
                std::io::Read::read_to_string(&mut f, &mut t).unwrap();
                if t.contains("src=\"../image/line-001.png\"") {
                    found = true;
                    assert!(t.contains(&format!("alt=\"{}\"", esc(alt.trim()))));
                    // the picture's own text is not repeated as text
                    assert!(!t.contains(&format!(">{}<", esc(alt.trim()))));
                }
            }
        }
        assert!(found);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn a_chosen_picture_replaces_the_box_in_the_epub() {
        let mut pr = crate::sample::sample_project();
        // a wide WebP-free BMP the person chose: becomes PNG, kept at its proportions
        let pic = std::env::temp_dir().join(format!("utsushi-chosen-{}.bmp", std::process::id()));
        image::RgbImage::from_pixel(40, 20, image::Rgb([200, 30, 30])).save(&pic).unwrap();
        let id = pr.pages[0].lines.iter().rev().find(|l| l.kind == LineKind::Body).unwrap().id;
        let l = pr.pages[0].lines.iter_mut().find(|l| l.id == id).unwrap();
        l.picture_file = Some(pic.to_string_lossy().into_owned());
        assert!(l.shows_picture());
        let book = crate::structure::build(&pr);
        let out = std::env::temp_dir().join(format!("utsushi-chosenpic-{}.epub", std::process::id()));
        let load = |i: usize| crate::sources::load_picture(&pr.pages[i], 300);
        write(&pr, &book, &out, &load, &|_| {}).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let mut bytes = vec![];
        std::io::Read::read_to_end(&mut z.by_name("item/image/line-001.png").unwrap(), &mut bytes).unwrap();
        let img = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (40, 20));
        assert_eq!(img.get_pixel(5, 5).0, [200, 30, 30]);
        let mut t = String::new();
        for i in 0..z.len() {
            let mut f = z.by_index(i).unwrap();
            if f.name().ends_with(".xhtml") {
                std::io::Read::read_to_string(&mut f, &mut t).unwrap();
            }
        }
        // twice as wide as high, like the chosen picture
        let at = t.find("line-001.png").unwrap();
        let style = &t[at..at + 200];
        let num = |key: &str| -> f32 { let i = style.find(key).unwrap() + key.len(); style[i..].split("em").next().unwrap().trim().parse().unwrap() };
        let (w, h) = (num("width:"), num("height:"));
        assert!((w / h - 2.0).abs() < 0.05, "{style}");
        // a JPEG the person chose stays a JPEG even when the book's pictures are JPEG XL, and
        // can be given its own size instead of the box's
        let jpg = std::env::temp_dir().join(format!("utsushi-chosen-{}.jpg", std::process::id()));
        image::RgbImage::from_pixel(30, 30, image::Rgb([20, 20, 20])).save(&jpg).unwrap();
        let mut pr2 = pr.clone();
        pr2.info.jxl_images = true;
        let l = pr2.pages[0].lines.iter_mut().find(|l| l.id == id).unwrap();
        l.picture_file = Some(jpg.to_string_lossy().into_owned());
        l.picture_size = PictureSize::Em(3.0);
        let book2 = crate::structure::build(&pr2);
        let out2 = std::env::temp_dir().join(format!("utsushi-chosenjpg-{}.epub", std::process::id()));
        let load2 = |i: usize| crate::sources::load_picture(&pr2.pages[i], 300);
        write(&pr2, &book2, &out2, &load2, &|_| {}).unwrap();
        let mut z2 = zip::ZipArchive::new(std::fs::File::open(&out2).unwrap()).unwrap();
        let mut b2 = vec![];
        std::io::Read::read_to_end(&mut z2.by_name("item/image/line-001.jpg").unwrap(), &mut b2).unwrap();
        assert!(b2.starts_with(&[0xFF, 0xD8]), "still the JPEG file");
        let mut t2 = String::new();
        for i in 0..z2.len() {
            let mut f = z2.by_index(i).unwrap();
            if f.name().ends_with(".xhtml") || f.name().ends_with(".opf") {
                std::io::Read::read_to_string(&mut f, &mut t2).unwrap();
            }
        }
        assert!(t2.contains("line-001.jpg\" alt=") && t2.contains("width: 3.00em; height: 3.00em;"), "{}", &t2[t2.find("line-001").unwrap()..][..120]);
        assert!(t2.contains("media-type=\"image/jpeg\" id=\"line-001\""));
        let _ = std::fs::remove_file(&out2);
        let _ = std::fs::remove_file(&jpg);
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_file(&pic);
    }

    #[test]
    fn custom_css_and_credit_roles_reach_the_book() {
        let mut info = BookInfo::default();
        info.custom_css = "body { font-family: serif; }\n.midashi-1 { color: #333; }".into();
        info.extra_metadata[0].value = "絵師 & Co".into();
        info.extra_metadata[1].value = "挿絵 作者".into();
        info.extra_metadata.push(MetadataField {
            name: "Series".into(),
            value: "A series".into(),
            property: MetadataProperty::Relation,
            role: String::new(),
        });
        let style = css(&info);
        assert!(style.rfind("body { font-family: serif; }").unwrap() > style.find("chosen in Utsushi").unwrap());
        let xml = extra_metadata_xml(&info);
        assert!(xml.contains("<dc:contributor id=\"extra01\">絵師 &amp; Co</dc:contributor>"));
        assert!(xml.contains("refines=\"#extra01\" property=\"role\" scheme=\"marc:relators\">art</meta>"));
        assert!(xml.contains("refines=\"#extra02\" property=\"role\" scheme=\"marc:relators\">ill</meta>"));
        assert!(xml.contains("<dc:relation id=\"extra03\">A series</dc:relation>"));
    }
}
