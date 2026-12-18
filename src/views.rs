//! The page view with its lines, the check columns, and the selected line's editor.

use crate::app::*;
use crate::model::*;
use crate::vtext::{book_font, hchar_grid, hchar_visual, reliable_grid_anchor, vchar, vchar_grid, vchar_visual};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

#[derive(Clone, Copy)]
pub struct Xf {
    pub origin: Pos2,
    pub s: f32,
}

impl Xf {
    pub fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + Vec2::new(x * self.s, y * self.s)
    }
    pub fn r(&self, b: &BBox) -> Rect {
        Rect::from_min_max(self.p(b.x0, b.y0), self.p(b.x1, b.y1))
    }
    pub fn inv(&self, p: Pos2) -> (f32, f32) {
        ((p.x - self.origin.x) / self.s, (p.y - self.origin.y) / self.s)
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn conf_color(p: f32) -> Color32 {
    if p < 0.5 {
        BAD
    } else if p < 0.8 {
        WARN
    } else {
        Color32::from_rgb(235, 235, 235)
    }
}

pub fn corner_hit(r: Rect, p: Pos2) -> Option<u8> {
    let cs = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    cs.iter()
        .enumerate()
        .map(|(i, c)| (i as u8, c.distance(p)))
        .filter(|(_, d)| *d < 14.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Which edge of `r` the pointer is on: 0 left, 1 top, 2 right, 3 bottom.
/// Generous outer hitbox (14 px) and adaptive inner hitbox so narrow boxes remain easy to grab.
pub fn edge_hit(r: Rect, p: Pos2) -> Option<u8> {
    let mids = [
        Pos2::new(r.left(), r.center().y),
        Pos2::new(r.center().x, r.top()),
        Pos2::new(r.right(), r.center().y),
        Pos2::new(r.center().x, r.bottom()),
    ];
    if let Some((i, _)) = mids
        .iter()
        .enumerate()
        .map(|(i, m)| (i as u8, m.distance(p)))
        .filter(|(_, d)| *d < 14.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        return Some(i);
    }
    let t_out = 14.0;
    let t_in_x = (r.width() * 0.38).clamp(5.0, 14.0);
    let t_in_y = (r.height() * 0.38).clamp(5.0, 14.0);
    let within_y = p.y >= r.top() - t_out && p.y <= r.bottom() + t_out;
    let within_x = p.x >= r.left() - t_out && p.x <= r.right() + t_out;
    let mut cands: Vec<(u8, f32)> = Vec::with_capacity(4);
    if within_y {
        let dl = p.x - r.left();
        if dl >= -t_out && dl <= t_in_x {
            cands.push((0, dl.abs()));
        }
        let dr = p.x - r.right();
        if dr >= -t_in_x && dr <= t_out {
            cands.push((2, dr.abs()));
        }
    }
    if within_x {
        let dt = p.y - r.top();
        if dt >= -t_out && dt <= t_in_y {
            cands.push((1, dt.abs()));
        }
        let db = p.y - r.bottom();
        if db >= -t_in_y && db <= t_out {
            cands.push((3, db.abs()));
        }
    }
    cands.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|(e, _)| e)
}

pub fn move_edge(b: &mut BBox, edge: u8, x: f32, y: f32) {
    let (mut x0, mut y0, mut x1, mut y1) = (b.x0, b.y0, b.x1, b.y1);
    match edge {
        0 => x0 = x,
        1 => y0 = y,
        2 => x1 = x,
        _ => y1 = y,
    }
    *b = BBox::new(x0, y0, x1, y1);
}

/// Move one corner of a box (0 top-left, 1 top-right, 2 bottom-right, 3 bottom-left).
pub fn resize_box(b: &mut BBox, corner: u8, x: f32, y: f32) {
    let (mut x0, mut y0, mut x1, mut y1) = (b.x0, b.y0, b.x1, b.y1);
    match corner {
        0 => {
            x0 = x;
            y0 = y;
        }
        1 => {
            x1 = x;
            y0 = y;
        }
        2 => {
            x1 = x;
            y1 = y;
        }
        _ => {
            x0 = x;
            y1 = y;
        }
    }
    *b = BBox::new(x0, y0, x1, y1);
}

pub fn draw_handles(p: &egui::Painter, r: Rect) {
    for c in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()] {
        let hr = Rect::from_center_size(c, Vec2::splat(8.0));
        p.rect_filled(hr, 2.0, Color32::WHITE);
        p.rect_stroke(hr, 2.0, Stroke::new(1.5, Color32::BLACK), StrokeKind::Outside);
    }
    if r.height() >= 28.0 {
        for x in [r.left(), r.right()] {
            let hr = Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(6.0, 12.0));
            p.rect_filled(hr, 2.0, ACCENT);
            p.rect_stroke(hr, 2.0, Stroke::new(1.2, Color32::WHITE), StrokeKind::Outside);
        }
    }
    if r.width() >= 28.0 {
        for y in [r.top(), r.bottom()] {
            let hr = Rect::from_center_size(Pos2::new(r.center().x, y), Vec2::new(12.0, 6.0));
            p.rect_filled(hr, 2.0, ACCENT);
            p.rect_stroke(hr, 2.0, Stroke::new(1.2, Color32::WHITE), StrokeKind::Outside);
        }
    }
}

pub fn draw_dashed_rect(p: &egui::Painter, r: Rect, stroke: Stroke, dash: f32, gap: f32) {
    let seg = |a: Pos2, b: Pos2| {
        let d = b - a;
        let len = d.length();
        if len < 0.5 {
            return;
        }
        let dir = d / len;
        let mut t = 0.0;
        while t < len {
            let t1 = (t + dash).min(len);
            p.line_segment([a + dir * t, a + dir * t1], stroke);
            t += dash + gap;
        }
    };
    seg(r.left_top(), r.right_top());
    seg(r.right_top(), r.right_bottom());
    seg(r.right_bottom(), r.left_bottom());
    seg(r.left_bottom(), r.left_top());
}

/// Smallest pan that brings a focused rectangle inside the available page view. Oversized
/// lines are centred on the axis that cannot fit; an already visible selection does not move.
pub fn pan_to_visible(available: Rect, focused: Rect) -> Vec2 {
    let safe = available.shrink2(Vec2::splat(28.0));
    if safe.width() <= 0.0 || safe.height() <= 0.0 || (safe.contains(focused.left_top()) && safe.contains(focused.right_bottom())) {
        return Vec2::ZERO;
    }
    let axis = |avail_min: f32, avail_max: f32, focus_min: f32, focus_max: f32| {
        if focus_max - focus_min > avail_max - avail_min {
            (avail_min + avail_max - focus_min - focus_max) * 0.5
        } else if focus_min < avail_min {
            avail_min - focus_min
        } else if focus_max > avail_max {
            avail_max - focus_max
        } else {
            0.0
        }
    };
    Vec2::new(axis(safe.left(), safe.right(), focused.left(), focused.right()), axis(safe.top(), safe.bottom(), focused.top(), focused.bottom()))
}

/// Each side of the selected box in red while ink still touches it, green once it is clear.
pub fn draw_edge_ink(painter: &egui::Painter, r: Rect, ink: [usize; 4]) {
    let side = |k: usize| -> [Pos2; 2] {
        match k {
            0 => [r.left_top(), r.left_bottom()],
            1 => [r.left_top(), r.right_top()],
            2 => [r.right_top(), r.right_bottom()],
            _ => [r.left_bottom(), r.right_bottom()],
        }
    };
    for k in 0..4 {
        let touching = ink[k] >= EDGE_INK_MIN;
        let col = if touching { BAD } else { OK };
        let [a, b] = side(k);
        let out = match k {
            0 => Vec2::new(-5.5, 0.0),
            1 => Vec2::new(0.0, -5.5),
            2 => Vec2::new(5.5, 0.0),
            _ => Vec2::new(0.0, 5.5),
        };
        painter.line_segment([a + out, b + out], Stroke::new(3.0, col));
        if touching {
            // the label sits on the visible part of the side
            let clip = painter.clip_rect();
            let (a2, b2) = (Pos2::new(a.x.clamp(clip.left(), clip.right()), a.y.clamp(clip.top(), clip.bottom())), Pos2::new(b.x.clamp(clip.left(), clip.right()), b.y.clamp(clip.top(), clip.bottom())));
            let mid = Pos2::new((a2.x + b2.x) * 0.5, (a2.y + b2.y) * 0.5) + out * 1.6;
            let align = match k {
                0 => Align2::RIGHT_CENTER,
                1 => Align2::CENTER_BOTTOM,
                2 => Align2::LEFT_CENTER,
                _ => Align2::CENTER_TOP,
            };
            let g = painter.layout_no_wrap("ink".into(), FontId::proportional(10.5), Color32::WHITE);
            let rect = align.anchor_size(mid, g.size() + Vec2::new(6.0, 2.0));
            painter.rect_filled(rect, 3.0, BAD);
            painter.galley(rect.min + Vec2::new(3.0, 1.0), g, Color32::WHITE);
        }
    }
}

/// Dark pixels on one side of a box before that side counts as touching ink (scan dust is lone pixels).
pub const EDGE_INK_MIN: usize = 2;

/// How far one arrow press moves a box edge: one pixel in fine mode, the chosen number of
/// pixels, or (automatic) 5% of the box's thickness.
pub fn box_step(b: &BBox, chosen: f32, fine: bool) -> f32 {
    if fine {
        1.0
    } else if chosen > 0.0 {
        chosen
    } else {
        (b.w().min(b.h()) * 0.05).max(1.5)
    }
}

/// The part of a box to keep in view after a keyboard change: a strip around each side that
/// moved (with room for the ink beyond it), or the whole box when it was moved as a whole.
pub fn moved_edges(before: &BBox, after: &BBox) -> Option<BBox> {
    let moved = [(before.x0 - after.x0).abs() > 0.01, (before.y0 - after.y0).abs() > 0.01, (before.x1 - after.x1).abs() > 0.01, (before.y1 - after.y1).abs() > 0.01];
    if moved.iter().all(|m| !m) {
        return None;
    }
    if moved.iter().all(|m| *m) {
        return Some(*after);
    }
    let room = after.w().min(after.h()).max(8.0) * 0.6;
    let strips = [
        BBox::new(after.x0 - room, after.y0, after.x0 + room, after.y1),
        BBox::new(after.x0, after.y0 - room, after.x1, after.y0 + room),
        BBox::new(after.x1 - room, after.y0, after.x1 + room, after.y1),
        BBox::new(after.x0, after.y1 - room, after.x1, after.y1 + room),
    ];
    // a side along a long box only needs the part near the middle of the view: its whole
    // length is kept by the strip's own size, which pan_to_visible centres when too big
    strips.iter().zip(moved).filter(|(_, m)| *m).map(|(s, _)| *s).reduce(|a, b| a.union(&b))
}

impl App {
    /// The keyboard step for box edges, in words.
    pub fn box_step_label(&self) -> String {
        if self.settings.fine_steps {
            "1 px (fine)".into()
        } else if self.settings.box_step > 0.0 {
            format!("{:.0} px", self.settings.box_step)
        } else {
            "5% of the box's thickness".into()
        }
    }

    /// Controls for the keyboard step of box edges. True when a setting changed.
    pub fn box_step_controls(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Arrow step").small().color(MUTED));
            let fine_key = self.key_label("fine_steps");
            let fine_caption = if fine_key.is_empty() { "1 px".to_string() } else { format!("1 px ({fine_key})") };
            changed |= ui.selectable_label(self.settings.fine_steps, fine_caption).on_hover_text("Fine steps: each arrow press moves a box edge by a single pixel").clicked().then(|| self.settings.fine_steps = !self.settings.fine_steps).is_some();
            let mut px = self.settings.box_step;
            let r = ui
                .add_enabled(!self.settings.fine_steps, egui::DragValue::new(&mut px).range(0.0..=60.0).speed(0.25).max_decimals(0).custom_formatter(|v, _| if v <= 0.0 { "auto".into() } else { format!("{v:.0} px") }))
                .on_hover_text("How far Shift/Ctrl+arrow moves a box edge and Alt+arrow moves a box; auto = 5% of the box's thickness");
            if r.changed() {
                self.settings.box_step = px.round().max(0.0);
                changed = true;
            }
        });
        changed
    }

    /// Ink on each side of the selected box (left, top, right, bottom): the number of dark
    /// pixels on the box's own outline. Measured again only when the box or levels change.
    pub fn selected_edge_ink(&mut self) -> Option<[usize; 4]> {
        if !self.settings.edge_ink {
            return None;
        }
        let l = self.sel_line()?;
        let (id, b) = (l.id, l.bbox);
        let (lb, lw) = (self.pr.detect.levels_black, self.pr.detect.levels_white);
        if let Some((cid, cb, cl, cw, v)) = self.edge_ink_cache {
            if cid == id && cb == b && cl == lb && cw == lw {
                return Some(v);
            }
        }
        let img = self.images.get(&self.page()?.id)?.clone();
        let v = crate::layout::edge_ink(&img, &b, lb, lw);
        self.edge_ink_cache = Some((id, b, lb, lw, v));
        Some(v)
    }

    /// Lay out the page picture in `ui`, with zoom and pan. None while the picture loads.
    pub fn canvas(&mut self, ui: &mut Ui) -> Option<(Response, Xf, [f32; 2])> {
        let ctx = ui.ctx().clone();
        let avail = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let resp = ui.allocate_rect(avail, Sense::click_and_drag());
        let Some((tex, size)) = self.page_texture(&ctx) else {
            let msg = match &self.load_error {
                Some((id, e)) if Some(*id) == self.page().map(|p| p.id) => format!("Could not open this page:\n{e}"),
                _ if self.pr.pages.is_empty() => "Open scans with Book → Open scans…".to_string(),
                _ => "Opening the page…".to_string(),
            };
            ui.painter().text(avail.center(), Align2::CENTER_CENTER, msg, FontId::proportional(16.0), MUTED);
            return None;
        };
        let fit = ((avail.width() - 24.0) / size[0]).min((avail.height() - 24.0) / size[1]).max(0.01);
        let s = fit * self.zoom;
        let disp = Vec2::new(size[0] * s, size[1] * s);
        let origin = avail.center() - disp / 2.0 + self.pan;
        // Ctrl+wheel (or a pinch) zooms around the pointer; the wheel scrolls. Keyboard
        // zoom, fit and focus use the configurable command map before the view is drawn.
        let (zd, scroll, pointer) = ui.input_mut(|i| {
            (
                if resp.hovered() { i.zoom_delta() } else { 1.0 },
                if resp.hovered() { i.smooth_scroll_delta } else { Vec2::ZERO },
                i.pointer.hover_pos(),
            )
        });
        if (zd - 1.0).abs() > 1e-4 {
            let pivot = pointer.filter(|p| avail.contains(*p)).unwrap_or(avail.center());
            let q = (pivot - origin) / s;
            let nz = (self.zoom * zd).clamp(0.3, 16.0);
            let ns = fit * nz;
            self.zoom = nz;
            self.pan = (pivot - q * ns) - (avail.center() - Vec2::new(size[0] * ns, size[1] * ns) / 2.0);
        } else if scroll != Vec2::ZERO {
            self.pan += scroll;
        }
        if self.zoom_selection {
            if let Some(b) = self.sel_line().map(|l| l.bbox) {
                // fit the selected line's length into the view
                let nz = ((avail.height() * 0.85 / b.h().max(1.0)).min(avail.width() * 0.85 / b.w().max(1.0)) / fit).clamp(1.0, 16.0);
                let ns = fit * nz;
                self.zoom = nz;
                self.pan = Vec2::new((size[0] / 2.0 - b.cx()) * ns, (size[1] / 2.0 - b.cy()) * ns);
            }
            self.zoom_selection = false;
        }
        if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            self.pan += resp.drag_delta();
        }
        let s = fit * self.zoom;
        let disp = Vec2::new(size[0] * s, size[1] * s);
        let origin = avail.center() - disp / 2.0 + self.pan;
        if self.reveal_selection {
            if let Some(b) = self.reveal_area.take().or_else(|| self.sel_line().map(|l| l.bbox)) {
                let focused = Rect::from_min_max(origin + Vec2::new(b.x0 * s, b.y0 * s), origin + Vec2::new(b.x1 * s, b.y1 * s));
                self.pan += pan_to_visible(avail, focused);
            }
            self.reveal_selection = false;
        }
        let origin = avail.center() - disp / 2.0 + self.pan;
        let painter = ui.painter_at(avail);
        painter.rect_filled(Rect::from_min_size(origin + Vec2::new(4.0, 5.0), disp), 2.0, Color32::from_black_alpha(90));
        painter.image(tex.id(), Rect::from_min_size(origin, disp), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        Some((resp, Xf { origin, s }, size))
    }

    pub fn zoom_bar(&mut self, ui: &mut Ui) {
        if ui.button("Fit").clicked() {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
        if ui.button("−").clicked() {
            self.zoom = (self.zoom / 1.25).max(0.3);
        }
        ui.label(RichText::new(format!("{:.0}%", self.zoom * 100.0)).color(MUTED));
        if ui.button("+").clicked() {
            self.zoom = (self.zoom * 1.25).min(12.0);
        }
    }

    pub fn view_bar(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Self, &mut Ui)) {
        egui::Frame::new()
            .fill(BG2)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                    add(self, ui);
                });
            });
    }

    pub fn nav_ids(&self) -> Vec<u64> {
        let Some(p) = self.page() else { return vec![] };
        p.lines
            .iter()
            .filter(|l| {
                if self.mode == Mode::Page {
                    true
                } else {
                    let keep_sel = Some(l.id) == self.sel;
                    l.kind.in_book() && (!self.only_unchecked || !l.verified || keep_sel) && (!self.low_only || keep_sel || (!l.chars.is_empty() && l.min_conf() < self.low_limit()))
                }
            })
            .map(|l| l.id)
            .collect()
    }

    pub fn step(&mut self, d: i32) {
        let ids = self.nav_ids();
        if ids.is_empty() {
            return;
        }
        let k = self.sel.and_then(|s| ids.iter().position(|&i| i == s));
        let n = match k {
            Some(k) => (k as i32 + d).clamp(0, ids.len() as i32 - 1) as usize,
            None => 0,
        };
        self.sel = Some(ids[n]);
        self.reveal_selection = true;
    }

    /// Mark the selected line checked and move on; finish the page when it's the last one.
    pub fn confirm_and_next(&mut self) {
        let Some(id) = self.sel else { return };
        if let Some(l) = self.sel_line_mut() {
            l.verified = true;
        }
        self.changed();
        let page = &self.pr.pages[self.cur];
        let next = page
            .lines
            .iter()
            .filter(|l| l.kind.in_book())
            .skip_while(|l| l.id != id)
            .skip(1)
            .find(|l| !l.verified)
            .map(|l| l.id)
            .or_else(|| page.lines.iter().find(|l| l.kind.in_book() && !l.verified).map(|l| l.id));
        match next {
            Some(n) => {
                self.sel = Some(n);
                self.reveal_selection = true;
            }
            None => {
                self.pr.pages[self.cur].status = PageStatus::Checked;
                let after = (self.cur + 1..self.pr.pages.len()).find(|&i| self.pr.pages[i].role.has_text() && self.pr.pages[i].status == PageStatus::Read);
                match after {
                    Some(i) => {
                        self.notify(format!("Page {} checked ✓ — on to page {}", self.cur + 1, i + 1));
                        self.go_page(i);
                        self.sel = self.pr.pages[i].lines.iter().find(|l| l.kind.in_book() && !l.verified).map(|l| l.id);
                        self.reveal_selection = true;
                    }
                    None => self.notify(format!("Page {} checked ✓", self.cur + 1)),
                }
            }
        }
    }

    pub fn set_kind(&mut self, k: LineKind) {
        self.snapshot();
        if let Some(l) = self.sel_line_mut() {
            l.kind = k;
        }
        if k == LineKind::Ruby && self.pr.detect.auto_ruby {
            if let Some(p) = self.page_mut() {
                crate::ocr::attach_ruby(&mut p.lines);
            }
        }
        self.changed();
    }

    pub fn delete_sel(&mut self) {
        let Some(id) = self.sel else { return };
        self.snapshot();
        let ids = self.nav_ids();
        let k = ids.iter().position(|&i| i == id);
        if let Some(p) = self.page_mut() {
            p.lines.retain(|l| l.id != id);
        }
        self.sel = k.and_then(|k| ids.get(k + 1).or(if k > 0 { ids.get(k - 1) } else { None }).copied()).filter(|&i| i != id);
        self.reveal_selection = true;
        self.changed();
    }

    /// The cutting tool from the keyboard: arrows pick the boundary, Enter cuts, Esc stops.
    fn split_keys(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() || self.ruby.is_some() {
            return;
        }
        let confirm = crate::keys::commands().iter().find(|c| c.id == "confirm_next").and_then(|c| crate::keys::command_shortcut(&self.settings, c));
        let (fwd, back, enter, esc) = ui.input_mut(|i| {
            let f = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) | i.consume_key(egui::Modifiers::NONE, Key::ArrowRight);
            let b = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) | i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft);
            (f, b, confirm.is_some_and(|s| s.consume(i)), i.consume_key(egui::Modifiers::NONE, Key::Escape))
        });
        if esc {
            self.split_tool = false;
            self.split_k = None;
            return;
        }
        let Some(l) = self.sel_line().cloned() else { return };
        let cuts = crate::tools::cut_points(&l);
        if cuts.is_empty() {
            return;
        }
        let pos = self.split_k.and_then(|k| cuts.iter().position(|c| c.0 == k));
        if fwd || back {
            let n = match pos {
                None => cuts.len() / 2,
                Some(p) if fwd => (p + 1).min(cuts.len() - 1),
                Some(p) => p.saturating_sub(1),
            };
            self.split_k = Some(cuts[n].0);
        }
        if enter {
            if let Some(p) = pos {
                let (k, at) = cuts[p];
                self.split_selected_at(k, at);
                self.split_k = None;
            }
        }
    }

    pub fn line_keys(&mut self, ui: &Ui) {
        if self.ruby.is_some() || self.modal_open() {
            return;
        }
        self.box_keys(ui);
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let vertical = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
        let check = self.mode == Mode::Check;
        let (next, prev, esc) = ui.input_mut(|i| {
            let left = i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft);
            let right = i.consume_key(egui::Modifiers::NONE, Key::ArrowRight);
            let down = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
            let up = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
            let (n, p) = if check && vertical { (left || down, right || up) } else { (down || right, up || left) };
            (n, p, (!self.multi.is_empty() || self.order_tool.is_some() || self.crop_tool) && i.consume_key(egui::Modifiers::NONE, Key::Escape))
        });
        if next {
            self.step(1);
        }
        if prev {
            self.step(-1);
        }
        if esc {
            self.multi.clear();
            self.order_tool = None;
            self.crop_tool = false;
        }
    }

    /// Change the selected box from the keyboard:
    /// - Shift+arrow pushes that side out (expand edge)
    /// - Ctrl+arrow or Ctrl+Shift+arrow pulls that side in (shrink edge)
    /// - Alt+arrow moves the whole box (Alt+Shift+arrow for 1 px fine nudge).
    /// Command actions such as tightening and thickness matching use the configurable map.
    fn box_keys(&mut self, ui: &Ui) {
        use egui::Modifiers as M;
        let typing = ui.ctx().egui_wants_keyboard_input();
        // Command actions run globally; only directional box editing stays here.
        let Some(b) = self.sel_line().map(|l| l.bbox) else { return };
        let keys = [Key::ArrowLeft, Key::ArrowUp, Key::ArrowRight, Key::ArrowDown];
        let mut grow = [false; 4];
        let mut shrink = [false; 4];
        let mut mv = [false; 4];
        let mut mv_fine = [false; 4];
        ui.input_mut(|i| {
            for (k, key) in keys.iter().enumerate() {
                shrink[k] = i.consume_key(M::COMMAND | M::SHIFT, *key) || i.consume_key(M::CTRL | M::SHIFT, *key) || (!typing && (i.consume_key(M::COMMAND, *key) || i.consume_key(M::CTRL, *key)));
                if !typing {
                    grow[k] = i.consume_key(M::SHIFT, *key);
                }
                mv_fine[k] = i.consume_key(M::ALT | M::SHIFT, *key);
                mv[k] = i.consume_key(M::ALT, *key);
            }
        });
        if !(grow.iter().any(|x| *x) || shrink.iter().any(|x| *x) || mv.iter().any(|x| *x) || mv_fine.iter().any(|x| *x)) {
            return;
        }
        let step = box_step(&b, self.settings.box_step, self.settings.fine_steps);
        let (mut x0, mut y0, mut x1, mut y1) = (b.x0, b.y0, b.x1, b.y1);
        if grow[0] {
            x0 -= step;
        }
        if grow[1] {
            y0 -= step;
        }
        if grow[2] {
            x1 += step;
        }
        if grow[3] {
            y1 += step;
        }
        if shrink[0] {
            x0 += step;
        }
        if shrink[1] {
            y0 += step;
        }
        if shrink[2] {
            x1 -= step;
        }
        if shrink[3] {
            y1 -= step;
        }
        let (dx, dy) = (
            (mv[2] as i32 - mv[0] as i32) as f32 * step + (mv_fine[2] as i32 - mv_fine[0] as i32) as f32,
            (mv[3] as i32 - mv[1] as i32) as f32 * step + (mv_fine[3] as i32 - mv_fine[1] as i32) as f32,
        );
        let (x0, x1, y0, y1) = (x0 + dx, x1 + dx, y0 + dy, y1 + dy);
        if x1 - x0 < 3.0 || y1 - y0 < 3.0 {
            return;
        }
        let size = self.page().and_then(|p| p.size).map(|(w, h)| (w as f32, h as f32)).unwrap_or((f32::MAX, f32::MAX));
        if self.pending_reread.is_none() {
            self.snapshot();
        }
        let id = self.sel.unwrap();
        let after = BBox::new(x0, y0, x1, y1).clamp(size.0, size.1);
        if let Some(l) = self.sel_line_mut() {
            l.bbox = after;
            crate::layout::refresh_char_positions(l);
        }
        self.crops.retain(|k, _| k.0 != id);
        self.pending_reread = Some((id, std::time::Instant::now()));
        self.reveal_selection = true;
        // keep the side being moved in view, not just some part of a long box
        self.reveal_area = if self.settings.follow_edge { moved_edges(&b, &after) } else { None };
        self.changed();
    }

    // ------------------------------------------------------------ page view

    /// Render the interactive result & preview banner for ruby inference and bulk line tightening.
    pub fn bulk_report_bar(&mut self, ui: &mut Ui) {
        let Some(rep) = self.active_report_for_current_page().cloned() else { return };
        let ctx = ui.ctx().clone();
        let is_preview = rep.preview_only;
        let border_col = if is_preview {
            Color32::from_rgb(255, 200, 70)
        } else if rep.expandable_count > 0 {
            WARN
        } else {
            OK
        };
        let bg_col = if is_preview {
            Color32::from_rgb(48, 44, 34)
        } else {
            Color32::from_rgb(35, 50, 44)
        };
        let mut do_preview_clipped = false;
        let mut do_apply_ink = false;
        let mut do_dismiss_prompt = false;
        let mut do_all_pages: Option<bool> = None;
        let mut do_undo = false;
        let mut do_close = false;
        let mut toggle_overlay = rep.show_overlay;
        let mut switch_to_page = false;

        egui::Frame::new()
            .fill(bg_col)
            .stroke(Stroke::new(1.0, border_col))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                    ui.label(RichText::new(rep.summary_title()).small().strong().color(if is_preview { WARN } else { Color32::WHITE }));
                    let pairs = rep.ruby_pairs_summary();
                    if !pairs.is_empty() {
                        ui.separator();
                        ui.label(RichText::new(pairs).small().color(Color32::from_rgb(255, 215, 110)));
                    }
                    if !is_preview {
                        ui.separator();
                        if self.mode == Mode::Check {
                            if ui.small_button("View on page").on_hover_text("See the before/after box outlines and ruby links on the scan").clicked() {
                                switch_to_page = true;
                            }
                        } else if ui.checkbox(&mut toggle_overlay, "Diff & links").on_hover_text("Show dashed before-outlines, shrunk margins, and ruby-to-kanji links").changed() {
                            if let Some(b) = self.bulk_report.as_mut() {
                                b.show_overlay = toggle_overlay;
                            }
                        }
                        if rep.expandable_count > 0 {
                            ui.separator();
                            ui.label(
                                RichText::new(format!("⚠ {} clipped:", rep.expandable_count))
                                    .small()
                                    .color(WARN)
                                    .strong(),
                            );
                            if ui
                                .small_button(RichText::new(format!("⤢ Expand clipped ({})", rep.expandable_count)).color(WARN).strong())
                                .on_hover_text("Grow the clipped boxes just enough to hold the characters that stick out (dashed outlines); Undo puts them back")
                                .clicked()
                            {
                                do_preview_clipped = true;
                            }
                            if rep.prompt_expand_open && ui.small_button("Keep shrink-only").clicked() {
                                do_dismiss_prompt = true;
                            }
                        }
                        let with_ruby = matches!(rep.kind, BulkActionKind::InferRuby | BulkActionKind::InferRubyAndTighten);
                        if !rep.nearby_ink
                            && ui
                                .small_button("Apply to all pages")
                                .on_hover_text("Run this bulk action on every read page in the book")
                                .clicked()
                        {
                            do_all_pages = Some(with_ruby);
                        }
                        if ui.small_button("↩ Undo").clicked() {
                            do_undo = true;
                        }
                        if ui.small_button("×").on_hover_text("Hide this result banner").clicked() {
                            do_close = true;
                        }
                    } else if rep.nearby_ink {
                        ui.separator();
                        if self.mode != Mode::Page && ui.small_button("View on page").clicked() {
                            switch_to_page = true;
                        }
                        ui.label(RichText::new("New furigana boxes from ink outside the boxes").small().color(MUTED));
                        if ui
                            .small_button(RichText::new("✓ Add furigana boxes").strong().color(OK))
                            .on_hover_text("Add the yellow boxes as furigana, read them and link each reading to the kanji beside it")
                            .clicked()
                        {
                            do_apply_ink = true;
                        }
                        if ui.small_button("Cancel").on_hover_text("Dismiss the preview without changing any boxes").clicked() {
                            do_close = true;
                        }
                    } else {
                        ui.label(RichText::new("(click button to apply)").small().color(MUTED));
                    }
                });
            });

        if switch_to_page {
            self.mode = Mode::Page;
        }
        if do_preview_clipped {
            self.expand_clipped_in_report();
        }
        if do_apply_ink {
            self.apply_nearby_ink_preview();
        }
        if do_dismiss_prompt {
            if let Some(b) = self.bulk_report.as_mut() {
                b.prompt_expand_open = false;
            }
        }
        if let Some(with_ruby) = do_all_pages {
            self.apply_bulk_action_all_pages(&ctx, with_ruby);
        }
        if do_undo {
            self.undo();
        }
        if do_close {
            self.bulk_report = None;
        }
    }

    /// Draw the visual before/after tightening diff, "Past ruby" badges, and ruby-to-kanji connectors.
    pub fn draw_bulk_report_overlay(&self, painter: &egui::Painter, xf: &Xf) {
        let Some(rep) = self.active_report_for_current_page() else { return };
        if !rep.show_overlay && !rep.preview_only {
            return;
        }
        let shrink_fill = Color32::from_rgba_unmultiplied(70, 230, 150, 48);
        let before_stroke = Stroke::new(1.3, Color32::from_rgba_unmultiplied(255, 185, 95, 210));
        let after_stroke = Stroke::new(2.0, Color32::from_rgb(80, 240, 155));
        let expand_stroke = Stroke::new(1.5, WARN);

        if rep.nearby_ink {
            let gold = Color32::from_rgb(255, 205, 65);
            for r in &rep.ink_ruby {
                let rr = xf.r(&r.bbox);
                let parent = xf.r(&r.parent_bbox);
                if rep.preview_only {
                    painter.rect_filled(rr, 1.0, Color32::from_rgba_unmultiplied(255, 200, 60, 70));
                    draw_dashed_rect(painter, rr, Stroke::new(1.8, gold), 5.0, 3.0);
                } else {
                    painter.rect_stroke(rr, 1.0, after_stroke, StrokeKind::Outside);
                }
                // a short tie to the line the furigana belongs to
                let (from, to) = if r.vertical {
                    (Pos2::new(rr.left(), rr.center().y), Pos2::new(parent.right(), rr.center().y))
                } else {
                    (Pos2::new(rr.center().x, rr.bottom()), Pos2::new(rr.center().x, parent.top()))
                };
                painter.line_segment([from, to], Stroke::new(1.2, gold));
                painter.circle_filled(to, 2.2, gold);
            }
            let _ = (before_stroke, expand_stroke);
            return;
        }

        let mut placed_pills: Vec<Rect> = Vec::new();
        for o in &rep.outcomes {
            if o.shrank {
                let rb = xf.r(&o.before);
                let ra = xf.r(&o.after);
                // Shade the 4 shrunk margin strips between `before` and `after`
                if ra.top() > rb.top() + 0.5 {
                    painter.rect_filled(Rect::from_min_max(rb.left_top(), Pos2::new(rb.right(), ra.top())), 0.0, shrink_fill);
                }
                if rb.bottom() > ra.bottom() + 0.5 {
                    painter.rect_filled(Rect::from_min_max(Pos2::new(rb.left(), ra.bottom()), rb.right_bottom()), 0.0, shrink_fill);
                }
                if ra.left() > rb.left() + 0.5 {
                    painter.rect_filled(Rect::from_min_max(Pos2::new(rb.left(), ra.top()), Pos2::new(ra.left(), ra.bottom())), 0.0, shrink_fill);
                }
                if rb.right() > ra.right() + 0.5 {
                    painter.rect_filled(Rect::from_min_max(Pos2::new(ra.right(), ra.top()), Pos2::new(rb.right(), ra.bottom())), 0.0, shrink_fill);
                }
                draw_dashed_rect(painter, rb, before_stroke, 5.0, 4.0);
                painter.rect_stroke(ra, 1.0, after_stroke, StrokeKind::Outside);

                if o.shrank_past_ruby {
                    let g = painter.layout_no_wrap("⇄ルビ".to_string(), FontId::proportional(9.5), Color32::from_rgb(150, 255, 200));
                    let pill_size = g.size() + Vec2::new(6.0, 3.0);
                    let mut at = Pos2::new(ra.center().x - pill_size.x * 0.5, ra.bottom() + 3.0);
                    let mut pill = Rect::from_min_size(at, pill_size);
                    for _ in 0..4 {
                        if placed_pills.iter().any(|p| p.expand(2.0).intersects(pill)) {
                            at.y += pill_size.y + 2.0;
                            pill = Rect::from_min_size(at, pill_size);
                        } else {
                            break;
                        }
                    }
                    placed_pills.push(pill);
                    painter.rect_filled(pill, 4.0, Color32::from_rgba_unmultiplied(20, 55, 42, 232));
                    painter.rect_stroke(pill, 4.0, Stroke::new(1.0, Color32::from_rgb(90, 235, 160)), StrokeKind::Outside);
                    painter.galley(pill.min + Vec2::new(3.0, 1.5), g, Color32::WHITE);
                }
            }
            if o.could_expand {
                let re = xf.r(&o.expanded);
                draw_dashed_rect(painter, re, expand_stroke, 4.0, 3.0);
            }
        }

        // Draw ruby-to-kanji links and reading pills (de-overlapping pills that sit at similar heights)
        let gold = Color32::from_rgb(255, 205, 65);
        let gold_bright = Color32::from_rgb(255, 225, 110);
        for rl in &rep.ruby_links {
            let rr = xf.r(&rl.ruby_bbox);
            let rt = xf.r(&rl.target_bbox);
            painter.rect_filled(rr, 2.0, Color32::from_rgba_unmultiplied(255, 200, 60, if rl.newly_inferred { 75 } else { 40 }));
            painter.rect_stroke(rr, 2.0, Stroke::new(if rl.newly_inferred { 2.4 } else { 1.8 }, gold), StrokeKind::Outside);

            if rl.parent_id != 0 {
                painter.rect_filled(rt, 2.0, Color32::from_rgba_unmultiplied(255, 200, 60, 42));
                painter.rect_stroke(rt, 2.0, Stroke::new(1.5, gold), StrokeKind::Inside);

                // Connector arrow from ruby box to target kanji span on parent line
                let from = if rr.left() >= rt.center().x {
                    Pos2::new(rr.left(), rr.center().y)
                } else {
                    Pos2::new(rr.center().x, rr.bottom())
                };
                let to = if rr.left() >= rt.center().x {
                    Pos2::new(rt.right(), rt.center().y)
                } else {
                    Pos2::new(rt.center().x, rt.top())
                };
                painter.line_segment([from, to], Stroke::new(1.8, gold_bright));
                painter.circle_filled(to, 3.0, gold_bright);
            }

            let label = match (rl.newly_inferred, rl.base_text.is_empty(), rl.reading_text.is_empty()) {
                (true, false, false) => format!("★ {}《{}》", rl.base_text, rl.reading_text),
                (false, false, false) => format!("{}《{}》", rl.base_text, rl.reading_text),
                (true, true, false) => format!("★ ルビ: {}", rl.reading_text),
                (false, true, false) => format!("ルビ: {}", rl.reading_text),
                (true, _, true) => "★ 新ルビ".to_string(),
                (false, _, true) => "ルビ".to_string(),
            };
            let g = painter.layout_no_wrap(label, FontId::proportional(11.0), gold_bright);
            let pill_size = g.size() + Vec2::new(10.0, 4.0);
            let mut at = Pos2::new(rr.right() + 4.0, rr.center().y - pill_size.y * 0.5);
            let mut pill = Rect::from_min_size(at, pill_size);
            for _ in 0..4 {
                if placed_pills.iter().any(|p| p.expand(2.0).intersects(pill)) {
                    at.y += pill_size.y + 3.0;
                    pill = Rect::from_min_size(at, pill_size);
                } else {
                    break;
                }
            }
            placed_pills.push(pill);
            painter.rect_filled(pill, 4.0, Color32::from_rgba_unmultiplied(24, 24, 30, 232));
            painter.rect_stroke(
                pill,
                4.0,
                Stroke::new(if rl.newly_inferred { 1.4 } else { 1.0 }, gold),
                StrokeKind::Outside,
            );
            painter.galley(pill.min + Vec2::new(5.0, 2.0), g, gold_bright);
        }
    }

    pub fn page_view(&mut self, ui: &mut Ui) {
        if self.split_tool {
            self.split_keys(ui);
        }
        self.line_keys(ui);
        let ctx_bar = ui.ctx().clone();
        let mut hovered_action: Option<BulkActionKind> = None;
        self.view_bar(ui, |me, ui| {
            ui.spacing_mut().item_spacing.x = 3.5;
            ui.spacing_mut().button_padding.x = 4.0;
            me.zoom_bar(ui);
            ui.separator();
            me.workflow_menu(ui);
            ui.separator();
            if let Some(role) = me.page().map(|p| p.role) {
                let mut r = role;
                egui::ComboBox::from_id_salt("role").width(72.0).selected_text(r.label()).show_ui(ui, |ui| {
                    for x in PageRole::ALL {
                        ui.selectable_value(&mut r, x, x.label());
                    }
                });
                if r != role {
                    if let Some(p) = me.page_mut() {
                        p.role = r;
                        p.role_by_person = true;
                    }
                    me.changed();
                }
                ui.separator();
            }
            let lvl_label = if me.pr.detect.has_levels() {
                format!("Levels ({}..{})", me.pr.detect.levels_black, me.pr.detect.levels_white)
            } else {
                "Levels".to_string()
            };
            ui.menu_button(lvl_label, |ui| {
                ui.set_min_width(240.0);
                ui.label(RichText::new("Image levels before detection & OCR").strong());
                ui.label(RichText::new("Increase black to darken ink; decrease white to clean paper.").small().color(MUTED));
                let mut b = me.pr.detect.levels_black;
                let mut w = me.pr.detect.levels_white;
                let cb = ui.add(egui::Slider::new(&mut b, 0..=180).text("black point")).changed();
                let cw = ui.add(egui::Slider::new(&mut w, 100..=255).text("white point")).changed();
                if cb || cw {
                    if b >= w {
                        w = b.saturating_add(10).min(255);
                    }
                    me.pr.detect.levels_black = b;
                    me.pr.detect.levels_white = w;
                    me.tex = None;
                    me.crops.clear();
                    me.preview = None;
                    me.changed();
                }
                ui.horizontal(|ui| {
                    if ui.button("Auto levels").clicked() {
                        me.auto_level_current_page(&ctx_bar);
                    }
                    if ui.button("Reset (0..255)").clicked() {
                        me.pr.detect.levels_black = 0;
                        me.pr.detect.levels_white = 255;
                        me.tex = None;
                        me.crops.clear();
                        me.preview = None;
                        me.changed();
                    }
                });
            });
            if let Some(angle) = me.page().map(|p| p.angle) {
                let label = if angle.abs() >= crate::skew::MIN_ANGLE { format!("Angle {angle:+.2}°") } else { "Angle".to_string() };
                let r = ui.menu_button(label, |ui| {
                    ui.set_min_width(260.0);
                    ui.label(RichText::new("Page angle").strong());
                    ui.label(RichText::new("Turn a tilted scan so its text runs straight. Boxes and reading follow the turned page; the book's pictures are turned too.").small().color(MUTED));
                    let mut a = angle;
                    ui.horizontal(|ui| {
                        if ui.small_button("−0.1°").clicked() {
                            a -= 0.1;
                        }
                        ui.add(egui::DragValue::new(&mut a).range(-45.0..=45.0).speed(0.02).fixed_decimals(2).suffix("°"));
                        if ui.small_button("+0.1°").clicked() {
                            a += 0.1;
                        }
                    });
                    if (a - angle).abs() >= crate::skew::MIN_ANGLE {
                        let cur = me.cur;
                        me.set_page_angle(cur, a, true);
                    }
                    ui.checkbox(&mut me.show_guides, "Straight guide lines").on_hover_text("Draw straight lines over the page to judge whether its text runs straight");
                    ui.separator();
                    if ui.button("Find the angle from the text").on_hover_text("Measure how tilted this page's columns (or rows) are and turn it straight").clicked() {
                        me.find_page_angle(&ctx_bar);
                    }
                    if ui.button("Use this angle on every page").on_hover_text("Text is set the same way throughout a book: give every page this angle").clicked() {
                        me.angle_to_all_pages();
                        ui.close();
                    }
                    if ui.button("Reset to 0°").clicked() {
                        let cur = me.cur;
                        me.set_page_angle(cur, 0.0, true);
                    }
                    ui.separator();
                    let mut auto = me.pr.detect.auto_straighten;
                    if ui.checkbox(&mut auto, "Straighten pages when reading them").on_hover_text("Each page read for the first time has its angle measured and is turned straight first (pages whose angle you set stay as they are)").changed() {
                        me.pr.detect.auto_straighten = auto;
                        me.changed();
                    }
                });
                r.response.on_hover_text("Turn this page so its text runs straight");
            }
            let btn_t = ui
                .small_button("Tighten")
                .on_hover_text("Tighten the selected box (or all boxes if none is selected) around ink & character boxes without expanding (T)");
            if btn_t.hovered() {
                hovered_action = Some(match me.sel {
                    Some(id) => BulkActionKind::TightenSingle(id),
                    None => BulkActionKind::TightenPage,
                });
            }
            if btn_t.clicked() {
                if me.sel.is_some() {
                    me.tighten_selected_box(&ctx_bar);
                } else {
                    me.tighten_page_boxes(&ctx_bar);
                }
            }
            let btn_ta = ui
                .small_button("Tighten all")
                .on_hover_text("Bulk-tighten every box on this page around its characters/ink and shrink line boxes past touching ruby boxes (Shift+T)");
            if btn_ta.hovered() {
                hovered_action = Some(BulkActionKind::TightenPage);
            }
            if btn_ta.clicked() {
                me.tighten_page_boxes(&ctx_bar);
            }
            if ui
                .small_button("✕ Furigana")
                .on_hover_text("Remove every furigana box on this page (readings already in the text stay), e.g. so Nearby ink finds them all again. Ctrl+Z brings them back")
                .clicked()
            {
                let n = me.remove_ruby_boxes();
                me.notify(format!("Removed {n} furigana box(es) from this page."));
            }
            if ui
                .small_button("Nearby ink…")
                .on_hover_text("Find furigana: groups of ink outside every box, beside a text line (the selected one, or all), become proposed ruby boxes. Apply adds them, reads them and links them to their kanji")
                .clicked()
            {
                me.preview_nearby_ink(&ctx_bar, me.sel.is_some());
            }
            if ui.small_button("Expand").on_hover_text("Expand the selected box on all sides by a fixed margin (E, Shift+E: all)").clicked() {
                if me.sel.is_some() {
                    me.expand_selected_box(8.0);
                } else {
                    me.expand_page_boxes(8.0);
                }
            }
            if ui.small_button("Shrink").on_hover_text("Shrink the selected box on all sides ([)").clicked() {
                if me.sel.is_some() {
                    me.expand_selected_box(-8.0);
                } else {
                    me.expand_page_boxes(-8.0);
                }
            }
            if ui.small_button("Same width").on_hover_text("Give every body line box on this page the same thickness (U / Shift+U)").clicked() {
                me.uniform_thickness_page();
            }
            if let Some(seed) = me.sel_line() {
                let vertical = seed.vertical;
                let count = crate::select::reading_axis_group(&me.page().unwrap().lines, seed.id).len().saturating_sub(1);
                let label = if vertical { format!("Join below +{count}") } else { format!("Join along row +{count}") };
                if ui
                    .small_button(label)
                    .on_hover_text("Automatically join every matching box after this one along the reading axis (Shift+J); other columns and furigana stay separate")
                    .clicked()
                {
                    me.join_reading_axis();
                }
            }
            let btn_ir = ui
                .small_button("Infer ruby")
                .on_hover_text("Infer furigana (ruby) boxes, tighten them, shrink touching line boxes past them, and link readings with visual preview (R)");
            if btn_ir.hovered() {
                hovered_action = Some(BulkActionKind::InferRuby);
            }
            if btn_ir.clicked() {
                me.infer_ruby_page(&ctx_bar);
            }
            let btn_irt = ui
                .small_button("Ruby+Tighten")
                .on_hover_text("Infer furigana (ruby), link readings, and bulk-tighten all line boxes on this page in one step");
            if btn_irt.hovered() {
                hovered_action = Some(BulkActionKind::InferRubyAndTighten);
            }
            if btn_irt.clicked() {
                me.infer_ruby_and_tighten_page(&ctx_bar);
            }
            ui.label(RichText::new("margin").small().color(MUTED));
            let mut pad = me.pr.detect.pad;
            if ui.add(egui::DragValue::new(&mut pad).range(0.0..=40.0).speed(0.5).suffix("%")).on_hover_text("Room tightening leaves around the ink, in % of the line's width: raise it if tightening cuts characters").changed() {
                me.pr.detect.pad = pad;
                me.hover_report = None;
                me.changed();
            }
            ui.checkbox(&mut me.show_char_boxes, "Chars").on_hover_text("Show per-character boxes spotted by CharSpot");
            ui.checkbox(&mut me.overlay_text, "Text");
            ui.separator();
            let cropping = me.crop_tool;
            if ui.selectable_label(cropping, "Crop").on_hover_text("Drag over the page to choose the part kept when it goes into the book as a picture (cover, colour pages, illustrations, comic pages…)").clicked() {
                me.crop_tool = !cropping;
                me.split_tool = false;
                me.order_tool = None;
            }
            if ui.small_button("Trim").on_hover_text("Crop the picture to what is printed, dropping the plain margins of the scan").clicked() {
                if let Some(img) = me.page_image_blocking(&ctx_bar) {
                    match crate::sources::trim_bounds(&img) {
                        Some(r) => {
                            if let Some(p) = me.page_mut() {
                                p.crop = Some(r);
                            }
                            me.changed();
                            me.notify("Picture trimmed to its printed area");
                        }
                        None => me.notify("Nothing to trim: the picture fills the page"),
                    }
                }
            }
            if me.page().is_some_and(|p| p.crop.is_some()) && ui.small_button("Uncrop").clicked() {
                if let Some(p) = me.page_mut() {
                    p.crop = None;
                }
                me.changed();
            }
            let ordering = me.order_tool.is_some();
            if ui.selectable_label(ordering, "Order").on_hover_text("Set the reading order: click the boxes one after another (O). , and . move the selected line earlier / later").clicked() {
                me.order_tool = if ordering { None } else { Some(0) };
                me.split_tool = false;
            }
            if me.page().is_some_and(|p| p.manual_order) && ui.small_button("Auto order").on_hover_text("Sort the reading order from the layout again").clicked() {
                me.auto_order();
            }
            if me.multi.len() > 1 {
                ui.separator();
                ui.label(RichText::new(format!("{} picked", me.multi.len())).strong().color(Color32::from_rgb(90, 220, 255)));
                if ui.small_button("Join (J)").on_hover_text("Make one line of them, in reading order").clicked() {
                    me.join_selection();
                }
                if ui.small_button("Remove (Del)").clicked() {
                    me.delete_selection();
                }
                ui.menu_button("Type…", |ui| {
                    for (i, k) in LineKind::ALL.iter().enumerate() {
                        if ui.button(format!("{}  {}", i + 1, k.label())).clicked() {
                            me.set_kind_selection(*k);
                            ui.close();
                        }
                    }
                });
            }
            if let Some(p) = me.page() {
                if !p.role.is_read() && !p.lines.is_empty() {
                    let n = p.lines.len();
                    ui.separator();
                    if ui.small_button(format!("Remove its {n} boxes")).on_hover_text("This page goes into the book as a picture, so its text boxes aren't used").clicked() {
                        me.clear_page_boxes();
                    }
                }
            }
        });
        self.update_hover_preview(&ctx_bar, hovered_action);
        self.workflow_bar(ui);
        self.bulk_report_bar(ui);
        let Some((resp, xf, size)) = self.canvas(ui) else { return };
        let painter = ui.painter_at(resp.rect);
        let lines: Vec<Line> = self.page().map(|p| p.lines.clone()).unwrap_or_default();
        let sel_rect = self.sel_line().map(|l| xf.r(&l.bbox));
        if self.show_guides {
            // straight lines about one character apart, to judge whether the text runs straight
            let em = crate::inkruby::char_size(&lines).max(size[0].min(size[1]) / 60.0).max(8.0);
            let guide = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 200, 255, 110));
            let vertical = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(true);
            let step = em * 2.0;
            let mut t = step * 0.5;
            if vertical {
                while t < size[0] {
                    painter.line_segment([xf.p(t, 0.0), xf.p(t, size[1])], guide);
                    t += step;
                }
            } else {
                while t < size[1] {
                    painter.line_segment([xf.p(0.0, t), xf.p(size[0], t)], guide);
                    t += step;
                }
            }
        }
        let mut order = 0;
        for l in &lines {
            let r = xf.r(&l.bbox);
            let col = rgb(l.kind.color());
            let is_sel = Some(l.id) == self.sel;
            let unsure = !l.verified && l.kind.in_book() && l.min_conf() < self.low_limit();
            if l.verified {
                painter.rect_filled(r, 1.0, OK.gamma_multiply(0.18));
            } else if unsure {
                painter.rect_filled(r, 1.0, BAD.gamma_multiply(0.22));
            }
            if self.show_char_boxes && l.kind != LineKind::Ignore {
                let c_col = if is_sel {
                    Color32::from_rgba_unmultiplied(110, 235, 190, 175)
                } else {
                    Color32::from_rgba_unmultiplied(110, 220, 180, 75)
                };
                for c in &l.chars {
                    if let Some(cb) = &c.bbox {
                        painter.rect_stroke(xf.r(cb), 1.0, Stroke::new(if is_sel { 1.2 } else { 0.8 }, c_col), StrokeKind::Inside);
                    }
                }
            }
            let alpha = if l.kind == LineKind::Ignore { 0.5 } else { 1.0 };
            painter.rect_stroke(r, 1.0, Stroke::new(if l.kind.in_book() { 1.6 } else { 1.0 }, col.gamma_multiply(alpha)), StrokeKind::Outside);
            if l.kind.in_book() {
                order += 1;
                painter.text(r.right_top() + Vec2::new(2.0, -1.0), Align2::LEFT_BOTTOM, order.to_string(), FontId::proportional(10.0), col);
            }
            if self.overlay_text && !l.text.is_empty() && l.kind != LineKind::Ruby {
                let plain = l.plain();
                let fs = (if l.vertical { r.width() } else { r.height() } * 0.8).clamp(8.0, 40.0);
                let n = plain.chars().count().max(1) as f32;
                let blue = Color32::from_rgb(20, 40, 160);
                if l.vertical {
                    let pitch = (r.height() / n).min(fs * 1.1);
                    let x = r.left() - fs * 0.65;
                    painter.rect_filled(Rect::from_min_max(Pos2::new(x - fs * 0.6, r.top()), Pos2::new(x + fs * 0.6, r.top() + pitch * n)), 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 225));
                    for (k, c) in plain.chars().enumerate() {
                        vchar(&painter, Pos2::new(x, r.top() + pitch * (k as f32 + 0.5)), c, fs.min(pitch), blue, &book_font(fs));
                    }
                } else {
                    let g = painter.layout_no_wrap(plain, book_font(fs), blue);
                    let at = r.left_top() - Vec2::new(0.0, g.size().y + 2.0);
                    painter.rect_filled(Rect::from_min_size(at, g.size()), 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 225));
                    painter.galley(at, g, Color32::BLACK);
                }
            }
        }
        self.draw_bulk_report_overlay(&painter, &xf);
        if self.split_opts.open {
            // where "Split pages in two" would cut this page
            let at = (self.split_opts.at / 100.0).clamp(0.1, 0.9) * size[0];
            let ov = (self.split_opts.overlap / 100.0) * size[0];
            if ov > 0.0 {
                painter.rect_filled(Rect::from_min_max(xf.p(at - ov, 0.0), xf.p(at + ov, size[1])), 0.0, ACCENT.gamma_multiply(0.15));
            }
            let (top, bottom) = (xf.p(at, 0.0), xf.p(at, size[1]));
            painter.line_segment([top, bottom], Stroke::new(2.0, ACCENT));
            painter.text(top + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, "✂", FontId::proportional(18.0), ACCENT);
        }
        // the part of the page kept as its picture
        if let Some(c) = self.page().and_then(|p| p.crop) {
            let r = Rect::from_min_max(xf.p(c.x0 * size[0], c.y0 * size[1]), xf.p(c.x1 * size[0], c.y1 * size[1]));
            let page_r = Rect::from_min_max(xf.p(0.0, 0.0), xf.p(size[0], size[1]));
            let shade = Color32::from_black_alpha(150);
            painter.rect_filled(Rect::from_min_max(page_r.min, Pos2::new(page_r.max.x, r.min.y)), 0.0, shade);
            painter.rect_filled(Rect::from_min_max(Pos2::new(page_r.min.x, r.max.y), page_r.max), 0.0, shade);
            painter.rect_filled(Rect::from_min_max(Pos2::new(page_r.min.x, r.min.y), Pos2::new(r.min.x, r.max.y)), 0.0, shade);
            painter.rect_filled(Rect::from_min_max(Pos2::new(r.max.x, r.min.y), Pos2::new(page_r.max.x, r.max.y)), 0.0, shade);
            draw_dashed_rect(&painter, r, Stroke::new(1.5, ACCENT), 8.0, 5.0);
            if self.crop_tool {
                draw_handles(&painter, r);
            }
        }
        if self.crop_tool {
            let banner = Rect::from_min_size(resp.rect.left_top() + Vec2::new(10.0, 8.0), Vec2::new(resp.rect.width().min(560.0) - 20.0, 26.0));
            painter.rect_filled(banner, 6.0, Color32::from_black_alpha(200));
            painter.text(banner.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, "Crop — drag over the part to keep; drag the crop's corners or edges to resize it, inside to move it · Esc: done", FontId::proportional(12.5), Color32::WHITE);
        }
        // boxes picked together
        for l in lines.iter().filter(|l| self.multi.contains(&l.id)) {
            let r = xf.r(&l.bbox);
            painter.rect_filled(r, 1.0, Color32::from_rgba_unmultiplied(90, 220, 255, 40));
            painter.rect_stroke(r.expand(2.0), 2.0, Stroke::new(2.0, Color32::from_rgb(90, 220, 255)), StrokeKind::Outside);
        }
        if let Some(next) = self.order_tool {
            // the reading order of the text lines, big, while it is being set
            for (k, l) in lines.iter().filter(|l| l.kind.in_book()).enumerate() {
                let r = xf.r(&l.bbox);
                let done = k < next;
                let c = Pos2::new(r.center().x, r.top() + 12.0);
                painter.circle_filled(c, 11.0, if done { ACCENT } else { Color32::from_black_alpha(170) });
                painter.text(c, Align2::CENTER_CENTER, (k + 1).to_string(), FontId::proportional(12.0), Color32::WHITE);
            }
            let banner = Rect::from_min_size(resp.rect.left_top() + Vec2::new(10.0, 8.0), Vec2::new(resp.rect.width().min(560.0) - 20.0, 26.0));
            painter.rect_filled(banner, 6.0, Color32::from_black_alpha(200));
            painter.text(banner.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, format!("Reading order — click the text boxes in order, or draw one stroke across them (next: {}) · Esc or O: done", next + 1), FontId::proportional(12.5), Color32::WHITE);
        }
        if let Some(r) = sel_rect {
            painter.rect_stroke(r.expand(2.0), 2.0, Stroke::new(2.5, Color32::WHITE), StrokeKind::Outside);
            // each side red while ink still touches it, green once clear
            if let Some(ink) = self.selected_edge_ink() {
                draw_edge_ink(&painter, r, ink);
            }
            if !self.split_tool && self.multi.len() <= 1 {
                draw_handles(&painter, r);
            }
        }
        if self.split_tool {
            let banner = Rect::from_min_size(resp.rect.left_top() + Vec2::new(10.0, 8.0), Vec2::new(resp.rect.width().min(560.0) - 20.0, 26.0));
            painter.rect_filled(banner, 6.0, Color32::from_black_alpha(200));
            let msg = if self.sel.is_some() { "✂ Cutting tool — click between characters · Ctrl+click: cut anywhere · Shift+click: lengthwise · ←→↑↓ + Enter · Esc" } else { "✂ Cutting tool — click a box to pick it, then click where to cut it · Esc: done" };
            painter.text(banner.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, msg, FontId::proportional(12.5), Color32::WHITE);
            if let Some(l) = self.sel_line().cloned() {
                let r = xf.r(&l.bbox);
                let shift = ui.input(|i| i.modifiers.shift);
                let hp = resp.hover_pos().filter(|p| r.expand(12.0).contains(*p));
                let cuts = crate::tools::cut_points(&l);
                // (character boundary, where along or across, lengthwise)
                let mut cut: Option<(usize, f32, bool)> = None;
                if let Some(p) = hp {
                    let (x, y) = xf.inv(p);
                    if shift {
                        let at = if l.vertical { x } else { y };
                        let (lo, hi) = if l.vertical { (l.bbox.x0, l.bbox.x1) } else { (l.bbox.y0, l.bbox.y1) };
                        if at > lo + 2.0 && at < hi - 2.0 {
                            cut = Some((0, at, true));
                        }
                    } else if ui.input(|i| i.modifiers.command) {
                        // free cut: exactly where the pointer is; the text is shared out by
                        // where its characters sit (a ruby word stays on the side holding most of it)
                        let along = if l.vertical { y } else { x };
                        let (lo, hi) = if l.vertical { (l.bbox.y0, l.bbox.y1) } else { (l.bbox.x0, l.bbox.x1) };
                        if along > lo + 1.0 && along < hi - 1.0 {
                            let geo = line_geo(&l, None);
                            let mut k = geo.centers.iter().filter(|c| **c < along).count();
                            let an = Annotated::parse(&l.text);
                            if let Some(r) = an.ruby.iter().find(|r| r.0 < k && k < r.1) {
                                k = if k - r.0 >= r.1 - k { r.1 } else { r.0 };
                            }
                            cut = Some((k, along, false));
                            self.split_k = None;
                        }
                    } else {
                        let along = if l.vertical { y } else { x };
                        if let Some(&(k, at)) = cuts.iter().min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs())) {
                            cut = Some((k, at, false));
                            self.split_k = Some(k);
                        }
                    }
                } else if let Some(k) = self.split_k {
                    cut = cuts.iter().find(|c| c.0 == k).map(|c| (c.0, c.1, false));
                }
                if let Some((k, at, across)) = cut {
                    let stroke = Stroke::new(2.5, ACCENT);
                    let (a, b) = match (l.vertical, across) {
                        (true, false) => (xf.p(l.bbox.x0 - 6.0, at), xf.p(l.bbox.x1 + 6.0, at)),
                        (false, false) => (xf.p(at, l.bbox.y0 - 6.0), xf.p(at, l.bbox.y1 + 6.0)),
                        (true, true) => (xf.p(at, l.bbox.y0 - 6.0), xf.p(at, l.bbox.y1 + 6.0)),
                        (false, true) => (xf.p(l.bbox.x0 - 6.0, at), xf.p(l.bbox.x1 + 6.0, at)),
                    };
                    painter.line_segment([a, b], stroke);
                    painter.text(a, Align2::RIGHT_CENTER, "✂", FontId::proportional(16.0), ACCENT);
                    if !across && !l.text.is_empty() {
                        let an = Annotated::parse(&l.text);
                        let before: String = an.chars[..k.min(an.chars.len())].iter().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
                        let after: String = an.chars[k.min(an.chars.len())..].iter().take(3).collect();
                        let tip = Rect::from_min_size(b + Vec2::new(8.0, -12.0), Vec2::new(120.0, 24.0));
                        painter.rect_filled(tip, 4.0, Color32::from_black_alpha(210));
                        painter.text(tip.center(), Align2::CENTER_CENTER, format!("{before} ✂ {after}"), FontId::proportional(14.0), Color32::WHITE);
                    }
                    if resp.clicked() && hp.is_some() {
                        if across {
                            self.split_selected_across(at);
                        } else {
                            self.split_selected_at(k, at);
                        }
                        self.split_k = None;
                        return;
                    }
                }
            }
        }
        // interaction — active box corners & edges get top priority, tested at press_origin
        let (pointer, press_pos) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.press_origin().or_else(|| i.pointer.interact_pos())));
        if let Some(hp) = resp.hover_pos() {
            // Check active box first for resize cursor feedback, then any other box
            let hit_cursor = sel_rect
                .and_then(|r| corner_hit(r, hp).map(|c| (Some(c), None)).or_else(|| edge_hit(r, hp).map(|e| (None, Some(e)))))
                .or_else(|| {
                    lines.iter().rev().find_map(|l| {
                        let r = xf.r(&l.bbox);
                        corner_hit(r, hp).map(|c| (Some(c), None)).or_else(|| edge_hit(r, hp).map(|e| (None, Some(e))))
                    })
                });
            let icon = match hit_cursor {
                Some((Some(0 | 2), _)) => Some(egui::CursorIcon::ResizeNwSe),
                Some((Some(_), _)) => Some(egui::CursorIcon::ResizeNeSw),
                Some((None, Some(0 | 2))) => Some(egui::CursorIcon::ResizeHorizontal),
                Some((None, Some(_))) => Some(egui::CursorIcon::ResizeVertical),
                _ => None,
            };
            if let Some(i) = icon {
                ui.ctx().set_cursor_icon(i);
            }
        }
        let cutting_here = self.split_tool && sel_rect.zip(press_pos).is_some_and(|(r, p)| r.expand(12.0).contains(p));
        if resp.drag_started_by(egui::PointerButton::Primary) && !cutting_here {
            if let Some(fid) = ui.ctx().memory(|m| m.focused()) {
                ui.ctx().memory_mut(|m| m.surrender_focus(fid));
            }
            if let Some(pp) = press_pos {
                let cur_p = pointer.unwrap_or(pp);
                let (x, y) = xf.inv(pp);
                // 1) Active box corner or edge at press_origin (or current pointer) has highest priority
                let active_corner = sel_rect.and_then(|r| corner_hit(r, pp).or_else(|| corner_hit(r, cur_p)));
                let active_edge = sel_rect.and_then(|r| edge_hit(r, pp).or_else(|| edge_hit(r, cur_p)));
                let active_inside = sel_rect.is_some_and(|r| r.contains(pp)) && self.sel.is_some();

                let shift = ui.input(|i| i.modifiers.shift);
                self.drag = if self.crop_tool {
                    // an existing crop: its corners and edges resize it, inside moves it
                    let crop = self.page().and_then(|p| p.crop);
                    let cr = crop.map(|c| Rect::from_min_max(xf.p(c.x0 * size[0], c.y0 * size[1]), xf.p(c.x1 * size[0], c.y1 * size[1])));
                    match (crop, cr) {
                        (Some(c), Some(r)) => {
                            if let Some(k) = corner_hit(r, pp) {
                                Drag::CropCorner { corner: k }
                            } else if let Some(e) = edge_hit(r, pp) {
                                Drag::CropEdge { edge: e }
                            } else if r.contains(pp) {
                                Drag::CropMove { dx: x - c.x0 * size[0], dy: y - c.y0 * size[1] }
                            } else {
                                Drag::Crop { x, y }
                            }
                        }
                        _ => Drag::Crop { x, y },
                    }
                } else if self.order_tool.is_some() {
                    self.order_path = vec![(x, y)];
                    Drag::OrderPath
                } else if shift {
                    Drag::Select { x, y }
                } else if let (Some(c), Some(id)) = (active_corner, self.sel) {
                    self.snapshot();
                    Drag::Resize { id, corner: c }
                } else if let (Some(e), Some(id)) = (active_edge, self.sel) {
                    self.snapshot();
                    Drag::Edge { id, edge: e }
                } else if active_inside {
                    let id = self.sel.unwrap();
                    let b = self.sel_line().unwrap().bbox;
                    self.snapshot();
                    Drag::Move { id, dx: x - b.x0, dy: y - b.y0 }
                } else if let Some(l) = lines.iter().rev().find(|l| {
                    let r = xf.r(&l.bbox);
                    r.expand(6.0).contains(pp) || corner_hit(r, pp).is_some() || edge_hit(r, pp).is_some()
                }) {
                    self.snapshot();
                    self.sel = Some(l.id);
                    let r = xf.r(&l.bbox);
                    if let Some(c) = corner_hit(r, pp) {
                        Drag::Resize { id: l.id, corner: c }
                    } else if let Some(e) = edge_hit(r, pp) {
                        Drag::Edge { id: l.id, edge: e }
                    } else {
                        Drag::Move { id: l.id, dx: x - l.bbox.x0, dy: y - l.bbox.y0 }
                    }
                } else {
                    Drag::NewBox { x, y }
                };
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(pp) = pointer {
                let (x, y) = xf.inv(pp);
                let (x, y) = (x.clamp(0.0, size[0]), y.clamp(0.0, size[1]));
                match self.drag {
                    Drag::Move { id, dx, dy } => {
                        if let Some(l) = self.page_mut().and_then(|p| p.lines.iter_mut().find(|l| l.id == id)) {
                            let (w, h) = (l.bbox.w(), l.bbox.h());
                            l.bbox = BBox::new(x - dx, y - dy, x - dx + w, y - dy + h);
                            crate::layout::refresh_char_positions(l);
                        }
                    }
                    Drag::Resize { id, corner } => {
                        if let Some(l) = self.page_mut().and_then(|p| p.lines.iter_mut().find(|l| l.id == id)) {
                            resize_box(&mut l.bbox, corner, x, y);
                            crate::layout::refresh_char_positions(l);
                        }
                    }
                    Drag::Edge { id, edge } => {
                        if let Some(l) = self.page_mut().and_then(|p| p.lines.iter_mut().find(|l| l.id == id)) {
                            move_edge(&mut l.bbox, edge, x, y);
                            crate::layout::refresh_char_positions(l);
                        }
                    }
                    Drag::NewBox { x: sx, y: sy } => {
                        painter.rect_stroke(xf.r(&BBox::new(sx, sy, x, y)), 0.0, Stroke::new(1.5, ACCENT), StrokeKind::Middle);
                    }
                    Drag::Crop { x: sx, y: sy } => {
                        draw_dashed_rect(&painter, xf.r(&BBox::new(sx, sy, x, y)), Stroke::new(2.0, ACCENT), 8.0, 5.0);
                    }
                    Drag::CropCorner { .. } | Drag::CropEdge { .. } | Drag::CropMove { .. } => {
                        let drag = self.drag;
                        if let Some(p) = self.page_mut() {
                            if let Some(c) = p.crop {
                                let mut b = BBox::new(c.x0 * size[0], c.y0 * size[1], c.x1 * size[0], c.y1 * size[1]);
                                match drag {
                                    Drag::CropCorner { corner } => resize_box(&mut b, corner, x, y),
                                    Drag::CropEdge { edge } => move_edge(&mut b, edge, x, y),
                                    Drag::CropMove { dx, dy } => {
                                        let (w, h) = (b.w(), b.h());
                                        let nx = (x - dx).clamp(0.0, size[0] - w);
                                        let ny = (y - dy).clamp(0.0, size[1] - h);
                                        b = BBox::new(nx, ny, nx + w, ny + h);
                                    }
                                    _ => {}
                                }
                                let b = b.clamp(size[0], size[1]);
                                if b.w() > 20.0 && b.h() > 20.0 {
                                    p.crop = Some(BBox::new(b.x0 / size[0], b.y0 / size[1], b.x1 / size[0], b.y1 / size[1]));
                                }
                            }
                        }
                    }
                    Drag::OrderPath => {
                        if self.order_path.last().is_none_or(|p| (p.0 - x).abs() + (p.1 - y).abs() > 2.0) {
                            self.order_path.push((x, y));
                        }
                        let pts: Vec<Pos2> = self.order_path.iter().map(|p| xf.p(p.0, p.1)).collect();
                        painter.add(egui::Shape::line(pts, Stroke::new(3.0, ACCENT)));
                    }
                    Drag::Select { x: sx, y: sy } => {
                        draw_dashed_rect(&painter, xf.r(&BBox::new(sx, sy, x, y)), Stroke::new(1.5, Color32::from_rgb(90, 220, 255)), 6.0, 4.0);
                    }
                    _ => {}
                }
            }
        }
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            match std::mem::replace(&mut self.drag, Drag::None) {
                Drag::NewBox { x: sx, y: sy } => {
                    if let Some(pp) = pointer {
                        let (x, y) = xf.inv(pp);
                        let b = BBox::new(sx, sy, x, y).clamp(size[0], size[1]);
                        if b.w() > 6.0 && b.h() > 6.0 {
                            self.add_box(b);
                        }
                    }
                }
                Drag::Crop { x: sx, y: sy } => {
                    if let Some(pp) = pointer {
                        let (x, y) = xf.inv(pp);
                        let b = BBox::new(sx, sy, x, y).clamp(size[0], size[1]);
                        if b.w() > 20.0 && b.h() > 20.0 {
                            if let Some(p) = self.page_mut() {
                                p.crop = Some(BBox::new(b.x0 / size[0], b.y0 / size[1], b.x1 / size[0], b.y1 / size[1]));
                            }
                            self.changed();
                            self.notify("Picture cropped: drag its corners or edges to adjust (Uncrop gives the whole page back)");
                        }
                    }
                }
                Drag::CropCorner { .. } | Drag::CropEdge { .. } | Drag::CropMove { .. } => self.changed(),
                Drag::OrderPath => {
                    let path = std::mem::take(&mut self.order_path);
                    self.order_stroke(&path);
                }
                Drag::Select { x: sx, y: sy } => {
                    if let Some(pp) = pointer {
                        let (x, y) = xf.inv(pp);
                        let r = BBox::new(sx, sy, x, y);
                        let ctrl = ui.input(|i| i.modifiers.command);
                        if !ctrl {
                            self.multi.clear();
                        }
                        for l in lines.iter().filter(|l| r.contains(l.bbox.cx(), l.bbox.cy())) {
                            if !self.multi.contains(&l.id) {
                                self.multi.push(l.id);
                            }
                        }
                        self.sel = self.multi.first().copied();
                    }
                }
                Drag::Move { id, .. } | Drag::Resize { id, .. } | Drag::Edge { id, .. } => {
                    let vb = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
                    if let Some(p) = self.page_mut() {
                        if !p.manual_order {
                    crate::ocr::reading_order(&mut p.lines, vb);
                }
                    }
                    self.crops.retain(|k, _| k.0 != id);
                    self.changed();
                    if self.settings.reread_after_resize {
                        self.reread_lines(&[id]);
                    }
                }
                _ => {}
            }
        }
        if resp.clicked() {
            if let Some(fid) = ui.ctx().memory(|m| m.focused()) {
                ui.ctx().memory_mut(|m| m.surrender_focus(fid));
            }
            if let Some(pp) = pointer {
                let hit = lines.iter().rev().find(|l| xf.r(&l.bbox).expand(4.0).contains(pp)).map(|l| l.id);
                let ctrl = ui.input(|i| i.modifiers.command);
                if self.order_tool.is_some() {
                    if let Some(id) = hit {
                        self.order_click(id);
                    }
                } else if ctrl {
                    if let Some(id) = hit {
                        self.toggle_multi(id);
                    }
                } else {
                    self.multi.clear();
                    // Keep active box if clicking on its handle/edge; otherwise select clicked box
                    let keep_active = sel_rect.is_some_and(|r| corner_hit(r, pp).is_some() || edge_hit(r, pp).is_some());
                    if !keep_active {
                        self.sel = hit;
                    }
                }
            }
        }
        if resp.double_clicked() && self.sel.is_some() {
            self.focus_editor = true;
        }
        if lines.is_empty() && self.page().is_some_and(|p| p.status == PageStatus::New && p.role.is_read()) {
            let c = resp.rect.center_top() + Vec2::new(0.0, 30.0);
            let r = Rect::from_center_size(c, Vec2::new(420.0, 36.0));
            painter.rect_filled(r, 8.0, Color32::from_black_alpha(190));
            painter.text(r.center(), Align2::CENTER_CENTER, "Not read yet — press ▶ Read this page", FontId::proportional(15.0), Color32::WHITE);
        }
    }

    /// A line drawn by hand: add it and have it read.
    fn add_box(&mut self, b: BBox) {
        self.snapshot();
        let id = self.pr.new_id();
        let pv = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
        let vertical = match self.pr.detect.scan_dir.forced() {
            Some(v) => v,
            None if b.h() >= b.w() * 1.25 => true,
            None if b.w() >= b.h() * 1.25 => false,
            None => pv,
        };
        let mut l = Line::new(id, b, vertical);
        l.score = 1.0;
        let vb = pv;
        let (auto_ruby, ratio, not_top) = (self.pr.detect.auto_ruby, self.pr.detect.ruby_ratio, self.pr.detect.infer_ruby_not_at_top);
        if let Some(p) = self.page_mut() {
            p.lines.push(l);
            if auto_ruby {
                let med = crate::ocr::body_thickness(&p.lines);
                let r = p.lines.len() - 1;
                if med > 0.0 {
                    if let Some(parent) = crate::ocr::ruby_parent(&p.lines, r, med) {
                        let p_vert = p.lines[parent].vertical;
                        let thick = if p_vert { p.lines[r].bbox.w() } else { p.lines[r].bbox.h() };
                        if thick < ratio * med || (not_top && crate::ocr::is_ruby_not_at_top(&p.lines, r, parent, med, None)) {
                            p.lines[r].kind = LineKind::Ruby;
                            p.lines[r].vertical = p_vert;
                        }
                    }
                }
            }
            if !p.manual_order {
                    crate::ocr::reading_order(&mut p.lines, vb);
                }
            if p.status == PageStatus::New {
                p.status = PageStatus::Read;
            }
        }
        self.sel = Some(id);
        self.changed();
        self.reread_lines(&[id]);
    }

    /// Draw a line as one or more columns of picture beside its text (rows for horizontal
    /// text), starting at the top-right corner `at` (top-left for horizontal).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_columns(&mut self, ctx: &egui::Context, p: &egui::Painter, l: &Line, lay: &LineLayout, segs: std::ops::Range<usize>, at: Pos2, vertical: bool, font: &FontId) {
        let tex = self.crop_texture(ctx, l, lay.w_img);
        let (b0, b1) = lay.range;
        let total = (b1 - b0).max(1.0);
        let first = segs.start;
        for (j, &(a, b)) in lay.segs.iter().enumerate().skip(segs.start).take(segs.len()) {
            let jj = (j - first) as f32;
            let len = (b - a) * lay.s;
            let (img_rect, uv, axis, start) = if vertical {
                let right = at.x - jj * lay.col;
                let r = Rect::from_min_size(Pos2::new(right - lay.w_img, at.y), Vec2::new(lay.w_img, len));
                (r, Rect::from_min_max(Pos2::new(0.0, (a - b0) / total), Pos2::new(1.0, (b - b0) / total)), r.left() - lay.size * 1.0, r.top())
            } else {
                let top = at.y + jj * lay.col;
                let r = Rect::from_min_size(Pos2::new(at.x, top), Vec2::new(len, lay.w_img));
                (r, Rect::from_min_max(Pos2::new((a - b0) / total, 0.0), Pos2::new((b - b0) / total, 1.0)), r.bottom() + lay.size * 0.85, r.left())
            };
            match &tex {
                Some(t) => {
                    p.image(t.id(), img_rect, uv, Color32::WHITE);
                }
                None => {
                    p.rect_filled(img_rect, 0.0, BG3);
                }
            }
            if j + 1 < lay.segs.len() {
                // a mark where the line goes on in the next column
                let m = if vertical { Pos2::new(img_rect.center().x, img_rect.bottom() + 6.0) } else { Pos2::new(img_rect.right() + 6.0, img_rect.center().y) };
                p.text(m, Align2::CENTER_CENTER, if vertical { "↙" } else { "↵" }, FontId::proportional(11.0), MUTED);
            }
            let map = |c: f32| start + (c - a) * lay.s;
            let lo = if j == 0 { f32::MIN } else { a };
            let hi = if j + 1 == lay.segs.len() { f32::MAX } else { b };
            draw_text_part(p, l, &lay.geo, (lo, hi), &map, axis, lay.size, vertical, font);
        }
    }
}

/// The size of one character square on a page, from its long body lines (in page pixels).
pub fn page_em(page: &Page) -> Option<f32> {
    let mut v: Vec<f32> = page
        .lines
        .iter()
        .filter(|l| l.kind == LineKind::Body)
        .filter_map(|l| {
            let n = l.plain().chars().count();
            (n >= 8).then(|| l.length_along() / n as f32)
        })
        .collect();
    if v.len() < 2 {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    Some(v[v.len() / 2])
}

/// Where each visible character of a line sits along it (page pixels), and how sure the
/// reader was of it.
pub struct LineGeo {
    pub centers: Vec<f32>,
    pub conf: Vec<Option<f32>>,
    pub em: f32,
    /// True when the centres form full character squares rather than following cropped ink boxes.
    pub grid: bool,
}

pub fn line_geo(l: &Line, page_em: Option<f32>) -> LineGeo {
    let plain: Vec<char> = l.plain().chars().collect();
    let n = plain.len();
    let (start, len) = if l.vertical { (l.bbox.y0, l.bbox.h()) } else { (l.bbox.x0, l.bbox.w()) };
    let slots = l.review_slots().filter(|s| s.len() == n && n > 0);
    let use_pos = slots.is_some();
    let raw: Vec<f32> = (0..n)
        .map(|k| match &slots {
            Some(s) => match s[k].bbox {
                Some(cb) => {
                    if l.vertical {
                        cb.cy()
                    } else {
                        cb.cx()
                    }
                }
                None => start + len * s[k].pos,
            },
            None => start + len * (k as f32 + 0.5) / n as f32,
        })
        .collect();
    let conf = (0..n).map(|k| slots.as_ref().map(|s| s[k].p)).collect();
    let own = if n > 0 { len / n as f32 } else { l.thickness() };
    // titles are set bigger than body text: keep their own spacing
    let base_em = match page_em {
        Some(e) if l.kind == LineKind::Body || (own > e * 0.8 && own < e * 1.25) => e,
        Some(_) if n >= 2 => own.min(len),
        _ => {
            return LineGeo { centers: raw, conf, em: own.min(l.thickness() * 1.2).max(1.0), grid: false };
        }
    };
    // !? !! ?! are set side by side in one square (縦中横), as the book prints them
    let slot = bang_slots(&plain);
    let squares = slot.last().map(|s| s + 1).unwrap_or(0).max(1);

    // Fit the square grid between the first and last useful spotted characters. Punctuation and
    // 一 often have ink-tight CharSpot boxes whose centres do not represent their full character
    // squares, so neither may pull an endpoint away from the printed monospace grid.
    let endpoints = slots.as_ref().and_then(|s| {
        let useful = |k: usize| s[k].bbox.is_some() && reliable_grid_anchor(plain[k]);
        let a = (0..n).find(|&k| useful(k))?;
        let b = (0..n).rfind(|&k| useful(k))?;
        (a < b && slot[b] > slot[a]).then_some((a, b))
    });
    let endpoint_fit = endpoints.and_then(|(a, b)| {
        let pitch = (raw[b] - raw[a]) / (slot[b] - slot[a]) as f32;
        (pitch.is_finite() && pitch > 1.0).then_some((a, pitch))
    });
    let em = endpoint_fit.map(|(_, pitch)| pitch).unwrap_or(base_em);
    let offset = if let Some((a, pitch)) = endpoint_fit {
        raw[a] - pitch * (slot[a] as f32 + 0.5)
    } else if use_pos {
        // With only one useful anchor, keep the page's pitch and use that character to fix the
        // grid's offset. If every box is unreliable, their average is the best available estimate.
        let s = slots.as_ref().unwrap();
        let reliable: Vec<usize> = (0..n).filter(|&k| s[k].bbox.is_some() && reliable_grid_anchor(plain[k])).collect();
        let count = if reliable.is_empty() { n } else { reliable.len() };
        (0..n)
            .filter(|k| reliable.is_empty() || reliable.contains(k))
            .map(|k| raw[k] - em * (slot[k] as f32 + 0.5))
            .sum::<f32>()
            / count.max(1) as f32
    } else {
        start + ((len - squares as f32 * em) / 2.0).max(0.0)
    };
    LineGeo { centers: (0..n).map(|k| offset + em * (slot[k] as f32 + 0.5)).collect(), conf, em, grid: true }
}

fn is_bang(c: char) -> bool {
    matches!(c, '!' | '?' | '！' | '？')
}

/// The square each character takes: a pair of !? shares one.
pub fn bang_slots(chars: &[char]) -> Vec<usize> {
    let mut out = Vec::with_capacity(chars.len());
    let mut s = 0usize;
    let mut k = 0;
    while k < chars.len() {
        out.push(s);
        let pair = is_bang(chars[k]) && k + 1 < chars.len() && is_bang(chars[k + 1]) && !(k + 2 < chars.len() && is_bang(chars[k + 2]));
        if pair {
            out.push(s);
            k += 1;
        }
        s += 1;
        k += 1;
    }
    out
}

/// Safe image boundaries between visible characters. A boundary must be outside both
/// CharSpot boxes and between their text centres; overlapping boxes or one multi-character
/// OCR token therefore cannot be cut through. Missing boxes fall back to the centre gap.
fn wrap_breaks(l: &Line, geo: &LineGeo) -> Vec<Option<f32>> {
    let n = geo.centers.len();
    let slots = l.review_slots().filter(|s| s.len() == n);
    (0..=n)
        .map(|e| {
            if e == 0 || e == n {
                return None;
            }
            if slots.as_ref().is_some_and(|s| s[e - 1].token == s[e].token) {
                return None;
            }
            let previous = geo.centers[e - 1];
            let next = geo.centers[e];
            let mut lo = previous;
            let mut hi = next;
            if let Some(s) = &slots {
                if let Some(b) = s[e - 1].bbox {
                    lo = lo.max(if l.vertical { b.y1 } else { b.x1 });
                }
                if let Some(b) = s[e].bbox {
                    hi = hi.min(if l.vertical { b.y0 } else { b.x0 });
                }
            }
            // Equal centres belong to one printed square (for example !?).
            if !lo.is_finite() || !hi.is_finite() || hi <= previous || lo > next || hi < lo {
                return None;
            }
            let at = ((lo + hi) * 0.5).max(previous + f32::EPSILON).min(next);
            (at > previous && at <= next).then_some(at)
        })
        .collect()
}

/// How a line is cut into columns at a given scale.
pub struct LineLayout {
    pub geo: LineGeo,
    pub range: (f32, f32),
    pub segs: Vec<(f32, f32)>,
    pub s: f32,
    pub w_img: f32,
    pub size: f32,
    pub col: f32,
}

impl LineLayout {
    /// `s`: screen pixels per page pixel; `room`: longest column on screen.
    pub fn new(l: &Line, page_em: Option<f32>, s: f32, room: f32) -> Self {
        let geo = line_geo(l, page_em);
        let range = if l.vertical { (l.bbox.y0, l.bbox.y1) } else { (l.bbox.x0, l.bbox.x1) };
        let max_len = (room / s).max(geo.em * 2.0);
        let n = geo.centers.len();
        let full_end = if n > 0 { range.1.max(geo.centers[n - 1] + geo.em * 0.5) } else { range.1 };
        let mut segs = vec![];
        if full_end - range.0 <= max_len || n < 2 {
            segs.push((range.0, full_end));
        } else {
            // Use as much of the available room as possible. Punctuation does not get a
            // preferred break: any safe gap between character boxes is valid in Check mode.
            let breaks = wrap_breaks(l, &geo);
            let mut a = range.0;
            let mut k = 0;
            while k < n {
                let mut first_safe = None;
                let mut fitting = None;
                for e in k + 1..n {
                    let Some(b) = breaks[e].filter(|b| *b > a && *b < full_end) else { continue };
                    first_safe.get_or_insert((e, b));
                    if b - a <= max_len {
                        fitting = Some((e, b));
                    } else {
                        break;
                    }
                }
                // If no safe gap fits, use the first one rather than cutting through a box.
                let Some((e, b)) = fitting.or(first_safe) else { break };
                segs.push((a, b));
                a = b;
                k = e;
            }
            segs.push((a, full_end));
        }
        // a tail of one or two characters stays with the column before it only if it still fits within max_len
        if segs.len() > 1 {
            let last = *segs.last().unwrap();
            let prev_start = segs[segs.len() - 2].0;
            if last.1 - last.0 < 2.6 * geo.em && (last.1 - prev_start) <= max_len {
                segs.pop();
                segs.last_mut().unwrap().1 = last.1;
            }
        }
        let w_img = l.thickness() * s;
        let size = (geo.em * s * 0.9).clamp(9.0, 140.0);
        let col = w_img + size * 1.85 + 12.0;
        LineLayout { geo, range, segs, s, w_img, size, col }
    }
    pub fn across(&self) -> f32 {
        self.segs.len() as f32 * self.col
    }
    pub fn along(&self) -> f32 {
        self.segs.iter().map(|(a, b)| (b - a) * self.s).fold(0.0, f32::max)
    }
}

/// Draw the characters of a line that fall in `range` (page pixels along the line), at
/// `map(along)` on screen, coloured by how sure the reader was, with ruby and emphasis.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_part(p: &egui::Painter, l: &Line, geo: &LineGeo, range: (f32, f32), map: &dyn Fn(f32) -> f32, axis: f32, size: f32, vertical: bool, font: &FontId) {
    let an = Annotated::parse(&l.text);
    let n = an.chars.len().min(geo.centers.len());
    // f32::MIN / f32::MAX: the first / last column also takes what lies past the box's ends
    let inside = |k: usize| (range.0 == f32::MIN || geo.centers[k] >= range.0) && (range.1 == f32::MAX || geo.centers[k] < range.1);
    if n == 0 {
        let r0 = if range.0 == f32::MIN { if l.vertical { l.bbox.y0 } else { l.bbox.x0 } } else { range.0 };
        let at = if vertical { Pos2::new(axis, map(r0) + 20.0) } else { Pos2::new(map(r0) + 20.0, axis) };
        p.text(at, Align2::CENTER_CENTER, "—", FontId::proportional(14.0), MUTED);
        return;
    }
    for k in (0..n).filter(|&k| inside(k)) {
        let col = geo.conf[k].map(conf_color).unwrap_or(Color32::from_rgb(235, 235, 235));
        let along = map(geo.centers[k]);
        let at = if vertical { Pos2::new(axis, along) } else { Pos2::new(along, axis) };
        if geo.conf[k].is_some_and(|c| c < 0.8) {
            p.rect_filled(Rect::from_center_size(at, Vec2::splat(size * 1.05)), 3.0, col.gamma_multiply(0.22));
        }
        // the second of a !? pair sharing this square was drawn with the first
        if k > 0 && geo.centers[k] == geo.centers[k - 1] && is_bang(an.chars[k]) {
            continue;
        }
        if vertical && k + 1 < n && geo.centers[k + 1] == geo.centers[k] && is_bang(an.chars[k]) && is_bang(an.chars[k + 1]) {
            let half = |c: char| match c {
                '！' => '!',
                '？' => '?',
                o => o,
            };
            let f = FontId::new(size * 0.72, font.family.clone());
            hchar_visual(p, at - Vec2::new(size * 0.22, 0.0), half(an.chars[k]), f.size, col, font);
            hchar_visual(p, at + Vec2::new(size * 0.22, 0.0), half(an.chars[k + 1]), f.size, col, font);
            continue;
        }
        match (vertical, geo.grid) {
            (true, true) => vchar_grid(p, at, an.chars[k], size, col, font),
            (true, false) => vchar_visual(p, at, an.chars[k], size, col, font),
            (false, true) => hchar_grid(p, at, an.chars[k], size, col, font),
            (false, false) => hchar_visual(p, at, an.chars[k], size, col, font),
        }
    }
    for e in an.emph.iter().filter(|e| !e.style.is_class()) {
        for k in (e.a..e.b.min(n)).filter(|&k| inside(k)) {
            let along = map(geo.centers[k]);
            let at = if vertical { Pos2::new(axis + size * 0.64, along) } else { Pos2::new(along, axis - size * 0.64) };
            p.text(at, Align2::CENTER_CENTER, e.style.mark_char(vertical), FontId::new(size * 0.42, font.family.clone()), ACCENT);
        }
    }
    for (a, b, reading) in &an.ruby {
        let ks: Vec<usize> = (*a..(*b).min(n)).filter(|&k| inside(k)).collect();
        if ks.is_empty() {
            continue;
        }
        let rs_max = size * 0.5;
        let place = |p: &egui::Painter, k0: usize, k1: usize, r: &str| {
            let (c0, c1) = (map(geo.centers[k0]), map(geo.centers[k1]));
            let rn = r.chars().count().max(1) as f32;
            let span = (c1 - c0) + size;
            let rs = rs_max.min(span / rn).max(7.0);
            let s0 = (c0 + c1) / 2.0 - rs * rn / 2.0;
            for (j, rc) in r.chars().enumerate() {
                let at = s0 + rs * (j as f32 + 0.5);
                if vertical {
                    vchar(p, Pos2::new(axis + size * 0.78, at), rc, rs, ACCENT, font);
                } else {
                    p.text(Pos2::new(at, axis - size * 0.78), Align2::CENTER_CENTER, rc, FontId::new(rs, font.family.clone()), ACCENT);
                }
            }
        };
        match reading_parts(reading, b - a) {
            Some(parts) => {
                for &k in &ks {
                    place(p, k, k, &parts[k - a]);
                }
            }
            None => place(p, ks[0], *ks.last().unwrap(), reading),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_steps_and_the_followed_edge() {
        let b = BBox::new(100.0, 100.0, 140.0, 1500.0);
        assert_eq!(box_step(&b, 0.0, true), 1.0);
        assert_eq!(box_step(&b, 3.0, false), 3.0);
        assert_eq!(box_step(&b, 0.0, false), 2.0);
        // growing the far end of a long column keeps that end in view, not the whole column
        let grown = BBox::new(100.0, 100.0, 140.0, 1504.0);
        let area = moved_edges(&b, &grown).unwrap();
        assert!(area.y0 > 1400.0 && area.y1 >= 1504.0, "{area:?}");
        assert!(area.x0 <= 100.0 && area.x1 >= 140.0);
        // a moved side across the column keeps that side, along its length
        let wider = BBox::new(100.0, 100.0, 142.0, 1500.0);
        let area = moved_edges(&b, &wider).unwrap();
        assert!(area.x0 > 100.0 && area.x1 > 142.0, "{area:?}");
        // a box moved as a whole is kept whole; nothing moved, nothing to follow
        let moved = BBox::new(102.0, 102.0, 142.0, 1502.0);
        assert_eq!(moved_edges(&b, &moved), Some(moved));
        assert_eq!(moved_edges(&b, &b), None);
    }

    #[test]
    fn focused_box_pans_only_when_needed() {
        let area = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(800.0, 600.0));
        let visible = Rect::from_min_max(Pos2::new(100.0, 100.0), Pos2::new(200.0, 250.0));
        assert_eq!(pan_to_visible(area, visible), Vec2::ZERO);
        let off_right = visible.translate(Vec2::new(1000.0, 0.0));
        let pan = pan_to_visible(area, off_right);
        assert!(pan.x < 0.0 && pan.y == 0.0);
        assert!(area.shrink(28.0).contains(off_right.translate(pan).center()));
        let oversized = Rect::from_min_max(Pos2::new(100.0, -300.0), Pos2::new(180.0, 1000.0));
        let pan = pan_to_visible(area, oversized);
        assert!((oversized.translate(pan).center().y - area.center().y).abs() < 0.01);
    }

    #[test]
    fn enlarged_edge_and_corner_hitboxes_work_on_narrow_boxes() {
        let r = Rect::from_min_max(Pos2::new(100.0, 100.0), Pos2::new(118.0, 500.0));
        // Clicking 11 px outside the left edge still hits the left edge (0)
        assert_eq!(edge_hit(r, Pos2::new(89.0, 250.0)), Some(0));
        // Clicking 11 px outside the right edge hits the right edge (2)
        assert_eq!(edge_hit(r, Pos2::new(129.0, 250.0)), Some(2));
        // Clicking 11 px above the top edge hits the top edge (1)
        assert_eq!(edge_hit(r, Pos2::new(109.0, 89.0)), Some(1));
        // Clicking 11 px below the bottom edge hits the bottom edge (3)
        assert_eq!(edge_hit(r, Pos2::new(109.0, 511.0)), Some(3));
        // Clicking 9 px away from top-left corner hits corner 0
        assert_eq!(corner_hit(r, Pos2::new(93.0, 94.0)), Some(0));
    }

    fn spotted_vertical(text: &str, boxes: &[(f32, f32)]) -> Line {
        let mut line = Line::new(77, BBox::new(100.0, 0.0, 140.0, boxes.last().map(|b| b.1).unwrap_or(0.0)), true);
        line.text = text.into();
        line.ocr_text = text.into();
        line.chars = text
            .chars()
            .zip(boxes)
            .enumerate()
            .map(|(k, (ch, b))| CharGuess {
                ch: ch.to_string(),
                p: 0.95,
                pos: (k as f32 + 0.5) / boxes.len() as f32,
                alts: vec![],
                bbox: Some(BBox::new(105.0, b.0, 135.0, b.1)),
            })
            .collect();
        line
    }

    #[test]
    fn check_wrap_uses_available_space_instead_of_preferring_punctuation() {
        let line = spotted_vertical("あ、いうえお", &[(0.0, 40.0), (40.0, 80.0), (80.0, 120.0), (120.0, 160.0), (160.0, 200.0), (200.0, 240.0)]);
        let layout = LineLayout::new(&line, None, 1.0, 125.0);
        assert_eq!(layout.segs.first().copied(), Some((0.0, 120.0)), "three characters fit; do not stop early after 、");
        assert!(layout.segs.iter().all(|(a, b)| b - a <= 125.001));
    }

    #[test]
    fn check_wrap_never_cuts_through_charspot_boxes() {
        let boxes = [(0.0, 45.0), (40.0, 85.0), (90.0, 130.0), (135.0, 170.0), (175.0, 200.0)];
        let line = spotted_vertical("あいうえお", &boxes);
        let layout = LineLayout::new(&line, None, 1.0, 100.0);
        assert_eq!(layout.segs.first().copied(), Some((0.0, 87.5)), "the overlapping first pair stays together");
        for &(_, b) in layout.segs.iter().take(layout.segs.len() - 1) {
            for &(y0, y1) in &boxes {
                assert!(b <= y0 + 0.001 || b >= y1 - 0.001, "break {b} cuts box {y0}..{y1}");
            }
        }
    }

    #[test]
    fn corrected_dash_pairs_wrap_outside_the_original_measured_span() {
        let mut line = Line::new(35, BBox::new(100.0, 0.0, 140.0, 280.0), true);
        line.ocr_text = "あ―いうえお".into();
        line.text = "あ――いうえお".into();
        line.chars = vec![
            CharGuess { ch: "あ".into(), p: 0.9, pos: 0.05, alts: vec![], bbox: Some(BBox::new(105.0, 0.0, 135.0, 40.0)) },
            CharGuess { ch: "―".into(), p: 0.6, pos: 0.2, alts: vec![], bbox: Some(BBox::new(105.0, 40.0, 135.0, 120.0)) },
            CharGuess { ch: "い".into(), p: 0.9, pos: 0.35, alts: vec![], bbox: Some(BBox::new(105.0, 120.0, 135.0, 160.0)) },
            CharGuess { ch: "う".into(), p: 0.9, pos: 0.5, alts: vec![], bbox: Some(BBox::new(105.0, 160.0, 135.0, 200.0)) },
            CharGuess { ch: "え".into(), p: 0.9, pos: 0.65, alts: vec![], bbox: Some(BBox::new(105.0, 200.0, 135.0, 240.0)) },
            CharGuess { ch: "お".into(), p: 0.9, pos: 0.8, alts: vec![], bbox: Some(BBox::new(105.0, 240.0, 135.0, 280.0)) },
        ];
        let geo = line_geo(&line, Some(40.0));
        let breaks = wrap_breaks(&line, &geo);
        assert_eq!(breaks[1], Some(40.0), "the boundary before the pair stays outside the measured ink");
        assert_eq!(breaks[2], None, "never cut through the original two-dash token");
        assert_eq!(breaks[3], Some(120.0), "the boundary after the pair stays outside the measured ink");
        assert_eq!(line.text, "あ――いうえお");
        assert_eq!(line.ocr_text, "あ―いうえお");
    }

    #[test]
    fn square_grid_is_anchored_to_first_and_last_charspot_boxes() {
        let text = "あいうえ";
        let centres = [30.0, 80.0, 140.0, 190.0];
        let mut line = Line::new(1, BBox::new(100.0, 0.0, 140.0, 220.0), true);
        line.text = text.into();
        line.ocr_text = text.into();
        line.chars = text
            .chars()
            .enumerate()
            .map(|(k, ch)| CharGuess {
                ch: ch.to_string(),
                p: 0.95,
                pos: centres[k] / 220.0,
                alts: vec![],
                bbox: Some(BBox::new(105.0, centres[k] - 10.0, 135.0, centres[k] + 10.0)),
            })
            .collect();

        let geo = line_geo(&line, Some(40.0));
        assert!((geo.centers[0] - 30.0).abs() < 0.001);
        assert!((geo.centers[3] - 190.0).abs() < 0.001);
        assert!((geo.em - 160.0 / 3.0).abs() < 0.001);
        assert!((geo.centers[1] - (30.0 + 160.0 / 3.0)).abs() < 0.001);
    }

    #[test]
    fn square_grid_skips_punctuation_and_ichi_at_both_ends() {
        let text = "「一あいう。」";
        // The outer boxes are deliberately ink-tight and off-centre. あ and う are the only
        // dependable endpoints: 40 px apart per character, on a grid starting at page y = 0.
        let centres = [3.0, 47.0, 100.0, 140.0, 180.0, 227.0, 269.0];
        let halves = [2.0, 2.0, 15.0, 12.0, 14.0, 3.0, 2.0];
        let mut line = Line::new(2, BBox::new(100.0, 0.0, 140.0, 280.0), true);
        line.text = text.into();
        line.ocr_text = text.into();
        line.chars = text
            .chars()
            .enumerate()
            .map(|(k, ch)| CharGuess {
                ch: ch.to_string(),
                p: 0.95,
                pos: centres[k] / 280.0,
                alts: vec![],
                bbox: Some(BBox::new(105.0, centres[k] - halves[k], 135.0, centres[k] + halves[k])),
            })
            .collect();

        let geo = line_geo(&line, Some(55.0));
        assert!(geo.grid);
        assert!((geo.em - 40.0).abs() < 0.001, "pitch must come from あ and う, not the outer ink");
        for (k, wanted) in [20.0, 60.0, 100.0, 140.0, 180.0, 220.0, 260.0].into_iter().enumerate() {
            assert!((geo.centers[k] - wanted).abs() < 0.001, "character {k} did not return to its monospace square");
        }
    }

    #[test]
    fn one_reliable_character_still_fixes_the_grid_offset() {
        let text = "。一あ";
        let centres = [4.0, 48.0, 100.0];
        let mut line = Line::new(3, BBox::new(100.0, 0.0, 140.0, 120.0), true);
        line.text = text.into();
        line.ocr_text = text.into();
        line.chars = text
            .chars()
            .enumerate()
            .map(|(k, ch)| CharGuess {
                ch: ch.to_string(),
                p: 0.95,
                pos: centres[k] / 120.0,
                alts: vec![],
                bbox: Some(BBox::new(105.0, centres[k] - 3.0, 135.0, centres[k] + 3.0)),
            })
            .collect();

        let geo = line_geo(&line, Some(40.0));
        assert!((geo.em - 40.0).abs() < 0.001);
        assert!((geo.centers[0] - 20.0).abs() < 0.001);
        assert!((geo.centers[1] - 60.0).abs() < 0.001);
        assert!((geo.centers[2] - 100.0).abs() < 0.001);
    }
}
