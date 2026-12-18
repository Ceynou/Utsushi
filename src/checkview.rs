//! The Check view. Lines: each line's picture beside what was read, drawn the way the line
//! runs on the scan (columns for vertical text, rows for horizontal text), whatever way
//! the book itself will be written. Ruby: every reading on the page on its own card, the
//! scan's kanji and furigana beside the typed ruby, with one reading per kanji a click away.

use crate::app::*;
use crate::model::*;
use crate::views::{line_geo, page_em, rgb, LineLayout};
use crate::vtext::{book_font, vchar};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2};

/// One thing to check in the ruby check.
#[derive(Clone, Debug)]
pub struct RubyItem {
    pub line_id: u64,
    /// First and end visible characters of the base (`usize::MAX` for a loose furigana box).
    pub a: usize,
    pub b: usize,
    pub base: Vec<char>,
    pub reading: String,
    pub checked: bool,
    pub vertical: bool,
    /// The part of the page to show: the base characters and the furigana beside them.
    pub region: BBox,
    /// Page pixels per character square, along the line.
    pub em: f32,
    pub thick: f32,
}

impl RubyItem {
    pub fn loose(&self) -> bool {
        self.a == usize::MAX
    }
    pub fn key(&self) -> (u64, usize) {
        (self.line_id, self.a)
    }
}

/// The readings to check on a page: every ruby group of its text lines, in reading order,
/// then the furigana boxes whose reading isn't on any line yet.
pub fn ruby_items(page: &Page) -> Vec<RubyItem> {
    let (pw, ph) = page.size.map(|(w, h)| (w as f32, h as f32)).unwrap_or((f32::MAX, f32::MAX));
    let mut out = vec![];
    for l in page.lines.iter().filter(|l| l.kind.in_book()) {
        let an = Annotated::parse(&l.text);
        if an.ruby.is_empty() {
            continue;
        }
        let geo = line_geo(l, None);
        let t = l.thickness().max(1.0);
        for (a, b, reading) in &an.ruby {
            let (a, b) = (*a, (*b).min(an.chars.len()));
            if a >= b || geo.centers.len() < b {
                continue;
            }
            let em = geo.em.max(t * 0.5);
            let (lo, hi) = (geo.centers[a] - em * 0.75, geo.centers[b - 1] + em * 0.75);
            let region = if l.vertical {
                BBox::new(l.bbox.x0 - t * 0.12, lo, l.bbox.x1 + t * 0.95, hi)
            } else {
                BBox::new(lo, l.bbox.y0 - t * 0.95, hi, l.bbox.y1 + t * 0.12)
            }
            .clamp(pw, ph);
            out.push(RubyItem { line_id: l.id, a, b, base: an.chars[a..b].to_vec(), reading: reading.clone(), checked: l.ruby_checked(a, reading), vertical: l.vertical, region, em, thick: t });
        }
    }
    // furigana boxes no line carries yet
    let med = crate::ocr::body_thickness(&page.lines);
    for (r, rl) in page.lines.iter().enumerate().filter(|(_, l)| l.kind == LineKind::Ruby) {
        let reading: String = rl.plain().chars().filter(|c| !c.is_whitespace()).collect();
        let parent = if med > 0.0 { crate::ocr::ruby_parent(&page.lines, r, med) } else { None };
        let linked = parent.is_some_and(|p| {
            !reading.is_empty() && Annotated::parse(&page.lines[p].text).ruby.iter().any(|g| g.2.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect::<String>() == reading)
        });
        if linked {
            continue;
        }
        let vertical = parent.map(|p| page.lines[p].vertical).unwrap_or(rl.vertical);
        let t = med.max(rl.thickness()).max(1.0);
        let region = if vertical {
            BBox::new(rl.bbox.x0 - t * 1.2, rl.bbox.y0 - t * 0.3, rl.bbox.x1 + t * 0.15, rl.bbox.y1 + t * 0.3)
        } else {
            BBox::new(rl.bbox.x0 - t * 0.3, rl.bbox.y0 - t * 0.15, rl.bbox.x1 + t * 0.3, rl.bbox.y1 + t * 1.2)
        }
        .clamp(pw, ph);
        out.push(RubyItem { line_id: rl.id, a: usize::MAX, b: usize::MAX, base: vec![], reading, checked: rl.verified, vertical, region, em: t, thick: t });
    }
    out
}

/// Draw a base with its reading the way the book prints it: readings to the right of
/// vertical text, above horizontal text; a reading written "こ・まく" sits per character.
#[allow(clippy::too_many_arguments)]
fn draw_ruby_sample(p: &egui::Painter, at: Pos2, base: &[char], reading: &str, vertical: bool, size: f32, font: &FontId, base_col: Color32) -> Vec2 {
    let n = base.len().max(1);
    let pitch = size * 1.08;
    let rs = size * 0.5;
    let parts = reading_parts(reading, base.len());
    let place = |c0: f32, c1: f32, r: &str| {
        let rn = r.chars().count().max(1) as f32;
        let span = (c1 - c0) + pitch;
        let s = rs.min(span / rn).max(7.0);
        let s0 = (c0 + c1) / 2.0 - s * rn / 2.0;
        for (j, rc) in r.chars().enumerate() {
            let along = s0 + s * (j as f32 + 0.5);
            if vertical {
                vchar(p, Pos2::new(at.x + size * 0.5 + size * 0.62, along), rc, s, ACCENT, font);
            } else {
                p.text(Pos2::new(along, at.y + rs * 0.6), Align2::CENTER_CENTER, rc, FontId::new(s, font.family.clone()), ACCENT);
            }
        }
    };
    let center = |k: usize| if vertical { at.y + pitch * (k as f32 + 0.5) } else { at.x + pitch * (k as f32 + 0.5) };
    for (k, c) in base.iter().enumerate() {
        if vertical {
            vchar(p, Pos2::new(at.x + size * 0.5, center(k)), *c, size, base_col, font);
        } else {
            p.text(Pos2::new(center(k), at.y + rs * 1.2 + size * 0.5), Align2::CENTER_CENTER, *c, FontId::new(size, font.family.clone()), base_col);
        }
    }
    match parts {
        Some(ps) => {
            for (k, r) in ps.iter().enumerate() {
                place(center(k), center(k), r);
            }
        }
        None if !base.is_empty() => place(center(0), center(n - 1), reading),
        None => {
            // a loose furigana box: show its text alone
            for (j, rc) in reading.chars().enumerate() {
                if vertical {
                    vchar(p, Pos2::new(at.x + size * 0.5, at.y + pitch * 0.6 * (j as f32 + 0.5)), rc, size * 0.6, ACCENT, font);
                } else {
                    p.text(Pos2::new(at.x + pitch * 0.6 * (j as f32 + 0.5), at.y + size * 0.5), Align2::CENTER_CENTER, rc, FontId::new(size * 0.6, font.family.clone()), ACCENT);
                }
            }
            let m = reading.chars().count().max(1) as f32 * pitch * 0.6;
            return if vertical { Vec2::new(size * 1.3, m) } else { Vec2::new(m, size * 1.3) };
        }
    }
    if vertical {
        Vec2::new(size * 1.75, pitch * n as f32)
    } else {
        Vec2::new(pitch * n as f32, size + rs * 1.4)
    }
}

impl App {
    /// A piece of the page as a texture, `scale` screen pixels per page pixel.
    pub fn region_texture(&mut self, ctx: &egui::Context, key: u64, b: BBox, scale: f32) -> Option<TextureHandle> {
        let bucket = (scale * 8.0).ceil().clamp(1.0, 40.0);
        let scale = bucket / 8.0;
        let (lb, lw) = (self.pr.detect.levels_black as i32, self.pr.detect.levels_white as i32);
        let k = (key, [b.x0 as i32, b.y0 as i32, b.x1 as i32, b.y1 as i32, bucket as i32, lb, lw]);
        if let Some(t) = self.crops.get(&k) {
            return Some(t.clone());
        }
        let img = self.page_image(ctx)?;
        let b = b.clamp(img.width() as f32, img.height() as f32);
        let (x, y, w, h) = (b.x0 as u32, b.y0 as u32, (b.w() as u32).max(1), (b.h() as u32).max(1));
        if x + w > img.width() || y + h > img.height() {
            return None;
        }
        let mut crop = image::imageops::crop_imm(img.as_ref(), x, y, w, h).to_image();
        crate::layout::apply_levels(&mut crop, self.pr.detect.levels_black, self.pr.detect.levels_white);
        let s = (scale * 1.5).min(3.0);
        let crop = if (s - 1.0).abs() > 0.05 { image::imageops::resize(&crop, ((w as f32 * s) as u32).max(1), ((h as f32 * s) as u32).max(1), image::imageops::FilterType::Triangle) } else { crop };
        let ci = egui::ColorImage::from_rgb([crop.width() as usize, crop.height() as usize], crop.as_raw());
        let t = ctx.load_texture(format!("region-{key}-{bucket}-{lb}-{lw}"), ci, TextureOptions::LINEAR);
        if self.crops.len() > 400 {
            self.crops.clear();
        }
        self.crops.insert(k, t.clone());
        Some(t)
    }

    pub fn check_view(&mut self, ui: &mut Ui) {
        if !self.check_ruby {
            self.line_keys(ui);
        }
        let (total, done) = self.page().map(|p| (p.lines.iter().filter(|l| l.kind.in_book()).count(), p.lines.iter().filter(|l| l.kind.in_book() && l.verified).count())).unwrap_or((0, 0));
        let items = self.page().map(ruby_items).unwrap_or_default();
        let (r_total, r_done) = (items.len(), items.iter().filter(|i| i.checked).count());
        self.view_bar(ui, |me, ui| {
            let lines_label = RichText::new(format!("Lines {done}/{total}")).strong();
            let ruby_label = RichText::new(format!("Ruby {r_done}/{r_total}")).strong();
            let switch_key = me.key_label("ruby_check");
            let switch_tip = if switch_key.is_empty() { "Switch between line and ruby checking".to_string() } else { format!("Switch between line and ruby checking ({switch_key})") };
            if ui.selectable_label(!me.check_ruby, lines_label).on_hover_text(switch_tip.clone()).clicked() {
                me.check_ruby = false;
            }
            if ui.selectable_label(me.check_ruby, ruby_label).on_hover_text(switch_tip).clicked() {
                me.check_ruby = true;
            }
            let (d, t) = if me.check_ruby { (r_done, r_total) } else { (done, total) };
            ui.add(egui::ProgressBar::new(if t > 0 { d as f32 / t as f32 } else { 0.0 }).desired_width(56.0).desired_height(7.0));
            ui.checkbox(&mut me.only_unchecked, "Only unchecked");
            if !me.check_ruby {
                ui.checkbox(&mut me.low_only, "Only below").on_hover_text("Show only lines whose least sure character is below this confidence (L). N / Shift+N jump to the next / previous one in the whole book; Ctrl+U lists them all.");
                let mut pct = me.settings.conf_limit * 100.0;
                if ui.add(egui::DragValue::new(&mut pct).range(5.0..=100.0).speed(1.0).suffix(" %")).changed() {
                    me.settings.conf_limit = pct / 100.0;
                    me.settings.save();
                }
                if ui.small_button("List…").on_hover_text("Every line of the book by confidence, searchable (Ctrl+U)").clicked() {
                    me.open_unsure();
                }
            }
            ui.separator();
            ui.label("Size");
            ui.spacing_mut().slider_width = 70.0;
            if ui.add(egui::Slider::new(&mut me.settings.check_zoom, 0.3..=5.0).logarithmic(true).show_value(false)).on_hover_text("Ctrl+wheel, + and − also change it. Long lines wrap at safe gaps between character boxes.").changed() {
                me.settings.save();
            }
            if !me.check_ruby {
                if ui.checkbox(&mut me.settings.grid_chars, "Square grid").on_hover_text("Fit full character squares between the first and last useful spotted characters, including after text corrections. Punctuation and 一 cannot pull the endpoints out of place, and keep their proper positions inside the grid.").changed() {
                    me.settings.save();
                }
                ui.separator();
                if ui.button("✓ Whole page is correct").on_hover_text("Mark every line on this page as checked").clicked() {
                    if let Some(p) = me.page_mut() {
                        for l in p.lines.iter_mut().filter(|l| l.kind.in_book()) {
                            l.verified = true;
                        }
                        p.status = PageStatus::Checked;
                    }
                    me.changed();
                }
                let key = me.key_label("confirm_next");
                ui.label(RichText::new(if key.is_empty() { "Check & next · arrows move".to_string() } else { format!("{key} = check & next · arrows move") }).small().color(MUTED));
            } else {
                ui.separator();
                if ui.button("✓ All ruby correct").on_hover_text("Mark every reading on this page as checked").clicked() {
                    me.confirm_all_ruby();
                }
                if ui.button("Link loose readings").on_hover_text("Bulk-link every furigana box on this page to the line beside it. No OCR, detection or tightening; existing ruby is kept.").clicked() {
                    me.link_ruby_bulk(false);
                }
                if ui.button("Split all per kanji").on_hover_text("Every reading on this page that the scan or the rest of the book explains gets one part per kanji; whole-word readings are kept").clicked() {
                    me.split_ruby_auto(false);
                }
                let enter = me.key_label("confirm_next");
                let per = me.key_label("ruby_per_kanji");
                let whole = me.key_label("ruby_whole");
                let edit = me.key_label("edit_line");
                ui.label(RichText::new(format!("{enter} = correct & next · {per} per kanji · {whole} whole word · {edit} edit")).small().color(MUTED));
            }
        });
        self.bulk_report_bar(ui);
        let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        // Ctrl+wheel (or a pinch) zooms; keyboard zoom uses the configurable command map.
        let hovered = ui.rect_contains_pointer(area);
        let zd = ui.input(|i| if hovered { i.zoom_delta() } else { 1.0 });
        if (zd - 1.0).abs() > 1e-4 {
            self.settings.check_zoom = (self.settings.check_zoom * zd).clamp(0.3, 5.0);
        }
        if self.check_ruby {
            self.check_ruby_cards(ui, area, items);
        } else {
            self.check_lines(ui, area, total);
        }
        // Check/ruby layouts have now followed the selection in their own virtual lists.
        self.reveal_selection = false;
    }

    fn check_lines(&mut self, ui: &mut Ui, area: Rect, total: usize) {
        let ctx = ui.ctx().clone();
        let resp = ui.allocate_rect(area, Sense::click());
        let painter = ui.painter_at(area);
        let Some(page) = self.page() else { return };
        if page.status == PageStatus::New {
            painter.text(area.center(), Align2::CENTER_CENTER, "This page has not been read yet.\nPress ▶ Read this page above.", FontId::proportional(17.0), MUTED);
            return;
        }
        let ids = self.nav_ids();
        let lines: Vec<Line> = ids.iter().filter_map(|id| page.lines.iter().find(|l| l.id == *id).cloned()).collect();
        if lines.is_empty() {
            let msg = if total > 0 { "Every line on this page is checked ✓" } else { "No text lines on this page." };
            painter.text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(17.0), MUTED);
            return;
        }
        let em = if self.settings.grid_chars { page_em(page) } else { None };
        // cards follow the page: columns right to left when its text is vertical, rows top
        // to bottom when horizontal; each line is drawn the way it runs on the scan
        let flow_v = self.pr.page_vertical(page);
        let mut thick: Vec<f32> = lines.iter().map(|l| l.thickness()).collect();
        thick.sort_by(|a, b| a.total_cmp(b));
        let med = thick[thick.len() / 2].max(4.0);
        let s = 54.0 * self.settings.check_zoom / med;
        let font = book_font(20.0);
        let room = |l: &Line| {
            if l.vertical {
                (area.height() - 58.0).max(80.0)
            } else if flow_v {
                (area.width() * 0.72 - 52.0).max(120.0)
            } else {
                (area.width() - 60.0).max(80.0)
            }
        };
        let layouts: Vec<LineLayout> = lines.iter().map(|l| LineLayout::new(l, em, s, room(l))).collect();
        let cards: Vec<Vec2> = lines.iter().zip(&layouts).map(|(l, lay)| if l.vertical { Vec2::new(lay.across() + 10.0, lay.along() + 46.0) } else { Vec2::new(lay.along() + 48.0, lay.across() + 10.0) }).collect();
        let sel_k = self.sel.and_then(|id| lines.iter().position(|l| l.id == id)).unwrap_or(0);
        // as many lines as fit, keeping the selected one in view
        let group = |k: usize| if flow_v { cards[k].x } else { cards[k].y } + 8.0;
        let room_across = if flow_v { area.width() - 16.0 } else { area.height() - 30.0 };
        let mut first = self.check_first.min(lines.len() - 1);
        if sel_k < first {
            first = sel_k;
        }
        while first < sel_k && (first..=sel_k).map(group).sum::<f32>() > room_across {
            first += 1;
        }
        self.check_first = first;
        let mut cursor = if flow_v { area.right() - 8.0 } else { area.top() + 8.0 };
        let (mut clicked, mut double, mut shown) = (None, false, 0);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        for k in first..lines.len() {
            let (l, lay, c) = (&lines[k], &layouts[k], cards[k]);
            let frame = if flow_v { Rect::from_min_size(Pos2::new(cursor - c.x, area.top() + 6.0), c) } else { Rect::from_min_size(Pos2::new(area.left() + 6.0, cursor), c) };
            if shown > 0 && ((flow_v && frame.left() < area.left()) || (!flow_v && frame.bottom() > area.bottom() - 18.0)) {
                break;
            }
            shown += 1;
            let sel = Some(l.id) == self.sel;
            painter.rect_filled(frame, 6.0, if sel { BG3 } else { Color32::from_rgb(34, 36, 42) });
            if sel {
                painter.rect_stroke(frame, 6.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
            } else if self.multi.contains(&l.id) {
                painter.rect_stroke(frame, 6.0, Stroke::new(2.0, Color32::from_rgb(90, 220, 255)), StrokeKind::Inside);
            } else if l.verified {
                painter.rect_stroke(frame, 6.0, Stroke::new(1.0, OK.gamma_multiply(0.6)), StrokeKind::Inside);
            }
            let (mark, mc) = if l.verified {
                ("✓", OK)
            } else if l.min_conf() < self.low_limit() {
                ("?", BAD)
            } else {
                ("•", MUTED)
            };
            let (mark_at, tag_at, para_at, at) = if l.vertical {
                (Pos2::new(frame.center().x, frame.top() + 12.0), Pos2::new(frame.center().x, frame.top() + 26.0), Pos2::new(frame.right() - 8.0, frame.top() + 12.0), Pos2::new(frame.right() - 6.0, frame.top() + 40.0))
            } else {
                let cy = frame.top() + lay.w_img * 0.5 + 5.0;
                (Pos2::new(frame.left() + 12.0, cy), Pos2::new(frame.left() + 28.0, cy), Pos2::new(frame.left() + 12.0, frame.top() + 8.0), Pos2::new(frame.left() + 42.0, frame.top() + 5.0))
            };
            painter.text(mark_at, Align2::CENTER_CENTER, mark, FontId::proportional(14.0), mc);
            if l.kind != LineKind::Body {
                painter.text(tag_at, Align2::CENTER_CENTER, l.kind.short(), FontId::proportional(11.0), rgb(l.kind.color()));
            }
            if l.new_paragraph == Some(true) || l.blank_before {
                painter.text(para_at, Align2::CENTER_CENTER, if l.blank_before { "⁂" } else { "¶" }, FontId::proportional(12.0), ACCENT);
            }
            self.draw_line_columns(&ctx, &painter, l, lay, 0..lay.segs.len(), at, l.vertical, &font);
            if pointer.is_some_and(|p| frame.contains(p)) {
                if resp.clicked() {
                    clicked = Some(l.id);
                }
                if resp.double_clicked() {
                    double = true;
                }
            }
            cursor = if flow_v { frame.left() - 8.0 } else { frame.bottom() + 8.0 };
        }
        if let Some(id) = clicked {
            if ui.input(|i| i.modifiers.command) {
                self.toggle_multi(id);
            } else {
                self.multi.clear();
                self.sel = Some(id);
            }
        }
        if double {
            self.focus_editor = true;
        }
        let back = if flow_v { "← more" } else { "↓ more" };
        let more = format!("lines {}–{} of {}{}", first + 1, first + shown, lines.len(), if first + shown < lines.len() { format!("  ·  {back}") } else { String::new() });
        painter.text(area.left_bottom() + Vec2::new(12.0, -6.0), Align2::LEFT_BOTTOM, more, FontId::proportional(12.0), MUTED);
    }

    // ------------------------------------------------------------ ruby check

    fn ruby_item_list(&self, items: Vec<RubyItem>) -> Vec<RubyItem> {
        items.into_iter().filter(|i| !self.only_unchecked || !i.checked || Some(i.key()) == self.ruby_sel).collect()
    }

    /// Change the reading of the ruby group starting at character `a` of a line.
    pub fn set_group_reading(&mut self, line_id: u64, a: usize, reading: String) {
        let cur = self.cur;
        if let Some(l) = self.pr.pages.get_mut(cur).and_then(|p| p.lines.iter_mut().find(|l| l.id == line_id)) {
            let mut an = Annotated::parse(&l.text);
            if let Some(g) = an.ruby.iter_mut().find(|g| g.0 == a) {
                if g.2 == reading {
                    return;
                }
                g.2 = reading;
            }
            l.text = an.render();
            self.changed();
        }
    }

    fn confirm_ruby(&mut self, it: &RubyItem) {
        let cur = self.cur;
        let reading = self.page().and_then(|p| p.lines.iter().find(|l| l.id == it.line_id)).map(|l| Annotated::parse(&l.text)).and_then(|an| an.ruby.iter().find(|g| g.0 == it.a).map(|g| g.2.clone()));
        if let Some(l) = self.pr.pages.get_mut(cur).and_then(|p| p.lines.iter_mut().find(|l| l.id == it.line_id)) {
            if it.loose() {
                l.verified = true;
            } else if let Some(r) = reading {
                l.ruby_ok.retain(|(s, _)| *s != it.a);
                l.ruby_ok.push((it.a, r));
            }
        }
        self.changed();
    }

    fn confirm_all_ruby(&mut self) {
        let items = self.page().map(ruby_items).unwrap_or_default();
        for it in &items {
            self.confirm_ruby(it);
        }
        self.notify(format!("{} reading(s) marked correct", items.len()));
    }

    fn remove_ruby(&mut self, it: &RubyItem) {
        self.snapshot();
        let cur = self.cur;
        if let Some(p) = self.pr.pages.get_mut(cur) {
            if it.loose() {
                p.lines.retain(|l| l.id != it.line_id);
            } else if let Some(l) = p.lines.iter_mut().find(|l| l.id == it.line_id) {
                let mut an = Annotated::parse(&l.text);
                an.ruby.retain(|g| g.0 != it.a);
                l.text = an.render();
                l.ruby_ok.retain(|(s, _)| *s != it.a);
            }
        }
        self.changed();
    }

    /// One reading per kanji: from where the furigana sit on the scan, else a kana-aware guess.
    pub fn ruby_per_kanji(&mut self, it: &RubyItem) {
        if it.loose() || it.base.len() < 2 {
            self.warn("Only a reading over two or more characters can be shared out per character.");
            return;
        }
        let flat: String = it.reading.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect();
        let table = crate::monoruby::learned(&self.pr);
        let dict = self.dict.clone();
        let parts = self.page().and_then(|p| {
            let li = p.lines.iter().position(|l| l.id == it.line_id)?;
            crate::monoruby::best_split(&p.lines, li, it.a, it.b, &flat, &table, &dict)
        });
        let (parts, how) = match parts {
            Some((p, crate::monoruby::How::Dictionary)) => (p, "from the kanji's dictionary readings"),
            Some((p, crate::monoruby::How::Position)) => (p, "from where the furigana sit on the scan"),
            Some((p, crate::monoruby::How::Book)) => (p, "from readings elsewhere in the book — check it"),
            None => match crate::tools::guess_parts(&flat, it.base.len()) {
                Some(p) => (p, "guessed — check it"),
                None => {
                    self.warn("The reading is shorter than the word: give each character its reading by hand.");
                    return;
                }
            },
        };
        self.snapshot();
        self.set_group_reading(it.line_id, it.a, parts.join("・"));
        self.notify(format!("One reading per character ({how})"));
    }

    pub fn ruby_whole(&mut self, it: &RubyItem) {
        if it.loose() {
            return;
        }
        let flat: String = it.reading.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect();
        self.snapshot();
        self.set_group_reading(it.line_id, it.a, flat);
    }

    fn check_ruby_cards(&mut self, ui: &mut Ui, area: Rect, items: Vec<RubyItem>) {
        let ctx = ui.ctx().clone();
        let page_new = self.page().map(|p| p.status == PageStatus::New).unwrap_or(true);
        if page_new {
            ui.painter_at(area).text(area.center(), Align2::CENTER_CENTER, "This page has not been read yet.\nPress ▶ Read this page above.", FontId::proportional(17.0), MUTED);
            return;
        }
        let all = items.len();
        let items = self.ruby_item_list(items);
        if items.is_empty() {
            let msg = if all > 0 {
                "Every reading on this page is checked ✓".to_string()
            } else {
                format!("No ruby on this page.\nAdd some in the line editor ({}) or with Infer ruby in the Page view.", self.key_label("add_ruby"))
            };
            ui.painter_at(area).text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(16.0), MUTED);
            return;
        }
        let mut k = self.ruby_sel.and_then(|s| items.iter().position(|i| i.key() == s));
        if k.is_none() {
            k = Some(items.iter().position(|i| !i.checked).unwrap_or(0));
            self.ruby_sel = Some(items[k.unwrap()].key());
            self.sel = Some(items[k.unwrap()].line_id);
        }
        let mut k = k.unwrap();
        // keys
        let mut scroll_to = false;
        let typing = ctx.egui_wants_keyboard_input() || self.modal_open();
        if !typing && self.ruby.is_none() {
            let specs = crate::keys::commands();
            let shortcut = |id: &str| specs.iter().find(|c| c.id == id).and_then(|c| crate::keys::command_shortcut(&self.settings, c));
            let confirm_shortcut = shortcut("confirm_next");
            let delete_shortcut = shortcut("delete_selection");
            let edit_shortcut = shortcut("edit_line");
            let (next, prev, enter, del, f2) = ui.input_mut(|i| {
                let n = i.consume_key(egui::Modifiers::NONE, Key::ArrowRight) | i.consume_key(egui::Modifiers::NONE, Key::ArrowDown);
                let p = i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft) | i.consume_key(egui::Modifiers::NONE, Key::ArrowUp);
                (
                    n,
                    p,
                    confirm_shortcut.is_some_and(|s| s.consume(i)),
                    delete_shortcut.is_some_and(|s| s.consume(i)),
                    edit_shortcut.is_some_and(|s| s.consume(i)),
                )
            });
            let it = items[k].clone();
            if enter {
                self.confirm_ruby(&it);
                let after = (k + 1..items.len()).chain(0..k).find(|&j| !items[j].checked).unwrap_or((k + 1).min(items.len() - 1));
                k = after;
                scroll_to = true;
            } else if next {
                k = (k + 1).min(items.len() - 1);
                scroll_to = true;
            } else if prev {
                k = k.saturating_sub(1);
                scroll_to = true;
            }
            if del {
                self.remove_ruby(&it);
                return;
            }
            if f2 {
                ctx.memory_mut(|mem| mem.request_focus(egui::Id::unique(("rpart", it.line_id, it.a, 0usize))));
            }
            self.ruby_sel = Some(items[k].key());
            self.sel = Some(items[k].line_id);
        }
        // fresh state after any key
        let items = self.page().map(ruby_items).map(|v| self.ruby_item_list(v)).unwrap_or_default();
        let sel_key = self.ruby_sel;
        let zoom = self.settings.check_zoom;
        let font = book_font(20.0);
        let mut action: Option<(RubyItem, &'static str)> = None;
        let mut new_reading: Option<(RubyItem, String)> = None;
        let mut pick: Option<(u64, usize)> = None;
        let mut field_focused = false;
        let Some(si) = items.iter().position(|i| Some(i.key()) == sel_key) else { return };
        let it = items[si].clone();
        // the selected reading, large, on the left; every reading of the page listed on the right
        let list_w = 210.0_f32.min(area.width() * 0.35);
        let focus = Rect::from_min_max(area.min + Vec2::new(4.0, 4.0), Pos2::new(area.right() - list_w - 8.0, area.bottom() - 4.0));
        let list = Rect::from_min_max(Pos2::new(area.right() - list_w - 2.0, area.top() + 4.0), area.max - Vec2::new(2.0, 4.0));
        let mut fui = ui.new_child(egui::UiBuilder::new().max_rect(focus));
        egui::Frame::new().fill(BG3).stroke(Stroke::new(2.0, ACCENT)).corner_radius(6.0).inner_margin(egui::Margin::same(8)).show(&mut fui, |ui| {
            ui.set_width(focus.width() - 20.0);
            ui.horizontal(|ui| {
                if ui.small_button("◀").on_hover_text("Previous reading (← or ↑)").clicked() && si > 0 {
                    pick = Some(items[si - 1].key());
                }
                ui.label(RichText::new(format!("Reading {} of {}", si + 1, items.len())).strong());
                if ui.small_button("▶").on_hover_text("Next reading (→ or ↓)").clicked() && si + 1 < items.len() {
                    pick = Some(items[si + 1].key());
                }
                let (mark, mc) = if it.checked { ("✓ checked", OK) } else if it.loose() { ("! furigana not on a line", WARN) } else { ("not checked yet", MUTED) };
                ui.label(RichText::new(mark).color(mc).small());
            });
            ui.add_space(4.0);
            // as large as the panel allows
            let room_h = (focus.height() - 190.0).max(80.0);
            let room_w = (focus.width() * 0.55).max(80.0);
            let s0 = (220.0 * zoom / it.thick).clamp(0.05, 8.0);
            let s = s0.min(room_h / it.region.h().max(1.0)).min(room_w / it.region.w().max(1.0));
            let tex = self.region_texture(&ctx, (1u64 << 62) | (it.line_id << 16) | (it.a.min(0xffff) as u64), it.region, s);
            let img_size = Vec2::new(it.region.w() * s, it.region.h() * s);
            let size = (it.em * s * 0.9).clamp(14.0, 110.0);
            let nb = it.base.len().max(1) as f32;
            let sample = if it.loose() {
                if it.vertical { Vec2::new(size * 1.4, img_size.y.max(size)) } else { Vec2::new(img_size.x.max(size), size * 1.4) }
            } else if it.vertical {
                Vec2::new(size * 1.85, nb * size * 1.08)
            } else {
                Vec2::new(nb * size * 1.08, size * 1.75)
            };
            let gap = 24.0;
            let pair = if it.vertical { Vec2::new(img_size.x + gap + sample.x, img_size.y.max(sample.y)) } else { Vec2::new(img_size.x.max(sample.x), img_size.y + gap + sample.y) };
            let (pr, _) = ui.allocate_exact_size(pair, Sense::hover());
            let img_rect = if it.vertical { Rect::from_min_size(Pos2::new(pr.right() - img_size.x, pr.top()), img_size) } else { Rect::from_min_size(Pos2::new(pr.left() + (pair.x - img_size.x) * 0.5, pr.top()), img_size) };
            match &tex {
                Some(t) => {
                    ui.painter().image(t.id(), img_rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    ui.painter().rect_filled(img_rect, 2.0, BG2);
                }
            }
            let at = if it.vertical { Pos2::new(pr.left(), pr.top() + (pair.y - sample.y) * 0.5) } else { Pos2::new(pr.left() + (pair.x - sample.x) * 0.5, img_rect.bottom() + gap) };
            draw_ruby_sample(ui.painter(), at, &it.base, &it.reading, it.vertical, size, &font, Color32::from_rgb(235, 235, 235));
            ui.add_space(6.0);
            // what "Per kanji" would do, and why, before pressing it
            if !it.loose() && it.base.len() >= 2 && reading_parts(&it.reading, it.base.len()).is_none() {
                let flat: String = it.reading.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect();
                let table = crate::monoruby::learned(&self.pr);
                let dict = self.dict.clone();
                let guess = self.page().and_then(|p| {
                    let li = p.lines.iter().position(|l| l.id == it.line_id)?;
                    Some(crate::monoruby::best_split(&p.lines, li, it.a, it.b, &flat, &table, &dict))
                });
                let base: String = it.base.iter().collect();
                let per_key = self.key_label("ruby_per_kanji");
                let msg = match guess.flatten() {
                    Some((parts, how)) => {
                        let shown: String = it.base.iter().zip(&parts).map(|(c, p)| format!("{c}《{p}》")).collect();
                        let why = match how {
                            crate::monoruby::How::Dictionary => "each kanji's dictionary readings fit only this way",
                            crate::monoruby::How::Position => "each kana sits clearly beside its kanji on the scan",
                            crate::monoruby::How::Book => "from readings elsewhere in the book — check it",
                        };
                        format!("Per kanji ({per_key}) would give {shown}: {why}")
                    }
                    None if crate::monoruby::is_jukujikun(&base) => format!("{base} is read as a whole word: kept whole"),
                    None if dict.is_empty() => format!("Per kanji ({per_key}): no evidence to split it — add a kanji dictionary in Settings"),
                    None => format!("Per kanji ({per_key}): the dictionaries and the scan don't show how it splits (or it's read as a whole)"),
                };
                ui.label(RichText::new(msg).small().color(MUTED));
            }
            field_focused |= ruby_editor(ui, &it, &mut action, &mut new_reading, &self.settings);
        });
        // the list
        let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(list));
        let last_id = egui::Id::unique("ruby-list-last");
        let last: Option<(u64, usize)> = ui.data(|d| d.get_temp(last_id));
        let moved = last != Some(it.key()) || scroll_to;
        ui.data_mut(|d| d.insert_temp(last_id, it.key()));
        egui::Frame::new().fill(BG2).corner_radius(6.0).inner_margin(egui::Margin::same(4)).show(&mut lui, |ui| {
            ui.set_min_size(list.size() - Vec2::splat(8.0));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (k, x) in items.iter().enumerate() {
                    let (mark, mc) = if x.checked { ("✓", OK) } else if x.loose() { ("!", WARN) } else { ("•", MUTED) };
                    let full = if x.loose() { format!("《{}》", x.reading) } else { format!("{}《{}》", x.base.iter().collect::<String>(), x.reading) };
                    let max = ((list_w - 40.0) / 15.0) as usize;
                    let label = if full.chars().count() > max { format!("{}…", full.chars().take(max.saturating_sub(1)).collect::<String>()) } else { full.clone() };
                    let r = ui.horizontal(|ui| {
                        ui.label(RichText::new(mark).color(mc));
                        ui.selectable_label(k == si, RichText::new(label).size(15.0))
                    });
                    let r2 = r.inner.on_hover_text(full);
                    if r2.clicked() {
                        pick = Some(x.key());
                    }
                    let r = egui::InnerResponse { inner: r2, response: r.response };
                    if k == si && moved {
                        r.inner.scroll_to_me(Some(egui::Align::Center));
                    }
                }
            });
        });
        if let Some(key) = pick {
            self.ruby_sel = Some(key);
            self.sel = Some(key.0);
        }
        if let Some((it, r)) = new_reading {
            self.set_group_reading(it.line_id, it.a, r);
        }
        // The configured confirm key in a reading box: correct & next.
        let confirm_shortcut = crate::keys::commands().iter().find(|c| c.id == "confirm_next").and_then(|c| crate::keys::command_shortcut(&self.settings, c));
        if field_focused && ui.input_mut(|i| confirm_shortcut.is_some_and(|s| s.consume(i))) {
            action = items.iter().find(|i| Some(i.key()) == sel_key).map(|i| (i.clone(), "ok"));
            ctx.memory_mut(|m| {
                if let Some(f) = m.focused() {
                    m.surrender_focus(f);
                }
            });
        }
        if let Some((it, what)) = action {
            match what {
                "ok" => {
                    self.confirm_ruby(&it);
                    let k = items.iter().position(|i| i.key() == it.key()).unwrap_or(0);
                    if let Some(j) = (k + 1..items.len()).chain(0..k).find(|&j| !items[j].checked && items[j].key() != it.key()) {
                        self.ruby_sel = Some(items[j].key());
                        self.sel = Some(items[j].line_id);
                    }
                }
                "per" => self.ruby_per_kanji(&it),
                "whole" => self.ruby_whole(&it),
                "range" => self.open_ruby_range(it.line_id, it.a, it.b, it.reading.clone()),
                "remove" => self.remove_ruby(&it),
                "link" => {
                    self.snapshot();
                    let n = self.page_mut().map(|p| crate::ocr::attach_ruby(&mut p.lines)).unwrap_or(0);
                    self.changed();
                    if n == 0 {
                        self.warn("No line beside this furigana box could take its reading (fix its text or box first).");
                    } else {
                        self.notify(format!("Linked {n} reading(s)"));
                    }
                }
                "body" => {
                    self.sel = Some(it.line_id);
                    self.set_kind(LineKind::Body);
                }
                _ => {}
            }
        }
        let _ = k;
    }
}

/// The selected ruby card's controls. Returns whether one of its text boxes has the focus.
fn ruby_editor(ui: &mut Ui, it: &RubyItem, action: &mut Option<(RubyItem, &'static str)>, new_reading: &mut Option<(RubyItem, String)>, settings: &AppSettings) -> bool {
    let mut focused = false;
    let key = |id: &str| crate::keys::commands().iter().find(|c| c.id == id).and_then(|c| crate::keys::command_shortcut(settings, c)).map(|s| s.label()).unwrap_or_default();
    if it.loose() {
        ui.label(RichText::new("This furigana box isn't attached to the line beside it.").small().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("Link to the line").on_hover_text("Put its reading over the kanji beside it").clicked() {
                *action = Some((it.clone(), "link"));
            }
            if ui.small_button("It's body text").clicked() {
                *action = Some((it.clone(), "body"));
            }
            if ui.small_button("Remove box").clicked() {
                *action = Some((it.clone(), "remove"));
            }
            if ui.small_button(RichText::new("✓ Fine").strong()).clicked() {
                *action = Some((it.clone(), "ok"));
            }
        });
        return false;
    }
    let n = it.base.len();
    let parts = reading_parts(&it.reading, n);
    let per = parts.is_some();
    egui::Grid::new(("rgrid", it.line_id, it.a)).num_columns(2).spacing([4.0, 2.0]).show(ui, |ui| {
        // what is being typed stays here until every box has something in it, so a box
        // can be emptied and typed again
        let buf_id = egui::Id::unique(("rbuf", it.line_id, it.a, it.reading.clone()));
        if per || n == 1 {
            let mut ps: Vec<String> = ui.data(|d| d.get_temp::<Vec<String>>(buf_id)).unwrap_or_else(|| parts.clone().unwrap_or_else(|| vec![it.reading.clone()]));
            ps.resize(n.max(1), String::new());
            let mut changed = false;
            for (i, c) in it.base.iter().enumerate() {
                ui.label(RichText::new(c.to_string()).size(20.0).strong());
                let r = ui.add(egui::TextEdit::singleline(&mut ps[i]).id(egui::Id::unique(("rpart", it.line_id, it.a, i))).desired_width(86.0).font(FontId::proportional(17.0)));
                focused |= r.has_focus();
                changed |= r.changed();
                ui.end_row();
            }
            if changed {
                if ps.iter().all(|p| !p.trim().is_empty()) {
                    let joined = ps.iter().map(|p| p.trim().to_string()).collect::<Vec<_>>().join("・");
                    *new_reading = Some((it.clone(), joined));
                }
                ui.data_mut(|d| d.insert_temp(buf_id, ps));
            }
        } else {
            let mut r: String = ui.data(|d| d.get_temp::<String>(buf_id)).unwrap_or_else(|| it.reading.clone());
            ui.label(RichText::new(it.base.iter().collect::<String>()).size(20.0).strong());
            let resp = ui.add(egui::TextEdit::singleline(&mut r).id(egui::Id::unique(("rpart", it.line_id, it.a, 0usize))).desired_width(120.0).font(FontId::proportional(17.0)));
            focused |= resp.has_focus();
            if resp.changed() {
                if !r.trim().is_empty() {
                    *new_reading = Some((it.clone(), r.trim().to_string()));
                }
                ui.data_mut(|d| d.insert_temp(buf_id, r));
            }
            ui.end_row();
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
        if n >= 2 {
            if per {
                if ui.small_button(format!("One reading ({})", key("ruby_whole"))).on_hover_text("One reading over the whole word (熟字訓: 今日《きょう》)").clicked() {
                    *action = Some((it.clone(), "whole"));
                }
            } else if ui.small_button(format!("Per kanji ({})", key("ruby_per_kanji"))).on_hover_text("Give each character its own part of the reading, placed from where the furigana sit on the scan").clicked() {
                *action = Some((it.clone(), "per"));
            }
        }
        if ui.small_button("Range…").on_hover_text(format!("Change which characters the reading covers ({})", key("add_ruby"))).clicked() {
            *action = Some((it.clone(), "range"));
        }
        if ui.small_button("Remove").on_hover_text("No ruby here (Delete)").clicked() {
            *action = Some((it.clone(), "remove"));
        }
        if ui.small_button(RichText::new("✓ Correct").strong()).on_hover_text("Enter").clicked() {
            *action = Some((it.clone(), "ok"));
        }
    });
    focused
}
