//! The selected line's editor: its picture beside what was read, the text with ruby and
//! emphasis, the reader's other guesses for unsure characters, and paragraph settings.

use crate::app::*;
use crate::model::*;
use crate::views::{conf_color, LineLayout};
use crate::vtext::book_font;
use eframe::egui::{self, Color32, FontId, Key, Pos2, RichText, Sense, Ui, Vec2};

impl App {
    pub fn line_editor(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(line) = self.sel_line().cloned() else {
            ui.add_space(10.0);
            ui.heading("Checking a line");
            ui.label(RichText::new("Pick a line on the page or in the Check view. Its picture appears here beside what was read: fix the text, add ruby, then press Enter to mark it correct and move to the next line.").color(MUTED));
            ui.add_space(8.0);
            ui.label(RichText::new("Red characters are the ones the reader was unsure about: click one to see its other guesses.").color(MUTED));
            return;
        };
        let ids = self.nav_ids();
        let k = ids.iter().position(|&i| i == line.id).map(|k| k + 1).unwrap_or(0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Line {k} of {}", ids.len())).strong().size(14.0));
            if !line.verified && line.min_conf() < 1.0 {
                ui.label(RichText::new(format!("({:.0}% min)", line.min_conf() * 100.0)).small().color(conf_color(line.min_conf())));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut kind = line.kind;
                egui::ComboBox::from_id_salt("kind").width(115.0).selected_text(kind.label()).show_ui(ui, |ui| {
                    for (i, kk) in LineKind::ALL.iter().enumerate() {
                        ui.selectable_value(&mut kind, *kk, format!("{}  {}", i + 1, kk.label()));
                    }
                });
                if kind != line.kind {
                    self.set_kind(kind);
                }
            });
        });
        // the text itself
        let id = egui::Id::new(("line-text", line.id));
        let mut text = line.text.clone();
        let out = egui::TextEdit::multiline(&mut text)
            .id(id)
            .font(FontId::new(self.settings.editor_font, egui::FontFamily::Proportional))
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .return_key(Some(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter)))
            .show(ui);
        let resp = out.response.response.clone();
        if self.focus_editor {
            resp.request_focus();
            self.focus_editor = false;
        }
        if let Some(cr) = out.cursor_range {
            let (a, b) = (cr.primary.index.min(cr.secondary.index), cr.primary.index.max(cr.secondary.index));
            self.edit_sel = Some((line.id, a.into(), b.into()));
        }
        if text != line.text {
            if let Some(l) = self.sel_line_mut() {
                l.text = text.replace('\n', "");
            }
            self.changed();
        }
        let focused = resp.has_focus();
        let (enter, ctrl_r, ctrl_e, esc, ctrl_k) = ui.input_mut(|i| {
            (
                focused && i.consume_key(egui::Modifiers::NONE, Key::Enter),
                !(self.mode == Mode::Check && self.check_ruby) && i.consume_key(egui::Modifiers::COMMAND, Key::R),
                i.consume_key(egui::Modifiers::COMMAND, Key::E),
                focused && i.consume_key(egui::Modifiers::NONE, Key::Escape),
                i.consume_key(egui::Modifiers::COMMAND, Key::K),
            )
        });
        if ctrl_k {
            self.split_at_text_cursor();
            return;
        }
        if esc {
            resp.surrender_focus();
        }
        if enter {
            self.confirm_and_next();
            self.focus_editor = true;
        }
        if ctrl_r {
            self.open_ruby();
        }
        if ctrl_e {
            self.wrap_emphasis();
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.5);
            let checked = line.verified;
            let label = if checked { "✓ Checked" } else { "✓ Correct (Enter)" };
            if ui.add(egui::Button::new(RichText::new(label).strong()).fill(if checked { OK.gamma_multiply(0.5) } else { ACCENT.gamma_multiply(0.7) })).clicked() {
                if checked {
                    if let Some(l) = self.sel_line_mut() {
                        l.verified = false;
                    }
                    self.changed();
                } else {
                    self.confirm_and_next();
                }
            }
            if ui.button("ルビ Ruby (Ctrl+R)").on_hover_text("Select the kanji in the text above, then type their reading").clicked() {
                self.open_ruby();
            }
            if ui.button("傍点 (Ctrl+E)").on_hover_text("Emphasis dots on the selected characters").clicked() {
                self.wrap_emphasis();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.5, 3.0);
            ui.spacing_mut().button_padding = Vec2::new(4.5, 1.5);
            ui.label(RichText::new("Box:").small().color(MUTED));
            if ui.small_button("Tighten (T)").on_hover_text("Shrink this box tightly around its ink and CharSpot character boxes (never expands)").clicked() {
                self.tighten_selected_box(&ctx);
            }
            if ui.small_button("Tighten all").on_hover_text("Bulk-tighten all boxes on this page and shrink line boxes past touching ruby boxes (Shift+T)").clicked() {
                self.tighten_page_boxes(&ctx);
            }
            if ui.small_button("Infer ruby (R)").on_hover_text("Infer furigana boxes on this page, tighten them, and link their readings").clicked() {
                self.infer_ruby_page(&ctx);
            }
            if ui.small_button("Expand (E)").on_hover_text("Expand this box on all 4 sides").clicked() {
                self.expand_selected_box(8.0);
            }
            if ui.small_button("Shrink ([)").on_hover_text("Shrink this box on all 4 sides").clicked() {
                self.expand_selected_box(-8.0);
            }
            if ui.small_button("Same width (U)").on_hover_text("Set this box's thickness to match the page's body lines").clicked() {
                self.uniform_thickness_selected();
            }
            if ui.small_button("Read again").on_hover_text("Read this box again with the model").clicked() {
                self.reread_lines(&[line.id]);
            }
            if ui.small_button("⇔ Join next").on_hover_text("Join with the next line (for a line the detector cut in two)").clicked() {
                self.join_next();
            }
            if ui.small_button("✂ Cut at cursor").on_hover_text("Split this box in two where the text cursor is (Ctrl+K): the text and ruby go with their half").clicked() {
                self.split_at_text_cursor();
            }
            if ui.small_button("✂ Cut at gaps").on_hover_text("Split this box wherever its characters leave a wide gap (G)").clicked() {
                self.split_selected_at_gaps();
            }
            let on = self.split_tool;
            if ui.selectable_label(on, "✂ Cutting tool").on_hover_text("Click on the page where to cut this box; Shift+click cuts it lengthwise (S)").clicked() {
                self.split_tool = !on;
                self.split_k = None;
                if self.split_tool {
                    self.mode = Mode::Page;
                }
            }
            if ui.small_button("Remove (Del)").on_hover_text("Delete this line box (Delete)").clicked() {
                self.delete_sel();
            }
            if line.kind == LineKind::Ruby {
                if ui.small_button("Link reading").on_hover_text("Put this furigana box's reading onto the kanji of the line beside it").clicked() {
                    self.snapshot();
                    let linked = self.page_mut().map(|p| crate::ocr::attach_ruby(&mut p.lines)).unwrap_or(0);
                    self.changed();
                    self.notify(format!("Linked {linked} ruby reading(s) to the parent line"));
                }
            }
        });
        // close-up: the line cut into columns big enough to read, fitted to the panel
        let em = if self.settings.grid_chars { self.page().and_then(crate::views::page_em) } else { None };
        let avail_w = ui.available_width();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Close-up size").small().color(MUTED));
            ui.spacing_mut().slider_width = 85.0;
            if ui.add(egui::Slider::new(&mut self.settings.closeup, 20.0..=160.0).show_value(false)).changed() {
                self.settings.save();
            }
            ui.label(RichText::new("Shift/Ctrl+←→↑↓ resize · Alt move").small().color(MUTED));
        });
        let win_h = ctx.content_rect().height();
        let room = if line.vertical { (win_h * 0.25).clamp(165.0, 260.0) } else { avail_w - 16.0 };
        let base_thick = line.thickness().max(em.unwrap_or(0.0) * 1.15).max(1.0);
        let mut s = self.settings.closeup / base_thick;
        let mut lay = LineLayout::new(&line, em, s, room);
        // On compact screens (e.g. 1366x768), if closeup is at or below default and columns would wrap
        // to a second row, scale down slightly so all segments fit side-by-side in 1 single row.
        if line.vertical && self.settings.closeup <= 34.0 {
            for _ in 0..8 {
                let per_r = (((avail_w - 12.0) / lay.col).floor() as usize).max(1);
                if lay.segs.len() <= per_r || lay.size <= 14.5 {
                    break;
                }
                s *= 0.88;
                lay = LineLayout::new(&line, em, s, room);
            }
        }
        let font = book_font(20.0);
        let n_segs = lay.segs.len();
        let per_row = if line.vertical { (((avail_w - 12.0) / lay.col).floor() as usize).max(1) } else { n_segs.max(1) };
        let rows = n_segs.div_ceil(per_row).max(1);
        let row_h = if line.vertical { lay.along() + 14.0 } else { lay.across() + 8.0 };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, rows as f32 * row_h + 6.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 6.0, BG2);
        for r in 0..rows {
            let segs = r * per_row..((r + 1) * per_row).min(n_segs);
            let at = if line.vertical { Pos2::new(rect.right() - 8.0, rect.top() + 5.0 + r as f32 * row_h) } else { Pos2::new(rect.left() + 6.0, rect.top() + 5.0) };
            self.draw_line_columns(&ctx, &painter, &line, &lay, segs, at, line.vertical, &font);
        }
        // what the reader saw, with its other guesses
        if line.plain() == line.ocr_text && !line.chars.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new("What the reader saw — click a character for other guesses").small().color(MUTED));
            let mut replace: Option<(usize, String)> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                ui.spacing_mut().button_padding = Vec2::new(3.5, 1.0);
                for (i, c) in line.chars.iter().enumerate() {
                    let label = RichText::new(&c.ch).size(16.0).color(conf_color(c.p));
                    let r = ui.menu_button(label, |ui| {
                        ui.label(RichText::new(format!("{} — {:.0}% sure", c.ch, c.p * 100.0)).strong());
                        for (alt, p) in &c.alts {
                            if ui.button(RichText::new(format!("{alt}    {:.0}%", p * 100.0)).size(18.0)).clicked() {
                                replace = Some((i, alt.clone()));
                                ui.close();
                            }
                        }
                        if c.alts.is_empty() {
                            ui.label(RichText::new("No other guess").color(MUTED));
                        }
                    });
                    r.response.on_hover_text(format!("{:.0}% sure", c.p * 100.0));
                }
            });
            if let Some((i, alt)) = replace {
                if let Some(l) = self.sel_line_mut() {
                    let mi = plain_to_markup_index(&l.text, i);
                    let mut cs: Vec<char> = l.text.chars().collect();
                    if mi < cs.len() {
                        cs.splice(mi..mi + 1, alt.chars());
                        l.text = cs.into_iter().collect();
                    }
                    l.chars[i].ch = alt;
                    l.chars[i].p = 1.0;
                    l.ocr_text = l.chars.iter().map(|c| c.ch.as_str()).collect();
                }
                self.changed();
            }
        }
        self.ruby_list(ui, &line);
        if line.kind == LineKind::Body {
            ui.add_space(3.0);
            ui.separator();
            let auto = self.page().map(|p| crate::structure::line_breaks(p, self.pr.page_vertical(p))).unwrap_or_default().into_iter().find(|b| b.0 == line.id).map(|b| b.1).unwrap_or(false);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("Paragraph (P):").small());
                let mut np = line.new_paragraph;
                ui.selectable_value(&mut np, None, format!("auto ({})", if auto { "new" } else { "cont." }));
                ui.selectable_value(&mut np, Some(true), "starts here");
                ui.selectable_value(&mut np, Some(false), "continues");
                if np != line.new_paragraph {
                    if let Some(l) = self.sel_line_mut() {
                        l.new_paragraph = np;
                    }
                    self.changed();
                }
            });
            let mut bb = line.blank_before;
            if ui.checkbox(&mut bb, "Empty line before (scene break)").changed() {
                if let Some(l) = self.sel_line_mut() {
                    l.blank_before = bb;
                }
                self.changed();
            }
        }
    }

    fn ruby_list(&mut self, ui: &mut Ui, line: &Line) {
        let an = Annotated::parse(&line.text);
        if an.ruby.is_empty() {
            return;
        }
        ui.add_space(3.0);
        ui.label(RichText::new("Ruby in this line").small().color(MUTED));
        let mut remove = None;
        let mut edit = None;
        let mut open = None;
        egui::Grid::new(("rubies", line.id)).num_columns(4).spacing([6.0, 3.0]).show(ui, |ui| {
            for (gi, (a, b, reading)) in an.ruby.iter().enumerate() {
                let base: String = an.chars[*a..*b].iter().collect();
                ui.label(RichText::new(&base).size(15.0));
                let mut r = reading.clone();
                if ui.add(egui::TextEdit::singleline(&mut r).desired_width(110.0)).changed() {
                    edit = Some((gi, r));
                }
                let per = reading_parts(reading, b - a).is_some();
                if ui.small_button(if per { "per char" } else { "edit…" }).on_hover_text("Change which characters it covers, or give each character its own reading").clicked() {
                    open = Some(gi);
                }
                if ui.small_button("×").on_hover_text("Remove this ruby").clicked() {
                    remove = Some(gi);
                }
                ui.end_row();
            }
        });
        if let Some(gi) = open {
            let (a, b, reading) = an.ruby[gi].clone();
            self.open_ruby_range(line.id, a, b, reading);
            return;
        }
        if edit.is_none() && remove.is_none() {
            return;
        }
        let mut an = an;
        if let Some((gi, r)) = edit {
            an.ruby[gi].2 = r;
        }
        if let Some(gi) = remove {
            an.ruby.remove(gi);
        }
        if let Some(l) = self.sel_line_mut() {
            l.text = an.render();
        }
        self.changed();
    }

    fn join_next(&mut self) {
        let Some(id) = self.sel else { return };
        let ids: Vec<u64> = self.page().map(|p| p.lines.iter().filter(|l| l.kind != LineKind::Ruby).map(|l| l.id).collect()).unwrap_or_default();
        let Some(k) = ids.iter().position(|&i| i == id) else { return };
        let Some(&next) = ids.get(k + 1) else { return };
        self.snapshot();
        let Some(p) = self.page_mut() else { return };
        let Some(nl) = p.lines.iter().find(|l| l.id == next).cloned() else { return };
        if let Some(l) = p.lines.iter_mut().find(|l| l.id == id) {
            l.bbox = l.bbox.union(&nl.bbox);
            l.text.push_str(&nl.text);
            l.ocr_text.push_str(&nl.ocr_text);
            l.chars.clear();
            l.verified = false;
        }
        p.lines.retain(|l| l.id != next);
        self.crops.clear();
        self.changed();
    }

    /// Ctrl+R: ruby for the selected characters, the ruby group under the cursor, or the
    /// kanji at the cursor.
    pub fn open_ruby(&mut self) {
        let Some(line) = self.sel_line().cloned() else { return };
        let an = Annotated::parse(&line.text);
        let n = an.chars.len();
        let (ma, mb) = match self.edit_sel {
            Some((id, a, b)) if id == line.id => (a, b),
            _ => (0, 0),
        };
        let (mut a, mut b) = (markup_to_plain_index(&line.text, ma).min(n), markup_to_plain_index(&line.text, mb).min(n));
        if b < a {
            std::mem::swap(&mut a, &mut b);
        }
        if a == b {
            if let Some(g) = an.ruby_at(a).or_else(|| a.checked_sub(1).and_then(|k| an.ruby_at(k))) {
                let (ra, rb, r) = an.ruby[g].clone();
                self.open_ruby_range(line.id, ra, rb, r);
                return;
            }
            // the kanji around the cursor, else the first kanji run
            let mut s = a;
            while s > 0 && is_kanji(an.chars[s - 1]) {
                s -= 1;
            }
            let mut e = a;
            while e < n && is_kanji(an.chars[e]) {
                e += 1;
            }
            if s == e {
                if let Some(f) = an.chars.iter().position(|c| is_kanji(*c)) {
                    s = f;
                    e = f;
                    while e < n && is_kanji(an.chars[e]) {
                        e += 1;
                    }
                }
            }
            a = s;
            b = e;
        }
        if a >= b {
            self.warn("Put the cursor on (or select) the characters that get ruby first.");
            return;
        }
        let reading = an.ruby.iter().find(|r| r.0 == a && r.1 == b).map(|r| r.2.clone()).unwrap_or_default();
        self.open_ruby_range(line.id, a, b, reading);
    }

    pub fn open_ruby_range(&mut self, line_id: u64, a: usize, b: usize, reading: String) {
        let parts = reading_parts(&reading, b - a);
        let per_char = parts.is_some();
        let mut ps = parts.unwrap_or_default();
        ps.resize(b - a, String::new());
        self.ruby = Some(RubyDialog { line_id, a, b, reading, parts: ps, per_char, just_opened: true });
    }

    pub fn wrap_emphasis(&mut self) {
        let Some((id, a, b)) = self.edit_sel else { return };
        if a >= b {
            self.warn("Select the characters to mark with emphasis dots first.");
            return;
        }
        if let Some(l) = self.sel_line_mut().filter(|l| l.id == id) {
            let s = char_slice(&l.text, a, b);
            l.text = format!("{}《《{}》》{}", char_slice(&l.text, 0, a), plain_text(&s), l.text.chars().skip(b).collect::<String>());
        }
        self.changed();
    }

    pub fn ruby_window(&mut self, ctx: &egui::Context) {
        let Some(line) = self.ruby.as_ref().and_then(|d| self.pr.pages.get(self.cur)?.lines.iter().find(|l| l.id == d.line_id).cloned()) else {
            self.ruby = None;
            return;
        };
        let an = Annotated::parse(&line.text);
        let n = an.chars.len();
        let Some(d) = self.ruby.as_mut() else { return };
        let (mut apply, mut remove, mut cancel) = (false, false, false);
        let old_span = (d.a, d.b);
        let default_x = (ctx.content_rect().width() - 780.0).max(160.0);
        egui::Window::new("Ruby (ルビ)").collapsible(false).resizable(false).constrain(true).default_pos([default_x, 90.0]).show(ctx, |ui| {
            ui.label(RichText::new("Click characters to choose which ones the reading covers").small().color(MUTED));
            // the characters around the selection; selected ones are lit
            let from = d.a.saturating_sub(6);
            let to = (d.b + 6).min(n);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for k in from..to {
                    let on = k >= d.a && k < d.b;
                    let has = an.ruby_at(k).is_some() && !on;
                    let t = RichText::new(an.chars[k].to_string()).size(24.0).color(if on { Color32::WHITE } else if has { ACCENT } else { MUTED });
                    let r = ui.add(egui::Button::new(t).fill(if on { ACCENT.gamma_multiply(0.7) } else { BG3 }).min_size(Vec2::splat(34.0)));
                    if r.clicked() {
                        if k < d.a {
                            d.a = k;
                        } else if k >= d.b {
                            d.b = k + 1;
                        } else if k == d.a && d.b - d.a > 1 {
                            d.a += 1;
                        } else if k + 1 == d.b && d.b - d.a > 1 {
                            d.b -= 1;
                        } else {
                            d.a = k;
                            d.b = k + 1;
                        }
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button("⇠ one more before").on_hover_text("Alt+←").clicked() && d.a > 0 {
                    d.a -= 1;
                }
                if ui.small_button("one more after ⇢").on_hover_text("Alt+→").clicked() && d.b < n {
                    d.b += 1;
                }
                if ui.small_button("drop first").on_hover_text("Alt+Shift+←").clicked() && d.b - d.a > 1 {
                    d.a += 1;
                }
                if ui.small_button("drop last").on_hover_text("Alt+Shift+→").clicked() && d.b - d.a > 1 {
                    d.b -= 1;
                }
            });
            let (al, ar, asl, asr) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::ALT, Key::ArrowLeft),
                    i.consume_key(egui::Modifiers::ALT, Key::ArrowRight),
                    i.consume_key(egui::Modifiers::ALT | egui::Modifiers::SHIFT, Key::ArrowLeft),
                    i.consume_key(egui::Modifiers::ALT | egui::Modifiers::SHIFT, Key::ArrowRight),
                )
            });
            if al && d.a > 0 {
                d.a -= 1;
            }
            if ar && d.b < n {
                d.b += 1;
            }
            if asl && d.b - d.a > 1 {
                d.a += 1;
            }
            if asr && d.b - d.a > 1 {
                d.b -= 1;
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut d.per_char, false, "One reading for all").on_hover_text("熟字訓 or a word read as a whole: 今日《きょう》");
                ui.selectable_value(&mut d.per_char, true, "A reading for each character").on_hover_text("Mono-ruby: 鼓《こ》膜《まく》");
            });
            d.parts.resize(d.b - d.a, String::new());
            let mut first: Option<egui::Response> = None;
            if d.per_char {
                egui::Grid::new("ruby-parts").num_columns(2).show(ui, |ui| {
                    for (i, k) in (d.a..d.b).enumerate() {
                        ui.label(RichText::new(an.chars[k].to_string()).size(26.0).strong());
                        let r = ui.add(egui::TextEdit::singleline(&mut d.parts[i]).font(FontId::proportional(22.0)).hint_text("かな").desired_width(200.0));
                        if i == 0 {
                            first = Some(r);
                        }
                        ui.end_row();
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(an.chars[d.a..d.b].iter().collect::<String>()).size(28.0).strong());
                    first = Some(ui.add(egui::TextEdit::singleline(&mut d.reading).font(FontId::proportional(24.0)).hint_text("かな").desired_width(230.0)));
                });
            }
            if let Some(r) = &first {
                if d.just_opened {
                    r.request_focus();
                    d.just_opened = false;
                }
            }
            ui.label(RichText::new("Enter adds it · Tab moves between boxes · Esc cancels").small().color(MUTED));
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                apply = true;
            }
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Add ruby").strong()).clicked() {
                    apply = true;
                }
                if ui.button("No ruby here").on_hover_text("Remove the ruby from these characters").clicked() {
                    remove = true;
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
            });
        });
        // switching between modes carries the reading over
        if d.per_char && d.parts.iter().all(|p| p.is_empty()) && !d.reading.is_empty() {
            if let Some(p) = reading_parts(&d.reading, d.b - d.a) {
                d.parts = p;
            } else if let Some(f) = d.parts.first_mut() {
                *f = d.reading.clone();
            }
        }
        if !d.per_char && d.reading.is_empty() && d.parts.iter().any(|p| !p.is_empty()) {
            d.reading = d.parts.concat();
        }
        if (d.a, d.b) != old_span {
            d.parts.resize(d.b - d.a, String::new());
        }
        if apply || remove {
            let d = self.ruby.take().unwrap();
            let reading = if d.per_char {
                if d.parts.iter().all(|p| p.trim().is_empty()) {
                    String::new()
                } else {
                    d.parts.iter().map(|p| if p.trim().is_empty() { "？".to_string() } else { p.trim().to_string() }).collect::<Vec<_>>().join("・")
                }
            } else {
                d.reading.trim().to_string()
            };
            let mut an = an;
            an.ruby.retain(|r| r.1 <= d.a || r.0 >= d.b);
            if !remove && !reading.is_empty() {
                an.ruby.push((d.a, d.b, reading));
            }
            let cur = self.cur;
            if let Some(l) = self.pr.pages[cur].lines.iter_mut().find(|l| l.id == d.line_id) {
                l.text = an.render();
            }
            self.changed();
            self.focus_editor = true;
        } else if cancel {
            self.ruby = None;
            self.focus_editor = true;
        }
    }
}
