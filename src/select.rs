//! Several boxes at once (Ctrl+click, Shift+drag): join them, delete them, give them a type;
//! and the reading order set by hand (the order tool, or moving a line earlier or later).

use crate::app::*;
use crate::model::*;

impl App {
    /// The boxes acted on: the multi-selection, else the selected box.
    pub fn selection(&self) -> Vec<u64> {
        if !self.multi.is_empty() {
            return self.multi.clone();
        }
        self.sel.into_iter().collect()
    }

    /// Ctrl+click: add a box to the selection, or take it out.
    pub fn toggle_multi(&mut self, id: u64) {
        if self.multi.is_empty() {
            if let Some(s) = self.sel.filter(|s| *s != id) {
                self.multi.push(s);
            }
        }
        if let Some(i) = self.multi.iter().position(|&m| m == id) {
            self.multi.remove(i);
            self.sel = self.multi.last().copied();
        } else {
            self.multi.push(id);
            self.sel = Some(id);
        }
    }

    pub fn select_all_boxes(&mut self) {
        self.multi = self.page().map(|p| p.lines.iter().map(|l| l.id).collect()).unwrap_or_default();
        self.sel = self.multi.first().copied();
    }

    pub fn delete_selection(&mut self) {
        let ids = self.selection();
        if ids.len() <= 1 {
            self.delete_sel();
            self.multi.clear();
            return;
        }
        self.snapshot();
        if let Some(p) = self.page_mut() {
            p.lines.retain(|l| !ids.contains(&l.id));
        }
        self.multi.clear();
        self.sel = None;
        self.crops.clear();
        self.changed();
        self.notify(format!("Removed {} boxes", ids.len()));
    }

    /// Remove every box on the page (pages kept as pictures don't need them).
    pub fn clear_page_boxes(&mut self) {
        self.snapshot();
        let n = self.page().map(|p| p.lines.len()).unwrap_or(0);
        if let Some(p) = self.page_mut() {
            p.lines.clear();
        }
        self.multi.clear();
        self.sel = None;
        self.changed();
        self.notify(format!("Removed the {n} boxes of this page (Ctrl+Z brings them back)"));
    }

    pub fn set_kind_selection(&mut self, k: LineKind) {
        let ids = self.selection();
        if ids.len() <= 1 {
            self.set_kind(k);
            return;
        }
        self.snapshot();
        if let Some(p) = self.page_mut() {
            for l in p.lines.iter_mut().filter(|l| ids.contains(&l.id)) {
                l.kind = k;
            }
        }
        self.changed();
    }

    /// Join the selected boxes into one, in reading order (a single box joins the next one).
    pub fn join_selection(&mut self) {
        let mut ids = self.selection();
        if ids.len() == 1 {
            let next = self.page().and_then(|p| {
                let i = p.lines.iter().position(|l| l.id == ids[0])?;
                p.lines[i + 1..].iter().find(|l| l.kind != LineKind::Ruby).map(|l| l.id)
            });
            match next {
                Some(n) => ids.push(n),
                None => return,
            }
        }
        if ids.len() < 2 {
            return;
        }
        self.snapshot();
        let Some(p) = self.page_mut() else { return };
        let parts: Vec<Line> = p.lines.iter().filter(|l| ids.contains(&l.id)).cloned().collect();
        let joined = join_lines(&parts);
        let first = parts[0].id;
        p.lines.retain(|l| !ids.contains(&l.id) || l.id == first);
        if let Some(l) = p.lines.iter_mut().find(|l| l.id == first) {
            *l = joined;
        }
        self.multi.clear();
        self.sel = Some(first);
        self.crops.clear();
        self.changed();
        self.notify(format!("Joined {} boxes", parts.len()));
    }

    /// Join the selected box with every matching box after it along the reading axis:
    /// below it in the same vertical column, or to its right in the same horizontal row.
    pub fn join_reading_axis(&mut self) {
        let Some(seed) = self.sel else {
            self.notify("Pick the first line of the column or row to join.");
            return;
        };
        let Some(page) = self.page() else { return };
        let vertical = page.lines.iter().find(|l| l.id == seed).map(|l| l.vertical).unwrap_or(true);
        let ids = reading_axis_group(&page.lines, seed);
        if ids.len() < 2 {
            self.notify(if vertical {
                "No matching text boxes sit below this one in the same column."
            } else {
                "No matching text boxes sit after this one in the same row."
            });
            return;
        }

        self.snapshot();
        let Some(p) = self.page_mut() else { return };
        // Geometric reading order, not the page's old inter-column reading order.
        let parts: Vec<Line> = ids.iter().filter_map(|id| p.lines.iter().find(|l| l.id == *id).cloned()).collect();
        let joined = join_lines(&parts);
        p.lines.retain(|l| !ids.contains(&l.id) || l.id == seed);
        if let Some(l) = p.lines.iter_mut().find(|l| l.id == seed) {
            *l = joined;
        }
        self.multi.clear();
        self.sel = Some(seed);
        self.crops.clear();
        self.changed();
        self.notify(format!(
            "Joined {} boxes along the {} (text and ruby kept in order)",
            parts.len(),
            if vertical { "column" } else { "row" }
        ));
    }

    /// Move the selected line one place earlier (-1) or later (+1) in the reading order.
    pub fn move_in_order(&mut self, d: i32) {
        let Some(id) = self.sel else { return };
        self.snapshot();
        let Some(p) = self.page_mut() else { return };
        let Some(i) = p.lines.iter().position(|l| l.id == id) else { return };
        let j = (i as i32 + d).clamp(0, p.lines.len() as i32 - 1) as usize;
        if i != j {
            p.lines.swap(i, j);
            p.manual_order = true;
        }
        self.changed();
    }

    /// The order tool: the box clicked becomes number `k + 1`.
    pub fn order_click(&mut self, id: u64) {
        let Some(k) = self.order_tool else { return };
        if self.page().and_then(|p| p.lines.iter().find(|l| l.id == id)).is_none_or(|l| !l.kind.in_book()) {
            return;
        }
        if k == 0 {
            self.snapshot();
        }
        if let Some(p) = self.page_mut() {
            place_in_book(p, id, k);
        }
        self.order_tool = Some(k + 1);
        self.sel = Some(id);
        self.changed();
    }

    /// The order tool with one stroke: the text boxes the stroke crosses take the next places,
    /// in the order it crosses them.
    pub fn order_stroke(&mut self, path: &[(f32, f32)]) {
        let Some(k) = self.order_tool else { return };
        let Some(page) = self.page() else { return };
        let mut seq: Vec<u64> = vec![];
        for w in path.windows(2) {
            // sample the stroke finely so thin columns are not skipped
            let (a, b) = (w[0], w[1]);
            let steps = (((b.0 - a.0).abs() + (b.1 - a.1).abs()) / 3.0).ceil().max(1.0) as usize;
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                if let Some(l) = page.lines.iter().find(|l| l.kind.in_book() && l.bbox.contains(x, y)) {
                    if !seq.contains(&l.id) {
                        seq.push(l.id);
                    }
                }
            }
        }
        if seq.is_empty() {
            return;
        }
        self.snapshot();
        let n = seq.len();
        if let Some(p) = self.page_mut() {
            for (j, id) in seq.iter().enumerate() {
                place_in_book(p, *id, k + j);
            }
        }
        self.order_tool = Some(k + n);
        self.sel = seq.last().copied();
        self.changed();
        self.notify(format!("{n} line(s) put in order"));
    }

    /// Back to the order found from the layout.
    pub fn auto_order(&mut self) {
        let vb = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
        self.snapshot();
        if let Some(p) = self.page_mut() {
            p.manual_order = false;
            crate::ocr::reading_order(&mut p.lines, vb);
        }
        self.changed();
        self.notify("Reading order sorted automatically again");
    }
}

/// The selected line and all lines of the same kind after it along its reading axis.
/// Across-axis overlap is preferred, with a centre-distance fallback for slightly skewed scans.
/// Furigana and other line types are never pulled into a body column.
pub fn reading_axis_group(lines: &[Line], seed_id: u64) -> Vec<u64> {
    let Some(seed) = lines.iter().find(|l| l.id == seed_id) else { return vec![] };
    if !seed.kind.in_book() {
        return vec![seed_id];
    }
    let vertical = seed.vertical;
    let mut after: Vec<&Line> = lines
        .iter()
        .filter(|l| {
            if l.id == seed.id || l.kind != seed.kind || l.vertical != vertical {
                return false;
            }
            if vertical {
                let overlap = seed.bbox.overlap_x(&l.bbox) / seed.bbox.w().min(l.bbox.w()).max(1.0);
                let same_column = overlap > 0.35 || (seed.bbox.cx() - l.bbox.cx()).abs() < 0.60 * seed.bbox.w().max(l.bbox.w());
                same_column && l.bbox.cy() > seed.bbox.cy() + 0.05 * seed.bbox.h().max(1.0)
            } else {
                let overlap = seed.bbox.overlap_y(&l.bbox) / seed.bbox.h().min(l.bbox.h()).max(1.0);
                let same_row = overlap > 0.35 || (seed.bbox.cy() - l.bbox.cy()).abs() < 0.60 * seed.bbox.h().max(l.bbox.h());
                same_row && l.bbox.cx() > seed.bbox.cx() + 0.05 * seed.bbox.w().max(1.0)
            }
        })
        .collect();
    after.sort_by(|a, b| {
        if vertical {
            a.bbox.y0.total_cmp(&b.bbox.y0).then_with(|| a.bbox.x0.total_cmp(&b.bbox.x0))
        } else {
            a.bbox.x0.total_cmp(&b.bbox.x0).then_with(|| a.bbox.y0.total_cmp(&b.bbox.y0))
        }
    });
    std::iter::once(seed_id).chain(after.into_iter().map(|l| l.id)).collect()
}

/// Make line `id` the `k`-th of the page's text lines (furigana, headers and page numbers
/// don't count and stay where they are).
pub fn place_in_book(p: &mut Page, id: u64, k: usize) {
    let Some(i) = p.lines.iter().position(|l| l.id == id) else { return };
    let l = p.lines.remove(i);
    let book: Vec<usize> = p.lines.iter().enumerate().filter(|(_, l)| l.kind.in_book()).map(|(i, _)| i).collect();
    let at = match book.get(k) {
        Some(&j) => j,
        None => book.last().map(|&j| j + 1).unwrap_or(0),
    };
    p.lines.insert(at, l);
    p.manual_order = true;
}

/// Several boxes as one line, in the order given: their text one after another, the box
/// around them all, and the reader's guesses kept when every part still has them.
pub fn join_lines(parts: &[Line]) -> Line {
    let mut out = parts[0].clone();
    let bbox = parts.iter().map(|l| l.bbox).reduce(|a, b| a.union(&b)).unwrap_or(out.bbox);
    let keep = parts.iter().all(|l| l.char_slots().is_some());
    let (ns, nl) = if out.vertical { (bbox.y0, bbox.h().max(1.0)) } else { (bbox.x0, bbox.w().max(1.0)) };
    out.bbox = bbox;
    out.text = parts.iter().map(|l| l.text.as_str()).collect();
    out.ruby_ok.clear();
    out.verified = false;
    if keep {
        out.chars = parts
            .iter()
            .flat_map(|l| {
                let (s, len) = if l.vertical { (l.bbox.y0, l.bbox.h().max(1.0)) } else { (l.bbox.x0, l.bbox.w().max(1.0)) };
                l.chars.iter().map(move |c| {
                    let mut c = c.clone();
                    c.pos = ((s + len * c.pos - ns) / nl).clamp(0.0, 1.0);
                    c
                })
            })
            .collect();
        out.ocr_text = out.chars.iter().map(|c| c.ch.as_str()).collect();
    } else {
        out.chars.clear();
        out.ocr_text = out.plain();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_text_boxes_and_guesses() {
        let mk = |id: u64, y0: f32, t: &str| {
            let mut l = Line::new(id, BBox::new(0.0, y0, 20.0, y0 + 20.0 * t.chars().count() as f32), true);
            l.text = t.into();
            l.ocr_text = t.into();
            let n = t.chars().count() as f32;
            l.chars = t.chars().enumerate().map(|(k, c)| CharGuess { ch: c.to_string(), p: 0.9, pos: (k as f32 + 0.5) / n, alts: vec![], bbox: None }).collect();
            l
        };
        let j = join_lines(&[mk(1, 0.0, "雨が"), mk(2, 40.0, "降る")]);
        assert_eq!(j.id, 1);
        assert_eq!(j.text, "雨が降る");
        assert_eq!(j.chars.len(), 4);
        assert!((j.bbox.y1 - 80.0).abs() < 0.1);
        assert!(j.chars[2].pos > 0.5 && j.chars[2].pos < 0.75);
        // a multi-character guess (――) still lines up character by character
        let mut l = mk(3, 0.0, "あ");
        l.text = "あ――".into();
        l.ocr_text = "あ――".into();
        l.chars.push(CharGuess { ch: "――".into(), p: 0.5, pos: 0.7, alts: vec![("―".into(), 0.3)], bbox: None });
        assert_eq!(l.char_slots().map(|s| s.len()), Some(3));
        assert_eq!(l.token_span(1), (1, 2));
    }

    #[test]
    fn reading_axis_group_follows_the_column_or_row_not_page_order() {
        let mk = |id, bbox, vertical| {
            let mut l = Line::new(id, bbox, vertical);
            l.text = id.to_string();
            l
        };
        let vertical = vec![
            mk(4, BBox::new(102.0, 180.0, 138.0, 220.0), true),
            mk(2, BBox::new(200.0, 60.0, 240.0, 100.0), true),
            mk(1, BBox::new(100.0, 20.0, 140.0, 60.0), true),
            mk(3, BBox::new(98.0, 100.0, 142.0, 140.0), true),
            mk(5, BBox::new(100.0, -40.0, 140.0, 0.0), true),
        ];
        assert_eq!(reading_axis_group(&vertical, 1), vec![1, 3, 4]);

        let horizontal = vec![
            mk(4, BBox::new(220.0, 102.0, 260.0, 138.0), false),
            mk(2, BBox::new(100.0, 200.0, 140.0, 240.0), false),
            mk(1, BBox::new(20.0, 100.0, 60.0, 140.0), false),
            mk(3, BBox::new(120.0, 98.0, 160.0, 142.0), false),
        ];
        assert_eq!(reading_axis_group(&horizontal, 1), vec![1, 3, 4]);
    }
}
