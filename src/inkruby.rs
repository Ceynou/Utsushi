//! Furigana from ink: finds groups of ink that lie outside every line box, beside a line of
//! text (right of a vertical column, above a horizontal row), and proposes a furigana (ruby)
//! box for each group. Nothing is changed until the person applies the proposals; the new
//! boxes are then read and linked to the kanji beside them like any other furigana box.

use crate::model::{BBox, Line, LineKind};
use image::RgbImage;

/// One proposed furigana box and the line it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct InkRuby {
    pub bbox: BBox,
    pub parent_id: u64,
    pub parent_bbox: BBox,
    /// The line's box trimmed back so it no longer reaches over its furigana.
    pub parent_trim: Option<BBox>,
    pub vertical: bool,
}

/// The size of one body character on the page: CharSpot's character boxes when there are
/// enough of them, otherwise the usual thickness of a body line box.
pub fn char_size(lines: &[Line]) -> f32 {
    let mut sizes: Vec<f32> = lines
        .iter()
        .filter(|l| l.kind == LineKind::Body)
        .flat_map(|l| l.chars.iter().filter_map(|c| c.bbox))
        .map(|b| b.w().max(b.h()))
        .filter(|s| *s > 2.0)
        .collect();
    if sizes.len() >= 8 {
        sizes.sort_by(|a, b| a.total_cmp(b));
        // the upper middle: small kana and punctuation pull the plain median down
        return sizes[sizes.len() * 2 / 3];
    }
    crate::ocr::body_thickness(lines)
}

/// A dark-ink threshold for the whole page (between the ink and paper means).
fn page_threshold(gray: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &g in gray.iter().step_by(3) {
        hist[g as usize] += 1;
    }
    let total: u64 = hist.iter().sum();
    if total == 0 {
        return 128;
    }
    let sum: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut sum_b, mut w_b, mut best, mut t) = (0.0f64, 0u64, 0.0f64, 128usize);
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
        let m_b = sum_b / w_b as f64;
        let m_f = (sum - sum_b) / w_f as f64;
        let between = w_b as f64 * w_f as f64 * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            t = i;
        }
    }
    (t as u8).clamp(40, 215)
}

/// Where a line's own characters end on the furigana side: past their CharSpot boxes when
/// there are any, otherwise where the ink across the line stops (a padded box may reach
/// over its furigana). Returns the far edge (x for a vertical line, y for a horizontal one).
fn text_edge(line: &Line, gray: &[u8], w: usize, h: usize, thr: u8) -> f32 {
    let b = line.bbox;
    let boxes: Vec<BBox> = line.chars.iter().filter_map(|c| c.bbox).filter(|c| c.overlap_x(&b) > 0.0 && c.overlap_y(&b) > 0.0).collect();
    if boxes.len() * 2 >= line.chars.len().max(1) && !boxes.is_empty() {
        return if line.vertical { boxes.iter().map(|c| c.x1).fold(f32::MIN, f32::max).min(b.x1) } else { boxes.iter().map(|c| c.y0).fold(f32::MAX, f32::min).max(b.y0) };
    }
    // ink profile across the line: the run of inked columns (rows) holding the middle
    let (x0, y0) = (b.x0.max(0.0) as usize, b.y0.max(0.0) as usize);
    let (x1, y1) = ((b.x1.ceil() as usize).min(w), (b.y1.ceil() as usize).min(h));
    if x1 <= x0 || y1 <= y0 {
        return if line.vertical { b.x1 } else { b.y0 };
    }
    let (n, len) = if line.vertical { (x1 - x0, y1 - y0) } else { (y1 - y0, x1 - x0) };
    let prof: Vec<usize> = (0..n)
        .map(|i| {
            (0..len)
                .filter(|&j| {
                    let (x, y) = if line.vertical { (x0 + i, y0 + j) } else { (x0 + j, y0 + i) };
                    gray[y * w + x] < thr
                })
                .count()
        })
        .collect();
    let min_ink = (len / 200).max(1);
    let mid = n / 2;
    if line.vertical {
        // furigana sit to the right: walk right from the middle until a clean column
        let mut i = mid;
        while i + 1 < n && prof[i + 1] >= min_ink {
            i += 1;
        }
        (x0 + i + 1) as f32
    } else {
        // furigana sit above: walk up from the middle until a clean row
        let mut i = mid;
        while i > 0 && prof[i - 1] >= min_ink {
            i -= 1;
        }
        (y0 + i) as f32
    }
}

/// Find furigana-sized ink groups outside every line box. `only` limits the search to one
/// line (its own side band). The image should already have the page's levels applied.
/// A line whose box reaches over its furigana is given a trimmed box (`parent_trim`).
pub fn find(img: &RgbImage, lines: &[Line], only: Option<u64>) -> Vec<InkRuby> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w < 8 || h < 8 {
        return vec![];
    }
    let em = char_size(lines);
    if !(em > 4.0) {
        return vec![];
    }
    let gray: Vec<u8> = img.pixels().map(|p| ((p.0[0] as u32 * 3 + p.0[1] as u32 * 6 + p.0[2] as u32) / 10) as u8).collect();
    let thr = page_threshold(&gray);

    let band = em * 0.85;
    let mut out: Vec<InkRuby> = vec![];
    for parent in lines.iter().filter(|l| l.kind.in_book() && only.map_or(true, |id| id == l.id)) {
        let b = parent.bbox;
        if b.w() < 2.0 || b.h() < 2.0 {
            continue;
        }
        // every other box, ruby included, is already taken
        let others: Vec<BBox> = lines.iter().filter(|l| l.id != parent.id).map(|l| l.bbox).collect();
        let edge = text_edge(parent, &gray, w, h, thr);
        // the strip where this line's furigana would sit
        let reach = em * 0.25;
        let area = if parent.vertical {
            BBox::new(edge, b.y0 - reach, b.x1.max(edge) + band, b.y1 + reach)
        } else {
            BBox::new(b.x0 - reach, b.y0.min(edge) - band, b.x1 + reach, edge)
        }
        .clamp(w as f32, h as f32);
        let (x0, y0) = (area.x0.floor() as usize, area.y0.floor() as usize);
        let (x1, y1) = ((area.x1.ceil() as usize).min(w), (area.y1.ceil() as usize).min(h));
        if x1 <= x0 + 1 || y1 <= y0 + 1 {
            continue;
        }
        let (bw, bh) = (x1 - x0, y1 - y0);
        let on: Vec<bool> = (0..bw * bh)
            .map(|i| {
                let (x, y) = (x0 + i % bw, y0 + i / bw);
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let past_text = if parent.vertical { fx >= edge } else { fy <= edge };
                gray[y * w + x] < thr && past_text && !others.iter().any(|o| o.contains(fx, fy))
            })
            .collect();
        let comps = crate::ocr::components(bw, bh, |i| on[i]);
        // nothing as big as body text; small strokes stay (thin kana break into pieces)
        let mut parts: Vec<(BBox, usize)> = comps
            .iter()
            .map(|c| (BBox::new((x0 + c.x0) as f32, (y0 + c.y0) as f32, (x0 + c.x1 + 1) as f32, (y0 + c.y1 + 1) as f32), c.count))
            .filter(|(r, _)| {
                let across = if parent.vertical { r.w() } else { r.h() };
                across <= em * 0.72
            })
            .collect();
        // ink touching the far edge of the strip belongs to the next line, not to furigana
        parts.retain(|(r, _)| if parent.vertical { r.x1 < area.x1 - 0.5 || r.w() < em * 0.3 } else { r.y0 > area.y0 + 0.5 || r.h() < em * 0.3 });
        if parts.is_empty() {
            continue;
        }
        // join marks into words along the reading direction
        let along = |r: &BBox| if parent.vertical { (r.y0, r.y1) } else { (r.x0, r.x1) };
        parts.sort_by(|a, b| along(&a.0).0.total_cmp(&along(&b.0).0));
        let gap = em * 0.3;
        let mut groups: Vec<(BBox, usize)> = vec![];
        for (r, n) in parts {
            match groups.last_mut() {
                Some((g, gn)) if along(&r).0 <= along(g).1 + gap => {
                    *g = g.union(&r);
                    *gn += n;
                }
                _ => groups.push((r, n)),
            }
        }
        let groups = join_spread_reading(groups, parent, em, &along);
        // dust and specks on their own are not furigana
        let min_ink = ((em * 0.1) * (em * 0.1)).max(6.0) as usize;
        for (g, ink) in groups {
            if ink < min_ink {
                continue;
            }
            let (len, across) = if parent.vertical { (g.h(), g.w()) } else { (g.w(), g.h()) };
            // a furigana group is at least one small kana long and about half a character wide
            if len < em * 0.22 || across < em * 0.14 || across > em * 0.75 {
                continue;
            }
            // it must lie beside the line, not past its ends
            let overlap = if parent.vertical { g.overlap_y(&b) } else { g.overlap_x(&b) };
            if overlap < len * 0.5 {
                continue;
            }
            let pad = (em * 0.07).max(1.0);
            let mut bbox = BBox::new(g.x0 - pad, g.y0 - pad, g.x1 + pad, g.y1 + pad).clamp(w as f32, h as f32);
            // never reach over the line's own characters or another box
            if parent.vertical {
                bbox.x0 = bbox.x0.max(edge);
            } else {
                bbox.y1 = bbox.y1.min(edge);
            }
            let bbox = trim_off(bbox, &others, parent.vertical);
            if bbox.w() < 2.0 || bbox.h() < 2.0 {
                continue;
            }
            if out.iter().any(|o| o.bbox.overlap_x(&bbox) * o.bbox.overlap_y(&bbox) > 0.3 * bbox.w() * bbox.h()) {
                continue;
            }
            out.push(InkRuby { bbox, parent_id: parent.id, parent_bbox: b, parent_trim: None, vertical: parent.vertical });
        }
    }
    // a line box reaching over its new furigana is trimmed back to them
    let mut trims: Vec<(u64, BBox)> = vec![];
    for r in &out {
        let cur = trims.iter().find(|t| t.0 == r.parent_id).map(|t| t.1).unwrap_or(r.parent_bbox);
        if cur.overlap_x(&r.bbox) > 0.0 && cur.overlap_y(&r.bbox) > 0.0 {
            let mut t = cur;
            if r.vertical {
                t.x1 = t.x1.min(r.bbox.x0);
            } else {
                t.y0 = t.y0.max(r.bbox.y1);
            }
            match trims.iter_mut().find(|x| x.0 == r.parent_id) {
                Some(x) => x.1 = t,
                None => trims.push((r.parent_id, t)),
            }
        }
    }
    for r in out.iter_mut() {
        r.parent_trim = trims.iter().find(|t| t.0 == r.parent_id).map(|t| t.1);
    }
    out
}

/// A reading spread out along a long word (ヴ…シュ…ヌ beside 白の剣) comes apart into
/// pieces. Furigana only belong to kanji, so a piece sitting beside kana alone is part of a
/// spread reading: join it with the pieces before and after it. Pieces beside their own
/// kanji (悪《あく》魔《ま》) stay apart.
fn join_spread_reading(groups: Vec<(BBox, usize)>, parent: &Line, em: f32, along: &dyn Fn(&BBox) -> (f32, f32)) -> Vec<(BBox, usize)> {
    let base: Vec<(BBox, bool)> = parent
        .chars
        .iter()
        .filter_map(|c| Some((c.bbox?, c.ch.chars().next().is_some_and(crate::model::is_kanji))))
        .collect();
    if base.is_empty() || groups.len() < 2 {
        return groups;
    }
    let beside_kana_only = |g: &BBox| {
        let (a, b) = along(g);
        let near: Vec<bool> = base
            .iter()
            .filter(|(c, _)| {
                let (ca, cb) = along(c);
                (cb.min(b) - ca.max(a)) > (cb - ca) * 0.3
            })
            .map(|(_, k)| *k)
            .collect();
        !near.is_empty() && near.iter().all(|k| !k)
    };
    let orphan: Vec<bool> = groups.iter().map(|(g, _)| beside_kana_only(g)).collect();
    let n = groups.len();
    let gap = |i: usize| along(&groups[i + 1].0).0 - along(&groups[i].0).1; // between i and i+1
    // runs of pieces joined because one of them sits beside kana alone
    let mut runs: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && (orphan[j] || orphan[j + 1]) && gap(j) < em * 1.6 {
            j += 1;
        }
        runs.push((i, j));
        i = j + 1;
    }
    // a spread reading is evenly spaced: a joined run takes in neighbours at the same spacing
    let mut k = 0;
    while k < runs.len() {
        let (a, b) = runs[k];
        if b > a {
            let mut gaps: Vec<f32> = (a..b).map(gap).collect();
            gaps.sort_by(|x, y| x.total_cmp(y));
            let g = gaps[gaps.len() / 2].max(0.0);
            let fits = |x: f32| x < em * 1.6 && x >= g * 0.6 - em * 0.08 && x <= g * 1.4 + em * 0.08;
            let (mut a2, mut b2) = (a, b);
            while a2 > 0 && runs[k - 1].1 == a2 - 1 && runs[k - 1].0 == a2 - 1 && fits(gap(a2 - 1)) {
                a2 -= 1;
                runs.remove(k - 1);
                k -= 1;
            }
            while b2 + 1 < n && k + 1 < runs.len() && runs[k + 1].0 == b2 + 1 && runs[k + 1].1 == b2 + 1 && fits(gap(b2)) {
                b2 += 1;
                runs.remove(k + 1);
            }
            runs[k] = (a2, b2);
        }
        k += 1;
    }
    runs.into_iter()
        .map(|(a, b)| groups[a..=b].iter().fold((groups[a].0, 0usize), |(bb, nn), (g, c)| (bb.union(g), nn + c)))
        .collect()
}

/// Pull the padded edges of a proposal back so it does not cover an existing box.
fn trim_off(mut r: BBox, taken: &[BBox], vertical: bool) -> BBox {
    for t in taken {
        if r.overlap_x(t) <= 0.0 || r.overlap_y(t) <= 0.0 {
            continue;
        }
        if vertical {
            if t.cx() < r.cx() {
                r.x0 = r.x0.max(t.x1);
            } else {
                r.x1 = r.x1.min(t.x0);
            }
        } else if t.cy() < r.cy() {
            r.y0 = r.y0.max(t.y1);
        } else {
            r.y1 = r.y1.min(t.y0);
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spread_reading_beside_kana_is_joined_but_per_kanji_readings_stay_apart() {
        let mut parent = Line::new(1, BBox::new(0.0, 0.0, 40.0, 400.0), true);
        let chars = ["白", "の", "剣", "に", "は", "悪", "魔"];
        parent.chars = chars
            .iter()
            .enumerate()
            .map(|(k, c)| crate::model::CharGuess { ch: c.to_string(), p: 0.9, pos: 0.0, alts: vec![], bbox: Some(BBox::new(0.0, k as f32 * 40.0, 40.0, k as f32 * 40.0 + 40.0)) })
            .collect();
        let piece = |y0: f32, y1: f32| (BBox::new(42.0, y0, 58.0, y1), 50usize);
        // ヴ beside 白, シュ beside の, ヌ beside 剣; あく beside 悪, ま beside 魔
        let groups = vec![piece(10.0, 25.0), piece(48.0, 72.0), piece(90.0, 105.0), piece(203.0, 238.0), piece(250.0, 270.0)];
        let along = |r: &BBox| (r.y0, r.y1);
        let out = join_spread_reading(groups, &parent, 40.0, &along);
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!((out[0].0.y0, out[0].0.y1), (10.0, 105.0));
    }

    #[test]
    fn an_evenly_spread_reading_joins_all_its_pieces() {
        let mut parent = Line::new(1, BBox::new(0.0, 0.0, 40.0, 400.0), true);
        parent.chars = ["仮", "初", "の", "安", "寧", "を"]
            .iter()
            .enumerate()
            .map(|(k, c)| crate::model::CharGuess { ch: c.to_string(), p: 0.9, pos: 0.0, alts: vec![], bbox: Some(BBox::new(0.0, k as f32 * 40.0, 40.0, k as f32 * 40.0 + 40.0)) })
            .collect();
        // ブ ラ フ マ ー, one beside each of 仮 初 の 安 寧, 40 px apart
        let groups: Vec<(BBox, usize)> = (0..5).map(|k| (BBox::new(42.0, 12.0 + k as f32 * 40.0, 58.0, 28.0 + k as f32 * 40.0), 50usize)).collect();
        let along = |r: &BBox| (r.y0, r.y1);
        let out = join_spread_reading(groups, &parent, 40.0, &along);
        assert_eq!(out.len(), 1, "{out:?}");
    }

    #[test]
    fn finds_furigana_ink_beside_vertical_lines_of_the_sample() {
        let pr = crate::sample::sample_project();
        let page = &pr.pages[0];
        let img = crate::sample::sample_page(1);
        let ruby: Vec<&Line> = page.lines.iter().filter(|l| l.kind == LineKind::Ruby).collect();
        assert!(!ruby.is_empty(), "the sample page has furigana boxes");
        // take the furigana boxes away: their ink is now outside every box
        let lines: Vec<Line> = page.lines.iter().filter(|l| l.kind != LineKind::Ruby).cloned().collect();
        let found = find(&img, &lines, None);
        for r in &ruby {
            let hit = found.iter().any(|f| f.bbox.overlap_x(&r.bbox) > 0.0 && f.bbox.overlap_y(&r.bbox) > 0.5 * r.bbox.h().min(f.bbox.h()));
            assert!(hit, "furigana at {:?} was not found among {:?}", r.bbox, found);
        }
        // every proposal sits right of its vertical line, clear of its characters and of
        // every other box; the line's own box is trimmed back to it where they touched
        for f in &found {
            assert!(f.vertical);
            assert!(f.bbox.cx() > f.parent_bbox.x1 - 2.0);
            for l in &lines {
                let b = if l.id == f.parent_id { f.parent_trim.unwrap_or(l.bbox) } else { l.bbox };
                assert!(f.bbox.overlap_x(&b) * f.bbox.overlap_y(&b) < 1.0, "{:?} covers {:?}", f.bbox, b);
                for c in l.chars.iter().filter_map(|c| c.bbox) {
                    assert!(f.bbox.overlap_x(&c) * f.bbox.overlap_y(&c) < 1.0, "{:?} covers a character {:?}", f.bbox, c);
                }
            }
        }
        // a proposal holds its whole furigana, not a sliver of it
        for r in &ruby {
            let f = found.iter().find(|f| f.bbox.overlap_y(&r.bbox) > 0.0 && f.bbox.overlap_x(&r.bbox) > 0.0).unwrap();
            assert!(f.bbox.w() >= r.bbox.w() * 0.6, "{:?} is only part of {:?}", f.bbox, r.bbox);
        }
        // with the furigana boxes kept, there is nothing new to find
        let again = find(&img, &page.lines, None);
        assert!(again.is_empty(), "already boxed furigana was proposed again: {again:?}");
    }
}
