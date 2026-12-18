//! Layout detection without a model: printed books keep their text in straight columns
//! (or rows), so the ink profile across the text area shows each line, and thin lines next
//! to thick ones are furigana. Every threshold is a setting the person tunes on a page.

use crate::model::{BBox, DetectSettings, Line, LineKind};
use image::{GrayImage, RgbImage};

/// Apply black-point and white-point leveling in place: pixels `<= black` become 0 (pure black),
/// pixels `>= white` become 255 (pure white), and values in between are stretched linearly.
pub fn apply_levels(img: &mut RgbImage, black: u8, white: u8) {
    if black == 0 && white == 255 {
        return;
    }
    let b = black.min(250) as f32;
    let w = (white as f32).max(b + 1.0);
    let span = w - b;
    let mut lut = [0u8; 256];
    for (v, out) in lut.iter_mut().enumerate() {
        let vf = v as f32;
        *out = if vf <= b {
            0
        } else if vf >= w {
            255
        } else {
            (((vf - b) / span) * 255.0).round().clamp(0.0, 255.0) as u8
        };
    }
    for byte in img.as_mut().iter_mut() {
        *byte = lut[*byte as usize];
    }
}

/// Return a leveled copy of `img`.
pub fn leveled(img: &RgbImage, black: u8, white: u8) -> RgbImage {
    let mut out = img.clone();
    apply_levels(&mut out, black, white);
    out
}

/// Suggest black and white points from the page's histogram so ink turns crisp
/// black and yellowed/gray paper turns pure white across all RGB channels.
pub fn auto_levels(img: &RgbImage) -> (u8, u8) {
    let (w, h) = img.dimensions();
    if w < 8 || h < 8 {
        return (0, 255);
    }
    let (x0, x1) = (w / 20, w - w / 20);
    let (y0, y1) = (h / 20, h - h / 20);
    let mut hist_dark = [0u64; 256];
    let mut hist_light = [0u64; 256];
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let p = img.get_pixel(x, y).0;
            let hi = p[0].max(p[1]).max(p[2]) as usize;
            let lo = p[0].min(p[1]).min(p[2]) as usize;
            hist_dark[hi] += 1;
            hist_light[lo] += 1;
        }
    }
    let total: u64 = hist_dark.iter().sum();
    if total == 0 {
        return (0, 255);
    }
    let mut acc = 0u64;
    let mut black = 0u8;
    for (i, &c) in hist_dark.iter().enumerate() {
        acc += c;
        if acc >= (total / 120).max(1) {
            black = (i as u8).saturating_add(12).clamp(15, 110);
            break;
        }
    }
    acc = 0;
    let mut white = 255u8;
    for (i, &c) in hist_light.iter().enumerate() {
        acc += c;
        if acc >= total * 75 / 100 {
            white = (i as u8).saturating_sub(6).clamp(black.saturating_add(45), 245);
            break;
        }
    }
    (black, white)
}

/// Otsu's threshold over the pixels inside `area`.
pub fn otsu(img: &GrayImage, area: &BBox) -> u8 {
    let mut hist = [0u64; 256];
    let (x0, y0, x1, y1) = px_bounds(img, area);
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            hist[img.get_pixel(x, y).0[0] as usize] += 1;
        }
    }
    let total: u64 = hist.iter().sum();
    if total == 0 {
        return 128;
    }
    let sum: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut sum_b, mut w_b, mut best, mut t) = (0.0, 0u64, 0.0, 128u8);
    for i in 0..256 {
        w_b += hist[i];
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += i as f64 * hist[i] as f64;
        let (m_b, m_f) = (sum_b / w_b as f64, (sum - sum_b) / w_f as f64);
        let between = w_b as f64 * w_f as f64 * (m_b - m_f).powi(2);
        if between > best {
            best = between;
            t = i as u8;
        }
    }
    t
}

fn px_bounds(img: &GrayImage, a: &BBox) -> (u32, u32, u32, u32) {
    let w = img.width() as f32;
    let h = img.height() as f32;
    let b = a.clamp(w, h);
    (b.x0 as u32, b.y0 as u32, (b.x1 as u32).min(img.width()), (b.y1 as u32).min(img.height()))
}

/// Guess whether the text inside `area` runs in columns (true) or rows (false): text lines
/// leave clean gaps between them, so the ink profile across the lines swings much more
/// than the profile along them.
pub fn guess_vertical(img: &GrayImage, area: &BBox, ink_offset: i32) -> Option<bool> {
    let (x0, y0, x1, y1) = px_bounds(img, area);
    if x1 <= x0 + 8 || y1 <= y0 + 8 {
        return None;
    }
    let t = (otsu(img, area) as i32 + ink_offset).clamp(1, 254) as u8;
    let mut cols = vec![0f64; (x1 - x0) as usize];
    let mut rows = vec![0f64; (y1 - y0) as usize];
    let mut ink = 0f64;
    for y in y0..y1 {
        for x in x0..x1 {
            if img.get_pixel(x, y).0[0] < t {
                cols[(x - x0) as usize] += 1.0;
                rows[(y - y0) as usize] += 1.0;
                ink += 1.0;
            }
        }
    }
    if ink < 50.0 {
        return None;
    }
    // smooth a little so single-pixel noise doesn't count as structure
    let swing = |v: &[f64]| -> f64 {
        let k = 2usize;
        let sm: Vec<f64> = (0..v.len())
            .map(|i| {
                let a = i.saturating_sub(k);
                let b = (i + k + 1).min(v.len());
                v[a..b].iter().sum::<f64>() / (b - a) as f64
            })
            .collect();
        let m = sm.iter().sum::<f64>() / sm.len().max(1) as f64;
        if m <= 0.0 {
            return 0.0;
        }
        // share of the profile that is (nearly) empty: the gaps between lines
        let empty = sm.iter().filter(|&&x| x < m * 0.08).count() as f64 / sm.len() as f64;
        let var = sm.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / sm.len() as f64;
        var.sqrt() / m + empty
    };
    let (sc, sr) = (swing(&cols), swing(&rows));
    if (sc - sr).abs() < 0.05 * sc.max(sr) {
        return None;
    }
    Some(sc > sr)
}

#[derive(Clone, Debug)]
pub struct Found {
    pub bbox: BBox,
    pub ruby: bool,
}

fn runs(profile: &[u32], min: u32) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut start = None;
    for (i, &v) in profile.iter().enumerate() {
        match (v >= min, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, profile.len()));
    }
    out
}

/// Find text lines inside `area` (page pixels). `vertical`: columns read top to bottom.
pub fn detect(img: &GrayImage, area: &BBox, vertical: bool, s: &DetectSettings) -> Vec<Found> {
    let (x0, y0, x1, y1) = px_bounds(img, area);
    if x1 <= x0 + 4 || y1 <= y0 + 4 {
        return vec![];
    }
    let t = (otsu(img, area) as i32 + s.ink_offset).clamp(1, 254) as u8;
    let dark = |x: u32, y: u32| img.get_pixel(x, y).0[0] < t;
    // across = the axis lines are stacked on; along = the reading direction
    let (a0, a1, l0, l1) = if vertical { (x0, x1, y0, y1) } else { (y0, y1, x0, x1) };
    let at = |a: u32, l: u32| if vertical { dark(a, l) } else { dark(l, a) };
    let mut profile = vec![0u32; (a1 - a0) as usize];
    for a in a0..a1 {
        let mut n = 0;
        for l in l0..l1 {
            if at(a, l) {
                n += 1;
            }
        }
        profile[(a - a0) as usize] = n;
    }
    let min_ink = ((l1 - l0) as f32 * 0.0015).max(2.0) as u32;
    let mut cols = runs(&profile, min_ink);
    let widths: Vec<f32> = cols.iter().map(|(a, b)| (b - a) as f32).filter(|&w| w >= 3.0).collect();
    let med = median(widths.clone());
    if med <= 0.0 {
        return vec![];
    }
    // join columns split by a hairline gap (a glyph with a white middle)
    let join = (s.join_gap / 100.0 * med).max(1.0);
    let mut merged: Vec<(usize, usize)> = vec![];
    for c in cols.drain(..) {
        if let Some(last) = merged.last_mut() {
            let gap = (c.0 - last.1) as f32;
            let both_full = (last.1 - last.0) as f32 > s.ruby_ratio * med && (c.1 - c.0) as f32 > s.ruby_ratio * med;
            if gap < join && !both_full {
                last.1 = c.1;
                continue;
            }
        }
        merged.push(c);
    }
    let med = median(merged.iter().map(|(a, b)| (b - a) as f32).filter(|&w| w >= 3.0).collect()).max(1.0);
    let mut found = vec![];
    for (ca, cb) in merged {
        let thick = (cb - ca) as f32;
        if thick < 2.0 {
            continue;
        }
        // where along the column is there ink?
        let mut along = vec![0u32; (l1 - l0) as usize];
        for l in l0..l1 {
            let mut n = 0;
            for a in (a0 + ca as u32)..(a0 + cb as u32) {
                if at(a, l) {
                    n += 1;
                }
            }
            along[(l - l0) as usize] = n;
        }
        let segs = runs(&along, 1);
        // join pieces separated by less than split_gap thicknesses (gaps between glyphs)
        let split = s.split_gap * thick.max(med * 0.5);
        let mut pieces: Vec<(usize, usize)> = vec![];
        for g in segs {
            if let Some(last) = pieces.last_mut() {
                if ((g.0 - last.1) as f32) < split {
                    last.1 = g.1;
                    continue;
                }
            }
            pieces.push(g);
        }
        for (pa, pb) in pieces {
            let len = (pb - pa) as f32;
            if len < s.min_len * thick.max(med * 0.5) {
                continue;
            }
            let pad = s.pad / 100.0 * thick;
            let (aa, ab) = (a0 as f32 + ca as f32 - pad, a0 as f32 + cb as f32 + pad);
            let (la, lb) = (l0 as f32 + pa as f32 - pad, l0 as f32 + pb as f32 + pad);
            let bbox = if vertical { BBox::new(aa, la, ab, lb) } else { BBox::new(la, aa, lb, ab) };
            found.push(Found { bbox: bbox.clamp(img.width() as f32, img.height() as f32), ruby: thick < s.ruby_ratio * med });
        }
    }
    // a thin line with no full line beside it is not furigana (a dash, a narrow column)
    let full: Vec<BBox> = found.iter().filter(|f| !f.ruby).map(|f| f.bbox).collect();
    for f in found.iter_mut().filter(|f| f.ruby) {
        let has_parent = full.iter().any(|p| {
            if vertical {
                let gap = f.bbox.x0 - p.x1;
                gap > -0.3 * p.w() && gap < 0.6 * p.w() && f.bbox.overlap_y(p) > 0.5 * f.bbox.h()
            } else {
                let gap = p.y0 - f.bbox.y1;
                gap > -0.3 * p.h() && gap < 0.6 * p.h() && f.bbox.overlap_x(p) > 0.5 * f.bbox.w()
            }
        });
        if !has_parent {
            f.ruby = false;
        }
    }
    if s.infer_ruby_not_at_top {
        let mut lines: Vec<Line> = found
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let mut l = Line::new(i as u64 + 1, f.bbox, vertical);
                if f.ruby {
                    l.kind = LineKind::Ruby;
                }
                l
            })
            .collect();
        crate::ocr::classify_ruby(&mut lines, s.ruby_ratio, true);
        found = lines
            .into_iter()
            .map(|l| Found {
                bbox: l.bbox,
                ruby: l.kind == LineKind::Ruby,
            })
            .collect();
    }
    found
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn percentile(mut v: Vec<f32>, pct: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let idx = (((v.len() - 1) as f32 * pct.clamp(0.0, 1.0)).round() as usize).min(v.len() - 1);
    v[idx]
}

/// Update each character's normalized position `pos` (0..1 along `line.bbox`) from its 2D
/// `bbox` when present.
pub fn refresh_char_positions(line: &mut Line) {
    let (start, len) = if line.vertical { (line.bbox.y0, line.bbox.h().max(1.0)) } else { (line.bbox.x0, line.bbox.w().max(1.0)) };
    for c in line.chars.iter_mut() {
        if let Some(cb) = c.bbox {
            let center = if line.vertical { cb.cy() } else { cb.cx() };
            c.pos = ((center - start) / len).clamp(0.0, 1.0);
        }
    }
}

/// What happened when tightening a single line box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TightenOutcome {
    pub line_id: u64,
    pub kind: LineKind,
    pub before: BBox,
    pub after: BBox,
    pub expanded: BBox,
    pub shrank: bool,
    pub shrank_past_ruby: bool,
    pub could_expand: bool,
}

/// Dark pixels lying on each side of a box's outline (left, top, right, bottom), after the
/// page's black/white levels. Any count above zero or two means ink still touches that side:
/// the box cuts a character and that side should grow.
pub fn edge_ink(img: &RgbImage, b: &BBox, black: u8, white: u8) -> [usize; 4] {
    let (w, h) = (img.width() as i64, img.height() as i64);
    let x0 = (b.x0.round() as i64).clamp(0, w - 1);
    let y0 = (b.y0.round() as i64).clamp(0, h - 1);
    let x1 = ((b.x1.round() as i64) - 1).clamp(x0, w - 1);
    let y1 = ((b.y1.round() as i64) - 1).clamp(y0, h - 1);
    let span = (white as i32 - black as i32).max(1);
    let luma = |x: i64, y: i64| -> u8 {
        let p = img.get_pixel(x as u32, y as u32).0;
        let v = (p[0] as i32 * 3 + p[1] as i32 * 6 + p[2] as i32) / 10;
        ((v - black as i32) * 255 / span).clamp(0, 255) as u8
    };
    // the threshold between ink and paper around this box
    let (mx, my) = ((x1 - x0) / 4 + 2, (y1 - y0) / 4 + 2);
    let mut hist = [0u64; 256];
    let step = (((x1 - x0 + 2 * mx) * (y1 - y0 + 2 * my)) / 60_000).max(1) as usize;
    for y in ((y0 - my).max(0)..=(y1 + my).min(h - 1)).step_by(step) {
        for x in ((x0 - mx).max(0)..=(x1 + mx).min(w - 1)).step_by(step) {
            hist[luma(x, y) as usize] += 1;
        }
    }
    let thr = ink_threshold(&hist);
    let dark = |x: i64, y: i64| luma(x, y) < thr;
    [
        (y0..=y1).filter(|&y| dark(x0, y)).count(),
        (x0..=x1).filter(|&x| dark(x, y0)).count(),
        (y0..=y1).filter(|&y| dark(x1, y)).count(),
        (x0..=x1).filter(|&x| dark(x, y1)).count(),
    ]
}

/// Compute a reliable ink threshold for a crop (works both before and after black/white leveling).
/// Uses the midpoint between Otsu's dark-class mean and light-class (paper) mean so contrast-stretched
/// histograms with empty plateau bins never lock onto 0 or near-white paper grain.
fn ink_threshold(hist: &[u64; 256]) -> u8 {
    let total: u64 = hist.iter().sum();
    if total == 0 {
        return 128;
    }
    let sum: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut sum_b, mut w_b, mut best) = (0.0, 0u64, 0.0);
    let (mut best_mb, mut best_mf) = (60.0, 240.0);
    for (i, &c) in hist.iter().enumerate() {
        w_b += c;
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += i as f64 * c as f64;
        let (m_b, m_f) = (sum_b / w_b as f64, (sum - sum_b) / w_f as f64);
        let between = w_b as f64 * w_f as f64 * (m_b - m_f).powi(2);
        if between > best {
            best = between;
            best_mb = m_b;
            best_mf = m_f;
        }
    }
    if best <= 0.0 || best_mf - best_mb < 18.0 {
        let mean = sum / total as f64;
        return if mean < 110.0 { 145 } else { 110 };
    }
    let mid = (best_mb + best_mf) * 0.5;
    let max_t = (best_mf - 14.0).clamp(45.0, 205.0);
    mid.round().clamp(45.0, max_t) as u8
}

/// Find the bounding box of dark ink inside `search`, ignoring pixels inside `exclude_boxes`.
/// When `trim_side` is given (`Some((vertical, ruby_on_positive_side))`), also checks for a
/// whitespace valley separating the main column from a furigana sliver near the ruby edge.
fn find_ink_bbox(
    img: &RgbImage,
    search: &BBox,
    exclude_boxes: &[BBox],
    trim_side: Option<(bool, bool)>,
) -> Option<BBox> {
    let (iw, ih) = (img.width(), img.height());
    if iw < 4 || ih < 4 {
        return None;
    }
    let x0 = (search.x0.floor().max(0.0) as u32).min(iw.saturating_sub(2));
    let y0 = (search.y0.floor().max(0.0) as u32).min(ih.saturating_sub(2));
    let x1 = (search.x1.ceil().max(0.0) as u32).clamp(x0 + 2, iw);
    let y1 = (search.y1.ceil().max(0.0) as u32).clamp(y0 + 2, ih);
    let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);

    let mut hist = [0u64; 256];
    let mut luma = vec![255u8; cw * ch];
    let mut masked = vec![false; cw * ch];
    for dy in 0..ch {
        let py = y0 + dy as u32;
        let fy = py as f32 + 0.5;
        for dx in 0..cw {
            let px = x0 + dx as u32;
            let fx = px as f32 + 0.5;
            if exclude_boxes.iter().any(|eb| eb.contains(fx, fy)) {
                masked[dy * cw + dx] = true;
                continue;
            }
            let p = img.get_pixel(px, py).0;
            let v = ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8;
            luma[dy * cw + dx] = v;
            hist[v as usize] += 1;
        }
    }
    let t = ink_threshold(&hist);
    let mut dark = vec![false; cw * ch];
    for i in 0..cw * ch {
        dark[i] = !masked[i] && luma[i] < t;
    }

    // If a touching ruby box sits on one side (or a ruby box overlaps a parent line on the other),
    // step across any clear whitespace valley separating the main ink from the adjacent column's sliver.
    if let Some((vertical, cut_positive_side)) = trim_side {
        if vertical && cw >= 10 {
            let mut col_ink = vec![0u32; cw];
            for dy in 0..ch {
                for dx in 0..cw {
                    if dark[dy * cw + dx] {
                        col_ink[dx] += 1;
                    }
                }
            }
            let total_ink: u32 = col_ink.iter().sum();
            if total_ink > 0 {
                if cut_positive_side {
                    // Trim a furigana sliver near the right edge if separated by a zero-ink gap
                    let start_scan = (cw * 58 / 100).max(4);
                    let mut acc_right = 0u32;
                    let mut cut_dx = None;
                    for dx in (start_scan..cw).rev() {
                        acc_right += col_ink[dx];
                        if col_ink[dx] == 0 && acc_right > 0 && (total_ink - acc_right) >= total_ink * 65 / 100 {
                            cut_dx = Some(dx);
                        }
                    }
                    if let Some(cdx) = cut_dx {
                        for dy in 0..ch {
                            for dx in cdx..cw {
                                dark[dy * cw + dx] = false;
                            }
                        }
                    }
                } else {
                    // For a ruby box overlapping a parent line on the left: trim parent sliver on the left
                    let end_scan = (cw * 45 / 100).min(cw.saturating_sub(4));
                    let mut acc_left = 0u32;
                    let mut cut_dx = None;
                    for dx in 0..=end_scan {
                        acc_left += col_ink[dx];
                        if col_ink[dx] == 0 && acc_left > 0 && (total_ink - acc_left) >= total_ink * 45 / 100 {
                            cut_dx = Some(dx);
                        }
                    }
                    if let Some(cdx) = cut_dx {
                        for dy in 0..ch {
                            for dx in 0..=cdx {
                                dark[dy * cw + dx] = false;
                            }
                        }
                    }
                }
            }
        } else if !vertical && ch >= 10 {
            let mut row_ink = vec![0u32; ch];
            for dy in 0..ch {
                for dx in 0..cw {
                    if dark[dy * cw + dx] {
                        row_ink[dy] += 1;
                    }
                }
            }
            let total_ink: u32 = row_ink.iter().sum();
            if total_ink > 0 && !cut_positive_side {
                // Horizontal line with ruby above (negative Y side): trim top sliver
                let end_scan = (ch * 42 / 100).min(ch.saturating_sub(4));
                let mut acc_top = 0u32;
                let mut cut_dy = None;
                for dy in 0..=end_scan {
                    acc_top += row_ink[dy];
                    if row_ink[dy] == 0 && acc_top > 0 && (total_ink - acc_top) >= total_ink * 65 / 100 {
                        cut_dy = Some(dy);
                    }
                }
                if let Some(cdy) = cut_dy {
                    for dy in 0..=cdy {
                        for dx in 0..cw {
                            dark[dy * cw + dx] = false;
                        }
                    }
                }
            }
        }
    }

    let comps = crate::ocr::components(cw, ch, |i| dark[i]);
    let max_count = comps.iter().map(|c| c.count).max().unwrap_or(0);
    let min_keep = if max_count >= 12 { 3 } else { 1 };
    let mut ink: Option<BBox> = None;
    for c in comps.iter().filter(|c| c.count >= min_keep) {
        let cb = BBox::new(
            x0 as f32 + c.x0 as f32,
            y0 as f32 + c.y0 as f32,
            x0 as f32 + c.x1 as f32 + 1.0,
            y0 as f32 + c.y1 as f32 + 1.0,
        );
        ink = Some(match ink {
            Some(u) => u.union(&cb),
            None => cb,
        });
    }
    ink
}

/// Tighten a line's box around its ink and/or spotted character boxes.
/// By default (`allow_expand == false`), every edge only shrinks or stays unchanged (never expands),
/// and any edge touching or overlapping a ruby box in `ruby_boxes` shrinks past that ruby box.
pub fn tighten_line_with_ruby(
    img: &RgbImage,
    line: &mut Line,
    _pad_pct: f32,
    _em_hint: Option<f32>,
    ruby_boxes: &[BBox],
    exclude_char_boxes: &[BBox],
    allow_expand: bool,
) -> TightenOutcome {
    let (pw, ph) = (img.width() as f32, img.height() as f32);
    let orig = line.bbox.clamp(pw, ph);
    let outcome = TightenOutcome {
        line_id: line.id,
        kind: line.kind,
        before: orig,
        after: orig,
        expanded: orig,
        shrank: false,
        shrank_past_ruby: false,
        could_expand: false,
    };
    if pw < 4.0 || ph < 4.0 || orig.w() < 4.0 || orig.h() < 4.0 {
        return outcome;
    }

    // 1) Determine ruby-exclusion bounds when a non-ruby line box touches or overlaps a ruby box
    let (mut min_x0, mut min_y0, mut max_x1, mut max_y1) = (orig.x0, orig.y0, orig.x1, orig.y1);
    let (mut touch_right, mut touch_left, mut touch_top, mut touch_bottom) = (false, false, false, false);
    let mut exclude: Vec<BBox> = Vec::new();

    if line.kind != LineKind::Ruby {
        for rb in ruby_boxes {
            if line.vertical {
                let ov_y = orig.overlap_y(rb);
                let gap_x = orig.x0.max(rb.x0) - orig.x1.min(rb.x1);
                if ov_y > 1.0 && gap_x <= 3.0 {
                    exclude.push(BBox::new(rb.x0 - 1.5, rb.y0 - 1.5, rb.x1 + 1.5, rb.y1 + 1.5));
                    if rb.cx() >= orig.cx() && rb.x0 > orig.x0 + 6.0 {
                        let cut = (rb.x0 - 1.5).max(orig.x0 + 6.0);
                        if cut < max_x1 {
                            max_x1 = cut;
                            touch_right = true;
                        }
                    } else if rb.cx() < orig.cx() && rb.x1 < orig.x1 - 6.0 {
                        let cut = (rb.x1 + 1.5).min(orig.x1 - 6.0);
                        if cut > min_x0 {
                            min_x0 = cut;
                            touch_left = true;
                        }
                    }
                }
            } else {
                let ov_x = orig.overlap_x(rb);
                let gap_y = orig.y0.max(rb.y0) - orig.y1.min(rb.y1);
                if ov_x > 1.0 && gap_y <= 3.0 {
                    exclude.push(BBox::new(rb.x0 - 1.5, rb.y0 - 1.5, rb.x1 + 1.5, rb.y1 + 1.5));
                    if rb.cy() <= orig.cy() && rb.y1 < orig.y1 - 6.0 {
                        let cut = (rb.y1 + 1.5).min(orig.y1 - 6.0);
                        if cut > min_y0 {
                            min_y0 = cut;
                            touch_top = true;
                        }
                    } else if rb.cy() > orig.cy() && rb.y0 > orig.y0 + 6.0 {
                        let cut = (rb.y0 - 1.5).max(orig.y0 + 6.0);
                        if cut < max_y1 {
                            max_y1 = cut;
                            touch_bottom = true;
                        }
                    }
                }
            }
        }
    } else {
        // When tightening a ruby box, mask out spotted character boxes of parent body lines
        for cb in exclude_char_boxes {
            if orig.overlap_x(cb) > 0.0 && orig.overlap_y(cb) > 0.0 {
                exclude.push(BBox::new(cb.x0 - 0.5, cb.y0 - 0.5, cb.x1 + 0.5, cb.y1 + 0.5));
            }
        }
    }

    let work_box = BBox::new(min_x0, min_y0, max_x1, max_y1);

    // 2) Collect spotted character boxes for this line (excluding any that sit inside a ruby box)
    let raw_cboxes: Vec<BBox> = line
        .chars
        .iter()
        .filter_map(|c| c.bbox)
        .map(|b| b.clamp(pw, ph))
        .filter(|b| b.w() >= 1.5 && b.h() >= 1.5)
        .filter(|b| {
            if line.kind == LineKind::Ruby {
                return true;
            }
            let area = (b.w() * b.h()).max(1.0);
            !ruby_boxes.iter().any(|rb| (b.overlap_x(rb) * b.overlap_y(rb)) / area > 0.25)
                && (!touch_left || b.cx() >= min_x0 - 1.0)
                && (!touch_right || b.cx() <= max_x1 + 1.0)
                && (!touch_top || b.cy() >= min_y0 - 1.0)
                && (!touch_bottom || b.cy() <= max_y1 + 1.0)
        })
        .collect();

    // Clipped character boxes within the ruby-safe boundary
    let safe_cboxes: Vec<BBox> = raw_cboxes
        .iter()
        .map(|b| BBox::new(b.x0.max(min_x0), b.y0.max(min_y0), b.x1.min(max_x1), b.y1.min(max_y1)))
        .filter(|b| b.w() >= 1.5 && b.h() >= 1.5)
        .collect();

    let cb_union = safe_cboxes.iter().copied().reduce(|a, b| a.union(&b));
    let raw_cb_union = raw_cboxes.iter().copied().reduce(|a, b| a.union(&b));
    let plain_len = line.plain().chars().count();
    let all_chars_spotted = !safe_cboxes.is_empty() && safe_cboxes.len() >= plain_len.max(1);

    // 3) Search for ink inside `work_box` (constrained across the column by `cb_union` when present)
    let ink_search = match cb_union {
        Some(cu) => {
            if all_chars_spotted {
                BBox::new(
                    cu.x0.max(work_box.x0),
                    cu.y0.max(work_box.y0),
                    cu.x1.min(work_box.x1),
                    cu.y1.min(work_box.y1),
                )
            } else if line.vertical {
                BBox::new(cu.x0.max(work_box.x0), work_box.y0, cu.x1.min(work_box.x1), work_box.y1)
            } else {
                BBox::new(work_box.x0, cu.y0.max(work_box.y0), work_box.x1, cu.y1.min(work_box.y1))
            }
        }
        None => work_box,
    };

    let trim_side = if line.kind == LineKind::Ruby {
        Some((line.vertical, false))
    } else if line.vertical && (touch_right || !ruby_boxes.is_empty()) {
        Some((true, true))
    } else if !line.vertical && (touch_top || !ruby_boxes.is_empty()) {
        Some((false, false))
    } else {
        None
    };

    let ink = find_ink_bbox(img, &ink_search, &exclude, trim_side);

    // 4) Combine character boxes and leveled ink so the box always tightens inside the character boxes / ink
    let tight = match (cb_union, ink) {
        (Some(cu), Some(ib)) => {
            let ib_pad = BBox::new(ib.x0 - 1.0, ib.y0 - 1.0, ib.x1 + 1.0, ib.y1 + 1.0);
            if line.vertical {
                let tx0 = ib_pad.x0.clamp(cu.x0, (cu.x1 - 2.0).max(cu.x0));
                let tx1 = ib_pad.x1.clamp((tx0 + 2.0).min(cu.x1), cu.x1);
                let (ty0, mut ty1) = if all_chars_spotted {
                    let y0 = ib_pad.y0.clamp(cu.y0, (cu.y1 - 2.0).max(cu.y0));
                    let y1 = ib_pad.y1.clamp((y0 + 2.0).min(cu.y1), cu.y1);
                    (y0, y1)
                } else {
                    (ib_pad.y0.min(cu.y0), ib_pad.y1.max(cu.y1))
                };
                if line.plain().ends_with(['。', '、', '．', '，']) {
                    ty1 = ty1.max(cu.y1);
                }
                BBox::new(tx0, ty0, tx1, ty1)
            } else {
                let ty0 = ib_pad.y0.clamp(cu.y0, (cu.y1 - 2.0).max(cu.y0));
                let ty1 = ib_pad.y1.clamp((ty0 + 2.0).min(cu.y1), cu.y1);
                let (tx0, mut tx1) = if all_chars_spotted {
                    let x0 = ib_pad.x0.clamp(cu.x0, (cu.x1 - 2.0).max(cu.x0));
                    let x1 = ib_pad.x1.clamp((x0 + 2.0).min(cu.x1), cu.x1);
                    (x0, x1)
                } else {
                    (ib_pad.x0.min(cu.x0), ib_pad.x1.max(cu.x1))
                };
                if line.plain().ends_with(['。', '、', '．', '，']) {
                    tx1 = tx1.max(cu.x1);
                }
                BBox::new(tx0, ty0, tx1, ty1)
            }
        }
        (Some(cu), None) => cu,
        (None, Some(ib)) => BBox::new(ib.x0 - 1.5, ib.y0 - 1.5, ib.x1 + 1.5, ib.y1 + 1.5),
        (None, None) => {
            if touch_right || touch_left || touch_top || touch_bottom {
                work_box
            } else {
                return outcome;
            }
        }
    };

    let tight = BBox::new(
        tight.x0.max(min_x0),
        tight.y0.max(min_y0),
        tight.x1.min(max_x1),
        tight.y1.min(max_y1),
    )
    .clamp(pw, ph);

    // 5) Shrink-only result: every edge is clamped to `orig` so it NEVER expands
    let mut after = BBox::new(
        tight.x0.max(orig.x0),
        tight.y0.max(orig.y0),
        tight.x1.min(orig.x1),
        tight.y1.min(orig.y1),
    );
    if after.w() < 4.0 {
        after.x0 = orig.x0;
        after.x1 = orig.x1;
    }
    if after.h() < 4.0 {
        after.y0 = orig.y0;
        after.y1 = orig.y1;
    }

    // 6) Check whether character boxes or clipped ink extend outside `orig` (for optional expand prompt)
    let mut expanded = after;
    if let Some(rcu) = raw_cb_union {
        let ex0 = if touch_left { after.x0 } else { after.x0.min(rcu.x0) };
        let ey0 = if touch_top { after.y0 } else { after.y0.min(rcu.y0) };
        let ex1 = if touch_right { after.x1 } else { after.x1.max(rcu.x1) };
        let ey1 = if touch_bottom { after.y1 } else { after.y1.max(rcu.y1) };
        expanded = BBox::new(ex0, ey0, ex1, ey1).clamp(pw, ph);
    } else if let Some(ib) = ink {
        // Without char boxes, check if ink was right up against an edge of `orig` and continues outside
        let probe = BBox::new(
            if touch_left { orig.x0 } else { (orig.x0 - 6.0).max(0.0) },
            if touch_top { orig.y0 } else { (orig.y0 - 6.0).max(0.0) },
            if touch_right { max_x1 } else { (orig.x1 + 6.0).min(pw) },
            if touch_bottom { max_y1 } else { (orig.y1 + 6.0).min(ph) },
        );
        let touches_edge = (ib.x0 - orig.x0).abs() <= 1.0
            || (ib.y0 - orig.y0).abs() <= 1.0
            || (orig.x1 - ib.x1).abs() <= 1.0
            || (orig.y1 - ib.y1).abs() <= 1.0;
        if touches_edge {
            if let Some(obe) = find_ink_bbox(img, &probe, &exclude, trim_side) {
                let ex0 = if (ib.x0 - orig.x0).abs() <= 1.0 && !touch_left { after.x0.min(obe.x0 - 1.0) } else { after.x0 };
                let ey0 = if (ib.y0 - orig.y0).abs() <= 1.0 && !touch_top { after.y0.min(obe.y0 - 1.0) } else { after.y0 };
                let ex1 = if (orig.x1 - ib.x1).abs() <= 1.0 && !touch_right { after.x1.max(obe.x1 + 1.0) } else { after.x1 };
                let ey1 = if (orig.y1 - ib.y1).abs() <= 1.0 && !touch_bottom { after.y1.max(obe.y1 + 1.0) } else { after.y1 };
                expanded = BBox::new(ex0, ey0, ex1, ey1).clamp(pw, ph);
            }
        }
    }

    let could_expand = (orig.x0 - expanded.x0) > 1.5
        || (orig.y0 - expanded.y0) > 1.5
        || (expanded.x1 - orig.x1) > 1.5
        || (expanded.y1 - orig.y1) > 1.5;

    let applied = if allow_expand { expanded } else { after };
    line.bbox = applied;
    refresh_char_positions(line);

    let shrank = (after.x0 - orig.x0) > 0.4
        || (after.y0 - orig.y0) > 0.4
        || (orig.x1 - after.x1) > 0.4
        || (orig.y1 - after.y1) > 0.4;
    let shrank_past_ruby = (touch_right && (orig.x1 - after.x1) > 0.4)
        || (touch_left && (after.x0 - orig.x0) > 0.4)
        || (touch_top && (after.y0 - orig.y0) > 0.4)
        || (touch_bottom && (orig.y1 - after.y1) > 0.4);

    TightenOutcome {
        line_id: line.id,
        kind: line.kind,
        before: orig,
        after,
        expanded,
        shrank,
        shrank_past_ruby,
        could_expand,
    }
}

/// Tighten a single line box (shrink-only by default).
pub fn tighten_line(img: &RgbImage, line: &mut Line, pad_pct: f32, em_hint: Option<f32>) -> TightenOutcome {
    tighten_line_with_ruby(img, line, pad_pct, em_hint, &[], &[], false)
}

/// Bulk-tighten all non-ignored line boxes on a page:
/// 1) Tightens furigana (ruby) boxes first (excluding parent body character boxes) so their bounds are tight.
/// 2) Tightens all body/heading/caption/other line boxes around their character boxes and leveled ink,
///    shrinking any line box that touches or overlaps a ruby box past that ruby box.
/// 3) Never expands any edge when `allow_expand == false`; records `could_expand` and `expanded` for any
///    box whose spotted characters or ink extend outside its current edges.
pub fn tighten_page_lines(
    img: &RgbImage,
    lines: &mut [Line],
    pad_pct: f32,
    em_hint: Option<f32>,
    allow_expand: bool,
) -> Vec<TightenOutcome> {
    let body_char_boxes: Vec<BBox> = lines
        .iter()
        .filter(|l| l.kind != LineKind::Ruby && l.kind != LineKind::Ignore)
        .flat_map(|l| l.chars.iter().filter_map(|c| c.bbox))
        .collect();

    let mut outcomes_by_idx: Vec<Option<TightenOutcome>> = vec![None; lines.len()];

    // Pass 1: tighten ruby boxes first so their boundaries are crisp before separating touching body lines
    for (i, l) in lines.iter_mut().enumerate() {
        if l.kind == LineKind::Ruby {
            outcomes_by_idx[i] = Some(tighten_line_with_ruby(img, l, pad_pct, em_hint, &[], &body_char_boxes, allow_expand));
        }
    }

    let ruby_boxes: Vec<BBox> = lines
        .iter()
        .filter(|l| l.kind == LineKind::Ruby)
        .map(|l| l.bbox)
        .collect();

    // Pass 2: tighten all non-ruby, non-ignored lines, shrinking past any touching ruby boxes
    for (i, l) in lines.iter_mut().enumerate() {
        if l.kind != LineKind::Ruby && l.kind != LineKind::Ignore {
            outcomes_by_idx[i] = Some(tighten_line_with_ruby(img, l, pad_pct, em_hint, &ruby_boxes, &[], allow_expand));
        }
    }

    outcomes_by_idx.into_iter().flatten().collect()
}

/// Expand (or shrink when `step_pct < 0.0`) a line box on all 4 sides by `step_pct` % of its
/// thickness (at least 2 pixels).
pub fn expand_line(line: &mut Line, step_pct: f32, page_w: f32, page_h: f32) {
    let delta = (line.thickness() * step_pct.abs() / 100.0).max(2.0) * step_pct.signum();
    let (nx0, ny0, nx1, ny1) = (line.bbox.x0 - delta, line.bbox.y0 - delta, line.bbox.x1 + delta, line.bbox.y1 + delta);
    if nx1 - nx0 >= 6.0 && ny1 - ny0 >= 6.0 {
        line.bbox = BBox::new(nx0, ny0, nx1, ny1).clamp(page_w, page_h);
        refresh_char_positions(line);
    }
}

/// The standard thickness (width for vertical lines, height for horizontal lines) of body
/// text lines on the page, ignoring furigana and narrow punctuation-only lines.
pub fn standard_body_thickness(lines: &[Line]) -> Option<f32> {
    let mut long: Vec<f32> = lines
        .iter()
        .filter(|l| l.kind == LineKind::Body && l.length_along() >= 2.5 * l.thickness())
        .map(|l| l.thickness())
        .collect();
    if long.is_empty() {
        long = lines
            .iter()
            .filter(|l| l.kind != LineKind::Ruby && l.kind != LineKind::Ignore)
            .map(|l| l.thickness())
            .collect();
    }
    if long.is_empty() {
        return None;
    }
    // Use the 65th percentile so lines containing only narrow kana/quotes don't shrink the column width
    Some(percentile(long, 0.65).max(8.0))
}

/// Give every non-ruby line box on a page the same thickness (`standard_body_thickness`),
/// centered on its characters, while preserving larger chapter headings.
pub fn normalize_line_thickness(lines: &mut [Line], page_w: f32, page_h: f32) -> Option<f32> {
    let target = standard_body_thickness(lines)?;
    let half = target * 0.5;
    for l in lines.iter_mut() {
        if l.kind == LineKind::Ruby || l.kind == LineKind::Ignore {
            continue;
        }
        // Chapter headings are often set in a larger font: don't shrink a thicker heading
        if matches!(l.kind, LineKind::Heading | LineKind::Subheading) && l.thickness() > target * 1.15 {
            continue;
        }
        if matches!(l.kind, LineKind::PageNumber | LineKind::RunningHead) {
            continue;
        }
        // Center on spotted character boxes when available, otherwise on the current box center
        let cboxes: Vec<BBox> = l.chars.iter().filter_map(|c| c.bbox).collect();
        if l.vertical {
            let cx = if !cboxes.is_empty() {
                median(cboxes.iter().map(|b| b.cx()).collect())
            } else {
                l.bbox.cx()
            };
            l.bbox = BBox::new(cx - half, l.bbox.y0, cx + half, l.bbox.y1).clamp(page_w, page_h);
        } else {
            let cy = if !cboxes.is_empty() {
                median(cboxes.iter().map(|b| b.cy()).collect())
            } else {
                l.bbox.cy()
            };
            l.bbox = BBox::new(l.bbox.x0, cy - half, l.bbox.x1, cy + half).clamp(page_w, page_h);
        }
        refresh_char_positions(l);
    }
    Some(target)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn edge_ink_finds_the_sides_that_cut_a_character() {
        let mut img = RgbImage::from_pixel(200, 200, image::Rgb([245, 243, 238]));
        // a "character" from x 60..100, y 60..140
        for y in 60..140 {
            for x in 60..100 {
                if (x + y) % 3 != 0 {
                    img.put_pixel(x, y, image::Rgb([30, 30, 30]));
                }
            }
        }
        // a box cutting its right side and bottom
        let cut = edge_ink(&img, &BBox::new(50.0, 50.0, 90.0, 120.0), 0, 255);
        assert_eq!(cut[0], 0, "{cut:?}");
        assert_eq!(cut[1], 0, "{cut:?}");
        assert!(cut[2] > 10 && cut[3] > 10, "{cut:?}");
        // a box clear of it on every side
        assert_eq!(edge_ink(&img, &BBox::new(50.0, 50.0, 110.0, 150.0), 0, 255), [0, 0, 0, 0]);
    }
    #[test]
    fn finds_columns_and_furigana() {
        let img = crate::sample::sample_page(1);
        let gray = image::DynamicImage::ImageRgb8(img).to_luma8();
        let (w, h) = (gray.width() as f32, gray.height() as f32);
        let area = crate::model::BBox::new(w * 0.06, h * 0.09, w * 0.94, h * 0.90);
        let s = crate::model::DetectSettings::default();
        let found = super::detect(&gray, &area, true, &s);
        let ruby = found.iter().filter(|f| f.ruby).count();
        for f in &found {
            eprintln!("{:?} ruby={}", f.bbox, f.ruby);
        }
        assert!(found.len() - ruby >= 9, "body lines: {}", found.len() - ruby);
        assert!(ruby >= 4, "furigana: {ruby}");
    }

    #[test]
    fn levels_tighten_expand_and_uniform_thickness_work() {
        let img = crate::sample::sample_page(1);
        let (b, w) = super::auto_levels(&img);
        assert!(b > 0 && w < 255 && b < w);
        let leveled = super::leveled(&img, b, w);
        // Paper corner should now be pure white (255, 255, 255)
        assert_eq!(leveled.get_pixel(10, 10).0, [255, 255, 255]);

        let mut pr = crate::sample::sample_project();
        let (pw, ph) = (img.width() as f32, img.height() as f32);
        // Artificially bloat one line box and narrow another
        let body_idx: Vec<usize> = pr.pages[0]
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == crate::model::LineKind::Body)
            .map(|(i, _)| i)
            .collect();
        let i0 = body_idx[0];
        let i1 = body_idx[1];
        let orig_b0 = pr.pages[0].lines[i0].bbox;
        pr.pages[0].lines[i0].bbox = crate::model::BBox::new(orig_b0.x0 - 25.0, orig_b0.y0 - 40.0, orig_b0.x1 + 25.0, orig_b0.y1 + 40.0);
        super::tighten_line(&leveled, &mut pr.pages[0].lines[i0], 6.0, None);
        assert!(pr.pages[0].lines[i0].bbox.h() < orig_b0.h() + 20.0);

        let before_exp = pr.pages[0].lines[i0].bbox;
        super::expand_line(&mut pr.pages[0].lines[i0], 10.0, pw, ph);
        assert!(pr.pages[0].lines[i0].bbox.w() > before_exp.w());

        pr.pages[0].lines[i1].bbox.x1 = pr.pages[0].lines[i1].bbox.x0 + 18.0;
        let target = super::normalize_line_thickness(&mut pr.pages[0].lines, pw, ph).unwrap();
        for &bi in &body_idx {
            assert!((pr.pages[0].lines[bi].thickness() - target).abs() < 0.5);
        }
    }

    #[test]
    fn tighten_never_expands_after_leveling_and_shrinks_past_touching_ruby_in_bulk() {
        let img = crate::sample::sample_page(1);
        let (b, w) = super::auto_levels(&img);
        let leveled = super::leveled(&img, b, w);
        let mut pr = crate::sample::sample_project();

        // On the sample page, every body line has space between its character boxes and line box,
        // and the body lines that have furigana initially touch/overlap their ruby boxes.
        let outcomes = super::tighten_page_lines(&leveled, &mut pr.pages[0].lines, 20.0, None, false);
        assert!(!outcomes.is_empty());

        let mut past_ruby = 0;
        for out in &outcomes {
            // Every edge must strictly shrink or stay unchanged (never expand)
            assert!(out.after.x0 >= out.before.x0 - 1e-4, "expanded left: {:?}", out);
            assert!(out.after.y0 >= out.before.y0 - 1e-4, "expanded top: {:?}", out);
            assert!(out.after.x1 <= out.before.x1 + 1e-4, "expanded right: {:?}", out);
            assert!(out.after.y1 <= out.before.y1 + 1e-4, "expanded bottom: {:?}", out);
            if out.kind == crate::model::LineKind::Body {
                assert!(out.shrank, "body line with space around char boxes must shrink: {:?}", out);
                assert!(out.after.w() < out.before.w() - 4.0, "width did not shrink enough: {:?}", out);
            }
            if out.shrank_past_ruby {
                past_ruby += 1;
            }
        }
        assert!(past_ruby >= 3, "expected at least 3 body lines to shrink past touching ruby boxes, got {past_ruby}");

        // Verify no body line overlaps any ruby box after bulk tightening
        let rubies: Vec<crate::model::BBox> = pr.pages[0]
            .lines
            .iter()
            .filter(|l| l.kind == crate::model::LineKind::Ruby)
            .map(|l| l.bbox)
            .collect();
        for l in pr.pages[0].lines.iter().filter(|l| l.kind == crate::model::LineKind::Body) {
            for rb in &rubies {
                if l.bbox.overlap_y(rb) > 1.0 {
                    assert_eq!(
                        l.bbox.overlap_x(rb),
                        0.0,
                        "body line {:?} still touches/overlaps ruby box {:?}",
                        l.bbox,
                        rb
                    );
                }
            }
        }

        // Running bulk tighten a second time on already-tightened boxes must never expand any box
        let second = super::tighten_page_lines(&leveled, &mut pr.pages[0].lines, 20.0, None, false);
        for out in &second {
            assert!(out.after.x0 >= out.before.x0 - 1e-4);
            assert!(out.after.y0 >= out.before.y0 - 1e-4);
            assert!(out.after.x1 <= out.before.x1 + 1e-4);
            assert!(out.after.y1 <= out.before.y1 + 1e-4);
        }
    }

    #[test]
    fn tighten_shrinks_past_touching_ruby_even_without_char_boxes_and_flags_optional_expand() {
        let img = crate::sample::sample_page(1);
        let (b, w) = super::auto_levels(&img);
        let leveled = super::leveled(&img, b, w);
        let mut pr = crate::sample::sample_project();

        // Strip character boxes from all lines to test pure ink-based tightening after leveling
        for l in pr.pages[0].lines.iter_mut() {
            for c in l.chars.iter_mut() {
                c.bbox = None;
            }
        }
        let outcomes = super::tighten_page_lines(&leveled, &mut pr.pages[0].lines, 15.0, None, false);
        let past_ruby = outcomes.iter().filter(|o| o.shrank_past_ruby).count();
        assert!(past_ruby >= 3, "ink-only bulk tighten should shrink body lines past touching ruby boxes, got {past_ruby}");

        // Now test a box whose character box extends outside the current line box:
        // default tighten (`allow_expand = false`) must NOT expand it, but must set `could_expand = true`
        let mut pr2 = crate::sample::sample_project();
        let bi = pr2.pages[0].lines.iter().position(|l| l.kind == crate::model::LineKind::Body).unwrap();
        // Clip the bottom of the line box by 30px so the last character box extends outside
        pr2.pages[0].lines[bi].bbox.y1 -= 30.0;
        let clipped_y1 = pr2.pages[0].lines[bi].bbox.y1;
        let out = super::tighten_line(&leveled, &mut pr2.pages[0].lines[bi], 8.0, None);
        assert_eq!(out.after.y1, clipped_y1, "shrink-only tighten must not expand clipped bottom edge");
        assert!(out.could_expand, "must flag that the box could expand to fit clipped character boxes");
        assert!(out.expanded.y1 > clipped_y1 + 20.0, "expanded bbox should cover the clipped character");
    }
}
