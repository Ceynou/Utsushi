//! Working from the keyboard alone, and finding lines by how sure the reader was:
//! - Ctrl+P: every command, searched by typing (arrows + Enter run it);
//! - Ctrl+U: the lines of the whole book within a confidence range, searchable by text;
//! - N / Shift+N: next / previous unsure line anywhere in the book; L: show only unsure lines;
//! - Q: the reader's other guesses for the selected line's unsure characters, picked by number;
//! - Ctrl+1…4: the four views; F5 / Shift+F5: read this page / the unread pages; F1: keys.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Key, Modifiers as M, RichText, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    View(Mode),
    ReadPage,
    ReadUnread,
    RereadPage,
    RereadAll,
    LinkRubyBook,
    Stop,
    Save,
    ExportEpub,
    ExportHtml,
    ExportText,
    Undo,
    Find,
    Settings,
    Keys,
    UnsureList,
    NextUnsure,
    PrevUnsure,
    ToggleLowFilter,
    ToggleOnlyUnchecked,
    Alternatives,
    PageCorrect,
    NextPage,
    PrevPage,
    NextToCheck,
    RubyCheck,
    CutTool,
    CutGaps,
    TightenPage,
    InferRuby,
    SplitRubyPage,
    SplitRubyBook,
    GuessTypes,
    TidyBook,
    MarkBook,
    SplitSpreads,
    Join,
    JoinAxis,
    OrderTool,
    AutoOrder,
    SelectAll,
    ClearBoxes,
    PageType(PageRole),
    LineKind(LineKind),
}

/// Every command, with its name and the keys that run it.
pub fn commands() -> Vec<(Cmd, String, &'static str)> {
    let mut v: Vec<(Cmd, String, &'static str)> = vec![
        (Cmd::View(Mode::Page), "Go to the Page view".into(), "Ctrl+1"),
        (Cmd::View(Mode::Check), "Go to the Check view".into(), "Ctrl+2"),
        (Cmd::View(Mode::Layout), "Go to the Layout view".into(), "Ctrl+3"),
        (Cmd::View(Mode::Book), "Go to the Book view".into(), "Ctrl+4"),
        (Cmd::ReadPage, "Read this page".into(), "F5"),
        (Cmd::ReadUnread, "Read every unread page".into(), "Shift+F5"),
        (Cmd::RereadPage, "Re-read this page's lines without detection (keep boxes)".into(), "Ctrl+F5"),
        (Cmd::RereadAll, "Re-read all lines in the book without detection (keep boxes)".into(), "Ctrl+Shift+F5"),
        (Cmd::LinkRubyBook, "Link all ruby readings to their lines in the whole book".into(), ""),
        (Cmd::Stop, "Stop reading".into(), ""),
        (Cmd::Save, "Save the project".into(), "Ctrl+S"),
        (Cmd::ExportEpub, "Export EPUB".into(), "Ctrl+Shift+E"),
        (Cmd::ExportHtml, "Export HTML".into(), ""),
        (Cmd::ExportText, "Export text (Aozora Bunko)".into(), ""),
        (Cmd::Undo, "Undo".into(), "Ctrl+Z"),
        (Cmd::Find, "Find and replace".into(), "Ctrl+F"),
        (Cmd::Settings, "Settings".into(), ""),
        (Cmd::Keys, "Keyboard keys".into(), "F1"),
        (Cmd::UnsureList, "Unsure lines in the whole book (search by confidence)".into(), "Ctrl+U"),
        (Cmd::NextUnsure, "Next unsure line in the book".into(), "N"),
        (Cmd::PrevUnsure, "Previous unsure line in the book".into(), "Shift+N"),
        (Cmd::ToggleLowFilter, "Show only unsure lines (below the confidence limit)".into(), "L"),
        (Cmd::ToggleOnlyUnchecked, "Show only unchecked lines".into(), ""),
        (Cmd::Alternatives, "Other guesses for the unsure characters".into(), "Q"),
        (Cmd::PageCorrect, "Mark the whole page correct".into(), ""),
        (Cmd::NextPage, "Next page".into(), "Page Down"),
        (Cmd::PrevPage, "Previous page".into(), "Page Up"),
        (Cmd::NextToCheck, "Next page waiting to be checked".into(), "Ctrl+Page Down"),
        (Cmd::RubyCheck, "Check lines / check ruby".into(), "Tab"),
        (Cmd::CutTool, "Cutting tool".into(), "S"),
        (Cmd::CutGaps, "Cut the selected box at its gaps".into(), "G"),
        (Cmd::TightenPage, "Tighten every box on this page".into(), "Shift+T"),
        (Cmd::InferRuby, "Infer ruby on this page".into(), "R"),
        (Cmd::SplitRubyPage, "Split ruby per character on this page".into(), ""),
        (Cmd::SplitRubyBook, "Split ruby per character in the whole book".into(), ""),
        (Cmd::GuessTypes, "Guess page types".into(), ""),
        (Cmd::TidyBook, "Tidy punctuation in the whole book".into(), ""),
        (Cmd::MarkBook, "Find page numbers, headers and chapter titles".into(), ""),
        (Cmd::SplitSpreads, "Split two-page spreads…".into(), ""),
        (Cmd::Join, "Join the picked boxes (or the selected one with the next)".into(), "J"),
        (Cmd::JoinAxis, "Join every box below in this column / along this row".into(), "Shift+J"),
        (Cmd::OrderTool, "Set the reading order by clicking boxes".into(), "O"),
        (Cmd::AutoOrder, "Sort the reading order automatically again".into(), ""),
        (Cmd::SelectAll, "Pick every box on this page".into(), "Ctrl+A"),
        (Cmd::ClearBoxes, "Remove every box on this page".into(), ""),
    ];
    for r in PageRole::ALL {
        v.push((Cmd::PageType(r), format!("Page type: {}", r.label()), ""));
    }
    for (i, k) in LineKind::ALL.iter().enumerate() {
        v.push((Cmd::LineKind(*k), format!("Line type: {}", k.label()), ["1", "2", "3", "4", "5", "6", "7", "8", "9"][i]));
    }
    v
}

#[derive(Default)]
pub struct Palette {
    pub query: String,
    pub sel: usize,
    pub just_opened: bool,
}

pub struct UnsureList {
    pub query: String,
    /// Confidence range shown, in %.
    pub lo: f32,
    pub hi: f32,
    pub unchecked_only: bool,
    pub sel: usize,
    pub just_opened: bool,
}

/// One line found by confidence: (page index, line id, lowest confidence, text).
pub type Found = (usize, u64, f32, String);

pub fn find_by_confidence(pr: &Project, lo: f32, hi: f32, query: &str, unchecked_only: bool) -> Vec<Found> {
    let q = query.trim();
    let mut v: Vec<Found> = vec![];
    for (pi, p) in pr.pages.iter().enumerate() {
        for l in p.lines.iter().filter(|l| l.kind.in_book() && !l.chars.is_empty()) {
            let c = l.min_conf();
            if c < lo || c > hi || (unchecked_only && l.verified) {
                continue;
            }
            let plain = l.plain();
            if !q.is_empty() && !plain.contains(q) && !l.text.contains(q) {
                continue;
            }
            v.push((pi, l.id, c, plain));
        }
    }
    v.sort_by(|a, b| a.2.total_cmp(&b.2));
    v
}

impl App {
    pub fn low_limit(&self) -> f32 {
        self.settings.conf_limit.clamp(0.05, 1.0)
    }

    fn line_unsure(&self, l: &Line) -> bool {
        l.kind.in_book() && !l.verified && !l.chars.is_empty() && l.min_conf() < self.low_limit()
    }

    /// The next (or previous) unsure line after the selected one, across pages, wrapping.
    pub fn step_unsure(&mut self, forward: bool) {
        let mut all: Vec<(usize, u64)> = vec![];
        for (pi, p) in self.pr.pages.iter().enumerate() {
            for l in &p.lines {
                if self.line_unsure(l) {
                    all.push((pi, l.id));
                }
            }
        }
        if all.is_empty() {
            self.notify(format!("No unchecked line below {:.0}% in the book", self.low_limit() * 100.0));
            return;
        }
        // where we are, in book order
        let here = self.sel.and_then(|id| self.page().and_then(|p| p.lines.iter().position(|l| l.id == id))).unwrap_or(0);
        let key = |pi: usize, id: u64| -> (usize, usize) { (pi, self.pr.pages[pi].lines.iter().position(|l| l.id == id).unwrap_or(0)) };
        let me = (self.cur, here);
        let pick = if forward {
            all.iter().find(|(pi, id)| key(*pi, *id) > me).or(all.first())
        } else {
            all.iter().rev().find(|(pi, id)| key(*pi, *id) < me).or(all.last())
        };
        if let Some(&(pi, id)) = pick {
            self.go_page(pi);
            self.sel = Some(id);
            if self.mode != Mode::Page && self.mode != Mode::Check {
                self.mode = Mode::Check;
            }
            self.check_ruby = false;
        }
    }

    pub fn run(&mut self, ctx: &egui::Context, c: Cmd) {
        match c {
            Cmd::View(m) => self.mode = m,
            Cmd::ReadPage => {
                if !self.worker.is_busy() {
                    self.read_pages(vec![self.cur]);
                }
            }
            Cmd::ReadUnread => {
                if !self.worker.is_busy() {
                    let idx: Vec<usize> = (0..self.pr.pages.len()).filter(|&i| self.pr.pages[i].status == PageStatus::New).collect();
                    self.read_pages(idx);
                }
            }
            Cmd::RereadPage => {
                if !self.worker.is_busy() {
                    self.reread_page_lines();
                }
            }
            Cmd::RereadAll => {
                if !self.worker.is_busy() {
                    self.reread_all_lines();
                }
            }
            Cmd::LinkRubyBook => self.link_ruby_bulk(true),
            Cmd::Stop => self.worker.cancel.store(true, std::sync::atomic::Ordering::SeqCst),
            Cmd::Save => self.save(false),
            Cmd::ExportEpub => self.export_epub(),
            Cmd::ExportHtml => self.export_html(),
            Cmd::ExportText => self.export_text(),
            Cmd::Undo => self.undo(),
            Cmd::Find => self.find.open = true,
            Cmd::Settings => self.show_settings = true,
            Cmd::Keys => self.show_keys = true,
            Cmd::UnsureList => self.open_unsure(),
            Cmd::NextUnsure => self.step_unsure(true),
            Cmd::PrevUnsure => self.step_unsure(false),
            Cmd::ToggleLowFilter => {
                self.low_only = !self.low_only;
                self.notify(if self.low_only { format!("Showing only lines below {:.0}%", self.low_limit() * 100.0) } else { "Showing every line".to_string() });
            }
            Cmd::ToggleOnlyUnchecked => self.only_unchecked = !self.only_unchecked,
            Cmd::Alternatives => self.open_alternatives(),
            Cmd::PageCorrect => {
                if let Some(p) = self.page_mut() {
                    for l in p.lines.iter_mut().filter(|l| l.kind.in_book()) {
                        l.verified = true;
                    }
                    p.status = PageStatus::Checked;
                }
                self.changed();
            }
            Cmd::NextPage => self.go_page((self.cur + 1).min(self.pr.pages.len().saturating_sub(1))),
            Cmd::PrevPage => self.go_page(self.cur.saturating_sub(1)),
            Cmd::NextToCheck => self.next_unchecked_page(),
            Cmd::RubyCheck => {
                self.mode = Mode::Check;
                self.check_ruby = !self.check_ruby;
            }
            Cmd::CutTool => {
                self.split_tool = !self.split_tool;
                self.split_k = None;
                if self.split_tool {
                    self.mode = Mode::Page;
                }
            }
            Cmd::CutGaps => self.split_selected_at_gaps(),
            Cmd::TightenPage => self.tighten_page_boxes(ctx),
            Cmd::InferRuby => self.infer_ruby_page(ctx),
            Cmd::SplitRubyPage => self.split_ruby_auto(false),
            Cmd::SplitRubyBook => self.split_ruby_auto(true),
            Cmd::GuessTypes => self.start_page_survey(true),
            Cmd::TidyBook => self.tidy_book(),
            Cmd::MarkBook => self.mark_book_auto(),
            Cmd::SplitSpreads => {
                self.split_opts.open = true;
                self.mode = Mode::Page;
            }
            Cmd::Join => self.join_selection(),
            Cmd::JoinAxis => self.join_reading_axis(),
            Cmd::OrderTool => {
                self.order_tool = if self.order_tool.is_some() { None } else { Some(0) };
                self.mode = Mode::Page;
                self.split_tool = false;
            }
            Cmd::AutoOrder => self.auto_order(),
            Cmd::SelectAll => {
                self.mode = Mode::Page;
                self.select_all_boxes();
            }
            Cmd::ClearBoxes => self.clear_page_boxes(),
            Cmd::PageType(r) => {
                if let Some(p) = self.page_mut() {
                    p.role = r;
                    p.role_by_person = true;
                }
                self.changed();
                self.notify(format!("Page type: {}", r.label()));
            }
            Cmd::LineKind(k) => {
                if self.sel.is_some() {
                    self.set_kind(k);
                }
            }
        }
    }

    /// Keys that work everywhere (also while a text box has the focus, when they carry Ctrl
    /// or are function keys).
    pub fn global_keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let modal = self.palette.is_some() || self.unsure.is_some() || self.alt_pick.is_some() || self.ruby.is_some();
        let mut todo: Vec<Cmd> = vec![];
        ctx.input_mut(|i| {
            if i.consume_key(M::COMMAND, Key::P) || i.consume_key(M::COMMAND | M::SHIFT, Key::P) {
                self.palette = Some(Palette { just_opened: true, ..Default::default() });
            }
            if i.consume_key(M::COMMAND, Key::U) {
                todo.push(Cmd::UnsureList);
            }
            for (k, m) in [(Key::Num1, Mode::Page), (Key::Num2, Mode::Check), (Key::Num3, Mode::Layout), (Key::Num4, Mode::Book)] {
                if i.consume_key(M::COMMAND, k) {
                    todo.push(Cmd::View(m));
                }
            }
            if i.consume_key(M::NONE, Key::F1) {
                todo.push(Cmd::Keys);
            }
            if i.consume_key(M::COMMAND | M::SHIFT, Key::F5) {
                todo.push(Cmd::RereadAll);
            } else if i.consume_key(M::COMMAND, Key::F5) {
                todo.push(Cmd::RereadPage);
            } else if i.consume_key(M::SHIFT, Key::F5) {
                todo.push(Cmd::ReadUnread);
            } else if i.consume_key(M::NONE, Key::F5) {
                todo.push(Cmd::ReadPage);
            }
            if i.consume_key(M::COMMAND | M::SHIFT, Key::E) {
                todo.push(Cmd::ExportEpub);
            }
            if !typing && !modal && matches!(self.mode, Mode::Page | Mode::Check) {
                if i.consume_key(M::SHIFT, Key::N) {
                    todo.push(Cmd::PrevUnsure);
                } else if i.consume_key(M::NONE, Key::N) {
                    todo.push(Cmd::NextUnsure);
                }
                if i.consume_key(M::NONE, Key::L) {
                    todo.push(Cmd::ToggleLowFilter);
                }
                if i.consume_key(M::NONE, Key::Q) {
                    todo.push(Cmd::Alternatives);
                }
            }
        });
        for c in todo {
            self.run(ctx, c);
        }
    }

    pub fn open_unsure(&mut self) {
        let hi = self.low_limit() * 100.0;
        self.unsure = Some(UnsureList { query: String::new(), lo: 0.0, hi, unchecked_only: true, sel: 0, just_opened: true });
    }

    pub fn open_alternatives(&mut self) {
        let Some(l) = self.sel_line() else {
            self.warn("Pick a line first.");
            return;
        };
        if l.chars.is_empty() || l.plain() != l.ocr_text {
            self.warn("Other guesses are only kept while the line's text is as the reader read it.");
            return;
        }
        let lim = self.low_limit();
        let first = l.chars.iter().enumerate().filter(|(_, c)| c.p < lim.max(0.9)).min_by(|a, b| a.1.p.total_cmp(&b.1.p)).map(|(i, _)| i).unwrap_or(0);
        self.alt_pick = Some((l.id, first));
    }

    /// Put guess `alt` in place of the reader's guess `t` of a line (which may cover several
    /// characters, as ―― does), as the person chose it.
    pub fn replace_char(&mut self, line_id: u64, t: usize, alt: &str) {
        let cur = self.cur;
        if let Some(l) = self.pr.pages.get_mut(cur).and_then(|p| p.lines.iter_mut().find(|l| l.id == line_id)) {
            if t >= l.chars.len() || l.char_slots().is_none() {
                return;
            }
            let (start, len) = l.token_span(t);
            let mut an = Annotated::parse(&l.text);
            let end = (start + len).min(an.chars.len());
            let new: Vec<char> = alt.chars().collect();
            let delta = new.len() as isize - (end - start) as isize;
            an.chars.splice(start..end, new);
            let shift = |k: usize| if k >= end { (k as isize + delta).max(0) as usize } else { k };
            an.ruby = an.ruby.into_iter().map(|r| (if r.0 >= end { shift(r.0) } else { r.0 }, shift(r.1), r.2)).filter(|r| r.0 < r.1).collect();
            an.emph = an.emph.into_iter().map(|e| (if e.0 >= end { shift(e.0) } else { e.0 }, shift(e.1))).filter(|e| e.0 < e.1).collect();
            l.text = an.render();
            l.chars[t].ch = alt.to_string();
            l.chars[t].p = 1.0;
            l.ocr_text = l.chars.iter().map(|c| c.ch.as_str()).collect();
        }
        self.changed();
    }

    /// The command palette, the unsure-line list and the guess picker.
    pub fn key_windows(&mut self, ctx: &egui::Context) {
        self.palette_window(ctx);
        self.unsure_window(ctx);
        self.alternatives_window(ctx);
    }

    fn palette_window(&mut self, ctx: &egui::Context) {
        let Some(p) = self.palette.as_mut() else { return };
        let words: Vec<String> = p.query.to_lowercase().split_whitespace().map(|s| s.to_string()).collect();
        let list: Vec<(Cmd, String, &'static str)> = commands().into_iter().filter(|(_, n, k)| words.iter().all(|w| n.to_lowercase().contains(w) || k.to_lowercase().contains(w))).collect();
        let (up, down, enter, esc) = ctx.input_mut(|i| (i.consume_key(M::NONE, Key::ArrowUp), i.consume_key(M::NONE, Key::ArrowDown), i.consume_key(M::NONE, Key::Enter), i.consume_key(M::NONE, Key::Escape)));
        if down {
            p.sel = (p.sel + 1).min(list.len().saturating_sub(1));
        }
        if up {
            p.sel = p.sel.saturating_sub(1);
        }
        p.sel = p.sel.min(list.len().saturating_sub(1));
        let mut run = None;
        let mut close = esc;
        egui::Window::new("Commands").id(egui::Id::unique("command-palette-2")).collapsible(false).resizable(false).title_bar(false).anchor(egui::Align2::CENTER_TOP, [0.0, 60.0]).min_width(480.0).max_width(480.0).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut p.query).hint_text("Type a command…  (↑↓ choose · Enter run · Esc close)").desired_width(f32::INFINITY).font(egui::TextStyle::Heading));
            if p.just_opened {
                r.request_focus();
                p.just_opened = false;
            }
            if r.changed() {
                p.sel = 0;
            }
            let rows = (list.len().max(1) as f32 * 24.0).min(340.0);
            egui::ScrollArea::vertical().max_height(340.0).min_scrolled_height(rows).auto_shrink([false, true]).show(ui, |ui| {
                for (k, (c, name, keys)) in list.iter().enumerate() {
                    let on = k == p.sel;
                    let resp = ui.horizontal(|ui| {
                        let b = ui.selectable_label(on, name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(*keys).small().monospace().color(MUTED));
                        });
                        b
                    });
                    if on && (up || down) {
                        resp.inner.scroll_to_me(None);
                    }
                    if resp.inner.clicked() {
                        run = Some(*c);
                    }
                }
                if list.is_empty() {
                    ui.label(RichText::new("No command matches").color(MUTED));
                }
            });
        });
        if enter {
            run = list.get(p.sel).map(|x| x.0);
        }
        if run.is_some() {
            close = true;
        }
        if close {
            self.palette = None;
        }
        if let Some(c) = run {
            self.run(ctx, c);
        }
    }

    fn unsure_window(&mut self, ctx: &egui::Context) {
        let Some(u) = self.unsure.as_mut() else { return };
        let found = find_by_confidence(&self.pr, u.lo / 100.0, u.hi / 100.0, &u.query, u.unchecked_only);
        let (up, down, enter, esc) = ctx.input_mut(|i| (i.consume_key(M::NONE, Key::ArrowUp), i.consume_key(M::NONE, Key::ArrowDown), i.consume_key(M::NONE, Key::Enter), i.consume_key(M::NONE, Key::Escape)));
        if down {
            u.sel = (u.sel + 1).min(found.len().saturating_sub(1));
        }
        if up {
            u.sel = u.sel.saturating_sub(1);
        }
        u.sel = u.sel.min(found.len().saturating_sub(1));
        let mut go: Option<(usize, u64)> = None;
        let mut open = true;
        egui::Window::new("Lines by confidence").open(&mut open).collapsible(false).resizable(true).default_size([520.0, 420.0]).anchor(egui::Align2::CENTER_TOP, [0.0, 60.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Confidence from");
                ui.add(egui::DragValue::new(&mut u.lo).range(0.0..=100.0).speed(1.0).suffix(" %"));
                ui.label("to");
                ui.add(egui::DragValue::new(&mut u.hi).range(0.0..=100.0).speed(1.0).suffix(" %"));
                ui.checkbox(&mut u.unchecked_only, "unchecked only");
            });
            let r = ui.add(egui::TextEdit::singleline(&mut u.query).hint_text("Text to look for (optional)").desired_width(f32::INFINITY));
            if u.just_opened {
                r.request_focus();
                u.just_opened = false;
            }
            if r.changed() {
                u.sel = 0;
            }
            ui.label(RichText::new(format!("{} line(s), least sure first · ↑↓ choose · Enter go · Esc close", found.len())).small().color(MUTED));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (k, (pi, id, c, text)) in found.iter().enumerate().take(2000) {
                    let on = k == u.sel;
                    let short: String = text.chars().take(34).collect();
                    let resp = ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{:>3.0}%", c * 100.0)).monospace().color(crate::views::conf_color(*c)));
                        ui.label(RichText::new(format!("p.{}", pi + 1)).small().color(MUTED));
                        ui.selectable_label(on, short)
                    });
                    if on && (up || down) {
                        resp.inner.scroll_to_me(None);
                    }
                    if resp.inner.clicked() {
                        go = Some((*pi, *id));
                    }
                }
            });
        });
        if enter {
            go = found.get(u.sel).map(|f| (f.0, f.1));
        }
        if !open || esc || go.is_some() {
            self.unsure = None;
        }
        if let Some((pi, id)) = go {
            self.go_page(pi);
            self.sel = Some(id);
            self.mode = Mode::Check;
            self.check_ruby = false;
        }
    }

    fn alternatives_window(&mut self, ctx: &egui::Context) {
        let Some((lid, mut k)) = self.alt_pick else { return };
        let Some(line) = self.page().and_then(|p| p.lines.iter().find(|l| l.id == lid)).cloned() else {
            self.alt_pick = None;
            return;
        };
        let n = line.chars.len();
        if n == 0 {
            self.alt_pick = None;
            return;
        }
        let lim = self.low_limit().max(0.9);
        let unsure: Vec<usize> = (0..n).filter(|&i| line.chars[i].p < lim).collect();
        let (left, right, esc, enter, digit) = ctx.input_mut(|i| {
            let mut d = None;
            for (j, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9].iter().enumerate() {
                if i.consume_key(M::NONE, *key) {
                    d = Some(j);
                }
            }
            let l = i.consume_key(M::NONE, Key::ArrowLeft) | i.consume_key(M::NONE, Key::ArrowUp);
            let r = i.consume_key(M::NONE, Key::ArrowRight) | i.consume_key(M::NONE, Key::ArrowDown);
            (l, r, i.consume_key(M::NONE, Key::Escape), i.consume_key(M::NONE, Key::Enter), d)
        });
        // arrows go through the unsure characters (every character when none is unsure)
        let stops: Vec<usize> = if unsure.is_empty() { (0..n).collect() } else { unsure.clone() };
        let pos = stops.iter().position(|&s| s >= k).unwrap_or(0);
        if right {
            k = stops[(pos + 1).min(stops.len() - 1)];
        }
        if left {
            k = stops[pos.saturating_sub(1)];
        }
        k = k.min(n - 1);
        let mut pick: Option<String> = digit.and_then(|d| line.chars[k].alts.get(d).map(|a| a.0.clone()));
        let close = esc;
        egui::Window::new("Other guesses").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 70.0]).show(ctx, |ui| {
            ui.label(RichText::new("←→ choose a character · 1-9 take a guess · Enter: line correct & next · Esc close").small().color(MUTED));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for (i, c) in line.chars.iter().enumerate() {
                    let t = RichText::new(&c.ch).size(22.0).color(crate::views::conf_color(c.p));
                    let b = egui::Button::new(t).fill(if i == k { ACCENT.gamma_multiply(0.6) } else { BG3 }).min_size(Vec2::splat(30.0));
                    if ui.add(b).clicked() {
                        k = i;
                    }
                }
            });
            ui.separator();
            let c = &line.chars[k];
            ui.label(RichText::new(format!("{}  —  {:.0}% sure", c.ch, c.p * 100.0)).strong().size(16.0));
            if c.alts.is_empty() {
                ui.label(RichText::new("The reader had no other guess for this character.").color(MUTED));
            }
            for (j, (alt, p)) in c.alts.iter().enumerate().take(9) {
                if ui.button(RichText::new(format!("{}   {alt}    {:.0}%", j + 1, p * 100.0)).size(18.0)).clicked() {
                    pick = Some(alt.clone());
                }
            }
        });
        if let Some(alt) = pick {
            self.snapshot();
            self.replace_char(lid, k, &alt);
            // on to the next unsure character
            if let Some(&nx) = unsure.iter().find(|&&u| u > k) {
                k = nx;
            }
        }
        if enter {
            self.alt_pick = None;
            self.sel = Some(lid);
            self.confirm_and_next();
            return;
        }
        self.alt_pick = if close { None } else { Some((lid, k)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_lines_by_confidence_and_text() {
        let pr = crate::sample::sample_project();
        let all = find_by_confidence(&pr, 0.0, 1.0, "", false);
        assert!(!all.is_empty());
        // least sure first
        assert!(all.windows(2).all(|w| w[0].2 <= w[1].2));
        let low = find_by_confidence(&pr, 0.0, 0.6, "", false);
        assert!(low.iter().all(|f| f.2 <= 0.6));
        assert!(low.len() < all.len());
        let q = find_by_confidence(&pr, 0.0, 1.0, "図書館", false);
        assert!(!q.is_empty() && q.iter().all(|f| f.3.contains("図書館")));
        // every command has a name, and the palette's search finds them
        assert!(commands().iter().any(|c| c.1.contains("Read this page") && c.2 == "F5"));
    }
}
