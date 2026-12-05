//! The page view with its lines, the check columns, and the selected line's editor.

use crate::app::*;
use crate::model::*;
use crate::vtext::{book_font, vchar};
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

impl App {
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
        // Ctrl+wheel (or a pinch) zooms around the pointer, the wheel scrolls, Shift+wheel
        // scrolls sideways; + − 0 and F zoom from the keyboard
        let typing = ctx.egui_wants_keyboard_input() || self.modal_open();
        let (zd, scroll, pointer, kplus, kminus, kfit, kfocus) = ui.input_mut(|i| {
            let k = |i: &mut egui::InputState, key| !typing && i.consume_key(egui::Modifiers::NONE, key);
            (
                if resp.hovered() { i.zoom_delta() } else { 1.0 },
                if resp.hovered() { i.smooth_scroll_delta } else { Vec2::ZERO },
                i.pointer.hover_pos(),
                k(i, Key::Plus) || k(i, Key::Equals),
                k(i, Key::Minus),
                k(i, Key::Num0),
                k(i, Key::F),
            )
        });
        let mut factor = zd;
        if kplus {
            factor *= 1.25;
        }
        if kminus {
            factor /= 1.25;
        }
        if (factor - 1.0).abs() > 1e-4 {
            let pivot = if zd != 1.0 { pointer.filter(|p| avail.contains(*p)).unwrap_or(avail.center()) } else { avail.center() };
            let q = (pivot - origin) / s;
            let nz = (self.zoom * factor).clamp(0.3, 16.0);
            let ns = fit * nz;
            self.zoom = nz;
            self.pan = (pivot - q * ns) - (avail.center() - Vec2::new(size[0] * ns, size[1] * ns) / 2.0);
        } else if scroll != Vec2::ZERO {
            self.pan += scroll;
        }
        if kfit {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
        if kfocus {
            if let Some(b) = self.sel_line().map(|l| l.bbox) {
                // fit the selected line's length into the view
                let nz = ((avail.height() * 0.85 / b.h().max(1.0)).min(avail.width() * 0.85 / b.w().max(1.0)) / fit).clamp(1.0, 16.0);
                let ns = fit * nz;
                self.zoom = nz;
                self.pan = Vec2::new((size[0] / 2.0 - b.cx()) * ns, (size[1] / 2.0 - b.cy()) * ns);
            }
        }
        if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            self.pan += resp.drag_delta();
        }
        let s = fit * self.zoom;
        let disp = Vec2::new(size[0] * s, size[1] * s);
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
            Some(n) => self.sel = Some(n),
            None => {
                self.pr.pages[self.cur].status = PageStatus::Checked;
                let after = (self.cur + 1..self.pr.pages.len()).find(|&i| self.pr.pages[i].role.has_text() && self.pr.pages[i].status == PageStatus::Read);
                match after {
                    Some(i) => {
                        self.notify(format!("Page {} checked ✓ — on to page {}", self.cur + 1, i + 1));
                        self.go_page(i);
                        self.sel = self.pr.pages[i].lines.iter().find(|l| l.kind.in_book() && !l.verified).map(|l| l.id);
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
        self.changed();
    }

    /// The cutting tool from the keyboard: arrows pick the boundary, Enter cuts, Esc stops.
    fn split_keys(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() || self.ruby.is_some() {
            return;
        }
        let (fwd, back, enter, esc) = ui.input_mut(|i| {
            let f = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) | i.consume_key(egui::Modifiers::NONE, Key::ArrowRight);
            let b = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) | i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft);
            (f, b, i.consume_key(egui::Modifiers::NONE, Key::Enter), i.consume_key(egui::Modifiers::NONE, Key::Escape))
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
        let (s_key, g_key) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, Key::S), i.consume_key(egui::Modifiers::NONE, Key::G)));
        if s_key {
            self.split_tool = !self.split_tool;
            self.split_k = None;
            if self.split_tool && self.mode != Mode::Page {
                self.mode = Mode::Page;
            }
        }
        if g_key {
            self.split_selected_at_gaps();
        }
        let vertical = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
        let check = self.mode == Mode::Check;
        let (next, prev, enter, del, f2, p_key, kind) = ui.input_mut(|i| {
            let left = i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft);
            let right = i.consume_key(egui::Modifiers::NONE, Key::ArrowRight);
            let down = i.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
            let up = i.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
            let (n, p) = if check && vertical { (left || down, right || up) } else { (down || right, up || left) };
            let mut kind = None;
            for (k, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8].iter().enumerate() {
                if i.consume_key(egui::Modifiers::NONE, *key) {
                    kind = Some(LineKind::ALL[k]);
                }
            }
            (
                n,
                p,
                i.consume_key(egui::Modifiers::NONE, Key::Enter),
                i.consume_key(egui::Modifiers::NONE, Key::Delete),
                i.consume_key(egui::Modifiers::NONE, Key::F2),
                i.consume_key(egui::Modifiers::NONE, Key::P),
                kind,
            )
        });
        if next {
            self.step(1);
        }
        if prev {
            self.step(-1);
        }
        if enter {
            self.confirm_and_next();
        }
        if del {
            self.delete_sel();
        }
        if f2 {
            self.focus_editor = true;
        }
        if let Some(k) = kind {
            self.set_kind(k);
        }
        if p_key {
            if let Some(l) = self.sel_line_mut() {
                l.new_paragraph = match l.new_paragraph {
                    None => Some(true),
                    Some(true) => Some(false),
                    Some(false) => None,
                };
            }
            self.changed();
        }
    }

    /// Change the selected box from the keyboard:
    /// - Shift+arrow pushes that side out (expand edge)
    /// - Ctrl+arrow or Ctrl+Shift+arrow pulls that side in (shrink edge)
    /// - Alt+arrow moves the whole box (Alt+Shift+arrow for 1 px fine nudge)
    /// - T tightens, E / ] expands all sides, [ shrinks all sides, U matches uniform thickness.
    fn box_keys(&mut self, ui: &Ui) {
        use egui::Modifiers as M;
        let typing = ui.ctx().egui_wants_keyboard_input();
        if !typing {
            let (t_sel, t_all, e_sel, e_all, s_sel, u_sel, u_all, r_infer) = ui.input_mut(|i| {
                (
                    i.consume_key(M::NONE, Key::T),
                    i.consume_key(M::SHIFT, Key::T),
                    i.consume_key(M::NONE, Key::E) || i.consume_key(M::NONE, Key::CloseBracket),
                    i.consume_key(M::SHIFT, Key::E),
                    i.consume_key(M::NONE, Key::OpenBracket),
                    i.consume_key(M::NONE, Key::U),
                    i.consume_key(M::SHIFT, Key::U),
                    i.consume_key(M::NONE, Key::R),
                )
            });
            if r_infer {
                self.infer_ruby_page(ui.ctx());
                return;
            }
            if t_all {
                self.tighten_page_boxes(ui.ctx());
                return;
            }
            if t_sel {
                if self.sel.is_some() {
                    self.tighten_selected_box(ui.ctx());
                } else {
                    self.tighten_page_boxes(ui.ctx());
                }
                return;
            }
            if e_all {
                self.expand_page_boxes(8.0);
                return;
            }
            if e_sel {
                self.expand_selected_box(8.0);
                return;
            }
            if s_sel {
                self.expand_selected_box(-8.0);
                return;
            }
            if u_all {
                self.uniform_thickness_page();
                return;
            }
            if u_sel {
                if self.sel.is_some() {
                    self.uniform_thickness_selected();
                } else {
                    self.uniform_thickness_page();
                }
                return;
            }
        }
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
        let step = (b.w().min(b.h()) * 0.05).max(1.5);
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
        if let Some(l) = self.sel_line_mut() {
            l.bbox = BBox::new(x0, y0, x1, y1).clamp(size.0, size.1);
            crate::layout::refresh_char_positions(l);
        }
        self.crops.retain(|k, _| k.0 != id);
        self.pending_reread = Some((id, std::time::Instant::now()));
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
        let mut do_expand_clipped = false;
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
                                .small_button(RichText::new(format!("⤢ Expand ({})", rep.expandable_count)).color(WARN).strong())
                                .on_hover_text("Expand only the edges where characters or ink extend outside the current box")
                                .clicked()
                            {
                                do_expand_clipped = true;
                            }
                            if rep.prompt_expand_open && ui.small_button("Keep shrink-only").clicked() {
                                do_dismiss_prompt = true;
                            }
                        }
                        let with_ruby = matches!(rep.kind, BulkActionKind::InferRuby | BulkActionKind::InferRubyAndTighten);
                        if ui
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
                    } else {
                        ui.label(RichText::new("(click button to apply)").small().color(MUTED));
                    }
                });
            });

        if switch_to_page {
            self.mode = Mode::Page;
        }
        if do_expand_clipped {
            self.expand_clipped_in_report();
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
            if ui.small_button("Expand").on_hover_text("Expand the selected box on all sides (E, Shift+E: all)").clicked() {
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
            ui.checkbox(&mut me.show_char_boxes, "Chars").on_hover_text("Show per-character boxes spotted by CharSpot");
            ui.checkbox(&mut me.overlay_text, "Text");
        });
        self.update_hover_preview(&ctx_bar, hovered_action);
        self.bulk_report_bar(ui);
        let Some((resp, xf, size)) = self.canvas(ui) else { return };
        let painter = ui.painter_at(resp.rect);
        let lines: Vec<Line> = self.page().map(|p| p.lines.clone()).unwrap_or_default();
        let sel_rect = self.sel_line().map(|l| xf.r(&l.bbox));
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
        if let Some(r) = sel_rect {
            painter.rect_stroke(r.expand(2.0), 2.0, Stroke::new(2.5, Color32::WHITE), StrokeKind::Outside);
            if !self.split_tool {
                draw_handles(&painter, r);
            }
        }
        if self.split_tool {
            let banner = Rect::from_min_size(resp.rect.left_top() + Vec2::new(10.0, 8.0), Vec2::new(resp.rect.width().min(560.0) - 20.0, 26.0));
            painter.rect_filled(banner, 6.0, Color32::from_black_alpha(200));
            let msg = if self.sel.is_some() { "✂ Cutting tool — click where to cut the white box · Shift+click: lengthwise · ←→↑↓ + Enter · Esc: done" } else { "✂ Cutting tool — click a box to pick it, then click where to cut it · Esc: done" };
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

                self.drag = if let (Some(c), Some(id)) = (active_corner, self.sel) {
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
                Drag::Move { id, .. } | Drag::Resize { id, .. } | Drag::Edge { id, .. } => {
                    let vb = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
                    if let Some(p) = self.page_mut() {
                        crate::ocr::reading_order(&mut p.lines, vb);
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
                // Keep active box if clicking on its handle/edge; otherwise select clicked box
                let keep_active = sel_rect.is_some_and(|r| corner_hit(r, pp).is_some() || edge_hit(r, pp).is_some());
                if !keep_active {
                    self.sel = lines.iter().rev().find(|l| xf.r(&l.bbox).expand(4.0).contains(pp)).map(|l| l.id);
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
            crate::ocr::reading_order(&mut p.lines, vb);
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
            draw_text_part(p, l, &lay.geo, (a, b), &map, axis, lay.size, vertical, font);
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
}

pub fn line_geo(l: &Line, page_em: Option<f32>) -> LineGeo {
    let plain: Vec<char> = l.plain().chars().collect();
    let n = plain.len();
    let (start, len) = if l.vertical { (l.bbox.y0, l.bbox.h()) } else { (l.bbox.x0, l.bbox.w()) };
    let use_pos = n > 0 && l.chars.len() == n && l.plain() == l.ocr_text;
    let raw: Vec<f32> = (0..n)
        .map(|k| {
            if use_pos {
                if let Some(cb) = l.chars[k].bbox {
                    return if l.vertical { cb.cy() } else { cb.cx() };
                }
                start + len * l.chars[k].pos
            } else {
                start + len * (k as f32 + 0.5) / n as f32
            }
        })
        .collect();
    let conf = (0..n).map(|k| if use_pos { Some(l.chars[k].p) } else { None }).collect();
    let own = if n > 0 { len / n as f32 } else { l.thickness() };
    // titles are set bigger than body text: keep their own spacing
    let em = match page_em {
        Some(e) if l.kind == LineKind::Body || (own > e * 0.8 && own < e * 1.25) => e,
        Some(_) if n >= 2 => own.min(len),
        _ => {
            return LineGeo { centers: raw, conf, em: own.min(l.thickness() * 1.2).max(1.0) };
        }
    };
    let offset = if use_pos {
        raw.iter().enumerate().map(|(k, c)| c - em * (k as f32 + 0.5)).sum::<f32>() / n as f32
    } else {
        start + ((len - n as f32 * em) / 2.0).max(0.0)
    };
    LineGeo { centers: (0..n).map(|k| offset + em * (k as f32 + 0.5)).collect(), conf, em }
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
        let mut segs = vec![];
        if range.1 - range.0 <= max_len || geo.centers.len() < 2 {
            segs.push(range);
        } else {
            // cut between characters so every segment is strictly <= max_len
            let mut a = range.0;
            let mut k = 0;
            let n = geo.centers.len();
            while k < n {
                let mut e = k;
                while e < n {
                    let next_end = if e + 1 >= n {
                        range.1.max(geo.centers[n - 1] + geo.em * 0.5)
                    } else {
                        (geo.centers[e] + geo.centers[e + 1]) / 2.0
                    };
                    if next_end - a <= max_len {
                        e += 1;
                    } else {
                        break;
                    }
                }
                if e == k {
                    e = k + 1;
                }
                let b = if e >= n { range.1.max(geo.centers[n - 1] + geo.em * 0.5) } else { (geo.centers[e - 1] + geo.centers[e]) / 2.0 };
                segs.push((a, b));
                a = b;
                k = e;
            }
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
    let inside = |k: usize| geo.centers[k] >= range.0 && geo.centers[k] < range.1;
    if n == 0 {
        let at = if vertical { Pos2::new(axis, map(range.0) + 20.0) } else { Pos2::new(map(range.0) + 20.0, axis) };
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
        if vertical {
            vchar(p, at, an.chars[k], size, col, font);
        } else {
            p.text(at, Align2::CENTER_CENTER, an.chars[k], FontId::new(size, font.family.clone()), col);
        }
    }
    for &(a, b) in &an.emph {
        for k in (a..b.min(n)).filter(|&k| inside(k)) {
            let along = map(geo.centers[k]);
            let at = if vertical { Pos2::new(axis + size * 0.62, along) } else { Pos2::new(along, axis - size * 0.62) };
            p.circle_filled(at, size * 0.08, ACCENT);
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
}
