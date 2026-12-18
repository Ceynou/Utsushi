//! Cutting things in parts: a line box split between two characters (or lengthwise, when
//! one box caught two lines), a box split wherever its characters leave a wide gap, and
//! scanned pages split virtually into a left and a right page (two-page spreads).
//! Also the helpers that give each kanji its own part of a ruby reading.

use crate::app::*;
use crate::model::*;
use crate::views::line_geo;

// ---------------------------------------------------------------- line splitting

/// Where each boundary between two characters of a line lies along it (page pixels):
/// entry `k` sits between character `k - 1` and `k`, for k in 1..n.
pub fn char_boundaries(l: &Line) -> Vec<(usize, f32)> {
    let geo = line_geo(l, None);
    let c = &geo.centers;
    (1..c.len()).map(|k| (k, (c[k - 1] + c[k]) * 0.5)).collect()
}

/// Boundaries a cut may use: not inside a ruby group, so readings stay whole.
pub fn cut_points(l: &Line) -> Vec<(usize, f32)> {
    let an = Annotated::parse(&l.text);
    let (lo, hi) = if l.vertical { (l.bbox.y0, l.bbox.y1) } else { (l.bbox.x0, l.bbox.x1) };
    char_boundaries(l).into_iter().filter(|(k, at)| !an.ruby.iter().any(|r| r.0 < *k && *k < r.1) && *at > lo + 1.0 && *at < hi - 1.0).collect()
}

fn part_text(an: &Annotated, lo: usize, hi: usize) -> String {
    Annotated {
        chars: an.chars[lo..hi].to_vec(),
        ruby: an.ruby.iter().filter(|r| r.0 >= lo && r.1 <= hi).map(|r| (r.0 - lo, r.1 - lo, r.2.clone())).collect(),
        emph: an
            .emph
            .iter()
            .filter_map(|e| {
                let (s, t) = (e.a.max(lo), e.b.min(hi));
                (s < t).then(|| Emphasis { a: s - lo, b: t - lo, style: e.style })
            })
            .collect(),
    }
    .render()
}

/// Cut a line between character `k - 1` and `k`, at `cut` page pixels along it. The text,
/// ruby, emphasis and the reader's character guesses go with their half.
pub fn split_line_along(l: &Line, k: usize, cut: f32, new_id: u64) -> (Line, Line) {
    let an = Annotated::parse(&l.text);
    let n = an.chars.len();
    let k = k.min(n);
    let (mut a, mut b) = (l.clone(), l.clone());
    b.id = new_id;
    if l.vertical {
        a.bbox.y1 = cut;
        b.bbox.y0 = cut;
    } else {
        a.bbox.x1 = cut;
        b.bbox.x0 = cut;
    }
    a.text = part_text(&an, 0, k);
    b.text = part_text(&an, k, n);
    // the reader's guesses go with their half when the cut falls between two of them
    let tk = l.char_slots().and_then(|_| (0..=l.chars.len()).find(|&t| l.token_span(t).0 == k));
    let matched = tk.is_some();
    let tk = tk.unwrap_or(0);
    let (start, len) = if l.vertical { (l.bbox.y0, l.bbox.h().max(1.0)) } else { (l.bbox.x0, l.bbox.w().max(1.0)) };
    for (part, chars) in [(&mut a, if matched { l.chars[..tk].to_vec() } else { vec![] }), (&mut b, if matched { l.chars[tk..].to_vec() } else { vec![] })] {
        let (ns, nl) = if part.vertical { (part.bbox.y0, part.bbox.h().max(1.0)) } else { (part.bbox.x0, part.bbox.w().max(1.0)) };
        part.chars = chars
            .into_iter()
            .map(|mut c| {
                let abs = start + len * c.pos;
                c.pos = ((abs - ns) / nl).clamp(0.0, 1.0);
                c
            })
            .collect();
        crate::layout::refresh_char_positions(part);
        part.ocr_text = if matched { part.chars.iter().map(|c| c.ch.as_str()).collect() } else { part.plain() };
        part.verified = false;
    }
    a.ruby_ok = l.ruby_ok.iter().filter(|(s, _)| *s < k).cloned().collect();
    b.ruby_ok = l.ruby_ok.iter().filter(|(s, _)| *s >= k).map(|(s, r)| (s - k, r.clone())).collect();
    b.new_paragraph = None;
    b.blank_before = false;
    (a, b)
}

/// Cut a box lengthwise (when it caught two lines side by side) at `cut` page pixels
/// across it. Both halves must be read again.
pub fn split_line_across(l: &Line, cut: f32, new_id: u64) -> (Line, Line) {
    let (mut a, mut b) = (l.clone(), l.clone());
    b.id = new_id;
    if l.vertical {
        // columns: the right one is read first
        a.bbox.x0 = cut;
        b.bbox.x1 = cut;
    } else {
        a.bbox.y1 = cut;
        b.bbox.y0 = cut;
    }
    for p in [&mut a, &mut b] {
        p.text.clear();
        p.ocr_text.clear();
        p.chars.clear();
        p.verified = false;
        p.ruby_ok.clear();
    }
    b.new_paragraph = None;
    b.blank_before = false;
    (a, b)
}

/// Boundaries where the characters leave a gap much wider than usual (a box that caught
/// several phrases, a title and its number…). Needs the reader's character positions.
pub fn gap_cuts(l: &Line) -> Vec<(usize, f32)> {
    let n = l.plain().chars().count();
    if n < 2 || l.chars.len() != n || l.plain() != l.ocr_text {
        return vec![];
    }
    let span = |c: &CharGuess| -> Option<(f32, f32)> { c.bbox.map(|b| if l.vertical { (b.y0, b.y1) } else { (b.x0, b.x1) }) };
    let (start, len) = if l.vertical { (l.bbox.y0, l.bbox.h()) } else { (l.bbox.x0, l.bbox.w()) };
    let centers: Vec<f32> = l.chars.iter().map(|c| span(c).map(|(a, b)| (a + b) * 0.5).unwrap_or(start + len * c.pos)).collect();
    let mut pitch: Vec<f32> = centers.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    pitch.sort_by(|a, b| a.total_cmp(b));
    let med = pitch[pitch.len() / 2].max(l.thickness() * 0.6).max(2.0);
    let an = Annotated::parse(&l.text);
    (1..n)
        .filter(|&k| !an.ruby.iter().any(|r| r.0 < k && k < r.1))
        .filter_map(|k| {
            // ink edges normally sit a tenth of a square apart; a blank square leaves a whole one
            let wide = match (span(&l.chars[k - 1]), span(&l.chars[k])) {
                (Some(a), Some(b)) => b.0 - a.1 > med * 0.75,
                _ => centers[k] - centers[k - 1] > med * 1.75,
            };
            wide.then(|| (k, (centers[k - 1] + centers[k]) * 0.5))
        })
        .collect()
}

// ---------------------------------------------------------------- ruby per character

/// Kana that can't start a character's reading: small kana, ー, ん, and the う that
/// lengthens an o- or u-sound (しょう, くう).
fn dependent(prev: char, c: char) -> bool {
    "ゃゅょぁぃぅぇぉゎっャュョァィゥェォヮッーんン".contains(c) || (c == 'う' && "おこそとのほもよろごぞどぼぽょゅうくすつぬふむゆるぐずづぶぷ".contains(prev))
}

/// Share a reading out over `n` base characters as evenly as kana allow (small kana, ー
/// and ん stay with the sound before them). A guess for the person to correct.
pub fn guess_parts(reading: &str, n: usize) -> Option<Vec<String>> {
    let r: Vec<char> = reading.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect();
    if n < 2 || r.len() < n {
        return None;
    }
    let mut cuts: Vec<usize> = (1..n).map(|i| (i * r.len() + n / 2) / n).collect();
    for i in 0..cuts.len() {
        let lo = if i == 0 { 1 } else { cuts[i - 1] + 1 };
        let hi = if i + 1 < cuts.len() { cuts[i + 1] - 1 } else { r.len() - 1 };
        let mut c = cuts[i].clamp(lo, hi.max(lo));
        while c < hi && dependent(r[c - 1], r[c]) {
            c += 1;
        }
        cuts[i] = c;
    }
    let mut out = vec![];
    let mut s = 0;
    for &c in cuts.iter().chain(std::iter::once(&r.len())) {
        if c <= s {
            return None;
        }
        out.push(r[s..c].iter().collect());
        s = c;
    }
    Some(out)
}

/// Split a reading by where its furigana actually sit on the scan: each kana goes to the
/// kanji it is printed beside. None when the furigana boxes don't match the reading.
pub fn parts_from_furigana(lines: &[Line], li: usize, a: usize, b: usize, reading: &str) -> Option<Vec<String>> {
    if b <= a + 1 {
        return None;
    }
    let pl = &lines[li];
    let geo = line_geo(pl, None);
    if geo.centers.len() < b {
        return None;
    }
    let em = geo.em.max(1.0);
    let (lo, hi) = (geo.centers[a] - em * 0.6, geo.centers[b - 1] + em * 0.6);
    let med = crate::ocr::body_thickness(lines);
    let mut kana: Vec<(f32, char)> = vec![];
    for (r, rl) in lines.iter().enumerate() {
        if rl.kind != LineKind::Ruby || crate::ocr::ruby_parent(lines, r, med) != Some(li) {
            continue;
        }
        let chars: Vec<char> = rl.plain().chars().filter(|c| !c.is_whitespace()).collect();
        if chars.is_empty() {
            continue;
        }
        let rg = line_geo(&Line { vertical: pl.vertical, ..rl.clone() }, None);
        for (k, ch) in chars.iter().enumerate() {
            let at = rg.centers.get(k).copied().unwrap_or(0.0);
            if at >= lo && at <= hi {
                kana.push((at, *ch));
            }
        }
    }
    kana.sort_by(|x, y| x.0.total_cmp(&y.0));
    let want: String = reading.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect();
    let got: String = kana.iter().map(|k| k.1).collect();
    if got != want || kana.len() < b - a {
        return None;
    }
    let mut parts = vec![String::new(); b - a];
    let mut last = 0;
    for (at, ch) in kana {
        // printers often spread a reading evenly over the whole word: a kana sitting near
        // the line between two kanji says nothing about which one it belongs to
        let mut d: Vec<f32> = (a..b).map(|x| (geo.centers[x] - at).abs()).collect();
        d.sort_by(|x, y| x.total_cmp(y));
        if d.len() >= 2 && d[1] - d[0] < em * 0.3 {
            return None;
        }
        let mut best = (a..b).min_by(|&x, &y| (geo.centers[x] - at).abs().total_cmp(&(geo.centers[y] - at).abs())).unwrap() - a;
        best = best.max(last);
        parts[best].push(ch);
        last = best;
    }
    parts.iter().all(|p| !p.is_empty()).then_some(parts)
}

// ---------------------------------------------------------------- page splitting

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplitScope {
    ThisPage,
    WidePages,
    AllPages,
}

#[derive(Clone, Debug)]
pub struct SplitPagesOpts {
    pub open: bool,
    pub scope: SplitScope,
    /// Where the cut lies, in % of the page width.
    pub at: f32,
    /// Each half also keeps this much (in % of the page width) beyond the cut.
    pub overlap: f32,
    /// The right half comes first (Japanese books, read right to left).
    pub right_first: bool,
}

impl Default for SplitPagesOpts {
    fn default() -> Self {
        SplitPagesOpts { open: false, scope: SplitScope::WidePages, at: 50.0, overlap: 0.0, right_first: true }
    }
}

/// A page's size in pixels without decoding it when that can be avoided.
fn page_dims(src: &PageSource, dpi: u32, pdf_cache: &mut std::collections::HashMap<std::path::PathBuf, Vec<(f32, f32)>>) -> Option<(f32, f32)> {
    match src {
        PageSource::File(p) => image::image_dimensions(p).ok().map(|(w, h)| (w as f32, h as f32)).or_else(|| crate::sources::load_page(src, dpi).ok().map(|i| (i.width() as f32, i.height() as f32))),
        PageSource::Pdf { file, page } => {
            let sizes = pdf_cache.entry(file.clone()).or_insert_with(|| pdf_page_sizes(file));
            sizes.get(*page as usize - 1).copied().or_else(|| crate::sources::load_page(src, dpi).ok().map(|i| (i.width() as f32, i.height() as f32)))
        }
        PageSource::Part { of, rect, .. } => page_dims(of, dpi, pdf_cache).map(|(w, h)| (w * rect.w(), h * rect.h())),
        _ => crate::sources::load_page(src, dpi).ok().map(|i| (i.width() as f32, i.height() as f32)),
    }
}

/// Every page's size (in points) from Poppler's pdfinfo.
fn pdf_page_sizes(file: &std::path::Path) -> Vec<(f32, f32)> {
    let Ok(out) = crate::paths::command("pdfinfo").args(["-f", "1", "-l", "100000"]).arg(file).output() else { return vec![] };
    let s = String::from_utf8_lossy(&out.stdout);
    let mut v = vec![];
    for line in s.lines() {
        // "Page    3 size: 595.276 x 841.89 pts (A4)"
        if line.starts_with("Page") && line.contains(" size:") {
            let rest = line.split(" size:").nth(1).unwrap_or("");
            let nums: Vec<f32> = rest.split_whitespace().filter_map(|t| t.parse().ok()).take(2).collect();
            if nums.len() == 2 {
                v.push((nums[0], nums[1]));
            }
        }
    }
    v
}


/// One page cut in two at `at` (0..1 of its width), each half keeping `ov` past the cut;
/// its lines go to the half their centre falls in, moved into that half's coordinates.
pub fn split_one(page: &Page, w: f32, h: f32, at: f32, ov: f32, right_first: bool, ids: [u64; 2]) -> Vec<Page> {
    let (whole, r) = page.source.whole();
    let whole = whole.clone();
    // the halves, in the page's own 0..1 coordinates
    let left = BBox::new(0.0, 0.0, (at + ov).min(1.0), 1.0);
    let right = BBox::new((at - ov).max(0.0), 0.0, 1.0, 1.0);
    let halves = if right_first { [(right, "right"), (left, "left")] } else { [(left, "left"), (right, "right")] };
    let mut new_pages = vec![];
    for (n, (half, label)) in halves.into_iter().enumerate() {
        let id = ids[n];
        // into the whole scan's coordinates
        let rect = BBox::new(r.x0 + half.x0 * r.w(), r.y0 + half.y0 * r.h(), r.x0 + half.x1 * r.w(), r.y0 + half.y1 * r.h());
        let mut np = Page::new(id, PageSource::Part { of: Box::new(whole.clone()), rect, label: label.to_string() });
        np.role = page.role;
        let (x0, x1) = (half.x0 * w, half.x1 * w);
        np.size = Some((((x1 - x0).round() as u32).max(1), h.round() as u32));
        let mine: Vec<Line> = page
            .lines
            .iter()
            .filter(|l| if label == "left" { l.bbox.cx() < at * w } else { l.bbox.cx() >= at * w })
            .cloned()
            .map(|mut l| {
                l.bbox = BBox::new(l.bbox.x0 - x0, l.bbox.y0, l.bbox.x1 - x0, l.bbox.y1).clamp(x1 - x0, h);
                for c in l.chars.iter_mut() {
                    if let Some(b) = c.bbox.as_mut() {
                        *b = BBox::new(b.x0 - x0, b.y0, b.x1 - x0, b.y1);
                    }
                }
                l
            })
            .collect();
        if !mine.is_empty() {
            np.status = page.status;
        }
        np.lines = mine;
        new_pages.push(np);
    }
    new_pages
}

/// Parts of one scan put back together as a single page with the given id.
pub fn join_parts(parts: &[Page], id: u64) -> Option<Page> {
    let of = match &parts.first()?.source {
        PageSource::Part { of, .. } => of.as_ref().clone(),
        _ => return None,
    };
    // the whole scan's size, from any part that knows its own
    let whole_size = parts.iter().find_map(|q| {
        let (_, r) = q.source.whole();
        q.size.map(|(w, h)| (w as f32 / r.w().max(0.01), h as f32 / r.h().max(0.01)))
    });
    let mut np = Page::new(id, of);
    np.role = parts[0].role;
    if let Some((w, h)) = whole_size {
        np.size = Some((w.round() as u32, h.round() as u32));
        for q in parts {
            let (_, r) = q.source.whole();
            let (dx, dy) = (r.x0 * w, r.y0 * h);
            for l in &q.lines {
                let mut l = l.clone();
                l.bbox = BBox::new(l.bbox.x0 + dx, l.bbox.y0 + dy, l.bbox.x1 + dx, l.bbox.y1 + dy);
                for c in l.chars.iter_mut() {
                    if let Some(bb) = c.bbox.as_mut() {
                        *bb = BBox::new(bb.x0 + dx, bb.y0 + dy, bb.x1 + dx, bb.y1 + dy);
                    }
                }
                np.lines.push(l);
            }
        }
    }
    np.status = if np.lines.is_empty() {
        PageStatus::New
    } else if parts.iter().all(|q| q.status == PageStatus::Checked) {
        PageStatus::Checked
    } else {
        PageStatus::Read
    };
    Some(np)
}

impl App {
    /// Cut the selected box between characters `k - 1` and `k` (at `cut` along it).
    pub fn split_selected_at(&mut self, k: usize, cut: f32) {
        let Some(id) = self.sel else { return };
        let Some(l) = self.sel_line().cloned() else { return };
        self.snapshot();
        let nid = self.pr.new_id();
        let (a, b) = split_line_along(&l, k, cut, nid);
        let reread = l.text.is_empty();
        self.replace_line(id, vec![a, b]);
        self.sel = Some(nid);
        if reread {
            self.reread_lines(&[id, nid]);
        }
        self.notify("Box split in two");
    }

    /// Cut the selected box lengthwise at `cut` page pixels across it; both halves are read again.
    pub fn split_selected_across(&mut self, cut: f32) {
        let Some(id) = self.sel else { return };
        let Some(l) = self.sel_line().cloned() else { return };
        self.snapshot();
        let nid = self.pr.new_id();
        let (a, b) = split_line_across(&l, cut, nid);
        self.replace_line(id, vec![a, b]);
        self.sel = Some(id);
        self.reread_lines(&[id, nid]);
        self.notify("Box split lengthwise — reading both parts again");
    }

    /// Cut the selected box wherever its characters leave a wide gap.
    pub fn split_selected_at_gaps(&mut self) {
        let Some(id) = self.sel else { return };
        let Some(l) = self.sel_line().cloned() else { return };
        let cuts = gap_cuts(&l);
        if cuts.is_empty() {
            self.warn("No wide gap between characters in this box (it needs to have been read).");
            return;
        }
        self.snapshot();
        let mut parts = vec![l];
        // cut from the end so earlier character positions stay valid
        for (k, at) in cuts.into_iter().rev() {
            let first = parts.remove(0);
            let nid = self.pr.new_id();
            let (a, b) = split_line_along(&first, k, at, nid);
            parts.insert(0, b);
            parts.insert(0, a);
        }
        let n = parts.len();
        self.replace_line(id, parts);
        self.notify(format!("Box split into {n} parts at its gaps"));
    }

    /// Cut the selected line where the text cursor is in the editor.
    pub fn split_at_text_cursor(&mut self) {
        let Some(l) = self.sel_line().cloned() else { return };
        let Some((lid, ma, _)) = self.edit_sel else {
            self.warn("Click in the text where the line should be cut first.");
            return;
        };
        if lid != l.id {
            return;
        }
        let k = markup_to_plain_index(&l.text, ma);
        match cut_points(&l).into_iter().find(|(b, _)| *b == k) {
            Some((k, at)) => self.split_selected_at(k, at),
            None => self.warn("Put the text cursor between two characters (not inside a ruby group, nor at either end)."),
        }
    }

    fn replace_line(&mut self, id: u64, parts: Vec<Line>) {
        let vb = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
        if let Some(p) = self.page_mut() {
            if let Some(i) = p.lines.iter().position(|l| l.id == id) {
                p.lines.splice(i..i + 1, parts);
            }
            if !p.manual_order {
                    crate::ocr::reading_order(&mut p.lines, vb);
                }
        }
        self.crops.clear();
        self.bulk_report = None;
        self.hover_report = None;
        self.changed();
    }

    /// Pages the split window would cut, with their size.
    fn split_targets(&mut self) -> Vec<(usize, (f32, f32))> {
        let dpi = self.settings.pdf_dpi;
        let scope = self.split_opts.scope;
        let mut cache = Default::default();
        let idx: Vec<usize> = match scope {
            SplitScope::ThisPage => vec![self.cur],
            _ => (0..self.pr.pages.len()).collect(),
        };
        let mut out = vec![];
        for i in idx {
            let Some(p) = self.pr.pages.get(i) else { continue };
            let size = p.size.map(|(w, h)| (w as f32, h as f32)).or_else(|| page_dims(&p.source, dpi, &mut cache));
            let Some(size) = size else { continue };
            if scope == SplitScope::WidePages && size.0 < size.1 * 1.05 {
                continue;
            }
            out.push((i, size));
        }
        out
    }

    /// Split pages in two, virtually: each half becomes its own page; nothing is written to disk.
    pub fn split_pages(&mut self) {
        let targets = self.split_targets();
        if targets.is_empty() {
            self.warn("No page to split (only pages wider than tall count as two-page spreads).");
            return;
        }
        let o = self.split_opts.clone();
        let at = (o.at / 100.0).clamp(0.1, 0.9);
        let ov = (o.overlap / 100.0).clamp(0.0, 0.2);
        let cur_id = self.pr.pages.get(self.cur).map(|p| p.id);
        let mut added = 0;
        for (i, (w, h)) in targets.into_iter().rev() {
            let ids = [self.pr.new_id(), self.pr.new_id()];
            let new_pages = split_one(&self.pr.pages[i], w, h, at, ov, o.right_first, ids);
            self.pr.pages.splice(i..i + 1, new_pages);
            added += 1;
        }
        self.cur = cur_id.and_then(|id| self.pr.pages.iter().position(|p| p.id == id)).unwrap_or_else(|| self.cur.min(self.pr.pages.len().saturating_sub(1)));
        self.after_pages_changed();
        self.notify(format!("Split {added} page(s) in two — {} pages now", self.pr.pages.len()));
    }

    /// Put the halves of a split page (and its neighbour from the same scan) back together.
    pub fn join_split_page(&mut self, i: usize) {
        let Some(p) = self.pr.pages.get(i) else { return };
        let PageSource::Part { of, .. } = &p.source else { return };
        let of = of.as_ref().clone();
        let same = |q: &Page| matches!(&q.source, PageSource::Part { of: o, .. } if **o == of);
        let mut a = i;
        while a > 0 && same(&self.pr.pages[a - 1]) {
            a -= 1;
        }
        let mut b = i + 1;
        while b < self.pr.pages.len() && same(&self.pr.pages[b]) {
            b += 1;
        }
        let parts: Vec<Page> = self.pr.pages[a..b].to_vec();
        let id = self.pr.new_id();
        let Some(mut np) = join_parts(&parts, id) else { return };
        let vb = self.pr.page_vertical(&np);
        if !np.manual_order {
            crate::ocr::reading_order(&mut np.lines, vb);
        }
        self.pr.pages.splice(a..b, [np]);
        self.cur = a;
        self.after_pages_changed();
        self.notify("Joined the halves back into one page");
    }

    /// Join every split page in the book back into whole scans.
    pub fn join_all_split_pages(&mut self) {
        let mut n = 0;
        while let Some(i) = self.pr.pages.iter().position(|p| matches!(p.source, PageSource::Part { .. })) {
            self.join_split_page(i);
            n += 1;
        }
        if n == 0 {
            self.notify("No split page to join.");
        }
    }

    fn after_pages_changed(&mut self) {
        self.sel = None;
        self.crops.clear();
        self.tex = None;
        self.undo.clear();
        self.bulk_report = None;
        self.hover_report = None;
        self.preview = None;
        self.book_cache = None;
        self.load_error = None;
        self.changed();
    }

    /// The window that splits two-page spreads.
    pub fn split_pages_window(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui::{self, RichText};
        if !self.split_opts.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut join_all = false;
        egui::Window::new("Split pages in two").open(&mut open).resizable(false).collapsible(false).constrain(true).default_pos([260.0, 110.0]).show(ctx, |ui| {
            ui.label(RichText::new("Each half becomes its own page in the book. Your scan files are not changed, and the halves can be joined again.").small().color(MUTED));
            ui.add_space(4.0);
            let o = &mut self.split_opts;
            ui.horizontal(|ui| {
                ui.label("Pages:");
                ui.selectable_value(&mut o.scope, SplitScope::ThisPage, "this page");
                ui.selectable_value(&mut o.scope, SplitScope::WidePages, "every two-page spread").on_hover_text("Pages wider than they are tall");
                ui.selectable_value(&mut o.scope, SplitScope::AllPages, "every page");
            });
            ui.horizontal(|ui| {
                ui.label("Cut at");
                ui.add(egui::Slider::new(&mut o.at, 30.0..=70.0).suffix(" %").step_by(0.5));
            });
            ui.horizontal(|ui| {
                ui.label("Keep past the cut");
                ui.add(egui::Slider::new(&mut o.overlap, 0.0..=10.0).suffix(" %").step_by(0.5)).on_hover_text("Each half keeps a little of the other side, for text close to the fold");
            });
            ui.horizontal(|ui| {
                ui.label("Order:");
                ui.selectable_value(&mut o.right_first, true, "right page first (縦書き)");
                ui.selectable_value(&mut o.right_first, false, "left page first");
            });
            ui.label(RichText::new("The cut is shown on the page in the Page view while this window is open.").small().color(MUTED));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("✂ Split").strong()).clicked() {
                    go = true;
                }
                if ui.button("Join all split pages back").clicked() {
                    join_all = true;
                }
            });
        });
        self.split_opts.open = open;
        if go {
            self.split_pages();
        }
        if join_all {
            self.join_all_split_pages();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, n: usize) -> Line {
        let mut l = Line::new(1, BBox::new(0.0, 0.0, 20.0, 20.0 * n as f32), true);
        l.text = text.to_string();
        l.ocr_text = plain_text(text);
        l.chars = plain_text(text)
            .chars()
            .enumerate()
            .map(|(k, c)| CharGuess { ch: c.to_string(), p: 0.9, pos: (k as f32 + 0.5) / n as f32, alts: vec![], bbox: None })
            .collect();
        l
    }

    #[test]
    fn split_keeps_ruby_and_text() {
        let l = line("私は｜漢字《かんじ》を読む", 7);
        let cuts = cut_points(&l);
        // no cut inside 漢字
        assert!(!cuts.iter().any(|(k, _)| *k == 3));
        let (k, at) = *cuts.iter().find(|(k, _)| *k == 4).unwrap();
        let (a, b) = split_line_along(&l, k, at, 2);
        assert_eq!(a.text, "私は｜漢字《かんじ》");
        assert_eq!(b.text, "を読む");
        assert_eq!(b.id, 2);
        assert!((a.bbox.y1 - 80.0).abs() < 0.5 && (b.bbox.y0 - 80.0).abs() < 0.5);
        assert_eq!(a.chars.len(), 4);
        assert_eq!(b.ocr_text, "を読む");
        assert!(b.chars[0].pos < 0.25);

        let style = EmphasisStyle::OpenDoubleCircle;
        let l = line(&emphasis_markup("強調", style), 2);
        let (a, b) = split_line_along(&l, 1, 10.0, 3);
        assert_eq!(a.text, emphasis_markup("強", style));
        assert_eq!(b.text, emphasis_markup("調", style));
    }

    #[test]
    fn page_parts_load_as_halves_and_furigana_split_per_kanji() {
        let whole = PageSource::Sample(1);
        let full = crate::sources::load_page(&whole, 300).unwrap();
        let half = crate::sources::load_page(&PageSource::Part { of: Box::new(whole), rect: BBox::new(0.5, 0.0, 1.0, 1.0), label: "right".into() }, 300).unwrap();
        assert_eq!(half.width(), full.width() / 2);
        assert_eq!(half.height(), full.height());
        assert_eq!(half.get_pixel(10, 10), full.get_pixel(full.width() / 2 + 10, 10));
        // the sample's 書架《しょか》: the furigana sit beside each kanji
        let pr = crate::sample::sample_project();
        let lines = &pr.pages[0].lines;
        let (li, a, b) = lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| Annotated::parse(&l.text).ruby.iter().find(|g| g.2 == "しょか").map(|g| (i, g.0, g.1)))
            .expect("sample has 書架《しょか》");
        let parts = parts_from_furigana(lines, li, a, b, "しょか");
        println!("{parts:?}");
        // positions decide only when each kana clearly sits by one kanji; never a wrong split
        if let Some(p) = parts {
            assert_eq!(p, vec!["しょ".to_string(), "か".to_string()]);
        }
        // with the kanji's readings known, the split is certain
        let mut dict = crate::dict::Dict::default();
        dict.kanji.insert('書', vec!["しょ".into()]);
        dict.kanji.insert('架', vec!["か".into()]);
        let got = crate::monoruby::best_split(lines, li, a, b, "しょか", &Default::default(), &dict).map(|x| x.0);
        assert_eq!(got, Some(vec!["しょ".to_string(), "か".to_string()]));
    }

    #[test]
    fn split_and_join_spread_keeps_lines() {
        let pr = crate::sample::sample_project();
        let page = &pr.pages[0];
        let (w, h) = page.size.map(|(w, h)| (w as f32, h as f32)).unwrap();
        let halves = split_one(page, w, h, 0.5, 0.02, true, [100, 101]);
        assert_eq!(halves.len(), 2);
        assert_eq!(halves[0].lines.len() + halves[1].lines.len(), page.lines.len());
        // right half first, its lines start near 0 in its own coordinates
        assert!(matches!(&halves[0].source, PageSource::Part { label, .. } if label == "right"));
        assert!(halves[0].lines.iter().all(|l| l.bbox.x1 <= w * 0.52 + 1.0));
        let back = join_parts(&halves, 200).unwrap();
        assert_eq!(back.source, page.source);
        assert_eq!(back.lines.len(), page.lines.len());
        for l in &page.lines {
            let m = back.lines.iter().find(|x| x.id == l.id).unwrap();
            assert!((m.bbox.x0 - l.bbox.x0).abs() < 1.5 && (m.bbox.y1 - l.bbox.y1).abs() < 1.5, "{:?} vs {:?}", m.bbox, l.bbox);
            assert_eq!(m.text, l.text);
        }
    }

    #[test]
    fn cuts_at_a_blank_square() {
        // 第三章　図書館: seven squares of 40 px, ink 34 px wide, the fourth square blank
        let mut l = Line::new(1, BBox::new(0.0, 0.0, 280.0, 40.0), false);
        let text = "第三章図書館";
        l.text = text.into();
        l.ocr_text = text.into();
        l.chars = text
            .chars()
            .enumerate()
            .map(|(k, c)| {
                let sq = if k < 3 { k } else { k + 1 } as f32;
                CharGuess { ch: c.to_string(), p: 0.9, pos: (sq + 0.5) / 7.0, alts: vec![], bbox: Some(BBox::new(sq * 40.0 + 3.0, 3.0, sq * 40.0 + 37.0, 37.0)) }
            })
            .collect();
        let cuts = gap_cuts(&l);
        assert_eq!(cuts.len(), 1);
        assert_eq!(cuts[0].0, 3);
    }

    #[test]
    fn reading_guesses() {
        assert_eq!(guess_parts("こまく", 2), Some(vec!["こま".to_string(), "く".to_string()]));
        assert_eq!(guess_parts("しょうがっこう", 3), Some(vec!["しょう".to_string(), "がっ".to_string(), "こう".to_string()]));
        assert_eq!(guess_parts("か", 2), None);
    }
}
