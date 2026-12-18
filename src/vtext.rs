//! Fonts for the window, and drawing Japanese text top-to-bottom as a book prints it.

use eframe::egui::{self, Color32, FontFamily, FontId, Painter, Pos2, Vec2};
use std::path::PathBuf;
use std::sync::Arc;

fn fc_match(pattern: &str) -> Option<(PathBuf, u32)> {
    let out = crate::paths::command("fc-match").args(["-f", "%{file}|%{index}", pattern]).output().ok()?;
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
    if cfg!(windows) {
        // no fontconfig on Windows: the Japanese fonts Windows comes with
        let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| "C:\\Windows".into()).join("Fonts");
        return [
            ("Yu Mincho", "yumin.ttf"),
            ("Yu Gothic", "YuGothM.ttc"),
            ("MS Mincho", "msmincho.ttc"),
            ("MS Gothic", "msgothic.ttc"),
            ("Meiryo", "meiryo.ttc"),
            ("BIZ UDMincho", "BIZ-UDMinchoM.ttc"),
            ("BIZ UDGothic", "BIZ-UDGothicR.ttc"),
        ]
        .iter()
        .filter(|(_, f)| dir.join(f).exists())
        .map(|(n, f)| FontChoice { label: n.to_string(), spec: format!("{}|0", dir.join(f).display()) })
        .collect();
    }
    let Ok(out) = crate::paths::command("fc-list").args([":lang=ja", "-f", "%{file}|%{index}|%{family[0]}|%{style[0]}\n"]).output() else { return vec![] };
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

/// Paint a laid-out glyph so the middle of its visible ink, not the middle of its font
/// advance box, lands on `center`. This matters for CharSpot boxes and punctuation, whose
/// visible bounds can sit well away from the logical text box's center.
fn centered_shape(center: Pos2, galley: Arc<egui::epaint::Galley>, color: Color32, angle: f32) -> egui::epaint::TextShape {
    let mut shape = egui::epaint::TextShape::new(Pos2::ZERO, galley, color).with_angle(angle);
    shape.pos += center - shape.visual_bounding_rect().center();
    shape
}

/// Punctuation whose ink-tight detection box is not a reliable full character square.
fn grid_punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(
            c,
            '\u{2000}'..='\u{206f}'
                | '\u{2e00}'..='\u{2e7f}'
                | '\u{3001}'..='\u{3003}'
                | '\u{3008}'..='\u{3011}'
                | '\u{3014}'..='\u{301f}'
                | '\u{30fb}'
                | '\u{fe10}'..='\u{fe19}'
                | '\u{fe30}'..='\u{fe4f}'
                | '\u{ff01}'..='\u{ff0f}'
                | '\u{ff1a}'..='\u{ff20}'
                | '\u{ff3b}'..='\u{ff40}'
                | '\u{ff5b}'..='\u{ff65}'
        )
}

/// Corner brackets belong in the corners of their full character square. CharSpot normally
/// records that square, not just the bracket's ink, so visible-ink centering would move them.
fn full_square_glyph(c: char) -> bool {
    matches!(c, '「' | '」' | '『' | '』' | '〈' | '〉' | '【' | '】')
}

/// Glyphs that must retain their font's position inside a full monospace square in grid mode.
fn grid_cell_glyph(c: char) -> bool {
    c == '一' || full_square_glyph(c) || grid_punctuation(c)
}

/// Whether this character's spotted ink box is a dependable endpoint for the square grid.
/// Punctuation, whitespace and 一 are deliberately excluded: their visible ink often sits away
/// from the centre of the full character cell that determines the surrounding text's pitch.
pub fn reliable_grid_anchor(c: char) -> bool {
    !c.is_whitespace() && !grid_cell_glyph(c)
}

/// Draw a horizontal character with its visible center on `center` (for scan comparison).
pub fn hchar_visual(p: &Painter, center: Pos2, c: char, size: f32, color: Color32, font: &FontId) {
    if c.is_whitespace() {
        return;
    }
    let fid = FontId::new(size, font.family.clone());
    if full_square_glyph(c) {
        p.text(center, egui::Align2::CENTER_CENTER, c, fid, color);
        return;
    }
    let galley = p.layout_no_wrap(c.to_string(), fid, color);
    p.add(centered_shape(center, galley, color, 0.0));
}

/// Draw a vertical character with its visible center on `center` (for scan comparison).
/// Unlike book-preview text, small kana get no extra typesetting offset: their CharSpot box
/// already records where their ink actually sits on the scan.
pub fn vchar_visual(p: &Painter, center: Pos2, c: char, size: f32, color: Color32, font: &FontId) {
    if c.is_whitespace() {
        return;
    }
    let angle = if rotated(c) && !c.is_ascii_digit() { std::f32::consts::FRAC_PI_2 } else { 0.0 };
    let shown = if angle == 0.0 { crate::sample::vertical_form(c) } else { c };
    let fid = FontId::new(size, font.family.clone());
    if full_square_glyph(c) {
        p.text(center, egui::Align2::CENTER_CENTER, shown, fid, color);
        return;
    }
    let galley = p.layout_no_wrap(shown.to_string(), fid, color);
    p.add(centered_shape(center, galley, color, angle));
}

/// Draw a horizontal character on the square grid. Ordinary ink is optically centred, while
/// punctuation and 一 keep the font's intended position within their full character cell.
pub fn hchar_grid(p: &Painter, center: Pos2, c: char, size: f32, color: Color32, font: &FontId) {
    if grid_cell_glyph(c) && !c.is_whitespace() {
        p.text(center, egui::Align2::CENTER_CENTER, c, FontId::new(size, font.family.clone()), color);
    } else {
        hchar_visual(p, center, c, size, color, font);
    }
}

/// Draw a vertical character on the square grid without centring punctuation by its cropped ink.
pub fn vchar_grid(p: &Painter, center: Pos2, c: char, size: f32, color: Color32, font: &FontId) {
    if !grid_cell_glyph(c) || c.is_whitespace() {
        vchar_visual(p, center, c, size, color, font);
        return;
    }
    let angle = if rotated(c) && !c.is_ascii_digit() { std::f32::consts::FRAC_PI_2 } else { 0.0 };
    let shown = if angle == 0.0 { crate::sample::vertical_form(c) } else { c };
    let fid = FontId::new(size, font.family.clone());
    if angle == 0.0 {
        p.text(center, egui::Align2::CENTER_CENTER, shown, fid, color);
    } else {
        let galley = p.layout_no_wrap(shown.to_string(), fid, color);
        let (w, h) = (galley.size().x, galley.size().y);
        let pos = Pos2::new(center.x + h / 2.0, center.y - w / 2.0);
        p.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(angle));
    }
}

/// Draw a run of characters down from `top`, one every `pitch` pixels.
pub fn vstring(p: &Painter, x: f32, top: f32, s: &str, size: f32, pitch: f32, color: Color32, font: &FontId) {
    for (k, c) in s.chars().enumerate() {
        vchar(p, Pos2::new(x, top + pitch * (k as f32 + 0.5)), c, size, color, font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_brackets_keep_their_full_square_position() {
        for c in ['「', '」', '『', '』', '〈', '〉', '【', '】'] {
            assert!(full_square_glyph(c), "{c} must not be re-centred by its ink");
        }
        assert!(!full_square_glyph('あ'));
    }

    #[test]
    fn grid_anchors_reject_cropped_punctuation_and_ichi() {
        for c in ['、', '。', '「', '』', '…', '!', '？', '・', '一', '　'] {
            assert!(!reliable_grid_anchor(c), "{c} must not move a grid endpoint");
            if !c.is_whitespace() {
                assert!(grid_cell_glyph(c), "{c} must keep its full-cell typesetting");
            }
        }
        for c in ['あ', '阿', 'い', '二', 'A'] {
            assert!(reliable_grid_anchor(c), "{c} is useful grid evidence");
            assert!(!grid_cell_glyph(c));
        }
    }

    #[test]
    fn visible_glyph_centers_include_rotation() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
            let painter = Painter::new(ctx.clone(), egui::LayerId::background(), egui::Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0)));
            let galley = painter.layout_no_wrap("j".into(), FontId::proportional(42.0), Color32::WHITE);
            let wanted = Pos2::new(137.0, 211.0);
            for angle in [0.0, std::f32::consts::FRAC_PI_2] {
                let shape = centered_shape(wanted, galley.clone(), Color32::WHITE, angle);
                let actual = shape.visual_bounding_rect().center();
                assert!((actual.x - wanted.x).abs() < 0.01, "x: {actual:?} at {angle}");
                assert!((actual.y - wanted.y).abs() < 0.01, "y: {actual:?} at {angle}");
            }
        });
        output.textures_delta.clear();
    }
}
