//! Working from the keyboard alone, and finding lines by how sure the reader was:
//! - Ctrl+P: every command, searched by typing (arrows + Enter run it);
//! - Ctrl+U: the lines of the whole book within a confidence range, searchable by text;
//! - N / Shift+N: next / previous unsure line anywhere in the book; L: show only unsure lines;
//! - Q: the reader's other guesses for the selected line's unsure characters, picked by number;
//! - Ctrl+1…4: the four views; F5 / Shift+F5: read this page / the unread pages; F1: keys.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Key, Modifiers as M, RichText, Stroke, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    View(Mode),
    CommandPalette,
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
    FirstPage,
    NextPage,
    PrevPage,
    LastPage,
    NextToCheck,
    ConfirmNext,
    EditLine,
    DeleteSelection,
    ToggleParagraph,
    Ruby,
    Emphasis,
    SplitCursor,
    RubyCheck,
    RubyPerKanji,
    RubyWhole,
    ZoomIn,
    ZoomInAlternate,
    ZoomOut,
    FitPage,
    FocusBox,
    CutTool,
    CutGaps,
    TightenSelected,
    TightenPage,
    ExpandSelected,
    ExpandSelectedAlt,
    ExpandPage,
    ShrinkSelected,
    UniformSelected,
    UniformPage,
    InferRuby,
    SplitRubyPage,
    SplitRubyBook,
    GuessTypes,
    TidyBook,
    RemoveRubyBoxes,
    Profiles,
    MarkBook,
    SplitSpreads,
    Join,
    JoinAxis,
    OrderTool,
    AutoOrder,
    MoveEarlier,
    MoveLater,
    SelectAll,
    ClearBoxes,
    FineSteps,
    WorkflowStart,
    WorkflowContinue,
    PageType(PageRole),
    LineKind(LineKind),
}

pub struct CommandSpec {
    pub cmd: Cmd,
    pub id: String,
    pub name: String,
    pub default: &'static str,
}

fn command(cmd: Cmd, id: &str, name: impl Into<String>, default: &'static str) -> CommandSpec {
    CommandSpec { cmd, id: id.into(), name: name.into(), default }
}

/// Every command, its stable id for saved settings, and its built-in shortcut.
pub fn commands() -> Vec<CommandSpec> {
    let mut v = vec![
        command(Cmd::View(Mode::Page), "view_page", "Go to the Page view", "Ctrl+1"),
        command(Cmd::View(Mode::Check), "view_check", "Go to the Check view", "Ctrl+2"),
        command(Cmd::View(Mode::Layout), "view_layout", "Go to the Layout view", "Ctrl+3"),
        command(Cmd::View(Mode::Book), "view_book", "Go to the Book view", "Ctrl+4"),
        command(Cmd::CommandPalette, "command_palette", "Search every command", "Ctrl+P"),
        command(Cmd::ReadPage, "read_page", "Read this page", "F5"),
        command(Cmd::ReadUnread, "read_unread", "Read every unread page", "Shift+F5"),
        command(Cmd::RereadPage, "reread_page", "Re-read this page's lines without detection (keep boxes)", "Ctrl+F5"),
        command(Cmd::RereadAll, "reread_all", "Re-read all lines in the book without detection (keep boxes)", "Ctrl+Shift+F5"),
        command(Cmd::LinkRubyBook, "link_ruby_book", "Link all ruby readings to their lines in the whole book", ""),
        command(Cmd::Stop, "stop_reading", "Stop reading", ""),
        command(Cmd::Save, "save", "Save the project", "Ctrl+S"),
        command(Cmd::ExportEpub, "export_epub", "Export EPUB", "Ctrl+Shift+E"),
        command(Cmd::ExportHtml, "export_html", "Export HTML", ""),
        command(Cmd::ExportText, "export_text", "Export text (Aozora Bunko)", ""),
        command(Cmd::Undo, "undo", "Undo", "Ctrl+Z"),
        command(Cmd::Find, "find", "Find and replace", "Ctrl+F"),
        command(Cmd::Settings, "settings", "Settings", ""),
        command(Cmd::Keys, "keyboard_keys", "Keyboard shortcuts", "F1"),
        command(Cmd::UnsureList, "unsure_list", "Unsure lines in the whole book (search by confidence)", "Ctrl+U"),
        command(Cmd::NextUnsure, "next_unsure", "Next unsure line in the book", "N"),
        command(Cmd::PrevUnsure, "prev_unsure", "Previous unsure line in the book", "Shift+N"),
        command(Cmd::ToggleLowFilter, "toggle_low_filter", "Show only unsure lines (below the confidence limit)", "L"),
        command(Cmd::ToggleOnlyUnchecked, "toggle_unchecked", "Show only unchecked lines", ""),
        command(Cmd::Alternatives, "alternatives", "Other guesses for the unsure characters", "Q"),
        command(Cmd::PageCorrect, "page_correct", "Mark the whole page correct", ""),
        command(Cmd::FirstPage, "first_page", "First page", "Home"),
        command(Cmd::NextPage, "next_page", "Next page", "Page Down"),
        command(Cmd::PrevPage, "prev_page", "Previous page", "Page Up"),
        command(Cmd::LastPage, "last_page", "Last page", "End"),
        command(Cmd::NextToCheck, "next_to_check", "Next page waiting to be checked", "Ctrl+Page Down"),
        command(Cmd::ConfirmNext, "confirm_next", "Line is correct; go to the next one", "Enter"),
        command(Cmd::EditLine, "edit_line", "Edit the selected line", "F2"),
        command(Cmd::DeleteSelection, "delete_selection", "Remove the selected line or zone", "Delete"),
        command(Cmd::ToggleParagraph, "toggle_paragraph", "Cycle paragraph start: automatic / yes / no", "P"),
        command(Cmd::Ruby, "add_ruby", "Add or edit ruby on the selected characters", "Ctrl+R"),
        command(Cmd::Emphasis, "emphasis", "Apply automatic emphasis marks to the selected characters", "Ctrl+E"),
        command(Cmd::SplitCursor, "split_cursor", "Split the line at the text cursor", "Ctrl+K"),
        command(Cmd::RubyCheck, "ruby_check", "Check lines / check ruby", "Tab"),
        command(Cmd::RubyPerKanji, "ruby_per_kanji", "Ruby check: one reading per kanji", "M"),
        command(Cmd::RubyWhole, "ruby_whole", "Ruby check: one reading for the whole word", "W"),
        command(Cmd::ZoomIn, "zoom_in", "Zoom in", "="),
        command(Cmd::ZoomInAlternate, "zoom_in_alternate", "Zoom in (additional key)", "+"),
        command(Cmd::ZoomOut, "zoom_out", "Zoom out", "Minus"),
        command(Cmd::FitPage, "fit_page", "Fit the whole page", "0"),
        command(Cmd::FocusBox, "focus_box", "Zoom to the selected line", "F"),
        command(Cmd::CutTool, "cut_tool", "Cutting tool", "S"),
        command(Cmd::CutGaps, "cut_gaps", "Cut the selected box at its gaps", "G"),
        command(Cmd::TightenSelected, "tighten_selected", "Tighten the selected box", "T"),
        command(Cmd::TightenPage, "tighten_page", "Tighten every box on this page", "Shift+T"),
        command(Cmd::ExpandSelected, "expand_selected", "Expand the selected box on all four sides", "E"),
        command(Cmd::ExpandSelectedAlt, "expand_selected_alt", "Expand the selected box (additional key)", "]"),
        command(Cmd::ExpandPage, "expand_page", "Expand every box on this page", "Shift+E"),
        command(Cmd::ShrinkSelected, "shrink_selected", "Shrink the selected box on all four sides", "["),
        command(Cmd::UniformSelected, "uniform_selected", "Match the selected box to the usual line thickness", "U"),
        command(Cmd::UniformPage, "uniform_page", "Match every body line to the usual line thickness", "Shift+U"),
        command(Cmd::InferRuby, "infer_ruby", "Infer ruby on this page", "R"),
        command(Cmd::SplitRubyPage, "split_ruby_page", "Split ruby per character on this page", ""),
        command(Cmd::SplitRubyBook, "split_ruby_book", "Split ruby per character in the whole book", ""),
        command(Cmd::GuessTypes, "guess_types", "Guess page types", ""),
        command(Cmd::TidyBook, "tidy_book", "Tidy punctuation in the whole book", ""),
        command(Cmd::RemoveRubyBoxes, "remove_ruby_boxes", "Remove every furigana box on this page", ""),
        command(Cmd::Profiles, "profiles", "Profiles (named sets of settings)…", ""),
        command(Cmd::MarkBook, "mark_book", "Find page numbers, headers and chapter titles", ""),
        command(Cmd::SplitSpreads, "split_spreads", "Split two-page spreads…", ""),
        command(Cmd::Join, "join", "Join the picked boxes (or the selected one with the next)", "J"),
        command(Cmd::JoinAxis, "join_axis", "Join every box below in this column / along this row", "Shift+J"),
        command(Cmd::OrderTool, "order_tool", "Set the reading order by clicking boxes", "O"),
        command(Cmd::AutoOrder, "auto_order", "Sort the reading order automatically again", ""),
        command(Cmd::MoveEarlier, "move_earlier", "Move the selected line earlier in reading order", ","),
        command(Cmd::MoveLater, "move_later", "Move the selected line later in reading order", "."),
        command(Cmd::SelectAll, "select_all", "Pick every box on this page (in the Check view: select the line's text)", "Ctrl+A"),
        command(Cmd::ClearBoxes, "clear_boxes", "Remove every box on this page", ""),
        command(Cmd::WorkflowStart, "workflow_start", "Run the page workflow on this page", "Ctrl+W"),
        command(Cmd::WorkflowContinue, "workflow_continue", "Workflow: done with this step, continue", "Ctrl+Enter"),
        command(Cmd::FineSteps, "fine_steps", "Fine box steps: arrow keys move a box edge 1 pixel at a time (on/off)", "X"),
    ];
    for r in PageRole::ALL {
        v.push(command(Cmd::PageType(r), &format!("page_type_{}", r as usize), format!("Page type: {}", r.label()), ""));
    }
    for (i, k) in LineKind::ALL.iter().enumerate() {
        v.push(command(Cmd::LineKind(*k), &format!("line_kind_{i}"), format!("Line type: {}", k.label()), ["1", "2", "3", "4", "5", "6", "7", "8", "9"][i]));
    }
    v
}

pub fn command_shortcut(settings: &AppSettings, spec: &CommandSpec) -> Option<crate::shortcuts::Shortcut> {
    crate::shortcuts::binding_or_default(&settings.shortcuts, &spec.id, spec.default)
}

/// Assign a key and clear it from any other command. Returns the old command's name.
pub fn assign_shortcut(settings: &mut AppSettings, specs: &[CommandSpec], id: &str, shortcut: crate::shortcuts::Shortcut) -> Option<String> {
    let mut moved = None;
    for c in specs {
        if c.id != id && command_shortcut(settings, c) == Some(shortcut) {
            moved = Some(c.name.clone());
            settings.shortcuts.insert(c.id.clone(), None);
        }
    }
    settings.shortcuts.insert(id.to_string(), Some(shortcut));
    moved
}

impl App {
    /// Current label for buttons and hover help; blank when the person unassigned the key.
    pub fn key_label(&self, id: &str) -> String {
        commands().iter().find(|c| c.id == id).and_then(|c| command_shortcut(&self.settings, c)).map(|s| s.label()).unwrap_or_default()
    }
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
            self.reveal_selection = true;
            if self.mode != Mode::Page && self.mode != Mode::Check {
                self.mode = Mode::Check;
            }
            self.check_ruby = false;
        }
    }

    pub fn run(&mut self, ctx: &egui::Context, c: Cmd) {
        match c {
            Cmd::View(m) => self.mode = m,
            Cmd::CommandPalette => self.palette = Some(Palette { just_opened: true, ..Default::default() }),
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
            Cmd::FirstPage => self.go_page(0),
            Cmd::NextPage => self.go_page((self.cur + 1).min(self.pr.pages.len().saturating_sub(1))),
            Cmd::PrevPage => self.go_page(self.cur.saturating_sub(1)),
            Cmd::LastPage => self.go_page(self.pr.pages.len().saturating_sub(1)),
            Cmd::NextToCheck => self.next_unchecked_page(),
            Cmd::ConfirmNext => {
                let keep_editing = ctx.egui_wants_keyboard_input();
                self.confirm_and_next();
                if keep_editing {
                    self.focus_editor = true;
                }
            }
            Cmd::EditLine => self.focus_editor = true,
            Cmd::DeleteSelection => self.delete_selection(),
            Cmd::ToggleParagraph => {
                if let Some(l) = self.sel_line_mut() {
                    l.new_paragraph = match l.new_paragraph {
                        None => Some(true),
                        Some(true) => Some(false),
                        Some(false) => None,
                    };
                    self.changed();
                }
            }
            Cmd::Ruby => {
                if self.mode == Mode::Check && self.check_ruby {
                    let item = self.page().map(crate::checkview::ruby_items).unwrap_or_default().into_iter().find(|it| Some(it.key()) == self.ruby_sel);
                    if let Some(it) = item {
                        if !it.loose() {
                            self.open_ruby_range(it.line_id, it.a, it.b, it.reading.clone());
                        }
                    }
                } else {
                    self.open_ruby();
                }
            }
            Cmd::Emphasis => self.wrap_emphasis(Some(EmphasisStyle::Auto)),
            Cmd::SplitCursor => self.split_at_text_cursor(),
            Cmd::RubyCheck => {
                self.mode = Mode::Check;
                self.check_ruby = !self.check_ruby;
            }
            Cmd::RubyPerKanji | Cmd::RubyWhole => {
                if self.mode == Mode::Check && self.check_ruby {
                    let item = self.page().map(crate::checkview::ruby_items).unwrap_or_default().into_iter().find(|it| Some(it.key()) == self.ruby_sel);
                    if let Some(it) = item {
                        if matches!(c, Cmd::RubyPerKanji) {
                            self.ruby_per_kanji(&it);
                        } else {
                            self.ruby_whole(&it);
                        }
                    }
                }
            }
            Cmd::ZoomIn | Cmd::ZoomInAlternate | Cmd::ZoomOut => {
                let factor = if self.mode == Mode::Check {
                    if matches!(c, Cmd::ZoomOut) { 1.0 / 1.2 } else { 1.2 }
                } else if matches!(c, Cmd::ZoomOut) {
                    1.0 / 1.25
                } else {
                    1.25
                };
                if self.mode == Mode::Check {
                    self.settings.check_zoom = (self.settings.check_zoom * factor).clamp(0.3, 5.0);
                    self.settings.save();
                } else {
                    self.zoom = (self.zoom * factor).clamp(0.3, 16.0);
                }
            }
            Cmd::FitPage => {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            Cmd::FocusBox => {
                if self.mode == Mode::Check {
                    self.reveal_selection = true;
                } else {
                    self.zoom_selection = true;
                }
            }
            Cmd::CutTool => {
                self.split_tool = !self.split_tool;
                self.split_k = None;
                if self.split_tool {
                    self.mode = Mode::Page;
                }
            }
            Cmd::CutGaps => self.split_selected_at_gaps(),
            Cmd::TightenSelected => {
                if self.sel.is_some() {
                    self.tighten_selected_box(ctx);
                } else {
                    self.tighten_page_boxes(ctx);
                }
            }
            Cmd::TightenPage => self.tighten_page_boxes(ctx),
            Cmd::ExpandSelected | Cmd::ExpandSelectedAlt => self.expand_selected_box(8.0),
            Cmd::ExpandPage => self.expand_page_boxes(8.0),
            Cmd::ShrinkSelected => self.expand_selected_box(-8.0),
            Cmd::UniformSelected => {
                if self.sel.is_some() {
                    self.uniform_thickness_selected();
                } else {
                    self.uniform_thickness_page();
                }
            }
            Cmd::UniformPage => self.uniform_thickness_page(),
            Cmd::InferRuby => self.infer_ruby_page(ctx),
            Cmd::SplitRubyPage => self.split_ruby_auto(false),
            Cmd::SplitRubyBook => self.split_ruby_auto(true),
            Cmd::GuessTypes => self.start_page_survey(true),
            Cmd::TidyBook => self.tidy_book(),
            Cmd::RemoveRubyBoxes => {
                let n = self.remove_ruby_boxes();
                self.notify(format!("Removed {n} furigana box(es) from this page."));
            }
            Cmd::Profiles => self.show_profiles = true,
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
            Cmd::MoveEarlier => self.move_in_order(-1),
            Cmd::MoveLater => self.move_in_order(1),
            Cmd::SelectAll => {
                if self.mode == Mode::Check && self.sel.is_some() && !self.check_ruby {
                    // in the Check view: all the text of the line being checked
                    self.focus_editor = true;
                    self.select_all_text = true;
                } else {
                    self.mode = Mode::Page;
                    self.select_all_boxes();
                }
            }
            Cmd::ClearBoxes => self.clear_page_boxes(),
            Cmd::WorkflowStart => self.start_workflow(ctx, false),
            Cmd::WorkflowContinue => {
                if self.workflow.is_some() {
                    self.continue_workflow(ctx);
                }
            }
            Cmd::FineSteps => {
                self.settings.fine_steps = !self.settings.fine_steps;
                self.settings.save();
                self.notify(if self.settings.fine_steps { "Fine steps on: arrow keys move a box edge 1 pixel at a time".to_string() } else { format!("Fine steps off: arrow keys move a box edge {}", self.box_step_label()) });
            }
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
                    self.set_kind_selection(k);
                }
            }
        }
    }

    /// Configurable command keys. A capture consumes the next complete key combination;
    /// assigning it moves that combination away from any other command.
    pub fn global_keys(&mut self, ctx: &egui::Context) {
        if self.capture_binding.is_some() {
            let event = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
            });
            if let Some((key, modifiers)) = event {
                if key == Key::Escape {
                    self.capture_binding = None;
                } else {
                    let shortcut = crate::shortcuts::Shortcut { key, command: modifiers.command, shift: modifiers.shift, alt: modifiers.alt };
                    let id = self.capture_binding.take().unwrap();
                    let specs = commands();
                    let command_name = specs.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or(id.clone());
                    let moved = assign_shortcut(&mut self.settings, &specs, &id, shortcut);
                    self.settings.save();
                    self.notify(if let Some(old) = moved {
                        format!("{} → {} (moved from {})", shortcut.label(), command_name, old)
                    } else {
                        format!("{} → {}", shortcut.label(), command_name)
                    });
                }
                // A captured key is settings input, never also an editor or canvas action.
                ctx.input_mut(|i| i.events.clear());
            }
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let modal = self.modal_open() || self.ruby.is_some();
        let specs = commands();
        let bound: Vec<(Cmd, Option<crate::shortcuts::Shortcut>)> = specs.iter().map(|c| (c.cmd, command_shortcut(&self.settings, c))).collect();
        let mut todo = vec![];
        ctx.input_mut(|i| {
            for (cmd, shortcut) in bound {
                let Some(shortcut) = shortcut else { continue };
                let ruby_mode = self.mode == Mode::Check && self.check_ruby;
                if (self.split_tool && matches!(cmd, Cmd::ConfirmNext))
                    || (ruby_mode && matches!(cmd, Cmd::ConfirmNext | Cmd::DeleteSelection | Cmd::EditLine))
                    || (self.mode == Mode::Layout && matches!(cmd, Cmd::DeleteSelection))
                {
                    continue;
                }
                if typing && !shortcut.works_while_typing() {
                    continue;
                }
                if modal && !shortcut.command {
                    continue;
                }
                if shortcut.consume(i) {
                    todo.push(cmd);
                }
            }
        });
        for c in todo {
            self.run(ctx, c);
        }
    }

    /// Search, capture, clear and restore command shortcuts. Standard text-editing and
    /// directional box gestures are listed separately because they are not command keys.
    pub fn shortcuts_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Command shortcuts");
        ui.label(RichText::new("Click a shortcut, then press the new key combination. Esc cancels capture. A moved combination is cleared from its old command.").small().color(MUTED));
        ui.add_space(6.0);
        let mut reset_all = false;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.key_query).hint_text("Find a command or shortcut…").desired_width(310.0));
            if ui.button("Restore all defaults").clicked() {
                reset_all = true;
            }
        });
        if reset_all {
            self.settings.shortcuts.clear();
            self.capture_binding = None;
            self.settings.save();
            self.notify("All command shortcuts restored to their defaults");
        }
        if let Some(id) = self.capture_binding.clone() {
            let name = commands().iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or(id);
            ui.add_space(6.0);
            egui::Frame::new().fill(ACCENT.gamma_multiply(0.35)).stroke(Stroke::new(1.0, ACCENT)).corner_radius(5.0).inner_margin(egui::Margin::symmetric(8, 5)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Press keys for “{name}”…")).strong());
                    if ui.small_button("Cancel").clicked() {
                        self.capture_binding = None;
                    }
                });
            });
        }
        ui.add_space(6.0);
        let query = self.key_query.to_lowercase();
        let rows: Vec<(String, String, String, Option<crate::shortcuts::Shortcut>)> = commands()
            .iter()
            .filter(|c| query.is_empty() || c.name.to_lowercase().contains(&query) || command_shortcut(&self.settings, c).is_some_and(|s| s.label().to_lowercase().contains(&query)))
            .map(|c| (c.id.clone(), c.name.clone(), c.default.to_string(), command_shortcut(&self.settings, c)))
            .collect();
        let mut capture = None;
        let mut clear = None;
        let mut restore = None;
        egui::Grid::new("configurable-shortcuts").striped(true).num_columns(4).spacing([8.0, 5.0]).show(ui, |ui| {
            for (id, name, default, shortcut) in rows {
                ui.label(name).on_hover_text(if default.is_empty() { "No built-in shortcut".into() } else { format!("Built-in shortcut: {default}") });
                let label = shortcut.map(|s| s.label()).unwrap_or_else(|| "＋ Assign".into());
                let selected = self.capture_binding.as_deref() == Some(id.as_str());
                if ui.add(egui::Button::new(label).min_size(Vec2::new(132.0, 22.0)).fill(if selected { ACCENT.gamma_multiply(0.65) } else { BG3 })).clicked() {
                    capture = Some(id.clone());
                }
                if ui.small_button("Clear").on_hover_text("Leave this command without a keyboard shortcut").clicked() {
                    clear = Some(id.clone());
                }
                if ui.small_button("↺").on_hover_text(if default.is_empty() { "Built in: unassigned".into() } else { format!("Restore built-in shortcut: {default}") }).clicked() {
                    restore = Some(id.clone());
                }
                ui.end_row();
            }
        });
        if let Some(id) = capture {
            self.capture_binding = Some(id);
        }
        if let Some(id) = clear {
            self.settings.shortcuts.insert(id, None);
            self.capture_binding = None;
            self.settings.save();
        }
        if let Some(id) = restore {
            self.settings.shortcuts.remove(&id);
            self.capture_binding = None;
            self.settings.save();
        }
        ui.add_space(10.0);
        ui.separator();
        ui.heading("Fixed editing gestures");
        ui.label(RichText::new("These directional and mouse conveniences stay available alongside your command shortcuts.").small().color(MUTED));
        egui::Grid::new("fixed-editing-keys").striped(true).show(ui, |ui| {
            for (keys, description) in [
                ("↑ ↓ ← →", "Previous / next line; move the text cursor normally while editing"),
                ("Shift / Ctrl + arrows", "Push out / pull in one edge of the selected box"),
                ("Alt + arrows", "Move the selected box (add Shift for a one-pixel move)"),
                ("Ctrl+wheel", "Zoom around the pointer"),
                ("Alt+← / Alt+→ (ruby window)", "Grow the selected ruby range; add Shift to shrink it"),
                ("Esc", "Leave a text box, cancel capture, or stop the current tool"),
                ("Ctrl+click / Shift+drag", "Pick several boxes; right/middle drag pans the scan"),
            ] {
                ui.label(RichText::new(keys).strong().monospace());
                ui.label(description);
                ui.end_row();
            }
        });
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
            an.emph = an.emph.into_iter().map(|e| Emphasis { a: if e.a >= end { shift(e.a) } else { e.a }, b: shift(e.b), style: e.style }).filter(|e| e.a < e.b).collect();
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
        let list: Vec<(Cmd, String, String)> = commands()
            .iter()
            .filter_map(|c| {
                let keys = command_shortcut(&self.settings, c).map(|s| s.label()).unwrap_or_else(|| "Unassigned".into());
                words.iter().all(|w| c.name.to_lowercase().contains(w) || keys.to_lowercase().contains(w)).then(|| (c.cmd, c.name.clone(), keys))
            })
            .collect();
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
                            ui.label(RichText::new(keys.as_str()).small().monospace().color(MUTED));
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
            self.reveal_selection = true;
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
        let confirm = commands().iter().find(|c| c.id == "confirm_next").and_then(|c| command_shortcut(&self.settings, c));
        let (left, right, esc, enter, digit) = ctx.input_mut(|i| {
            let mut d = None;
            for (j, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9].iter().enumerate() {
                if i.consume_key(M::NONE, *key) {
                    d = Some(j);
                }
            }
            let l = i.consume_key(M::NONE, Key::ArrowLeft) | i.consume_key(M::NONE, Key::ArrowUp);
            let r = i.consume_key(M::NONE, Key::ArrowRight) | i.consume_key(M::NONE, Key::ArrowDown);
            (l, r, i.consume_key(M::NONE, Key::Escape), confirm.is_some_and(|s| s.consume(i)), d)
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
        assert!(commands().iter().any(|c| c.name.contains("Read this page") && c.default == "F5"));
    }

    #[test]
    fn command_ids_and_default_shortcuts_are_stable_and_valid() {
        let specs = commands();
        let ids: std::collections::HashSet<&str> = specs.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), specs.len(), "saved settings need unique command ids");
        for c in &specs {
            if !c.default.is_empty() {
                assert!(crate::shortcuts::parse_shortcut(c.default).is_some(), "{} has an invalid default", c.id);
            }
        }
        let mut settings = AppSettings::default();
        let read = specs.iter().find(|c| c.id == "read_page").unwrap();
        assert_eq!(command_shortcut(&settings, read).unwrap().label(), "F5");
        settings.shortcuts.insert("read_page".into(), None);
        assert_eq!(command_shortcut(&settings, read), None);
        settings.shortcuts.remove("read_page");
        assert_eq!(command_shortcut(&settings, read).unwrap().label(), "F5");

        let save_shortcut = crate::shortcuts::parse_shortcut("Ctrl+S").unwrap();
        let moved = assign_shortcut(&mut settings, &specs, "read_page", save_shortcut);
        assert_eq!(moved.as_deref(), Some("Save the project"));
        assert_eq!(command_shortcut(&settings, read), Some(save_shortcut));
        let save = specs.iter().find(|c| c.id == "save").unwrap();
        assert_eq!(command_shortcut(&settings, save), None, "a moved key must not run two commands");
    }
}
