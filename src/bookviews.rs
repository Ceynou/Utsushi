//! The layout template (zones and the tunable detector, with a live preview) and the book
//! view (vertical preview of each chapter, the book's details and export).

use crate::app::*;
use crate::model::*;
use crate::views::{corner_hit, draw_handles, edge_hit, move_edge, resize_box, rgb};
use crate::vtext::{book_font, vchar};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

impl App {
    pub fn layout_view(&mut self, ui: &mut Ui) {
        self.view_bar(ui, |me, ui| {
            me.zoom_bar(ui);
            ui.separator();
            ui.label("Drag on the page to draw a");
            egui::ComboBox::from_id_salt("newzone").selected_text(me.new_zone_kind.label()).show_ui(ui, |ui| {
                for k in ZoneKind::ALL {
                    ui.selectable_value(&mut me.new_zone_kind, k, k.label());
                }
            });
            ui.label("zone · Delete removes the selected zone");
        });
        self.bulk_report_bar(ui);
        let page_index = self.cur;
        let ctx = ui.ctx().clone();
        let Some((resp, xf, size)) = self.canvas(ui) else { return };
        let painter = ui.painter_at(resp.rect);
        let zr = |z: &Zone| xf.r(&BBox::new(z.rect.x0 * size[0], z.rect.y0 * size[1], z.rect.x1 * size[0], z.rect.y1 * size[1]));
        if self.pr.detect.detector == Detector::Layout {
            // live preview of the layout detector
            let pid = self.page().map(|p| p.id).unwrap_or(0);
            let sig = zone_sig(&self.pr.zones);
            let stale = self.preview.as_ref().is_none_or(|(id, s, _)| *id != pid || *s != self.pr.detect) || sig != self.preview_zone_sig;
            if stale {
                if let Some(img) = self.leveled_page_image(&ctx) {
                    self.preview = Some((pid, self.pr.detect.clone(), preview_layout(&img, &self.pr, page_index)));
                    self.preview_zone_sig = sig;
                }
            }
            if let Some((_, _, found)) = &self.preview {
                for f in found {
                    let col = if f.ruby { Color32::from_rgb(255, 200, 70) } else { Color32::from_rgb(80, 160, 255) };
                    painter.rect_stroke(xf.r(&f.bbox), 0.0, Stroke::new(1.4, col), StrokeKind::Middle);
                }
            }
        } else if let Some(p) = self.page() {
            for l in &p.lines {
                painter.rect_stroke(xf.r(&l.bbox), 0.0, Stroke::new(1.0, rgb(l.kind.color()).gamma_multiply(0.45)), StrokeKind::Middle);
            }
        }
        self.draw_bulk_report_overlay(&painter, &xf);
        for (i, z) in self.pr.zones.iter().enumerate() {
            if !z.pages.applies(page_index) {
                continue;
            }
            let r = zr(z);
            let col = rgb(z.kind.color());
            let a = if z.enabled { 1.0 } else { 0.35 };
            painter.rect_filled(r, 2.0, col.gamma_multiply(0.10 * a));
            painter.rect_stroke(r, 2.0, Stroke::new(if Some(i) == self.zone_sel { 2.5 } else { 1.5 }, col.gamma_multiply(a)), StrokeKind::Middle);
            painter.text(r.left_top() + Vec2::new(4.0, 3.0), Align2::LEFT_TOP, format!("{} · {}", z.name, z.pages.label()), FontId::proportional(12.0), col);
            if Some(i) == self.zone_sel {
                draw_handles(&painter, r);
            }
        }
        let (pointer, press_pos) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.press_origin().or_else(|| i.pointer.interact_pos())));
        let sel_zrect = self.zone_sel.and_then(|i| self.pr.zones.get(i)).filter(|z| z.pages.applies(page_index)).map(zr);
        if let (Some(r), Some(hp)) = (sel_zrect, resp.hover_pos()) {
            let icon = match (corner_hit(r, hp), edge_hit(r, hp)) {
                (Some(0 | 2), _) => Some(egui::CursorIcon::ResizeNwSe),
                (Some(_), _) => Some(egui::CursorIcon::ResizeNeSw),
                (None, Some(0 | 2)) => Some(egui::CursorIcon::ResizeHorizontal),
                (None, Some(_)) => Some(egui::CursorIcon::ResizeVertical),
                _ => None,
            };
            if let Some(i) = icon {
                ui.ctx().set_cursor_icon(i);
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pp) = press_pos {
                let cur_p = pointer.unwrap_or(pp);
                let (x, y) = xf.inv(pp);
                let (nx, ny) = (x / size[0], y / size[1]);
                let corner = sel_zrect.and_then(|r| corner_hit(r, pp).or_else(|| corner_hit(r, cur_p)));
                let edge = sel_zrect.and_then(|r| edge_hit(r, pp).or_else(|| edge_hit(r, cur_p)));
                let active_inside = sel_zrect.is_some_and(|r| r.contains(pp)) && self.zone_sel.is_some();
                let hit = self.pr.zones.iter().enumerate().rev().find(|(_, z)| z.pages.applies(page_index) && zr(z).expand(4.0).contains(pp)).map(|(i, z)| (i, z.rect));
                self.drag = if let (Some(c), Some(i)) = (corner, self.zone_sel) {
                    Drag::ResizeZone { idx: i, corner: c }
                } else if let (Some(e), Some(i)) = (edge, self.zone_sel) {
                    Drag::EdgeZone { idx: i, edge: e }
                } else if active_inside {
                    let i = self.zone_sel.unwrap();
                    let r = self.pr.zones[i].rect;
                    Drag::MoveZone { idx: i, dx: nx - r.x0, dy: ny - r.y0 }
                } else if let Some((i, r)) = hit {
                    self.zone_sel = Some(i);
                    Drag::MoveZone { idx: i, dx: nx - r.x0, dy: ny - r.y0 }
                } else {
                    Drag::NewZone { x: nx, y: ny }
                };
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(pp) = pointer {
                let (x, y) = xf.inv(pp);
                let (nx, ny) = ((x / size[0]).clamp(0.0, 1.0), (y / size[1]).clamp(0.0, 1.0));
                match self.drag {
                    Drag::MoveZone { idx, dx, dy } => {
                        if let Some(z) = self.pr.zones.get_mut(idx) {
                            let (w, h) = (z.rect.w(), z.rect.h());
                            let x0 = (nx - dx).clamp(0.0, 1.0 - w);
                            let y0 = (ny - dy).clamp(0.0, 1.0 - h);
                            z.rect = BBox::new(x0, y0, x0 + w, y0 + h);
                        }
                    }
                    Drag::ResizeZone { idx, corner } => {
                        if let Some(z) = self.pr.zones.get_mut(idx) {
                            resize_box(&mut z.rect, corner, nx, ny);
                        }
                    }
                    Drag::EdgeZone { idx, edge } => {
                        if let Some(z) = self.pr.zones.get_mut(idx) {
                            move_edge(&mut z.rect, edge, nx, ny);
                        }
                    }
                    Drag::NewZone { x: sx, y: sy } => {
                        let r = xf.r(&BBox::new(sx * size[0], sy * size[1], nx * size[0], ny * size[1]));
                        painter.rect_stroke(r, 0.0, Stroke::new(1.5, rgb(self.new_zone_kind.color())), StrokeKind::Middle);
                    }
                    _ => {}
                }
            }
        }
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            if let (Drag::NewZone { x: sx, y: sy }, Some(pp)) = (self.drag, pointer) {
                let (x, y) = xf.inv(pp);
                let r = BBox::new(sx, sy, (x / size[0]).clamp(0.0, 1.0), (y / size[1]).clamp(0.0, 1.0));
                if r.w() > 0.01 && r.h() > 0.01 {
                    let kind = self.new_zone_kind;
                    self.pr.zones.push(Zone { name: kind.label().into(), kind, rect: r, pages: ZonePages::All, enabled: true });
                    self.zone_sel = Some(self.pr.zones.len() - 1);
                }
            }
            self.drag = Drag::None;
            self.changed();
        }
        if resp.clicked() {
            if let Some(pp) = pointer {
                self.zone_sel = self.pr.zones.iter().enumerate().rev().find(|(_, z)| z.pages.applies(page_index) && zr(z).contains(pp)).map(|(i, _)| i);
            }
        }
        let delete_shortcut = crate::keys::commands().iter().find(|c| c.id == "delete_selection").and_then(|c| crate::keys::command_shortcut(&self.settings, c));
        if !ui.ctx().egui_wants_keyboard_input() && ui.input_mut(|i| delete_shortcut.is_some_and(|s| s.consume(i))) {
            if let Some(i) = self.zone_sel.take() {
                if i < self.pr.zones.len() {
                    self.pr.zones.remove(i);
                    self.changed();
                }
            }
        }
    }

    pub fn layout_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().slider_width = 105.0;
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.add_space(1.0);
        ui.heading("Where things sit on the page");
        ui.label(RichText::new("Draw zones once for the book: lines inside get that zone's type (odd and even pages can have their own zones).").small().color(MUTED));
        ui.add_space(2.0);
        let mut remove = None;
        let mut mirror = None;
        let page_index = self.cur;
        let mut any_change = false;
        for (i, z) in self.pr.zones.iter_mut().enumerate() {
            let sel = Some(i) == self.zone_sel;
            let before = z.clone();
            egui::Frame::new().fill(if sel { BG3 } else { BG2 }).corner_radius(5.0).inner_margin(egui::Margin::symmetric(6, 3)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, rgb(z.kind.color()));
                    ui.checkbox(&mut z.enabled, "");
                    ui.add(egui::TextEdit::singleline(&mut z.name).desired_width(92.0));
                    egui::ComboBox::from_id_salt(("zk", i)).width(110.0).selected_text(z.kind.label()).show_ui(ui, |ui| {
                        for k in ZoneKind::ALL {
                            ui.selectable_value(&mut z.kind, k, k.label());
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("on").small().color(MUTED));
                    egui::ComboBox::from_id_salt(("zp", i)).width(88.0).selected_text(z.pages.label()).show_ui(ui, |ui| {
                        for p in [ZonePages::All, ZonePages::Odd, ZonePages::Even] {
                            ui.selectable_value(&mut z.pages, p, p.label());
                        }
                    });
                    if ui.small_button("Mirror").on_hover_text("Copy it, flipped left-right, for the facing pages").clicked() {
                        mirror = Some(i);
                    }
                    if ui.small_button("×").clicked() {
                        remove = Some(i);
                    }
                    if !z.pages.applies(page_index) {
                        ui.label(RichText::new("(other page)").small().color(MUTED));
                    }
                });
            });
            if *z != before {
                any_change = true;
            }
        }
        if any_change {
            self.changed();
        }
        if let Some(i) = mirror {
            let mut z = self.pr.zones[i].clone();
            z.rect = BBox::new(1.0 - z.rect.x1, z.rect.y0, 1.0 - z.rect.x0, z.rect.y1);
            z.pages = match z.pages {
                ZonePages::Odd => ZonePages::Even,
                ZonePages::Even => ZonePages::Odd,
                ZonePages::All => {
                    let here = if page_index % 2 == 0 { ZonePages::Odd } else { ZonePages::Even };
                    self.pr.zones[i].pages = here;
                    if here == ZonePages::Odd {
                        ZonePages::Even
                    } else {
                        ZonePages::Odd
                    }
                }
            };
            self.pr.zones.push(z);
            self.changed();
        }
        if let Some(i) = remove {
            self.pr.zones.remove(i);
            self.zone_sel = None;
            self.changed();
        }
        if self.pr.zones.is_empty() {
            ui.label(RichText::new("No zones yet: drag on the page to draw the text area.").small().color(WARN));
        }
        if ui.small_button("Give read pages the zones' line types").on_hover_text("Re-sort the lines of every page already read (checked lines keep their type)").clicked() {
            self.reapply_zones();
        }
        ui.add_space(4.0);
        ui.separator();
        ui.heading("Image levels (before processing)");
        ui.label(RichText::new("Darken faded ink (black) or clean paper grain (white) before detection & OCR.").small().color(MUTED));
        let ctx_panel = ui.ctx().clone();
        let mut auto_lvl = false;
        let mut reset_lvl = false;
        {
            let d = &mut self.pr.detect;
            let cb = ui.add(egui::Slider::new(&mut d.levels_black, 0..=180).text("black point (darken ink)")).changed();
            let cw = ui.add(egui::Slider::new(&mut d.levels_white, 100..=255).text("white point (clean paper)")).changed();
            if cb || cw {
                if d.levels_black >= d.levels_white {
                    d.levels_white = d.levels_black.saturating_add(10).min(255);
                }
                self.tex = None;
                self.crops.clear();
                self.preview = None;
                self.changed();
            }
        }
        ui.horizontal(|ui| {
            if ui.small_button("Auto levels from this page").clicked() {
                auto_lvl = true;
            }
            if ui.small_button("Reset (0..255)").clicked() {
                reset_lvl = true;
            }
        });
        if auto_lvl {
            self.auto_level_current_page(&ctx_panel);
        }
        if reset_lvl {
            self.pr.detect.levels_black = 0;
            self.pr.detect.levels_white = 255;
            self.tex = None;
            self.crops.clear();
            self.preview = None;
            self.changed();
        }
        ui.add_space(4.0);
        ui.separator();
        ui.heading("Finding lines");
        let before = self.pr.detect.clone();
        let preview_count = self.preview.as_ref().map(|(_, _, f)| (f.len(), f.iter().filter(|f| f.ruby).count()));
        let mut do_tighten = false;
        let mut do_ink_preview = false;
        let mut do_expand = false;
        let mut do_shrink = false;
        let mut do_uniform = false;
        let mut do_infer_ruby = false;
        let mut do_ruby_and_tighten = false;
        let mut do_bulk_all: Option<bool> = None;
        let mut do_link_ruby = false;
        let mut do_reread_all = false;
        let mut hovered_action: Option<BulkActionKind> = None;
        {
            let d = &mut self.pr.detect;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut d.detector, Detector::Model, "Model (PP-OCRv6)").on_hover_text("The detection model finds every line on its own");
                ui.selectable_value(&mut d.detector, Detector::Layout, "Layout (tuned by you)").on_hover_text("Finds the columns from the ink; tune it here and watch the preview");
            });
            ui.horizontal(|ui| {
                ui.label("Text on the scans:").on_hover_text("Which way the text runs on the pages. The book you export can still be vertical (see the Book view).");
                egui::ComboBox::from_id_salt("scan-dir").selected_text(d.scan_dir.label()).show_ui(ui, |ui| {
                    for t in [TextDir::Auto, TextDir::Vertical, TextDir::Horizontal] {
                        ui.selectable_value(&mut d.scan_dir, t, t.label());
                    }
                });
            });
            match d.detector {
                Detector::Model => {
                    ui.add(egui::Slider::new(&mut d.thresh, 0.05..=0.6).text("ink sensitivity"));
                    ui.add(egui::Slider::new(&mut d.box_thresh, 0.1..=0.8).text("keep lines surer than"));
                    ui.add(egui::Slider::new(&mut d.unclip, 1.0..=2.5).text("box margin"));
                    ui.add(egui::Slider::new(&mut d.long_side, 640..=2048).step_by(32.0).text("detail (px)"));
                    ui.add(egui::Slider::new(&mut d.ruby_ratio, 0.3..=0.9).text("furigana thinner than"));
                    ui.add(egui::Slider::new(&mut d.pad, 0.0..=40.0).suffix("%").text("tightened box margin"));
                }
                Detector::Layout => {
                    ui.add(egui::Slider::new(&mut d.ink_offset, -60..=60).text("ink darkness"));
                    ui.add(egui::Slider::new(&mut d.join_gap, 0.0..=80.0).suffix("%").text("join columns closer than"));
                    ui.add(egui::Slider::new(&mut d.split_gap, 0.5..=6.0).text("split at gaps of (chars)"));
                    ui.add(egui::Slider::new(&mut d.ruby_ratio, 0.3..=0.9).text("furigana thinner than"));
                    ui.add(egui::Slider::new(&mut d.min_len, 0.2..=4.0).text("ignore specks shorter than"));
                    ui.add(egui::Slider::new(&mut d.pad, 0.0..=40.0).suffix("%").text("margin around lines"));
                    if let Some((all, r)) = preview_count {
                        ui.label(RichText::new(format!("Preview: {} lines, {} furigana (blue & yellow)", all - r, r)).small().color(OK));
                    }
                }
            }
            ui.checkbox(&mut d.auto_straighten, "Straighten tilted pages when reading them")
                .on_hover_text("Measure each new page's angle from its text and turn it straight before finding boxes (Page view → Angle sets it by hand)");
            ui.checkbox(&mut d.auto_tighten, "Auto-tighten boxes (shrinks past touching ruby)")
                .on_hover_text("Tighten detected boxes around ink & character boxes and shrink line boxes past touching ruby boxes");
            ui.checkbox(&mut d.prompt_to_expand, "Prompt to expand when characters extend outside")
                .on_hover_text("Prompt to expand when tightening a box with clipped characters or ink");
            ui.checkbox(&mut d.uniform_thickness, "Uniform thickness for body line boxes (not ruby)");
            ui.checkbox(&mut d.infer_ruby_not_at_top, "Infer ruby next to a line (not starting at top)")
                .on_hover_text("Even when a box is not thinner than a body line, treat it as furigana (ruby) if it sits next to a line and starts below the top");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                let bt = ui.small_button("Tighten page").on_hover_text("Bulk-tighten every box on this page and shrink line boxes past touching ruby boxes (Shift+T)");
                if bt.hovered() {
                    hovered_action = Some(BulkActionKind::TightenPage);
                }
                if bt.clicked() {
                    do_tighten = true;
                }
                if ui.small_button("Nearby ink…").on_hover_text("Find furigana: groups of ink outside every box, beside a text line, become proposed ruby boxes. Apply adds them, reads them and links them to their kanji").clicked() {
                    do_ink_preview = true;
                }
                let bir = ui.small_button("Infer ruby").on_hover_text("Infer furigana (ruby) boxes on this page, tighten them, and link their readings (R)");
                if bir.hovered() {
                    hovered_action = Some(BulkActionKind::InferRuby);
                }
                if bir.clicked() {
                    do_infer_ruby = true;
                }
                let birt = ui.small_button("Ruby+Tighten").on_hover_text("Infer furigana, link readings, and bulk-tighten all line boxes on this page");
                if birt.hovered() {
                    hovered_action = Some(BulkActionKind::InferRubyAndTighten);
                }
                if birt.clicked() {
                    do_ruby_and_tighten = true;
                }
                if ui.small_button("Expand").on_hover_text("Expand every box on this page slightly (Shift+E)").clicked() {
                    do_expand = true;
                }
                if ui.small_button("Shrink").on_hover_text("Shrink every box on this page slightly").clicked() {
                    do_shrink = true;
                }
                if ui.small_button("Same width").on_hover_text("Give every non-ruby body line on this page the same width (Shift+U)").clicked() {
                    do_uniform = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                ui.label(RichText::new("All pages:").small().color(MUTED));
                if ui.small_button("Tighten all read").on_hover_text("Bulk-tighten line boxes across every read page in the book").clicked() {
                    do_bulk_all = Some(false);
                }
                if ui.small_button("Ruby+Tighten all read").on_hover_text("Infer ruby, link readings, and bulk-tighten line boxes across every read page").clicked() {
                    do_bulk_all = Some(true);
                }
                if ui.small_button("Link readings all read").on_hover_text("Only link existing furigana text to neighbouring lines across the book: no OCR, detection, classification or tightening").clicked() {
                    do_link_ruby = true;
                }
                if ui.small_button("Re-read all lines").on_hover_text("OCR every existing box in the book again without detection; all box positions and types stay unchanged (Ctrl+Shift+F5)").clicked() {
                    do_reread_all = true;
                }
            });
            ui.add_space(4.0);
            ui.heading("Reading");
            ui.horizontal(|ui| {
                ui.label("Reader");
                ui.selectable_value(&mut d.recognizer, Recognizer::PpOcr, "PP-OCRv6 manga");
                ui.selectable_value(&mut d.recognizer, Recognizer::CharSpot, "CharSpot").on_hover_text("Muscgab's manga-ocr-charspot-small ONNX model: spots 2D character boxes and reads text");
            });
            if d.recognizer == Recognizer::PpOcr {
                ui.checkbox(&mut d.use_charspot_boxes, "Use CharSpot for 2D character boxes & guesses")
                    .on_hover_text("Spots every character's exact box on the page and adds alternative character guesses");
            }
            ui.checkbox(&mut d.auto_ruby, "Turn furigana into ruby automatically");
            ui.checkbox(&mut d.auto_mark, "Find page numbers, running headers and chapter titles by themselves").on_hover_text("After each page is read: short numbers in the margin, headers repeated from page to page, and lines like 第一章 or titles listed on the scanned contents page");
            ui.checkbox(&mut d.auto_mono_ruby, "Split ruby per character by itself").on_hover_text("After reading: 鼓膜《こまく》 → 鼓《こ》膜《まく》 when the furigana's places on the scan, or the book's other readings of those kanji, show how it splits. Whole-word readings (今日《きょう》) are kept.");
            ui.checkbox(&mut d.auto_roles, "Guess page types by themselves").on_hover_text("Cover, colour frontispieces, pictures, contents, afterword, colophon and ads, from how each page looks and what it says");
            ui.checkbox(&mut d.drop_outside_text_area, "Ignore lines outside the text area zones");
        }
        let changed = self.pr.detect != before;
        self.update_hover_preview(&ctx_panel, hovered_action);
        if do_tighten {
            self.tighten_page_boxes(&ctx_panel);
        }
        if do_ink_preview {
            self.preview_nearby_ink(&ctx_panel, false);
        }
        if do_expand {
            self.expand_page_boxes(8.0);
        }
        if do_shrink {
            self.expand_page_boxes(-8.0);
        }
        if do_uniform {
            self.uniform_thickness_page();
        }
        if do_infer_ruby {
            self.infer_ruby_page(&ctx_panel);
        }
        if do_ruby_and_tighten {
            self.infer_ruby_and_tighten_page(&ctx_panel);
        }
        if let Some(with_ruby) = do_bulk_all {
            self.apply_bulk_action_all_pages(&ctx_panel, with_ruby);
        }
        if do_link_ruby {
            self.link_ruby_bulk(true);
        }
        if do_reread_all {
            self.reread_all_lines();
        }
        let mut v = self.pr.info.vertical;
        if ui.checkbox(&mut v, "The book is written vertically (縦書き)").changed() {
            self.pr.info.vertical = v;
            self.changed();
        }
        if changed {
            self.changed();
        }
        ui.add_space(8.0);
        let has_checked = self.page().is_some_and(|p| p.lines.iter().any(|l| l.verified));
        if ui.add_enabled(!self.worker.is_busy(), egui::Button::new(RichText::new("▶ Read this page with these settings").strong())).clicked() {
            self.read_pages(vec![self.cur]);
        }
        if has_checked {
            ui.label(RichText::new("This page has checked lines: reading it again replaces them (Ctrl+Z brings them back).").small().color(WARN));
        }
    }

    fn reapply_zones(&mut self) {
        let zones = self.pr.zones.clone();
        let drop = self.pr.detect.drop_outside_text_area;
        let mut n = 0;
        for (i, p) in self.pr.pages.iter_mut().enumerate() {
            let Some((w, h)) = p.size else { continue };
            if p.lines.is_empty() {
                continue;
            }
            let keep: Vec<(u64, LineKind)> = p.lines.iter().filter(|l| l.verified).map(|l| (l.id, l.kind)).collect();
            for l in p.lines.iter_mut().filter(|l| matches!(l.kind, LineKind::PageNumber | LineKind::RunningHead | LineKind::Ignore | LineKind::Heading)) {
                l.kind = LineKind::Body;
            }
            apply_zones(&zones, drop, i, &mut p.lines, w as f32, h as f32);
            for (id, k) in keep {
                if let Some(l) = p.lines.iter_mut().find(|l| l.id == id) {
                    l.kind = k;
                }
            }
            n += 1;
        }
        self.changed();
        self.notify(format!("Zones applied to {n} pages."));
    }

    // ------------------------------------------------------------ book view

    pub fn book_view(&mut self, ui: &mut Ui) {
        let book = self.book().clone();
        let mut chap = self.book_chapter.min(book.chapters.len().saturating_sub(1));
        let mut spread = self.book_spread;
        self.view_bar(ui, |_, ui| {
            ui.label("Chapter");
            let name = |c: &crate::structure::Chapter| if c.title.is_empty() { "(before the first title)".to_string() } else { c.title.clone() };
            egui::ComboBox::from_id_salt("chap").width(200.0).selected_text(book.chapters.get(chap).map(name).unwrap_or_default()).show_ui(ui, |ui| {
                for (i, c) in book.chapters.iter().enumerate() {
                    let n = c.blocks.iter().filter(|b| matches!(b, crate::structure::Block::Para { .. })).count();
                    ui.selectable_value(&mut chap, i, format!("{}  ({n} paragraphs)", name(c)));
                }
            });
            if ui.button("◀ next page").clicked() {
                spread += 1;
            }
            if ui.button("previous ▶").clicked() {
                spread = spread.saturating_sub(1);
            }
            ui.label(RichText::new(format!("{} chapters · {} paragraphs · {} pictures", book.chapters.len(), book.paragraph_count(), book.image_count())).color(MUTED));
        });
        if chap != self.book_chapter {
            self.book_chapter = chap;
            spread = 0;
        }
        let full = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let area = full.shrink(12.0);
        ui.allocate_rect(full, Sense::hover());
        let painter = ui.painter_at(full);
        let Some(ch) = book.chapters.get(chap) else {
            painter.text(area.center(), Align2::CENTER_CENTER, "Nothing in the book yet: read and check some pages first.", FontId::proportional(16.0), MUTED);
            return;
        };
        let ph = area.height();
        let pw = (ph * 0.70).min(area.width());
        let paper = Rect::from_center_size(area.center(), Vec2::new(pw, ph));
        painter.rect_filled(paper.translate(Vec2::new(4.0, 5.0)), 4.0, Color32::from_black_alpha(100));
        painter.rect_filled(paper, 4.0, Color32::from_rgb(250, 246, 236));
        let fs = (ph / 32.0).clamp(12.0, 22.0);
        let ink = Color32::from_rgb(35, 32, 30);
        let font = book_font(fs);
        let margin = fs * 2.2;
        let inner = paper.shrink(margin);
        let vertical = self.pr.info.vertical;
        let per_col = if vertical { (inner.height() / fs) as usize } else { (inner.width() / fs) as usize }.max(4);
        let pitch = fs * 1.85;
        let cols_per_page = if vertical { (inner.width() / pitch) as usize } else { (inner.height() / pitch) as usize }.max(2);
        let cols = layout_columns(ch, per_col);
        let pages = cols.len().div_ceil(cols_per_page).max(1);
        spread = spread.min(pages - 1);
        self.book_spread = spread;
        let start = spread * cols_per_page;
        let along0 = if vertical { inner.top() } else { inner.left() };
        for (k, col) in cols.iter().skip(start).take(cols_per_page).enumerate() {
            let axis = if vertical { inner.right() - pitch * (k as f32 + 0.5) } else { inner.top() + pitch * (k as f32 + 0.5) };
            for cell in col {
                let size = fs * cell.scale;
                let along = along0 + fs * (cell.at + 0.5 * cell.scale);
                let pos = if vertical { Pos2::new(axis, along) } else { Pos2::new(along, axis) };
                if vertical {
                    vchar(&painter, pos, cell.ch, size, ink, &font);
                } else {
                    painter.text(pos, Align2::CENTER_CENTER, cell.ch, FontId::new(size, font.family.clone()), ink);
                }
                if let Some(style) = cell.emph.filter(|s| !s.is_class()) {
                    let d = if vertical { Pos2::new(axis + fs * 0.64, along) } else { Pos2::new(along, axis - fs * 0.64) };
                    painter.text(d, Align2::CENTER_CENTER, style.mark_char(vertical), FontId::new(fs * 0.42, font.family.clone()), ink);
                }
                if let Some((reading, n)) = &cell.ruby {
                    let rn = reading.chars().count().max(1) as f32;
                    let span = fs * *n as f32;
                    let rs = (fs * 0.5).min(span / rn);
                    let s0 = along0 + fs * cell.at + (span - rs * rn) / 2.0;
                    for (j, rc) in reading.chars().enumerate() {
                        let a = s0 + rs * (j as f32 + 0.5);
                        if vertical {
                            vchar(&painter, Pos2::new(axis + fs * 0.74, a), rc, rs, ink, &font);
                        } else {
                            painter.text(Pos2::new(a, axis - fs * 0.74), Align2::CENTER_CENTER, rc, FontId::new(rs, font.family.clone()), ink);
                        }
                    }
                }
            }
        }
        painter.text(paper.center_bottom() - Vec2::new(0.0, margin * 0.5), Align2::CENTER_CENTER, format!("{} / {}", spread + 1, pages), FontId::proportional(11.0), MUTED);
    }

    pub fn book_panel(&mut self, ui: &mut Ui) {
        ui.spacing_mut().slider_width = 105.0;
        ui.add_space(2.0);
        ui.heading("About the book");
        let found = self.meta_found.clone();
        let mut meta_action: Option<&'static str> = None;
        let mut use_found: Vec<usize> = vec![];
        let info = &mut self.pr.info;
        let before = info.clone();
        let mut copy_metadata = false;
        let mut css_error = None;
        egui::Grid::new("meta").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
            ui.label("Title");
            ui.add(egui::TextEdit::singleline(&mut info.title).desired_width(205.0));
            ui.end_row();
            ui.label("Title reading");
            ui.add(egui::TextEdit::singleline(&mut info.title_kana).hint_text("カタカナ (for sorting)").desired_width(205.0));
            ui.end_row();
            ui.label("Author");
            ui.add(egui::TextEdit::singleline(&mut info.author).desired_width(205.0));
            ui.end_row();
            ui.label("Author reading");
            ui.add(egui::TextEdit::singleline(&mut info.author_kana).hint_text("カタカナ").desired_width(205.0));
            ui.end_row();
            ui.label("Publisher");
            ui.add(egui::TextEdit::singleline(&mut info.publisher).desired_width(205.0));
            ui.end_row();
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.small_button("Find details on the pages").on_hover_text("Read the release date, publisher, label, author reading, illustrator, designer and copyright from the colophon (奥付), credits, author profile and title pages").clicked() {
                meta_action = Some("find");
            }
            if ui.small_button("Copy details from another project…").on_hover_text("Reuse title, author, publisher, credits, colophon details and custom fields for another volume. Scans, output settings, CSS and the unique book id are not copied.").clicked() {
                copy_metadata = true;
            }
            if ui.small_button("Give other books these details…").on_hover_text("For a series: pick the other volumes' project files; they get this book's author, publisher, label, credits, custom CSS and export choices. Their own titles, dates, copyright and pages stay.").clicked() {
                meta_action = Some("series");
            }
            if ui.small_button("Use for new books").on_hover_text("Every book you start from now on begins with these shared details (author, label, credits, styling, export choices)").clicked() {
                meta_action = Some("defaults");
            }
        });
        if let Some(found) = found.as_ref() {
            egui::Frame::new().fill(BG3).corner_radius(4.0).inner_margin(6).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Found on the pages ({})", found.len())).strong());
                    let differing: Vec<usize> = (0..found.len()).filter(|&i| found[i].field.current(info) != found[i].value).collect();
                    if !differing.is_empty() && ui.small_button("Use all").clicked() {
                        use_found = differing;
                    }
                    if ui.small_button("×").on_hover_text("Close").clicked() {
                        meta_action = Some("close");
                    }
                });
                if found.is_empty() {
                    ui.label(RichText::new("Nothing found: mark the colophon page as Colophon (奥付) and the credits pages as Credits / notes, then try again.").small().color(MUTED));
                }
                for (i, s) in found.iter().enumerate() {
                    let now = s.field.current(info);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}:", s.field.label())).small().color(MUTED));
                        ui.label(RichText::new(&s.value).small().strong());
                        ui.label(RichText::new(format!("p.{}", s.page + 1)).small().color(MUTED));
                        if now == s.value {
                            ui.label(RichText::new("✓").small().color(OK));
                        } else {
                            if !now.is_empty() {
                                ui.label(RichText::new(format!("(now: {now})")).small().color(WARN));
                            }
                            if ui.small_button("Use").clicked() {
                                use_found.push(i);
                            }
                        }
                    });
                }
            });
        }
        egui::CollapsingHeader::new(format!("Credits & custom metadata ({})", info.extra_metadata.len())).id_salt("extra-metadata").default_open(true).show(ui, |ui| {
            ui.label(RichText::new("Cover artist and illustrator are ready to fill in. Add any other Dublin Core field; credits accept a MARC role such as art, ill, edt or trl.").small().color(MUTED));
            let mut remove = None;
            for (i, field) in info.extra_metadata.iter_mut().enumerate() {
                egui::Frame::new().fill(BG2).corner_radius(4.0).inner_margin(egui::Margin::symmetric(5, 3)).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                        ui.add(egui::TextEdit::singleline(&mut field.name).hint_text("Field name").desired_width(92.0));
                        ui.add(egui::TextEdit::singleline(&mut field.value).hint_text("Value").desired_width(112.0));
                        egui::ComboBox::from_id_salt(("metadata-property", i)).width(112.0).selected_text(field.property.label()).show_ui(ui, |ui| {
                            for property in MetadataProperty::ALL {
                                ui.selectable_value(&mut field.property, property, property.label());
                            }
                        });
                        if ui.small_button("×").on_hover_text("Remove this field").clicked() {
                            remove = Some(i);
                        }
                        if field.property.takes_role() {
                            ui.add(egui::TextEdit::singleline(&mut field.role).hint_text("role").desired_width(45.0)).on_hover_text("Standard MARC relator: art = artist, ill = illustrator, edt = editor, trl = translator");
                        }
                    });
                });
            }
            if let Some(i) = remove {
                info.extra_metadata.remove(i);
            }
            if ui.small_button("+ Add a metadata field").clicked() {
                info.extra_metadata.push(MetadataField::new("New field", MetadataProperty::Contributor, ""));
            }
        });
        egui::CollapsingHeader::new("Colophon details (奥付)").id_salt("colophon-details").show(ui, |ui| {
            egui::Grid::new("meta2").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                ui.label("Imprint");
                ui.add(egui::TextEdit::singleline(&mut info.label).hint_text("○○文庫 (レーベル)").desired_width(190.0));
                ui.end_row();
                ui.label("Published");
                ui.add(egui::TextEdit::singleline(&mut info.release_date).hint_text("2025年1月1日").desired_width(190.0));
                ui.end_row();
                ui.label("Copyright");
                ui.add(egui::TextEdit::singleline(&mut info.copyright).hint_text("©Name 2025").desired_width(190.0));
                ui.end_row();
                ui.label("Printed book");
                ui.add(egui::TextEdit::singleline(&mut info.original_edition).hint_text("○○文庫『題名』2010年10月20日 初版発行").desired_width(190.0)).on_hover_text("The printed edition this e-book is made from (底本)");
                ui.end_row();
                ui.label("発行者");
                ui.add(egui::TextEdit::singleline(&mut info.publish_person).desired_width(190.0));
                ui.end_row();
            });
            ui.label(RichText::new("Laid out like the example books' colophon. Lines read from a page marked Colophon are added below.").small().color(MUTED));
        });
        ui.add_space(3.0);
        ui.checkbox(&mut info.vertical, "Vertical writing, right to left (縦書き)");
        ui.checkbox(&mut info.auto_tcy, "Upright short numbers/letters and ? / !? (縦中横)").on_hover_text("Keeps lone ! and ? (and runs of three) upright too; a two-mark pair such as !? shares one character square");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut info.make_titlepage, "Title page").on_hover_text("Made from the title and author, unless a page is marked as the title page");
            ui.checkbox(&mut info.make_toc, "Table of contents (目次)");
            ui.checkbox(&mut info.make_caution, "Notice page (注意書き)").on_hover_text("The short notice commercial e-books put after the title page");
        });
        if info.make_caution {
            ui.add(egui::TextEdit::multiline(&mut info.caution_text).desired_rows(2).desired_width(f32::INFINITY));
        }
        egui::CollapsingHeader::new("Book styling (CSS)").id_salt("book-css").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Stylesheet:");
                if info.stylesheet.trim().is_empty() {
                    ui.label(RichText::new("the one that comes with Utsushi").small().color(MUTED));
                } else {
                    let path = std::path::Path::new(info.stylesheet.trim());
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let ok = path.is_file();
                    ui.label(RichText::new(if ok { name } else { format!("{name} (missing: Utsushi's own is used)") }).small().color(if ok { OK } else { WARN })).on_hover_text(info.stylesheet.trim());
                }
                if ui.small_button("Use a stylesheet file…").on_hover_text("Write the EPUB and HTML with this CSS file instead of the built-in stylesheet. It is read at each export, so changes to the file show in the next export.").clicked() {
                    if let Some(path) = rfd::FileDialog::new().set_title("The stylesheet this book is written with").add_filter("CSS", &["css"]).pick_file() {
                        info.stylesheet = path.display().to_string();
                    }
                }
                if ui.small_button("Save the built-in one as a file…").on_hover_text("A copy of the stylesheet that comes with Utsushi, to edit; the book then uses that file").clicked() {
                    if let Some(path) = rfd::FileDialog::new().set_title("Save the built-in stylesheet").set_file_name("book-style.css").add_filter("CSS", &["css"]).save_file() {
                        match std::fs::write(&path, crate::epub::BASE_CSS) {
                            Ok(()) => info.stylesheet = path.display().to_string(),
                            Err(e) => css_error = Some(format!("Could not write {}: {e}", path.display())),
                        }
                    }
                }
                if !info.stylesheet.trim().is_empty() && ui.small_button("Back to the built-in one").clicked() {
                    info.stylesheet.clear();
                }
            });
            ui.label(RichText::new("Profiles (Edit → Profiles…) can carry a stylesheet, so every new book of a kind starts with it.").small().color(MUTED));
            ui.separator();
            ui.label(RichText::new("These rules are appended to the EPUB and HTML stylesheet, after the publisher-style defaults. Useful selectors: body, p, .midashi-1, ruby > rt, .p-titlepage, .p-colophon.").small().color(MUTED));
            ui.add(egui::TextEdit::multiline(&mut info.custom_css).id_salt("custom-book-css").font(egui::TextStyle::Monospace).desired_rows(6).desired_width(f32::INFINITY).hint_text("/* Example */\nbody { line-height: 1.8; }\nruby > rt { font-size: 0.45em; }"));
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Load a CSS file…").clicked() {
                    if let Some(path) = rfd::FileDialog::new().set_title("Use a CSS file for this book").add_filter("CSS", &["css"]).pick_file() {
                        match std::fs::read_to_string(&path) {
                            Ok(text) => info.custom_css = text,
                            Err(e) => css_error = Some(format!("Could not read {}: {e}", path.display())),
                        }
                    }
                }
                if ui.small_button("Clear custom CSS").clicked() {
                    info.custom_css.clear();
                }
            });
        });
        ui.add_space(3.0);
        ui.label(RichText::new("Output").strong());
        ui.checkbox(&mut info.indent_paragraphs, "Indent paragraphs that are indented on the page")
            .on_hover_text("Japanese books start each paragraph one character lower (字下げ). Lines opening with 「 are never indented.");
        ui.add_enabled_ui(info.indent_paragraphs, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("  Indent:");
                ui.selectable_value(&mut info.indent_style, IndentStyle::Space, "full-width space").on_hover_text("The character 「　」 at the start, as printed books and the 電書協 guide do. Copying the text keeps it.");
                ui.selectable_value(&mut info.indent_style, IndentStyle::Css, "style only").on_hover_text("No character in the text; the reader app indents the first line by one character.");
                ui.selectable_value(&mut info.indent_style, IndentStyle::None, "none");
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label("Between paragraphs:");
            ui.selectable_value(&mut info.para_spacing, ParaSpacing::None, "nothing").on_hover_text("As printed Japanese books");
            ui.selectable_value(&mut info.para_spacing, ParaSpacing::Small, "a little room");
            ui.selectable_value(&mut info.para_spacing, ParaSpacing::Line, "empty line");
        });
        ui.add(egui::Slider::new(&mut info.line_height, 1.3..=2.2).text("line spacing"));
        ui.checkbox(&mut info.tidy_text, "Tidy OCR punctuation and stray spaces").on_hover_text("Fixes lookalikes such as ・・・ and ーー, spaces between Japanese characters, half-width brackets, half-width ! and ? (made full-width, with a full-width space after them inside a sentence). Existing … and ─ characters keep their exact count. Your text in the project is not changed.");
        ui.checkbox(&mut info.split_spoken, "Each spoken line (「…」) is its own paragraph").on_hover_text("Cuts paragraphs where 」 is followed by 「, where a sentence ends right before 「, and starts a new paragraph after a column ending with 」 unless the next one carries on (「…」と言った)");
        ui.checkbox(&mut info.keep_placement, "Keep lines placed lower (signatures, dates)").on_hover_text("A line set at the bottom becomes right-aligned (地付き); a line set several characters down keeps its indent");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut info.keep_ruby, "Keep ruby (furigana)");
            ui.checkbox(&mut info.keep_emphasis, "Keep emphasis (傍点)");
        });
        picture_settings(ui, info);
        ui.label("Note for the colophon (奥付)");
        ui.add(egui::TextEdit::multiline(&mut info.colophon_note).desired_rows(1).desired_width(f32::INFINITY));
        if *info != before {
            self.changed();
        }
        if copy_metadata {
            self.copy_metadata_from_project();
        }
        if !use_found.is_empty() {
            if let Some(found) = self.meta_found.clone() {
                for i in use_found {
                    if let Some(s) = found.get(i) {
                        s.field.apply(&mut self.pr.info, &s.value);
                    }
                }
                self.changed();
            }
        }
        match meta_action {
            Some("find") => self.meta_found = Some(crate::metadata::metadata_from_pages(&self.pr)),
            Some("close") => self.meta_found = None,
            Some("series") => self.copy_series_to_projects(),
            Some("defaults") => {
                self.settings.default_info = Some(self.pr.info.clone());
                self.settings.save();
                self.notify("New books will start with this book's shared details (their own title comes from the scans).");
            }
            _ => {}
        }
        if let Some(error) = css_error {
            self.warn(error);
        }
        ui.add_space(4.0);
        ui.separator();
        ui.heading("Before exporting");
        let unread = self.pr.pages.iter().filter(|p| p.role.is_read() && p.status == PageStatus::New).count();
        let unchecked: usize = self.pr.pages.iter().filter(|p| p.role.has_text()).map(|p| p.unchecked_lines()).sum();
        let has_cover = self.pr.pages.iter().any(|p| p.role == PageRole::Cover);
        let titled = self.book().chapters.iter().filter(|c| !c.title.is_empty()).count();
        let row = |ui: &mut Ui, ok: bool, s: String| {
            ui.label(RichText::new(format!("{} {s}", if ok { "✓" } else { "•" })).small().color(if ok { OK } else { WARN }));
        };
        row(ui, unread == 0, if unread == 0 { "Every text page is read".into() } else { format!("{unread} text page(s) not read yet") });
        row(ui, unchecked == 0, if unchecked == 0 { "Every line is checked".into() } else { format!("{unchecked} line(s) not checked yet") });
        row(ui, has_cover, if has_cover { "Cover picture set".into() } else { "No cover (right-click a page → Cover)".into() });
        {
            let count = |r: PageRole| self.pr.pages.iter().filter(|p| p.role == r).count();
            let parts: Vec<String> = [(PageRole::Frontispiece, "colour"), (PageRole::ChapterOpener, "chapter picture"), (PageRole::Illustration, "illustration"), (PageRole::Jacket, "jacket"), (PageRole::Ad, "ad")]
                .iter()
                .filter_map(|(r, n)| {
                    let c = count(*r);
                    (c > 0).then(|| format!("{c} {n}"))
                })
                .collect();
            if !parts.is_empty() {
                row(ui, true, format!("Picture pages: {}", parts.join(", ")));
            }
            let has_colophon = count(PageRole::Colophon) > 0 || !self.pr.info.release_date.is_empty();
            row(ui, has_colophon, if has_colophon { "Colophon details given".into() } else { "Colophon: fill in its details above, or mark the scanned 奥付 page".into() });
        }
        row(ui, titled > 0, format!("{titled} chapter title(s) for the contents"));
        {
            // ornament lines (✽, ◆…) read best as the scan's own picture
            let orn = self.pr.pages.iter().flat_map(|p| &p.lines).filter(|l| l.kind.in_book() && !l.shows_picture() && is_ornament(&l.text)).count();
            let pics = self.pr.pages.iter().flat_map(|p| &p.lines).filter(|l| l.kind.in_book() && l.shows_picture()).count();
            ui.horizontal_wrapped(|ui| {
                row(ui, orn == 0, if orn == 0 { format!("Ornament lines: {pics} shown as pictures") } else { format!("{orn} ornament line(s) (✽, ◆…) shown as text") });
                if orn > 0 && ui.small_button("Show them as pictures").on_hover_text("Lines that are only a symbol or two (✽ ◆ ＊ ☆…) use the scan's own picture of them in the book").clicked() {
                    let n = self.set_picture_where(true, |l| is_ornament(&l.text));
                    self.notify(format!("{n} ornament line(s) now show their picture from the scan."));
                }
            });
            // each kind of ornament can also be replaced by a picture file of the person's
            let mut kinds: Vec<(String, usize, Option<String>)> = vec![];
            for l in self.pr.pages.iter().flat_map(|p| &p.lines).filter(|l| l.kind.in_book() && (is_ornament(&l.text) || l.picture_file.is_some())) {
                let t = l.plain().trim().to_string();
                match kinds.iter_mut().find(|k| k.0 == t) {
                    Some(k) => {
                        k.1 += 1;
                        if k.2.is_none() {
                            k.2 = l.picture_file.clone();
                        }
                    }
                    None => kinds.push((t, 1, l.picture_file.clone())),
                }
            }
            if !kinds.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Your own image for:").small());
                    for (t, n, file) in kinds.into_iter().take(10) {
                        let label = match &file {
                            Some(f) => format!("「{t}」 ×{n} → {}", std::path::Path::new(f).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()),
                            None => format!("「{t}」 ×{n} → image…"),
                        };
                        if ui.small_button(label).on_hover_text("Choose a picture file to show in the book instead of every line with exactly this text").clicked() {
                            if let Some(p) = crate::editor::pick_box_picture() {
                                let n = self.set_pictures_where(|l| l.plain().trim() == t, |l| {
                                    l.as_picture = true;
                                    l.picture_file = Some(p.clone());
                                });
                                self.notify(format!("{n} line(s) reading 「{t}」 now show your image in the book."));
                            }
                        }
                        if file.is_some() && ui.small_button("×").on_hover_text(format!("Stop using the image for 「{t}」 (the scan's picture is used)")).clicked() {
                            let n = self.set_pictures_where(|l| l.plain().trim() == t, |l| l.picture_file = None);
                            self.notify(format!("{n} line(s) reading 「{t}」 use the scan's picture again."));
                        }
                    }
                });
            }
        }
        {
            // ！ and ？ inside a sentence are followed by a full-width space
            let lacking: Vec<(usize, u64)> = self.pr.pages.iter().enumerate().flat_map(|(pi, p)| p.lines.iter().filter(|l| l.kind.in_book() && crate::auto::missing_space_after_marks(&l.text) > 0).map(move |l| (pi, l.id))).collect();
            let tidy_on = self.pr.info.tidy_text;
            ui.horizontal_wrapped(|ui| {
                row(ui, lacking.is_empty(), if lacking.is_empty() {
                    "Every ！ and ？ inside a sentence has its full-width space after it".into()
                } else {
                    format!("{} line(s) with no full-width space after ！ or ？ inside a sentence{}", lacking.len(), if tidy_on { " (export adds it)" } else { "" })
                });
                if !lacking.is_empty() {
                    if ui.small_button("Next one").on_hover_text("Show the next such line in the Check view").clicked() {
                        let here = self.sel.and_then(|id| lacking.iter().position(|&(pi, l)| pi == self.cur && l == id));
                        let (pi, id) = match here {
                            Some(k) => lacking[(k + 1) % lacking.len()],
                            None => lacking.iter().copied().find(|&(pi, _)| pi >= self.cur).unwrap_or(lacking[0]),
                        };
                        self.go_page(pi);
                        self.mode = Mode::Check;
                        self.check_ruby = false;
                        self.sel = Some(id);
                    }
                    if ui.small_button("Add the spaces").on_hover_text("Write the space into those lines (with the rest of the punctuation tidy: half-width ! and ? become full-width). Ctrl+Z undoes it page by page.").clicked() {
                        let n = self.add_mark_spaces();
                        self.notify(format!("Added the space after ！ or ？ in {n} line(s)."));
                    }
                }
            });
        }
        let issues = crate::structure::punctuation_issues(self.book());
        row(ui, issues.is_empty(), if issues.is_empty() { "Punctuation looks right".into() } else { format!("{} punctuation question(s) — see below", issues.len()) });
        if !issues.is_empty() {
            let mut go: Option<(usize, String)> = None;
            egui::CollapsingHeader::new(format!("Punctuation check ({})", issues.len())).id_salt("punct").show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for (k, it) in issues.iter().take(300).enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button(format!("p.{}", it.page + 1)).on_hover_text("Go to this line in the Check view").clicked() {
                                go = Some((it.page, it.excerpt.clone()));
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&it.excerpt).size(13.0));
                                ui.label(RichText::new(it.problem).small().color(WARN));
                            });
                        });
                        let _ = k;
                    }
                });
            });
            if let Some((page, excerpt)) = go {
                self.go_page(page);
                self.mode = Mode::Check;
                self.check_ruby = false;
                let head: String = excerpt.chars().filter(|c| *c != '　').take(4).collect();
                self.sel = self.page().and_then(|p| p.lines.iter().find(|l| l.kind.in_book() && l.plain().contains(&head)).or_else(|| p.lines.iter().find(|l| l.kind.in_book())).map(|l| l.id));
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("Export EPUB…").strong().size(15.0)).fill(ACCENT.gamma_multiply(0.8))).clicked() {
                self.export_epub();
            }
            if ui.button("HTML…").on_hover_text("One web page: every paragraph a <p>, spoken lines on their own, with ruby").clicked() {
                self.export_html();
            }
            if ui.button("Export text…").on_hover_text("Plain text in Aozora Bunko notation (ruby as ｜漢字《かんじ》)").clicked() {
                self.export_text();
            }
        });
        ui.label(RichText::new("Follows the Japanese publisher layout (電書協 guide): cover, title page, contents, chapters, colophon, vertical RTL with ruby.").small().color(MUTED));
    }
}

pub fn zone_sig(z: &[Zone]) -> String {
    serde_json::to_string(z).unwrap_or_default()
}

/// Run the layout detector on a smaller copy of the page, for the live preview.
fn preview_layout(img: &image::RgbImage, pr: &Project, page_index: usize) -> Vec<crate::layout::Found> {
    let (w, h) = img.dimensions();
    let s = (1800.0 / h.max(w) as f32).min(1.0);
    let small = image::imageops::resize(img, ((w as f32 * s) as u32).max(1), ((h as f32 * s) as u32).max(1), image::imageops::FilterType::Triangle);
    let gray = image::DynamicImage::ImageRgb8(small).to_luma8();
    let (sw, sh) = (gray.width() as f32, gray.height() as f32);
    let mut areas: Vec<BBox> = pr.zones.iter().filter(|z| z.enabled && z.kind == ZoneKind::TextArea && z.pages.applies(page_index)).map(|z| BBox::new(z.rect.x0 * sw, z.rect.y0 * sh, z.rect.x1 * sw, z.rect.y1 * sh)).collect();
    if areas.is_empty() {
        areas.push(BBox::new(sw * 0.03, sh * 0.03, sw * 0.97, sh * 0.97));
    }
    let mut out = vec![];
    for a in areas {
        let dir = pr.detect.scan_dir.forced().or_else(|| crate::layout::guess_vertical(&gray, &a, pr.detect.ink_offset)).unwrap_or(pr.info.vertical);
        for mut f in crate::layout::detect(&gray, &a, dir, &pr.detect) {
            f.bbox = BBox::new(f.bbox.x0 / s, f.bbox.y0 / s, f.bbox.x1 / s, f.bbox.y1 / s);
            out.push(f);
        }
    }
    out
}

pub struct Cell {
    pub ch: char,
    pub at: f32,
    pub scale: f32,
    pub ruby: Option<(String, usize)>,
    pub emph: Option<EmphasisStyle>,
}

/// Break a chapter into columns of `per_col` characters, as a reader app would show it.
pub fn layout_columns(ch: &crate::structure::Chapter, per_col: usize) -> Vec<Vec<Cell>> {
    use crate::structure::Block;
    let mut cols: Vec<Vec<Cell>> = vec![];
    for b in &ch.blocks {
        match b {
            Block::Blank => cols.push(vec![]),
            Block::LinePicture { alt, indent, .. } => {
                let label = format!("［{alt}］");
                let first = (*indent as usize).min(per_col.saturating_sub(1));
                cols.push(label.chars().enumerate().map(|(i, c)| Cell { ch: c, at: (first + i) as f32, scale: 1.0, ruby: None, emph: None }).collect());
            }
            Block::Image { page } | Block::Opener { page } => {
                cols.push(vec![]);
                let label = format!("［挿絵　p.{}］", page + 1);
                cols.push(label.chars().enumerate().map(|(i, c)| Cell { ch: c, at: (i + 2) as f32, scale: 1.0, ruby: None, emph: None }).collect());
                cols.push(vec![]);
            }
            Block::Heading { level, text, .. } => {
                cols.push(vec![]);
                let indent = if *level == 1 { 3.0 } else { 2.0 };
                let scale = if *level == 1 { 1.3 } else { 1.12 };
                cols.push(plain_text(text).chars().enumerate().map(|(i, c)| Cell { ch: c, at: indent + i as f32 * scale, scale, ruby: None, emph: None }).collect());
                cols.push(vec![]);
            }
            Block::Placed { text, indent, end, .. } => {
                let chars: Vec<char> = plain_text(text).chars().collect();
                let n = chars.len();
                let first = if *end { per_col.saturating_sub(n) } else { (*indent as usize).min(per_col.saturating_sub(1)) };
                cols.push(chars.iter().enumerate().map(|(i, c)| Cell { ch: *c, at: (first + i) as f32, scale: 1.0, ruby: None, emph: None }).collect());
            }
            Block::Para { text, .. } => {
                let mut cells: Vec<(char, Option<(String, usize)>, Option<EmphasisStyle>)> = vec![];
                for seg in parse_ruby(text) {
                    match seg {
                        Seg::Text(t) => cells.extend(t.chars().map(|c| (c, None, None))),
                        Seg::Emphasis { text, style } => cells.extend(text.chars().map(|c| (c, None, Some(style)))),
                        Seg::Ruby { base, reading } => {
                            let n = base.chars().count();
                            for (i, c) in base.chars().enumerate() {
                                cells.push((c, if i == 0 { Some((reading.clone(), n)) } else { None }, None));
                            }
                        }
                    }
                }
                if cells.is_empty() {
                    cols.push(vec![]);
                }
                for chunk in cells.chunks(per_col) {
                    cols.push(chunk.iter().enumerate().map(|(i, (c, r, e))| Cell { ch: *c, at: i as f32, scale: 1.0, ruby: r.clone(), emph: *e }).collect());
                }
            }
        }
    }
    cols
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_preview_keeps_each_emphasis_style() {
        let styles: Vec<EmphasisStyle> = EmphasisStyle::STANDARD.into_iter().chain([EmphasisStyle::Custom('※')]).collect();
        let text = styles.iter().map(|&style| emphasis_markup("強", style)).collect::<String>();
        let chapter = crate::structure::Chapter { title: String::new(), blocks: vec![crate::structure::Block::Para { text, page: 0 }], afterword: false };
        let cells: Vec<Cell> = layout_columns(&chapter, 100).into_iter().flatten().collect();
        assert_eq!(cells.len(), styles.len());
        for (cell, style) in cells.iter().zip(styles) {
            assert_eq!(cell.emph, Some(style));
            assert_eq!(cell.ch, '強');
        }
    }
}

/// The book's picture format and that format's own settings.
fn picture_settings(ui: &mut Ui, info: &mut BookInfo) {
    ui.label(RichText::new("Pictures").strong());
    let fmt = info.picture_format();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label("Format:");
        for f in PicFormat::ALL {
            if ui.selectable_label(fmt == f, f.label()).on_hover_text(f.hint()).clicked() {
                info.pic_format = Some(f);
                info.jxl_images = f == PicFormat::Jxl;
            }
        }
    });
    let fmt = info.picture_format();
    if fmt == PicFormat::Original {
        ui.label(RichText::new("Each scan's own file goes in as it is (JPEG, PNG, GIF, WebP, AVIF, JPEG XL); split or cropped JPEG pages are cut without loss. Turned pages, other crops, PDF pages that aren't one JPEG and pictures above the largest side are made in:").small().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label("  Fallback:");
            for f in PicFormat::ALL.into_iter().filter(|f| *f != PicFormat::Original) {
                ui.selectable_value(&mut info.original_fallback, f, f.label()).on_hover_text(f.hint());
            }
        });
        format_settings(ui, info, info.original_fallback.or_jpeg());
    } else {
        format_settings(ui, info, fmt);
    }
    if !fmt.in_epub_standard() && (fmt != PicFormat::Original || !info.original_fallback.in_epub_standard()) {
        let what = if fmt == PicFormat::Original { "Original AVIF or JPEG XL files, and this fallback," } else { fmt.label() };
        ui.label(RichText::new(format!("⚠ {what} isn't an EPUB standard picture format: check your reading app shows it.")).small().color(WARN));
    } else if fmt == PicFormat::Original {
        ui.label(RichText::new("⚠ AVIF or JPEG XL scans kept as they are aren't EPUB standard picture formats.").small().color(MUTED));
    }
    for f in [fmt, info.original_fallback] {
        if let Some(m) = crate::pictures::missing_tools(info, f) {
            ui.label(RichText::new(format!("⚠ {m}")).small().color(WARN));
        }
    }
    ui.add(egui::Slider::new(&mut info.image_max, 1200..=12000).step_by(100.0).suffix(" px").text("largest picture side")).on_hover_text("Bigger pictures are scaled down to this; set it above the scan's size to keep the scan's full size");
}

/// One format's own settings.
fn format_settings(ui: &mut Ui, info: &mut BookInfo, f: PicFormat) {
    match f {
        PicFormat::Jpeg | PicFormat::Original => {
            ui.add(egui::Slider::new(&mut info.image_quality, 40..=100).text("JPEG quality")).on_hover_text("Higher: closer to the scan, larger files. 85–92 looks like the scan to most eyes");
        }
        PicFormat::Png => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("  PNG compression:");
                ui.selectable_value(&mut info.png_compression, 0, "fast");
                ui.selectable_value(&mut info.png_compression, 1, "balanced");
                ui.selectable_value(&mut info.png_compression, 2, "smallest files").on_hover_text("Slower to export; the pictures are the same, only the files are smaller");
            });
        }
        PicFormat::WebP => {
            ui.checkbox(&mut info.lossless_images, "Lossless WebP").on_hover_text("Every pixel kept; files are smaller than PNG");
            ui.add_enabled(!info.lossless_images, egui::Slider::new(&mut info.webp_quality, 1..=100).text("WebP quality"));
        }
        PicFormat::Avif => {
            ui.checkbox(&mut info.lossless_images, "Lossless AVIF");
            ui.add_enabled(!info.lossless_images, egui::Slider::new(&mut info.avif_quality, 1..=100).text("AVIF quality")).on_hover_text("AVIF keeps a good look at lower numbers than JPEG: 60–75 is usually plenty");
            ui.add(egui::Slider::new(&mut info.avif_speed, 0..=10).text("AVIF speed")).on_hover_text("Lower: slower export, smaller files");
        }
        PicFormat::Jxl => {
            ui.checkbox(&mut info.jxl_repack_jpeg, "Repack JPEG scans without loss").on_hover_text("JPEG files, and PDF pages made of one JPEG (even split or cropped), become JPEG XL about 20% smaller, and the original JPEG can be rebuilt bit for bit (needs jpegtran for split or cropped pages)");
            ui.checkbox(&mut info.lossless_images, "Lossless for the other pictures");
            ui.add_enabled(!info.lossless_images, egui::Slider::new(&mut info.jxl_quality, 50..=100).text("JPEG XL quality"));
            ui.add(egui::Slider::new(&mut info.jxl_effort, 1..=9).text("JPEG XL effort")).on_hover_text("Higher: slower export, smaller files");
        }
    }
}
