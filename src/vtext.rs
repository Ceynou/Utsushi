//! Fonts for the window, and drawing Japanese text top-to-bottom as a book prints it.

use eframe::egui::{self, Color32, FontFamily, FontId, Painter, Pos2, Vec2};
use std::path::PathBuf;
use std::sync::Arc;

fn fc_match(pattern: &str) -> Option<(PathBuf, u32)> {
    let out = std::process::Command::new("fc-match").args(["-f", "%{file}|%{index}", pattern]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let (f, i) = s.split_once('|')?;
    let p = PathBuf::from(f.trim());
    p.exists().then(|| (p, i.trim().parse().unwrap_or(0)))
}

fn first(list: &[&str]) -> Option<(PathBuf, u32)> {
    list.iter().map(PathBuf::from).find(|p| p.exists()).map(|p| (p, 0))
}

/// A Japanese font on this computer: what to show, and "path|index" to load it.
#[derive(Clone, Debug, PartialEq)]
pub struct FontChoice {
    pub label: String,
    pub spec: String,
}

/// The Japanese fonts installed on this computer (from fontconfig).
pub fn japanese_fonts() -> Vec<FontChoice> {
    let Ok(out) = std::process::Command::new("fc-list").args([":lang=ja", "-f", "%{file}|%{index}|%{family[0]}|%{style[0]}\n"]).output() else { return vec![] };
    let mut v: Vec<FontChoice> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut it = l.splitn(4, '|');
            let (file, idx, fam, style) = (it.next()?, it.next()?, it.next()?, it.next().unwrap_or(""));
            if file.ends_with(".pcf") || file.ends_with(".pcf.gz") {
                return None;
            }
            Some(FontChoice { label: format!("{fam} {style}").trim().to_string(), spec: format!("{file}|{idx}") })
        })
        .collect();
    v.sort_by(|a, b| a.label.cmp(&b.label));
    v.dedup_by(|a, b| a.label == b.label);
    v
}

fn parse_spec(spec: &str) -> Option<(PathBuf, u32)> {
    if spec.trim().is_empty() {
        return None;
    }
    let (f, i) = spec.rsplit_once('|').unwrap_or((spec, "0"));
    let p = PathBuf::from(f);
    p.exists().then(|| (p, i.parse().unwrap_or(0)))
}

/// Set the window's fonts: `ui_font` for the interface and the text editor, `book_font`
/// for the Japanese text drawn beside the scans and in the book preview ("" = automatic).
pub fn install_fonts(ctx: &egui::Context, ui_font: &str, book_font: &str) {
    use egui::{FontData, FontDefinitions};
    let mut defs = FontDefinitions::default();
    let sans = parse_spec(ui_font).or_else(|| first(&[
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "C:\\Windows\\Fonts\\YuGothM.ttc",
        "C:\\Windows\\Fonts\\msgothic.ttc",
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
    ]))
    .or_else(|| fc_match("sans-serif:lang=ja"));
    let serif = parse_spec(book_font).or_else(|| first(&[
        "/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        "C:\\Windows\\Fonts\\yumin.ttf",
        "C:\\Windows\\Fonts\\msmincho.ttc",
    ]))
    .or_else(|| fc_match("serif:lang=ja"));
    if let Some((p, idx)) = sans {
        if let Ok(b) = std::fs::read(&p) {
            let mut fd = FontData::from_owned(b);
            fd.index = idx;
            defs.font_data.insert("jp-sans".into(), Arc::new(fd));
            for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                defs.families.entry(fam).or_default().push("jp-sans".into());
            }
        }
    }
    // symbols (✓ × …) for the buttons, when the system has a font with them
    if let Some((p, idx)) = first(&["/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf", "C:\\Windows\\Fonts\\seguisym.ttf"]) {
        if let Ok(b) = std::fs::read(&p) {
            let mut fd = FontData::from_owned(b);
            fd.index = idx;
            defs.font_data.insert("symbols".into(), Arc::new(fd));
            for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                defs.families.entry(fam).or_default().push("symbols".into());
            }
        }
    }
    let mut book_family = vec![];
    if let Some((p, idx)) = serif {
        if let Ok(b) = std::fs::read(&p) {
            let mut fd = FontData::from_owned(b);
            fd.index = idx;
            defs.font_data.insert("jp-serif".into(), Arc::new(fd));
            book_family.push("jp-serif".to_string());
        }
    }
    book_family.extend(defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    defs.families.insert(FontFamily::Name("book".into()), book_family);
    ctx.set_fonts(defs);
}

pub fn book_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("book".into()))
}

fn rotated(c: char) -> bool {
    matches!(c, 'ー' | '～' | '〜' | '―' | '─' | '－' | '-' | '=' | '＝' | '→' | '←' | '(' | ')' | '[' | ']' | '｛' | '｝' | '{' | '}' | '＜' | '＞' | '<' | '>' | ':' | ';' | '：' | '；')
        || c.is_ascii_alphanumeric()
}

fn small_kana(c: char) -> bool {
    "ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ".contains(c)
}

/// Draw one character centred on `center`, in vertical writing.
pub fn vchar(p: &Painter, center: Pos2, c: char, size: f32, color: Color32, font: &FontId) {
    if c.is_whitespace() {
        return;
    }
    let fid = FontId::new(size, font.family.clone());
    if rotated(c) && !c.is_ascii_digit() {
        let galley = p.layout_no_wrap(c.to_string(), fid, color);
        let (w, h) = (galley.size().x, galley.size().y);
        let pos = Pos2::new(center.x + h / 2.0, center.y - w / 2.0);
        p.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(std::f32::consts::FRAC_PI_2));
        return;
    }
    let v = crate::sample::vertical_form(c);
    let mut at = center;
    if small_kana(c) {
        at += Vec2::new(size * 0.1, -size * 0.1);
    }
    p.text(at, egui::Align2::CENTER_CENTER, v, fid, color);
}

/// Draw a run of characters down from `top`, one every `pitch` pixels.
pub fn vstring(p: &Painter, x: f32, top: f32, s: &str, size: f32, pitch: f32, color: Color32, font: &FontId) {
    for (k, c) in s.chars().enumerate() {
        vchar(p, Pos2::new(x, top + pitch * (k as f32 + 0.5)), c, size, color, font);
    }
}
