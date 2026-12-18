//! Page angle: a scan is often a little tilted. Each page can carry an angle that turns its
//! picture straight before anything else looks at it (boxes, reading, the book's pictures),
//! so line boxes follow the text even when the paper was crooked on the scanner.
//! The angle can be measured from the text itself or set by the person.

use crate::model::{BBox, Line};
use image::{Rgb, RgbImage};

/// Smallest angle (degrees) worth turning a page for.
pub const MIN_ANGLE: f32 = 0.01;

/// Turn a picture by `deg` degrees (positive turns clockwise on screen) around its centre,
/// keeping its size. Corners that come from outside are filled with the paper's colour.
pub fn rotate(img: &RgbImage, deg: f32) -> RgbImage {
    if deg.abs() < MIN_ANGLE {
        return img.clone();
    }
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return img.clone();
    }
    let paper = paper_colour(img);
    let (s, c) = (-deg.to_radians()).sin_cos();
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let src = img.as_raw();
    let mut out = RgbImage::new(w, h);
    let stride = w as usize * 3;
    out.as_mut().chunks_mut(stride).enumerate().for_each(|(y, row)| {
        let dy = y as f32 + 0.5 - cy;
        for x in 0..w as usize {
            let dx = x as f32 + 0.5 - cx;
            // where this output pixel comes from in the original
            let sx = cx + dx * c - dy * s - 0.5;
            let sy = cy + dx * s + dy * c - 0.5;
            let px = sample(src, w, h, sx, sy).unwrap_or(paper.0);
            row[x * 3..x * 3 + 3].copy_from_slice(&px);
        }
    });
    out
}

fn sample(src: &[u8], w: u32, h: u32, x: f32, y: f32) -> Option<[u8; 3]> {
    if x < -0.5 || y < -0.5 || x > w as f32 - 0.5 || y > h as f32 - 0.5 {
        return None;
    }
    let (x, y) = (x.clamp(0.0, w as f32 - 1.0), y.clamp(0.0, h as f32 - 1.0));
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |xx: u32, yy: u32, k: usize| src[(yy as usize * w as usize + xx as usize) * 3 + k] as f32;
    let mut px = [0u8; 3];
    for (k, p) in px.iter_mut().enumerate() {
        let top = at(x0, y0, k) * (1.0 - fx) + at(x1, y0, k) * fx;
        let bot = at(x0, y1, k) * (1.0 - fx) + at(x1, y1, k) * fx;
        *p = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
    }
    Some(px)
}

/// The usual colour of the scan's edges (its paper).
fn paper_colour(img: &RgbImage) -> Rgb<u8> {
    let (w, h) = img.dimensions();
    let mut px: Vec<[u8; 3]> = (0..w).step_by(7).flat_map(|x| [img.get_pixel(x, 0).0, img.get_pixel(x, h - 1).0]).chain((0..h).step_by(7).flat_map(|y| [img.get_pixel(0, y).0, img.get_pixel(w - 1, y).0])).collect();
    if px.is_empty() {
        return Rgb([255, 255, 255]);
    }
    px.sort_by_key(|p| p[0] as u32 + p[1] as u32 + p[2] as u32);
    Rgb(px[px.len() / 2])
}

/// Move a point of the page by the turn `rotate` makes (`deg`, around the page centre).
pub fn turn_point(x: f32, y: f32, deg: f32, w: f32, h: f32) -> (f32, f32) {
    let (s, c) = deg.to_radians().sin_cos();
    let (cx, cy) = (w * 0.5, h * 0.5);
    let (dx, dy) = (x - cx, y - cy);
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

/// Move a box with the page turn: its centre turns, its size stays.
pub fn turn_box(b: &BBox, deg: f32, w: f32, h: f32) -> BBox {
    let (x, y) = turn_point(b.cx(), b.cy(), deg, w, h);
    let (hw, hh) = (b.w() * 0.5, b.h() * 0.5);
    BBox::new(x - hw, y - hh, x + hw, y + hh).clamp(w, h)
}

/// Move every line and character box on a page after its angle changed by `delta` degrees.
pub fn turn_lines(lines: &mut [Line], delta: f32, w: f32, h: f32) {
    if delta.abs() < MIN_ANGLE {
        return;
    }
    for l in lines.iter_mut() {
        l.bbox = turn_box(&l.bbox, delta, w, h);
        for c in l.chars.iter_mut() {
            if let Some(b) = c.bbox.as_mut() {
                *b = turn_box(b, delta, w, h);
            }
        }
    }
}

/// Measure how tilted the text on a picture is, in degrees: the turn `rotate` should make to
/// set the text's columns (or rows) straight. Columns and rows of Japanese text are both on
/// a grid, so the sharpest ink profile across them gives the angle. None when there is too
/// little text to tell.
pub fn estimate(img: &RgbImage, vertical: bool) -> Option<f32> {
    let (w, h) = img.dimensions();
    if w < 32 || h < 32 {
        return None;
    }
    // a small copy is enough and quick
    let scale = (900.0 / w.max(h) as f32).min(1.0);
    let small = if scale < 1.0 { image::imageops::resize(img, (w as f32 * scale) as u32, (h as f32 * scale) as u32, image::imageops::FilterType::Triangle) } else { img.clone() };
    let (sw, sh) = small.dimensions();
    let gray: Vec<u8> = small.pixels().map(|p| ((p.0[0] as u32 * 3 + p.0[1] as u32 * 6 + p.0[2] as u32) / 10) as u8).collect();
    let mut hist = [0u64; 256];
    for &g in &gray {
        hist[g as usize] += 1;
    }
    let thr = otsu(&hist).min(200);
    // ink away from the edges (scanner shadows and page edges are not text)
    let (mx, my) = (sw as f32 * 0.04, sh as f32 * 0.04);
    let (cx, cy) = (sw as f32 * 0.5, sh as f32 * 0.5);
    let mut pts: Vec<(f32, f32)> = vec![];
    for y in 0..sh {
        for x in 0..sw {
            let (fx, fy) = (x as f32, y as f32);
            if fx < mx || fy < my || fx > sw as f32 - mx || fy > sh as f32 - my {
                continue;
            }
            if gray[(y * sw + x) as usize] < thr {
                pts.push((fx - cx, fy - cy));
            }
        }
    }
    // too little ink, or a page that is mostly ink (a picture), says nothing about text
    let area = (sw * sh) as f32;
    if pts.len() < 300 || pts.len() as f32 > area * 0.35 {
        return None;
    }
    if pts.len() > 160_000 {
        let step = pts.len() / 160_000 + 1;
        pts = pts.into_iter().step_by(step).collect();
    }
    let span = (sw.max(sh) as f32 * 1.5) as usize + 4;
    let score = |deg: f32| -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let mut bins = vec![0u32; span];
        let off = span as f32 * 0.5;
        for &(x, y) in &pts {
            // where the point lands across the lines once the page is turned by `deg`
            let v = if vertical { x * c - y * s } else { x * s + y * c };
            let i = (v + off) as usize;
            if i < span {
                bins[i] += 1;
            }
        }
        bins.iter().map(|&b| (b as f64) * (b as f64)).sum()
    };
    let mut best = (0.0f32, score(0.0));
    let base = best.1;
    let mut a = -10.0f32;
    while a <= 10.0 + 1e-3 {
        let sc = score(a);
        if sc > best.1 {
            best = (a, sc);
        }
        a += 0.25;
    }
    let centre = best.0;
    let mut a = centre - 0.3;
    while a <= centre + 0.3 + 1e-3 {
        let sc = score(a);
        if sc > best.1 {
            best = (a, sc);
        }
        a += 0.05;
    }
    // a gain smaller than noise means the page is already straight
    if best.1 < base * 1.01 {
        return Some(0.0);
    }
    Some((best.0 * 20.0).round() / 20.0)
}

fn otsu(hist: &[u64; 256]) -> u8 {
    let total: u64 = hist.iter().sum();
    let sum: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let (mut sum_b, mut w_b, mut best, mut t) = (0.0f64, 0u64, 0.0f64, 128u8);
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
            t = i as u8;
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_sample_page_is_measured_and_set_straight() {
        let page = crate::sample::sample_page(1);
        let straight = estimate(&page, true).unwrap();
        assert!(straight.abs() <= 0.15, "the straight sample measured {straight}°");
        for tilt in [2.4f32, -1.5] {
            let tilted = rotate(&page, tilt);
            let found = estimate(&tilted, true).unwrap();
            assert!((found + tilt).abs() <= 0.2, "tilted {tilt}°, measured {found}°");
        }
    }

    #[test]
    fn boxes_follow_the_page_turn_and_back() {
        let b = BBox::new(100.0, 50.0, 140.0, 400.0);
        let t = turn_box(&b, 3.0, 800.0, 1200.0);
        assert!((t.w() - b.w()).abs() < 0.01 && (t.h() - b.h()).abs() < 0.01);
        assert!(t.cx() != b.cx());
        let back = turn_box(&t, -3.0, 800.0, 1200.0);
        assert!((back.cx() - b.cx()).abs() < 0.01 && (back.cy() - b.cy()).abs() < 0.01);
        // a dark dot moves where turn_point says when the picture is turned
        let mut img = RgbImage::from_pixel(400, 300, Rgb([255, 255, 255]));
        for y in 40..46 {
            for x in 60..66 {
                img.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        let r = rotate(&img, 5.0);
        let (tx, ty) = turn_point(63.0, 43.0, 5.0, 400.0, 300.0);
        assert!(r.get_pixel(tx as u32, ty as u32).0[0] < 100, "dot not found at {tx},{ty}");
        assert_eq!(r.get_pixel(5, 5).0, [255, 255, 255]);
    }
}
