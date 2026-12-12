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
        return esc(s);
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
        let bang = |c: char| matches!(c, '!' | '?' | '！' | '？');
        if bang(c) && i + 1 < chars.len() && bang(chars[i + 1]) && (i + 2 >= chars.len() || !bang(chars[i + 2])) {
            let half = |c: char| match c {
                '！' => '!',
                '？' => '?',
                o => o,
            };
            out.push_str(&format!("<span class=\"tcy\">{}{}</span>", half(c), half(chars[i + 1])));
            i += 2;
            continue;
        }
        // A lone half-width question mark is rotated sideways by many vertical EPUB
        // readers, while a full-width one is upright. Give both spellings the same,
        // explicit upright form; a !? pair above still shares one square (縦中横).
        if matches!(c, '?' | '？') {
            out.push_str("<span class=\"upright\">？</span>");
            i += 1;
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
            Seg::Emphasis(t) => out.push_str(&format!("<span class=\"em-sesame\">{}</span>", inline_text(&t, tcy))),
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

const CSS: &str = r#"@charset "UTF-8";
/* Book style for Japanese reflowable EPUB, following the class names of the
   電書協 EPUB 3 production guide (vrtl / hltr, start-Nem, font-1emNN, tcy, em-sesame…). */

html, body, div, p, h1, h2, h3, h4, ruby, rt, span, img, svg {
  margin: 0; padding: 0; border: 0; font-size: 100%; vertical-align: baseline;
}
html { -epub-line-break: strict; line-break: strict; -epub-word-break: normal; word-break: normal; }

/* writing direction */
.vrtl { -epub-writing-mode: vertical-rl; -webkit-writing-mode: vertical-rl; writing-mode: vertical-rl; }
.hltr { -epub-writing-mode: horizontal-tb; -webkit-writing-mode: horizontal-tb; writing-mode: horizontal-tb; }

body { font-family: serif-ja, serif; line-height: 1.75; text-align: justify; -epub-text-align-last: start; }
.vrtl body { font-family: serif-ja-v, serif-ja, serif; }
p { display: block; margin: 0; }
.main { }

/* headings */
h1, h2, h3 { font-weight: bold; line-height: 1.5; }
.vrtl h1, .vrtl h2, .vrtl h3 { font-family: serif-ja-v, serif-ja, serif; }
.midashi-1 { font-size: 1.40em; margin-block-end: 2em; }
.midashi-2 { font-size: 1.15em; margin-block-start: 1em; margin-block-end: 1em; }

/* ruby, emphasis and tate-chu-yoko */
ruby > rt { font-size: 0.5em; }
.tcy { -epub-text-combine: horizontal; -webkit-text-combine: horizontal; text-combine-upright: all; }
.upright { -epub-text-orientation: upright; -webkit-text-orientation: upright; text-orientation: upright; }
.em-sesame { -epub-text-emphasis-style: filled sesame; -webkit-text-emphasis-style: filled sesame; text-emphasis-style: filled sesame; }
.hltr .em-sesame { -epub-text-emphasis-style: filled dot; -webkit-text-emphasis-style: filled dot; text-emphasis-style: filled dot; }

/* indents (start = top of the column in vertical text) */
.start-1em { padding-block-start: 1em; }
.start-2em { padding-block-start: 2em; }
.start-3em { padding-block-start: 3em; }
.start-4em { padding-block-start: 4em; }
.vrtl .start-1em { -webkit-padding-before: 1em; }
.vrtl .start-2em { -webkit-padding-before: 2em; }
.vrtl .start-3em { -webkit-padding-before: 3em; }
.vrtl .start-4em { -webkit-padding-before: 4em; }
.start-5em { padding-block-start: 5em; } .start-6em { padding-block-start: 6em; } .start-7em { padding-block-start: 7em; }
.start-8em { padding-block-start: 8em; } .start-9em { padding-block-start: 9em; } .start-10em { padding-block-start: 10em; }
.vrtl .start-5em { -webkit-padding-before: 5em; } .vrtl .start-6em { -webkit-padding-before: 6em; } .vrtl .start-7em { -webkit-padding-before: 7em; }
.vrtl .start-8em { -webkit-padding-before: 8em; } .vrtl .start-9em { -webkit-padding-before: 9em; } .vrtl .start-10em { -webkit-padding-before: 10em; }
.h-indent-1em p { padding-inline-start: 1em; text-indent: -1em; }
.align-start { text-align: start; }
.align-center { text-align: center; }
.align-end { text-align: end; }

/* font sizes */
.font-0em80 { font-size: 0.80em; }
.font-0em90 { font-size: 0.90em; }
.font-1em10 { font-size: 1.10em; }
.font-1em20 { font-size: 1.20em; }
.font-1em40 { font-size: 1.40em; }
.gfont { font-family: sans-serif-ja, sans-serif; }
.bold { font-weight: bold; }

/* links in the table of contents */
a { color: inherit; text-decoration: none; }
.em-line { text-decoration: underline; }

/* picture pages */
.p-cover .main, .p-image .main { margin: 0; padding: 0; height: 100%; }
.p-cover svg, .p-image svg { width: 100%; height: 100%; }
img.fit { width: 100%; height: 100%; object-fit: contain; }
.p-image p { text-indent: 0; }

/* title page (扉) */
.p-titlepage .main { padding-block-start: 3em; }
.p-titlepage .book-title { font-size: 1.6em; font-weight: bold; margin-block-end: 2em; }
.p-titlepage .author { font-size: 1.2em; padding-block-start: 6em; }
.p-titlepage .label { padding-block-start: 3em; font-size: 0.9em; }

/* notice and credits */
.p-caution .main { font-size: 0.9em; }

/* colophon (奥付), as the example books lay it out */
.p-colophon .main { padding-block-start: 2em; }
.colophon-title, .p-colophon .book-title { font-size: 1.2em; font-weight: bold; margin-block-end: 1em; }
.p-colophon .author, .p-colophon .label, .p-colophon .release-date, .p-colophon .copyright { margin-block-end: 0.5em; }
.p-colophon .original-books, .p-colophon .publisher-data { margin-block-start: 1em; font-size: 0.9em; }
"#;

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
        a.emph.clear();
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

fn css(info: &BookInfo) -> String {
    let mut s = CSS.to_string();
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

fn svg_page(img: &str, w: u32, h: u32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"100%\" height=\"100%\" viewBox=\"0 0 {w} {h}\">\n<image width=\"{w}\" height=\"{h}\" xlink:href=\"../image/{img}\"/>\n</svg>\n"
    )
}

fn jpeg(img: &RgbImage, max_side: u32, quality: u8) -> Result<(Vec<u8>, u32, u32)> {
    let (w, h) = img.dimensions();
    let s = (max_side as f32 / w.max(h) as f32).min(1.0);
    let small;
    let img = if s < 1.0 {
        small = image::imageops::resize(img, (w as f32 * s) as u32, (h as f32 * s) as u32, image::imageops::FilterType::Lanczos3);
        &small
    } else {
        img
    };
    let mut buf = vec![];
    if quality == 0 {
        // lossless: PNG, every pixel as scanned
        use image::ImageEncoder;
        let enc = image::codecs::png::PngEncoder::new_with_quality(&mut buf, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive);
        enc.write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)?;
    } else {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.clamp(40, 100));
        enc.encode_image(img)?;
    }
    Ok((buf, img.width(), img.height()))
}

/// The quality given to the picture encoder: 0 asks for lossless PNG.
fn pic_quality(info: &BookInfo) -> u8 {
    if info.lossless_images {
        0
    } else {
        info.image_quality
    }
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
    let encode = |i: usize| -> Result<(Vec<u8>, u32, u32)> {
        if info.jxl_images {
            let (b, w, h, how) = crate::jxl::page_to_jxl(&pr.pages[i], &|| load(i), info.lossless_images, info.image_quality, info.image_max)?;
            if how == crate::jxl::JxlHow::JpegTranscoded {
                transcoded.set(transcoded.get() + 1);
            }
            return Ok((b, w, h));
        }
        jpeg(&load(i)?, info.image_max, pic_quality(info))
    };
    let v = info.vertical;
    let title = if info.title.trim().is_empty() { "無題".to_string() } else { info.title.trim().to_string() };
    let tcy = info.auto_tcy && v;
    let mut docs: Vec<Doc> = vec![];
    let mut images: Vec<(String, Vec<u8>)> = vec![];
    let mut nav: Vec<(String, String)> = vec![];
    let spread = |i: usize| if !v { "" } else if i % 2 == 0 { "page-spread-right" } else { "page-spread-left" };

    // cover
    let mut cover_name = None;
    if let Some(ci) = book.cover {
        progress("Preparing the cover".into());
        let (bytes, w, h) = encode(ci)?;
        images.push(("cover.jpg".into(), bytes));
        cover_name = Some("cover.jpg");
        docs.push(Doc { id: "p-cover".into(), href: "xhtml/p-cover.xhtml".into(), body: xhtml(&title, "p-cover", v, &svg_page("cover.jpg", w, h), Some((w, h))), props: FIXED_CENTER });
        nav.push(("表紙".into(), "xhtml/p-cover.xhtml".into()));
    }
    // a page that is only a picture of a scanned page
    let picture = |images: &mut Vec<(String, Vec<u8>)>, page: usize, id: String, name: String, title_attr: Option<(&str, &str)>, props: &'static str| -> Result<Doc> {
        let (bytes, w, h) = encode(page)?;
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
                Block::Image { page } => {
                    flush_text(&mut body, &mut text_n, &mut chapter_docs);
                    pic_n += 1;
                    progress(format!("Adding picture {pic_n}"));
                    let name = format!("i-{:03}.jpg", pic_n);
                    let (bytes, w, h) = encode(*page)?;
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
    // PNG (lossless) and JPEG XL pictures: give them their own file name everywhere
    let ext = if info.jxl_images { Some(".jxl") } else if info.lossless_images { Some(".png") } else { None };
    if let Some(ext) = ext {
        for (name, _) in images.iter_mut() {
            *name = name.replace(".jpg", ext);
        }
        for d in docs.iter_mut() {
            if d.body.contains("../image/") {
                d.body = d.body.replace(".jpg\"/>", &format!("{ext}\"/>"));
            }
        }
    }
    let mut manifest = String::from("<!-- navigation -->\n<item media-type=\"application/xhtml+xml\" id=\"toc\" href=\"navigation-documents.xhtml\" properties=\"nav\"/>\n<item media-type=\"application/x-dtbncx+xml\" id=\"ncx\" href=\"toc.ncx\"/>\n\n<!-- style -->\n<item media-type=\"text/css\" id=\"book-style\" href=\"style/book-style.css\"/>\n\n<!-- image -->\n");
    for (name, _) in &images {
        let id = name.trim_end_matches(".jpg").trim_end_matches(".png").trim_end_matches(".jxl");
        let props = if id == "cover" { " properties=\"cover-image\"" } else { "" };
        manifest.push_str(&format!("<item media-type=\"{}\" id=\"{id}\" href=\"image/{name}\"{props}/>\n", if name.ends_with(".png") {
            "image/png"
        } else if name.ends_with(".jxl") {
            "image/jxl"
        } else {
            "image/jpeg"
        }));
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
        assert_eq!(inline("本当?", false), "本当?");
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
