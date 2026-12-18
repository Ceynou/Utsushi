//! A sample page of a vertical Japanese novel, drawn with a system font, and the lines an
//! OCR pass would give for it (with two misreadings), so the app can be tried at once.

use crate::model::*;
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use image::{Rgb, RgbImage};

pub const W: u32 = 1240;
pub const H: u32 = 1754;
const CHAR: f32 = 44.0;
const PITCH: f32 = 78.0;
const TOP: f32 = 190.0;
const PER_COL: usize = 30;
const RIGHT: f32 = 1080.0;

const HEADING: &str = "第一章　雨の図書館";
const PARAS: &[&str] = &[
    "　雨の日の図書館は、古い紙の匂いで満ちている。窓｜硝子《ガラス》を叩く雨音に耳を澄ませながら、私は｜書架《しょか》の間をゆっくりと歩いた。",
    "　｜司書《ししょ》の老人は、｜眼鏡《めがね》の奥で静かに微笑んでいる。",
    "「探している本は見つかりましたか」",
    "　その声は、まるで｜頁《ページ》をめくる音のように柔らかかった。私は首を振り、もう少しだけ探してみますと答えた。",
    "　閉館の鐘が鳴るまで、あと一時間ほどある。",
];

pub fn font_paths() -> Vec<&'static str> {
    vec![
        "/usr/share/fonts/noto-cjk/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "C:\\Windows\\Fonts\\yumin.ttf",
        "C:\\Windows\\Fonts\\msmincho.ttc",
    ]
}

fn load_font() -> Option<FontVec> {
    for p in font_paths() {
        if let Ok(b) = std::fs::read(p) {
            if let Ok(f) = FontVec::try_from_vec_and_index(b, 0) {
                return Some(f);
            }
        }
    }
    let out = crate::paths::command("fc-match").args(["-f", "%{file}", "serif:lang=ja"]).output().ok()?;
    let p = String::from_utf8_lossy(&out.stdout).to_string();
    FontVec::try_from_vec_and_index(std::fs::read(p.trim()).ok()?, 0).ok()
}

pub fn vertical_form(c: char) -> char {
    match c {
        '、' => '︑',
        '。' => '︒',
        '「' => '﹁',
        '」' => '﹂',
        '『' => '﹃',
        '』' => '﹄',
        '（' => '︵',
        '）' => '︶',
        '…' => '︙',
        '‥' => '︰',
        '〈' => '︿',
        '〉' => '﹀',
        '【' => '︻',
        '】' => '︼',
        _ => c,
    }
}

struct Placed {
    col: usize,
    plain: String,
    ruby: Vec<(usize, usize, String)>,
    heading: bool,
    first_of_para: bool,
}

/// Wrap the sample text into columns.
fn layout() -> Vec<Placed> {
    let mut out = vec![Placed { col: 0, plain: HEADING.into(), ruby: vec![], heading: true, first_of_para: true }];
    let mut col = 2;
    for para in PARAS {
        let mut chars: Vec<char> = vec![];
        let mut rubies: Vec<(usize, usize, String)> = vec![];
        for s in parse_ruby(para) {
            match s {
                Seg::Text(t) => chars.extend(t.chars()),
                Seg::Emphasis { text, .. } => chars.extend(text.chars()),
                Seg::Ruby { base, reading } => {
                    let a = chars.len();
                    chars.extend(base.chars());
                    rubies.push((a, chars.len(), reading));
                }
            }
        }
        let mut start = 0;
        let mut first = true;
        while start < chars.len() {
            let end = (start + PER_COL).min(chars.len());
            let ruby = rubies.iter().filter(|r| r.0 >= start && r.1 <= end).map(|r| (r.0 - start, r.1 - start, r.2.clone())).collect();
            out.push(Placed { col, plain: chars[start..end].iter().collect(), ruby, heading: false, first_of_para: first });
            first = false;
            start = end;
            col += 1;
        }
    }
    out
}

fn col_x(col: usize) -> f32 {
    RIGHT - col as f32 * PITCH
}

fn draw_char(img: &mut RgbImage, font: &FontVec, c: char, cx: f32, top: f32, size: f32) {
    if c.is_whitespace() {
        return;
    }
    let c = vertical_form(c);
    let scale = PxScale::from(size);
    let sf = font.as_scaled(scale);
    let id = font.glyph_id(c);
    let adv = sf.h_advance(id);
    let g = id.with_scale_and_position(scale, ab_glyph::point(cx - adv / 2.0, top + sf.ascent() - (sf.ascent() + sf.descent() - size) / 2.0 - size * 0.06));
    if let Some(o) = font.outline_glyph(g) {
        let b = o.px_bounds();
        o.draw(|x, y, cov| {
            let (px, py) = (b.min.x as i32 + x as i32, b.min.y as i32 + y as i32);
            if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                let p = img.get_pixel_mut(px as u32, py as u32);
                for k in 0..3 {
                    let ink = [38.0, 34.0, 30.0][k];
                    p.0[k] = (p.0[k] as f32 * (1.0 - cov) + ink * cov) as u8;
                }
            }
        });
    }
}

fn draw_h(img: &mut RgbImage, font: &FontVec, s: &str, x: f32, top: f32, size: f32) {
    let mut x = x;
    let sf = font.as_scaled(PxScale::from(size));
    for c in s.chars() {
        let adv = sf.h_advance(font.glyph_id(c));
        draw_char(img, font, c, x + adv / 2.0, top, size);
        x += adv;
    }
}

pub fn sample_page(_n: u32) -> RgbImage {
    let mut img = RgbImage::from_fn(W, H, |x, y| {
        // warm paper with a faint gradient and grain, like a scan
        let g = ((x * 7 + y * 13) % 17) as f32 / 17.0 * 6.0;
        let shade = 248.0 - (x as f32 / W as f32) * 8.0 - g;
        Rgb([shade as u8, (shade - 4.0) as u8, (shade - 14.0) as u8])
    });
    let Some(font) = load_font() else { return img };
    for p in layout() {
        let x = col_x(p.col);
        let size = if p.heading { CHAR * 1.25 } else { CHAR };
        let top = if p.heading { TOP + CHAR * 3.0 } else { TOP };
        for (k, c) in p.plain.chars().enumerate() {
            draw_char(&mut img, &font, c, x, top + k as f32 * size, size);
        }
        for (a, b, reading) in &p.ruby {
            let n = reading.chars().count() as f32;
            let span = (b - a) as f32 * size;
            let rs = (size * 0.5).min(span / n.max(1.0));
            let start = top + *a as f32 * size + (span - n * rs) / 2.0;
            for (k, c) in reading.chars().enumerate() {
                draw_char(&mut img, &font, c, x + size * 0.5 + rs * 0.55, start + k as f32 * rs, rs);
            }
        }
    }
    draw_h(&mut img, &font, "雨の図書館", 130.0, 92.0, 22.0);
    draw_h(&mut img, &font, "12", W as f32 / 2.0 - 12.0, H as f32 - 110.0, 24.0);
    img
}

/// The sample book: one page with what an OCR pass gives, partly checked already.
pub fn sample_project() -> Project {
    let mut pr = Project::default();
    pr.info.title = "雨の図書館（見本）".into();
    pr.info.title_kana = "アメノトショカン".into();
    pr.info.author = "見本 太郎".into();
    pr.info.author_kana = "ミホンタロウ".into();
    let pid = pr.new_id();
    let mut page = Page::new(pid, PageSource::Sample(1));
    page.size = Some((W, H));
    page.status = PageStatus::Read;
    page.folio = "12".into();
    for (i, p) in layout().into_iter().enumerate() {
        let x = col_x(p.col);
        let size = if p.heading { CHAR * 1.25 } else { CHAR };
        let top = if p.heading { TOP + CHAR * 3.0 } else { TOP };
        let n = p.plain.chars().count();
        let id = pr.new_id();
        let mut l = Line::new(id, BBox::new(x - size * 0.62, top - 6.0, x + size * 0.62, top + n as f32 * size + 6.0), true);
        l.kind = if p.heading { LineKind::Heading } else { LineKind::Body };
        let mut plain: Vec<String> = p.plain.chars().map(|c| c.to_string()).collect();
        let mut probs = vec![0.99f32; n];
        let mut alts = vec![vec![]; n];
        // two misreadings to show how unsure characters are flagged
        if i == 1 {
            if let Some(k) = p.plain.chars().position(|c| c == '匂') {
                plain[k] = "句".into();
                probs[k] = 0.41;
                alts[k] = vec![("匂".to_string(), 0.37), ("旬".to_string(), 0.08)];
            }
        }
        if i == 6 {
            if let Some(k) = p.plain.chars().position(|c| c == '頁') {
                plain[k] = "貢".into();
                probs[k] = 0.52;
                alts[k] = vec![("頁".to_string(), 0.33), ("員".to_string(), 0.05)];
            }
        }
        l.chars = (0..n)
            .map(|k| {
                let cy0 = top + k as f32 * size;
                CharGuess {
                    ch: plain[k].clone(),
                    p: probs[k],
                    pos: (k as f32 + 0.5) / n as f32 * (n as f32 * size) / (n as f32 * size + 12.0) + 6.0 / (n as f32 * size + 12.0),
                    alts: alts[k].clone(),
                    bbox: Some(BBox::new(x - size * 0.48, cy0, x + size * 0.48, cy0 + size)),
                }
            })
            .collect();
        l.ocr_text = plain.concat();
        let mut text = String::new();
        let pc: Vec<char> = l.ocr_text.chars().collect();
        let mut k = 0;
        for (a, b, r) in &p.ruby {
            text.extend(&pc[k..*a]);
            text.push_str(&ruby_markup(&pc[*a..*b].iter().collect::<String>(), r));
            k = *b;
        }
        text.extend(&pc[k..]);
        l.text = text;
        l.verified = i == 0 || i == 3;
        l.score = 0.9;
        let _ = p.first_of_para;
        // the furigana lines themselves, as the detector finds them
        for (a, b, reading) in &p.ruby {
            let rn = reading.chars().count() as f32;
            let span = (b - a) as f32 * size;
            let rs = (size * 0.5).min(span / rn.max(1.0));
            let start = top + *a as f32 * size + (span - rn * rs) / 2.0;
            let rx = x + size * 0.5 + rs * 0.55;
            let rid = pr.new_id();
            let mut r = Line::new(rid, BBox::new(rx - rs * 0.6, start - 2.0, rx + rs * 0.6, start + rn * rs + 2.0), true);
            r.kind = LineKind::Ruby;
            r.text = reading.clone();
            r.ocr_text = reading.clone();
            r.chars = reading.chars().enumerate().map(|(k, c)| CharGuess { ch: c.to_string(), p: 0.97, pos: (k as f32 + 0.5) / rn, alts: vec![], bbox: None }).collect();
            page.lines.push(r);
        }
        page.lines.push(l);
    }
    let rid = pr.new_id();
    let mut rh = Line::new(rid, BBox::new(124.0, 86.0, 246.0, 122.0), false);
    rh.kind = LineKind::RunningHead;
    rh.text = "雨の図書館".into();
    rh.ocr_text = rh.text.clone();
    page.lines.push(rh);
    let nid = pr.new_id();
    let mut pn = Line::new(nid, BBox::new(W as f32 / 2.0 - 18.0, H as f32 - 116.0, W as f32 / 2.0 + 18.0, H as f32 - 82.0), false);
    pn.kind = LineKind::PageNumber;
    pn.text = "12".into();
    pn.ocr_text = "12".into();
    page.lines.push(pn);
    crate::ocr::reading_order(&mut page.lines, true);
    pr.pages.push(page);
    pr.zones = vec![
        Zone { name: "Text area".into(), kind: ZoneKind::TextArea, rect: BBox::new(0.06, 0.09, 0.94, 0.90), pages: ZonePages::All, enabled: true },
        Zone { name: "Page number".into(), kind: ZoneKind::PageNumber, rect: BBox::new(0.40, 0.92, 0.60, 0.97), pages: ZonePages::All, enabled: true },
        Zone { name: "Header".into(), kind: ZoneKind::RunningHead, rect: BBox::new(0.06, 0.03, 0.40, 0.08), pages: ZonePages::All, enabled: true },
    ];
    pr
}
