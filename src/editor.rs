//! The selected line's editor: its picture beside what was read, the text with ruby and
//! emphasis, the reader's other guesses for unsure characters, and paragraph settings.

use crate::app::*;
use crate::model::*;
use crate::views::{conf_color, LineLayout};
use crate::vtext::book_font;
use eframe::egui::{self, Color32, FontId, Key, Pos2, RichText, Sense, Ui, Vec2};

fn key_caption(base: &str, key: String) -> String {
    if key.is_empty() { base.to_string() } else { format!("{base} ({key})") }
}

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
        let confirm_key = self.key_label("confirm_next");
        let ruby_key = self.key_label("add_ruby");
        let emphasis_key = self.key_label("emphasis");
        let paragraph_key = self.key_label("toggle_paragraph");
        let tighten_key = self.key_label("tighten_selected");
        let expand_key = self.key_label("expand_selected");
        let shrink_key = self.key_label("shrink_selected");
        let uniform_key = self.key_label("uniform_selected");
        let join_key = self.key_label("join_axis");
        let cut_cursor_key = self.key_label("split_cursor");
        let cut_gaps_key = self.key_label("cut_gaps");
        let cut_tool_key = self.key_label("cut_tool");
        let delete_key = self.key_label("delete_selection");
        let confirm_shortcut = crate::keys::commands().iter().find(|c| c.id == "confirm_next").and_then(|c| crate::keys::command_shortcut(&self.settings, c));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Line {k} of {}", ids.len())).strong().size(14.0));
            if !line.verified && line.min_conf() < 1.0 {
                ui.label(RichText::new(format!("({:.0}% min)", line.min_conf() * 100.0)).small().color(conf_color(line.min_conf())));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut kind = line.kind;
                egui::ComboBox::from_id_salt("kind").width(115.0).selected_text(kind.label()).show_ui(ui, |ui| {
                    for (i, kk) in LineKind::ALL.iter().enumerate() {
                        let key = self.key_label(&format!("line_kind_{i}"));
                        ui.selectable_value(&mut kind, *kk, key_caption(kk.label(), key));
                    }
                });
                if kind != line.kind {
                    self.set_kind(kind);
                }
            });
        });
        // the text itself
        let id = egui::Id::unique(("line-text", line.id));
        let mut text = line.text.clone();
        let out = egui::TextEdit::multiline(&mut text)
            .id(id)
            .font(FontId::new(self.settings.editor_font, egui::FontFamily::Proportional))
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .return_key(Some(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter)))
            .show(ui);
        let resp = out.response.response.clone();
        crate::textmenu::text_menu(ui, &resp, id, &mut text);
        if self.reveal_selection && !self.focus_editor {
            resp.scroll_to_me(None);
        }
        if self.focus_editor {
            resp.request_focus();
            resp.scroll_to_me(Some(egui::Align::Center));
            self.focus_editor = false;
            if self.select_all_text {
                self.select_all_text = false;
                let n = text.chars().count();
                let mut st = out.state.clone();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
                st.store(ui.ctx(), id);
            }
        }
        if let Some(cr) = out.cursor_range {
            let (a, b) = (cr.primary.index.min(cr.secondary.index), cr.primary.index.max(cr.secondary.index));
            self.edit_sel = Some((line.id, a.into(), b.into()));
        }
        if text != line.text {
            // one undo step for each stretch of typing in a line, so Ctrl+Z outside the text
            // box takes back the typing, not the box changes made before it
            if self.typing_undo_for != Some(line.id) {
                self.snapshot();
                self.typing_undo_for = Some(line.id);
            }
            if let Some(l) = self.sel_line_mut() {
                l.text = text.replace('\n', "");
            }
            self.changed();
        }
        let focused = resp.has_focus();
        if resp.lost_focus() || (!focused && self.typing_undo_for.is_some_and(|i| i != line.id)) {
            self.typing_undo_for = None;
        }
        let (enter, esc) = ui.input_mut(|i| {
            (
                focused && confirm_shortcut.is_some_and(|s| s.consume(i)),
                focused && i.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        if esc {
            resp.surrender_focus();
        }
        if enter {
            self.confirm_and_next();
            self.focus_editor = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.5);
            let checked = line.verified;
            let label = if checked {
                "✓ Checked".to_string()
            } else if confirm_key.is_empty() {
                "✓ Correct".to_string()
            } else {
                format!("✓ Correct ({confirm_key})")
            };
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
            let ruby_label = if ruby_key.is_empty() { "ルビ Ruby".to_string() } else { format!("ルビ Ruby ({ruby_key})") };
            if ui.button(ruby_label).on_hover_text("Select the kanji in the text above, then type their reading").clicked() {
                self.open_ruby();
            }
            ui.menu_button("圏点 Emphasis ▾", |ui| {
                ui.label(RichText::new("Apply one mark to each selected character").small().color(MUTED));
                let mut choice = None;
                let auto_tip = if emphasis_key.is_empty() {
                    "Sesame in vertical writing, dots in horizontal writing".to_string()
                } else {
                    format!("Sesame in vertical writing, dots in horizontal writing ({emphasis_key})")
                };
                if ui.button(EmphasisStyle::Auto.label()).on_hover_text(auto_tip).clicked() {
                    choice = Some(Some(EmphasisStyle::Auto));
                    ui.close();
                }
                ui.separator();
                for style in EmphasisStyle::STANDARD {
                    if ui.button(style.label()).clicked() {
                        choice = Some(Some(style));
                        ui.close();
                    }
                }
                ui.separator();
                ui.label(RichText::new("Custom single character").small().color(MUTED));
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(&mut self.settings.emphasis_custom).desired_width(42.0)).changed() {
                        self.settings.save();
                    }
                    if ui.button("Apply custom").clicked() {
                        let c = self.settings.emphasis_custom.chars().find(|c| !c.is_control() && !matches!(c, '｜' | '《' | '》'));
                        if let Some(c) = c {
                            choice = Some(Some(EmphasisStyle::Custom(c)));
                            ui.close();
                        } else {
                            self.warn("Type one visible character to use as the emphasis mark.");
                        }
                    }
                });
                ui.separator();
                if ui.button("Remove emphasis from selection").clicked() {
                    choice = Some(None);
                    ui.close();
                }
                if let Some(choice) = choice {
                    self.wrap_emphasis(choice);
                }
            });
            self.style_menu(ui, &line);
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.5, 3.0);
            ui.spacing_mut().button_padding = Vec2::new(4.5, 1.5);
            ui.label(RichText::new("Box:").small().color(MUTED));
            if ui.small_button(key_caption("Tighten", tighten_key)).on_hover_text("Shrink this box tightly around its ink and CharSpot character boxes (never expands)").clicked() {
                self.tighten_selected_box(&ctx);
            }
            if ui.small_button("Nearby ink…").on_hover_text("Find furigana beside this line: ink outside every box becomes proposed ruby boxes. Apply adds them, reads them and links them").clicked() {
                self.preview_nearby_ink(&ctx, true);
                return;
            }
            if ui.small_button(key_caption("Expand", expand_key)).on_hover_text("Expand this box on all 4 sides").clicked() {
                self.expand_selected_box(8.0);
            }
            if ui.small_button(key_caption("Shrink", shrink_key)).on_hover_text("Shrink this box on all 4 sides").clicked() {
                self.expand_selected_box(-8.0);
            }
            if ui.small_button(key_caption("Same width", uniform_key)).on_hover_text("Set this box's thickness to match the page's body lines").clicked() {
                self.uniform_thickness_selected();
            }
            if ui.small_button("Read again").on_hover_text("Read this box again and link its furigana. The Read pages menu can optionally replace ALL automatic and manual ruby.").clicked() {
                self.reread_lines(&[line.id]);
            }
            let join_label = key_caption(if line.vertical { "Join below" } else { "Join along row" }, join_key);
            if ui.small_button(join_label).on_hover_text("Join every matching box after this one along the reading axis; furigana and other columns stay separate").clicked() {
                self.join_reading_axis();
                return;
            }
            if ui.small_button(key_caption("✂ Cut at cursor", cut_cursor_key)).on_hover_text("Split this box in two where the text cursor is: the text and ruby go with their half").clicked() {
                self.split_at_text_cursor();
            }
            if ui.small_button(key_caption("✂ Cut at gaps", cut_gaps_key)).on_hover_text("Split this box wherever its characters leave a wide gap").clicked() {
                self.split_selected_at_gaps();
            }
            let on = self.split_tool;
            if ui.selectable_label(on, key_caption("✂ Cutting tool", cut_tool_key)).on_hover_text("Click on the page where to cut this box; Shift+click cuts it lengthwise").clicked() {
                self.split_tool = !on;
                self.split_k = None;
                if self.split_tool {
                    self.mode = Mode::Page;
                }
            }
            if ui.small_button(key_caption("Remove", delete_key)).on_hover_text("Delete this line box").clicked() {
                self.delete_sel();
            }
            if line.kind.in_book() {
                let mut pic = line.shows_picture();
                let mut file = line.picture_file.clone();
                if ui.checkbox(&mut pic, "Picture").on_hover_text("In the book, show this box's picture from the scan instead of its text (ornaments such as ✽, logos, characters no font has). The text stays as its description.").changed() {
                    self.snapshot();
                    if let Some(l) = self.sel_line_mut() {
                        l.as_picture = pic;
                        if !pic {
                            l.picture_file = None;
                        }
                    }
                    if !pic {
                        file = None;
                    }
                    self.changed();
                }
                if ui.small_button(if file.is_some() { "Other image…" } else { "Image…" }).on_hover_text("Choose a picture file (PNG, JPEG, GIF, WebP, SVG…) to show in the book instead of this box. It is sized to the box's ink, so it sits in the text like a character.").clicked() {
                    if let Some(p) = pick_box_picture() {
                        self.snapshot();
                        if let Some(l) = self.sel_line_mut() {
                            l.picture_file = Some(p.clone());
                            l.as_picture = true;
                        }
                        self.changed();
                        file = Some(p);
                        pic = true;
                    }
                }
                if let Some(f) = &file {
                    let short = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.clone());
                    let ok = std::path::Path::new(f).exists();
                    ui.label(RichText::new(if ok { short } else { format!("{short} (missing)") }).small().color(if ok { Color32::GRAY } else { Color32::from_rgb(230, 120, 90) })).on_hover_text(f.as_str());
                    if ui.small_button("×").on_hover_text("Stop using this image: the scan's own picture of the box is used").clicked() {
                        self.snapshot();
                        if let Some(l) = self.sel_line_mut() {
                            l.picture_file = None;
                        }
                        self.changed();
                        file = None;
                    }
                }
                let mut size = line.picture_size;
                if pic {
                    let label = |s: PictureSize| match s {
                        PictureSize::Box => "size of the box".to_string(),
                        PictureSize::Em(n) => format!("{n:.1} characters"),
                        PictureSize::Own => "its own size".to_string(),
                    };
                    let before = size;
                    egui::ComboBox::from_id_salt(("pic-size", line.id)).selected_text(label(size)).width(120.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut size, PictureSize::Box, "size of the box").on_hover_text("As big as the box's ink on the page: it sits in the text like a character");
                        if ui.selectable_label(matches!(size, PictureSize::Em(_)), "characters…").on_hover_text("A size you choose, counted in characters (em) on its longest side").clicked() && !matches!(size, PictureSize::Em(_)) {
                            size = PictureSize::Em(2.0);
                        }
                        ui.selectable_value(&mut size, PictureSize::Own, "its own size").on_hover_text("The picture's own pixel size, never wider or taller than the reader's page");
                    }).response.on_hover_text("How big the picture is in the book");
                    if let PictureSize::Em(n) = &mut size {
                        ui.add(egui::DragValue::new(n).range(0.3..=40.0).speed(0.05).suffix(" em")).on_hover_text("Characters on its longest side");
                    }
                    if size != before {
                        self.snapshot();
                        if let Some(l) = self.sel_line_mut() {
                            l.picture_size = size;
                        }
                        self.changed();
                    }
                }
                let plain = line.plain().trim().to_string();
                if !plain.is_empty() && plain.chars().count() <= 4 {
                    let same = self.pr.pages.iter().flat_map(|p| &p.lines).filter(|l| l.kind.in_book() && l.plain().trim() == plain && (l.shows_picture() != pic || l.picture_file != file || (pic && l.picture_size != size))).count();
                    if same > 0 && ui.small_button(format!("same for every 「{plain}」 ({same})")).on_hover_text("Do the same for every line in the book with exactly this text (picture or text, and the chosen image)").clicked() {
                        let n = self.set_pictures_where(|l| l.plain().trim() == plain, |l| {
                            l.as_picture = pic;
                            l.picture_file = if pic { file.clone() } else { None };
                            if pic {
                                l.picture_size = size;
                            }
                        });
                        self.notify(format!("{n} line(s) reading 「{plain}」 now show {} in the book.", if file.is_some() { "your image" } else if pic { "their picture" } else { "their text" }));
                    }
                }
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
        let ink = self.selected_edge_ink();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if self.box_step_controls(ui) {
                self.settings.save();
            }
            if let Some(ink) = ink {
                let names = ["left", "top", "right", "bottom"];
                let touching: Vec<&str> = (0..4).filter(|&k| ink[k] >= crate::views::EDGE_INK_MIN).map(|k| names[k]).collect();
                if touching.is_empty() {
                    ui.label(RichText::new("✓ no ink on the edges").small().color(OK));
                } else {
                    ui.label(RichText::new(format!("ink touches: {}", touching.join(", "))).small().color(BAD))
                        .on_hover_text("Ink still touches these sides of the box: grow them (Shift+arrow) until they turn green");
                }
            }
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
                        // the reader's own choice first: clicking it keeps it and marks it sure
                        if ui.button(RichText::new(format!("{}    {:.0}%  ✓ keep", c.ch, c.p * 100.0)).size(18.0).strong()).on_hover_text("This is right: keep it and stop marking it as unsure").clicked() {
                            replace = Some((i, c.ch.clone()));
                            ui.close();
                        }
                        for (alt, p) in c.alts.iter().filter(|a| a.0 != c.ch) {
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
                self.snapshot();
                self.replace_char(line.id, i, &alt);
            }
        }
        self.ruby_list(ui, &line);
        if line.kind == LineKind::Body {
            ui.add_space(3.0);
            ui.separator();
            let auto = self.page().map(|p| crate::structure::line_breaks(p, self.pr.page_vertical(p))).unwrap_or_default().into_iter().find(|b| b.0 == line.id).map(|b| b.1).unwrap_or(false);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(if paragraph_key.is_empty() { "Paragraph:".to_string() } else { format!("Paragraph ({paragraph_key}):") }).small());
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

    /// Apply, change, or remove emphasis on the selected characters without losing ruby.
    /// The selected characters as plain text (what the reader sees), when any are selected.
    fn selected_plain(&self, line: &Line) -> Option<String> {
        let (id, ma, mb) = self.edit_sel?;
        if id != line.id || ma == mb {
            return None;
        }
        let an = Annotated::parse(&line.text);
        let n = an.chars.len();
        let (a, b) = (markup_to_plain_index(&line.text, ma.min(mb)).min(n), markup_to_plain_index(&line.text, ma.max(mb)).min(n));
        (a < b).then(|| an.chars[a..b].iter().collect())
    }

    /// Put a class from the book's custom CSS on the selected characters (or on every
    /// occurrence of them in the book), for styling only: `.num`, `.dot`…
    fn style_menu(&mut self, ui: &mut Ui, line: &Line) {
        let classes = css_classes(&self.pr.info.custom_css);
        let picked = self.selected_plain(line);
        ui.menu_button("Style ▾", |ui| {
            ui.set_min_width(250.0);
            ui.label(RichText::new("Give the selected characters a class from the book's CSS (Book view → Custom CSS). It changes only how they look in the EPUB.").small().color(MUTED));
            if classes.is_empty() {
                ui.label(RichText::new("The book's CSS has no classes yet: add one below.").small().color(WARN));
            }
            let mut apply: Option<(EmphasisStyle, bool)> = None;
            if let Some(n) = ClassName::new(ClassName::APART) {
                ui.horizontal(|ui| {
                    if ui.button("Keep apart").on_hover_text("！？ (or !! ??) stay two upright marks here instead of sharing one character square (縦中横)").clicked() {
                        apply = Some((EmphasisStyle::Class(n), false));
                        ui.close();
                    }
                    if let Some(t) = picked.as_ref() {
                        if ui.small_button(format!("every 「{t}」")).on_hover_text("Keep these marks apart everywhere in the book").clicked() {
                            apply = Some((EmphasisStyle::Class(n), true));
                            ui.close();
                        }
                    }
                });
                ui.separator();
            }
            for c in classes.iter().filter(|c| c.as_str() != ClassName::APART) {
                let Some(n) = ClassName::new(c) else { continue };
                ui.horizontal(|ui| {
                    if ui.button(format!(".{c}")).on_hover_text("Apply to the selected characters").clicked() {
                        apply = Some((EmphasisStyle::Class(n), false));
                        ui.close();
                    }
                    if let Some(t) = picked.as_ref() {
                        if ui.small_button(format!("every 「{t}」")).on_hover_text("Apply to every place in the book where these characters appear (places already styled stay as they are)").clicked() {
                            apply = Some((EmphasisStyle::Class(n), true));
                            ui.close();
                        }
                    }
                });
            }
            ui.separator();
            if ui.button("Remove style or emphasis from selection").clicked() {
                self.wrap_emphasis(None);
                ui.close();
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("New class").small().color(MUTED));
                let r = ui.add(egui::TextEdit::singleline(&mut self.new_class).hint_text("name").desired_width(90.0));
                let add = ui.small_button("Add").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                if add {
                    match ClassName::new(&self.new_class) {
                        Some(n) => {
                            let css = &mut self.pr.info.custom_css;
                            if !css.is_empty() && !css.ends_with('\n') {
                                css.push('\n');
                            }
                            css.push_str(&format!("\n.{} {{\n  \n}}\n", n.as_str()));
                            self.new_class.clear();
                            self.changed();
                            self.notify(format!("Added .{} to the book's CSS: write its rules in Book view → Custom CSS.", n.as_str()));
                        }
                        None => self.warn("A class name uses letters, digits, - or _, and starts with a letter."),
                    }
                }
            });
            if let Some((style, everywhere)) = apply {
                if everywhere {
                    if let Some(t) = picked.clone() {
                        self.style_everywhere(&t, style);
                    }
                } else {
                    self.wrap_emphasis(Some(style));
                }
            }
        });
    }

    /// Put `style` on every occurrence of `needle` in the book's text lines, where those
    /// characters carry no style or emphasis yet. Each changed page can be undone.
    pub fn style_everywhere(&mut self, needle: &str, style: EmphasisStyle) {
        let pat: Vec<char> = needle.chars().collect();
        if pat.is_empty() {
            return;
        }
        let mut count = 0;
        let mut pages = 0;
        for pi in 0..self.pr.pages.len() {
            let mut changed = false;
            let before = self.pr.pages[pi].lines.clone();
            for l in self.pr.pages[pi].lines.iter_mut().filter(|l| l.kind.in_book()) {
                let n = apply_style_to_matches(&mut l.text, &pat, style);
                if n > 0 {
                    count += n;
                    changed = true;
                }
            }
            if changed {
                pages += 1;
                let id = self.pr.pages[pi].id;
                self.undo.push((id, before));
            }
        }
        while self.undo.len() > 80 {
            self.undo.remove(0);
        }
        if count > 0 {
            self.changed();
        }
        self.notify(format!("Styled {count} place(s) of 「{needle}」 on {pages} page(s)."));
    }

    /// Show (or stop showing) the scan's picture for every text line matching `pick`, with an
    /// undo step for each changed page. Returns how many lines changed.
    pub fn set_picture_where(&mut self, on: bool, pick: impl Fn(&Line) -> bool) -> usize {
        self.set_pictures_where(|l| l.as_picture != on && pick(l), |l| {
            l.as_picture = on;
            if !on {
                l.picture_file = None;
            }
        })
    }

    /// Change how every text line matching `pick` shows in the book (scan picture, chosen
    /// image or text), with an undo step for each changed page. Returns how many lines changed.
    pub fn set_pictures_where(&mut self, pick: impl Fn(&Line) -> bool, edit: impl Fn(&mut Line)) -> usize {
        let mut n = 0;
        for pi in 0..self.pr.pages.len() {
            let before = self.pr.pages[pi].lines.clone();
            let mut changed = false;
            for l in self.pr.pages[pi].lines.iter_mut().filter(|l| l.kind.in_book()) {
                if pick(l) {
                    let was = (l.as_picture, l.picture_file.clone(), l.picture_size);
                    edit(l);
                    if was != (l.as_picture, l.picture_file.clone(), l.picture_size) {
                        changed = true;
                        n += 1;
                    }
                }
            }
            if changed {
                let id = self.pr.pages[pi].id;
                self.undo.push((id, before));
            }
        }
        while self.undo.len() > 80 {
            self.undo.remove(0);
        }
        if n > 0 {
            self.changed();
        }
        n
    }

    pub fn wrap_emphasis(&mut self, style: Option<EmphasisStyle>) {
        let Some((id, ma, mb)) = self.edit_sel else {
            self.warn("Select the characters to mark with emphasis first.");
            return;
        };
        if ma == mb {
            self.warn("Select the characters to mark with emphasis first.");
            return;
        }
        let Some(line) = self.sel_line().filter(|l| l.id == id).cloned() else { return };
        let mut an = Annotated::parse(&line.text);
        let n = an.chars.len();
        let (mut a, mut b) = (markup_to_plain_index(&line.text, ma).min(n), markup_to_plain_index(&line.text, mb).min(n));
        if b < a {
            std::mem::swap(&mut a, &mut b);
        }
        if a >= b {
            self.warn("Select the visible characters to mark with emphasis first.");
            return;
        }
        self.snapshot();
        an.emph.retain(|e| e.b <= a || e.a >= b);
        if let Some(style) = style {
            an.emph.push(Emphasis { a, b, style });
            an.emph.sort_by_key(|e| (e.a, e.b));
        }
        if let Some(l) = self.sel_line_mut().filter(|l| l.id == id) {
            l.text = an.render();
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

/// Put `style` on every place `pat` appears in a line's visible text, where none of those
/// characters is styled or emphasised yet. Returns how many places were styled.
pub fn apply_style_to_matches(text: &mut String, pat: &[char], style: EmphasisStyle) -> usize {
    let mut an = Annotated::parse(text);
    let n = an.chars.len();
    let m = pat.len();
    if m == 0 || n < m {
        return 0;
    }
    let mut k = 0;
    let mut count = 0;
    while k + m <= n {
        if an.chars[k..k + m] == *pat && !an.emph.iter().any(|e| e.a < k + m && e.b > k) {
            an.emph.push(Emphasis { a: k, b: k + m, style });
            count += 1;
            k += m;
        } else {
            k += 1;
        }
    }
    if count > 0 {
        an.emph.sort_by_key(|e| (e.a, e.b));
        *text = an.render();
    }
    count
}

#[cfg(test)]
mod style_tests {
    use super::*;

    #[test]
    fn a_style_class_round_trips_and_reaches_the_epub() {
        let num = EmphasisStyle::Class(ClassName::new("num").unwrap());
        let mut t = "第66期名人戦、｜筒隠《つつ・かくし》は66手目".to_string();
        assert_eq!(apply_style_to_matches(&mut t, &['6', '6'], num), 2);
        assert_eq!(t, "第《《#num｜66》》期名人戦、｜筒隠《つつ・かくし》は《《#num｜66》》手目");
        assert_eq!(plain_text(&t), "第66期名人戦、筒隠は66手目");
        // already styled places are left alone
        assert_eq!(apply_style_to_matches(&mut t, &['6', '6'], num), 0);
        let x = crate::epub::inline(&t, false);
        assert!(x.contains("<span class=\"num\">66</span>"), "{x}");
        // turning emphasis off for the export keeps the person's styling
        let mut info = BookInfo::default();
        info.keep_emphasis = false;
        assert!(crate::epub::strip_marks(&info, &t).contains("《《#num｜66》》"));
        assert_eq!(css_classes(".num {\n text-orientation: upright;\n}\n/* .old */\n.dot, p.x { a: b }\n@media x { .in { } }"), vec!["num", "dot", "x"]);
    }
}

/// Ask for a picture file to stand in for a box in the book.
pub fn pick_box_picture() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Choose a picture for this box")
        .add_filter("Pictures", &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "tif", "tiff", "avif"])
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}
