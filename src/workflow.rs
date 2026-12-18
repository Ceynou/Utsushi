//! The page workflow: a list of steps run one after the other on a page, so a page goes from
//! rough boxes to read, linked text with little left to do by hand. Automatic steps run by
//! themselves; at a step for the person (adjusting boxes, checking) the workflow waits for
//! Continue. The steps, their order and which ones run are kept in the settings.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText, Ui, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Remove the furigana boxes found so far (they are found again from the ink later).
    RemoveRuby,
    /// Measure the page's tilt from its text and turn it straight.
    Straighten,
    /// The person adjusts the boxes roughly.
    EditBoxes,
    /// Fit every text line: tighten to its ink, grow where ink is cut, same width for all.
    FitLines,
    /// Furigana boxes from ink lying outside every box.
    NearbyInk,
    /// The person checks the boxes.
    Verify,
    /// Read every box of the page again, keeping the boxes, and link the furigana.
    Reread,
}

impl Step {
    pub const ALL: [Step; 7] = [Step::RemoveRuby, Step::Straighten, Step::EditBoxes, Step::FitLines, Step::NearbyInk, Step::Verify, Step::Reread];

    pub fn label(self) -> &'static str {
        match self {
            Step::RemoveRuby => "Remove the furigana boxes",
            Step::Straighten => "Straighten the page (angle from the text)",
            Step::EditBoxes => "You: adjust the boxes roughly",
            Step::FitLines => "Fit every line (tighten, grow where ink is cut, same width)",
            Step::NearbyInk => "Furigana boxes from nearby ink",
            Step::Verify => "You: check the boxes",
            Step::Reread => "Read the page again (boxes kept) and link furigana",
        }
    }

    /// A step that waits for the person.
    pub fn is_manual(self) -> bool {
        matches!(self, Step::EditBoxes | Step::Verify)
    }

    /// What the person is asked to do at a manual step.
    pub fn ask(self) -> &'static str {
        match self {
            Step::EditBoxes => "Adjust the boxes roughly: draw missing lines, remove wrong ones, join or cut. Sizes are fitted next.",
            Step::Verify => "Check the boxes: furigana in yellow, lines in blue. Fix anything wrong, then the page is read again.",
            _ => "",
        }
    }
}

/// The steps in order, each switched on or off.
pub fn default_steps() -> Vec<(Step, bool)> {
    Step::ALL.iter().map(|s| (*s, true)).collect()
}

/// Every step appears once: missing ones are added (switched off), unknown repeats dropped.
pub fn complete(steps: &[(Step, bool)]) -> Vec<(Step, bool)> {
    let mut out: Vec<(Step, bool)> = vec![];
    for (s, on) in steps {
        if !out.iter().any(|(x, _)| x == s) {
            out.push((*s, *on));
        }
    }
    for s in Step::ALL {
        if !out.iter().any(|(x, _)| *x == s) {
            out.push((s, false));
        }
    }
    out
}

/// A workflow running on one page.
#[derive(Clone, Debug)]
pub struct Run {
    pub page_id: u64,
    /// The steps switched on, in order.
    pub steps: Vec<Step>,
    /// The step being done (or waited for).
    pub at: usize,
    /// Go on with the next page that has text when this one is done.
    pub whole_book: bool,
    /// Notes of what each automatic step did.
    pub notes: Vec<String>,
    /// Waiting for the reader to finish reading the page.
    pub reading: bool,
}

impl App {
    /// Start the workflow on the current page.
    pub fn start_workflow(&mut self, ctx: &egui::Context, whole_book: bool) {
        let Some(page) = self.page() else { return };
        let steps: Vec<Step> = complete(&self.settings.workflow).into_iter().filter(|(_, on)| *on).map(|(s, _)| s).collect();
        if steps.is_empty() {
            self.warn("Every workflow step is switched off (Workflow menu).");
            return;
        }
        self.workflow = Some(Run { page_id: page.id, steps, at: 0, whole_book, notes: vec![], reading: false });
        self.mode = Mode::Page;
        self.advance_workflow(ctx);
    }

    /// Run automatic steps until one waits for the person, or the workflow ends.
    pub fn advance_workflow(&mut self, ctx: &egui::Context) {
        loop {
            let Some(run) = self.workflow.clone() else { return };
            if run.reading {
                return;
            }
            if self.page().map(|p| p.id) != Some(run.page_id) {
                // the person went to another page: the workflow follows only its own page
                match self.pr.pages.iter().position(|p| p.id == run.page_id) {
                    Some(i) => self.go_page(i),
                    None => {
                        self.workflow = None;
                        return;
                    }
                }
            }
            let Some(&step) = run.steps.get(run.at) else {
                self.finish_workflow_page(ctx);
                return;
            };
            if step.is_manual() {
                self.mode = Mode::Page;
                return;
            }
            let note = self.run_step(ctx, step);
            if let Some(r) = self.workflow.as_mut() {
                r.notes.push(format!("{}: {note}", step.label()));
                if step == Step::Reread && r.reading {
                    // wait for the reader; the worker's answer moves the workflow on
                    r.at += 1;
                    return;
                }
                r.at += 1;
            }
        }
    }

    /// The person finished a manual step.
    pub fn continue_workflow(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.workflow.as_mut() {
            if r.reading {
                return;
            }
            r.at += 1;
        }
        self.advance_workflow(ctx);
    }

    /// The page is done: go on with the next page in a whole-book run, or stop.
    fn finish_workflow_page(&mut self, ctx: &egui::Context) {
        let Some(run) = self.workflow.take() else { return };
        let Some(pi) = self.pr.pages.iter().position(|p| p.id == run.page_id) else { return };
        if run.whole_book {
            if let Some(next) = (pi + 1..self.pr.pages.len()).find(|&i| self.pr.pages[i].role.has_text() && !self.pr.pages[i].lines.is_empty()) {
                self.go_page(next);
                self.notify(format!("Page {} done — workflow on page {}", pi + 1, next + 1));
                self.start_workflow(ctx, true);
                return;
            }
        }
        self.mode = Mode::Check;
        self.check_ruby = false;
        self.sel = self.page().and_then(|p| p.lines.iter().find(|l| l.kind.in_book() && !l.verified).map(|l| l.id));
        self.reveal_selection = true;
        self.notify(format!("Workflow done on page {}: check its text now.", pi + 1));
    }

    /// The reader finished a page: a workflow waiting for it goes on.
    pub fn workflow_page_read(&mut self, ctx: &egui::Context, page_id: u64) {
        let waiting = self.workflow.as_ref().is_some_and(|r| r.reading && r.page_id == page_id);
        if waiting {
            if let Some(r) = self.workflow.as_mut() {
                r.reading = false;
            }
            self.advance_workflow(ctx);
        }
    }

    fn run_step(&mut self, ctx: &egui::Context, step: Step) -> String {
        match step {
            Step::RemoveRuby => {
                let n = Some(self.remove_ruby_boxes());
                format!("{} furigana box(es) removed", n.unwrap_or(0))
            }
            Step::Straighten => {
                let before = self.page().map(|p| p.angle).unwrap_or(0.0);
                self.find_page_angle(ctx);
                let after = self.page().map(|p| p.angle).unwrap_or(0.0);
                if (after - before).abs() < crate::skew::MIN_ANGLE {
                    format!("already straight ({after:+.2}°)")
                } else {
                    format!("turned {after:+.2}°")
                }
            }
            Step::FitLines => self.fit_page_lines(ctx),
            Step::NearbyInk => self.add_ink_ruby_boxes(ctx),
            Step::Reread => {
                let n = self.page().map(|p| p.lines.len()).unwrap_or(0);
                if n == 0 || self.worker.is_busy() {
                    return if n == 0 { "no boxes to read".into() } else { "the reader is busy: read the page later (Ctrl+F5)".into() };
                }
                self.reread_page_lines();
                if let Some(r) = self.workflow.as_mut() {
                    r.reading = true;
                }
                format!("reading {n} box(es)…")
            }
            Step::EditBoxes | Step::Verify => String::new(),
        }
    }

    /// Fit every text line of the page: shrink to its ink, grow where ink is cut, and give
    /// all body lines the same width, centred on their characters.
    pub fn fit_page_lines(&mut self, ctx: &egui::Context) -> String {
        let Some(img) = self.leveled_page_image_blocking(ctx) else { return "the page picture could not be opened".into() };
        let pad = self.pr.detect.pad;
        let Some(page) = self.page() else { return String::new() };
        let em = crate::views::page_em(page);
        let size = page.size.map(|(w, h)| (w as f32, h as f32)).unwrap_or((img.width() as f32, img.height() as f32));
        let mut lines = page.lines.clone();
        self.snapshot();
        let outs = crate::layout::tighten_page_lines(&img, &mut lines, pad, em, false);
        // grow where characters stick out, then the same width for every body line
        let mut grown = 0;
        for o in outs.iter().filter(|o| o.could_expand) {
            if let Some(l) = lines.iter_mut().find(|l| l.id == o.line_id && l.kind != LineKind::Ruby) {
                l.bbox = l.bbox.union(&o.expanded).clamp(size.0, size.1);
                crate::layout::refresh_char_positions(l);
                grown += 1;
            }
        }
        let width = crate::layout::normalize_line_thickness(&mut lines, size.0, size.1);
        let shrunk = outs.iter().filter(|o| o.shrank).count();
        if let Some(p) = self.page_mut() {
            p.lines = lines;
        }
        self.crops.clear();
        self.bulk_report = None;
        self.changed();
        match width {
            Some(w) => format!("{shrunk} tightened, {grown} grown, all {w:.0} px wide"),
            None => format!("{shrunk} tightened, {grown} grown"),
        }
    }

    /// Add furigana boxes for ink outside every box (no reading yet: the page is read later).
    pub fn add_ink_ruby_boxes(&mut self, ctx: &egui::Context) -> String {
        let Some(img) = self.leveled_page_image_blocking(ctx) else { return "the page picture could not be opened".into() };
        let Some(page) = self.page() else { return String::new() };
        let found = crate::inkruby::find(&img, &page.lines, None);
        if found.is_empty() {
            return "no furigana-sized ink outside the boxes".into();
        }
        self.snapshot();
        let ids: Vec<u64> = found.iter().map(|_| self.pr.new_id()).collect();
        let vb = self.pr.info.vertical;
        let forced = self.pr.detect.scan_dir.forced();
        if let Some(p) = self.page_mut() {
            for r in &found {
                if let Some(t) = r.parent_trim {
                    if let Some(l) = p.lines.iter_mut().find(|l| l.id == r.parent_id) {
                        l.bbox = t;
                        crate::layout::refresh_char_positions(l);
                    }
                }
            }
            for (r, id) in found.iter().zip(&ids) {
                let mut l = Line::new(*id, r.bbox, r.vertical);
                l.kind = LineKind::Ruby;
                l.score = 1.0;
                p.lines.push(l);
            }
            if !p.manual_order {
                let pv = forced.or_else(|| lines_vertical(&p.lines)).unwrap_or(vb);
                crate::ocr::reading_order(&mut p.lines, pv);
            }
        }
        self.crops.clear();
        self.bulk_report = None;
        self.changed();
        format!("{} furigana box(es) added", found.len())
    }

    /// The bar over the page while a workflow runs: where it is and what to do.
    pub fn workflow_bar(&mut self, ui: &mut Ui) {
        let Some(run) = self.workflow.clone() else { return };
        let ctx = ui.ctx().clone();
        let n = run.steps.len();
        let step = run.steps.get(run.at).copied();
        let mut cont = false;
        let mut stop = false;
        let cont_key = self.key_label("workflow_continue");
        egui::Frame::new().fill(Color32::from_rgb(34, 44, 60)).stroke(egui::Stroke::new(1.0, ACCENT)).corner_radius(4.0).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 3.0);
                let page_no = self.pr.pages.iter().position(|p| p.id == run.page_id).map(|i| i + 1).unwrap_or(0);
                ui.label(RichText::new(format!("Workflow · page {page_no} · step {} of {n}", (run.at + 1).min(n))).small().strong().color(ACCENT));
                match step {
                    _ if run.reading => {
                        ui.label(RichText::new("Reading the page…").small().color(Color32::WHITE));
                    }
                    Some(s) if s.is_manual() => {
                        ui.label(RichText::new(s.ask()).small().color(Color32::WHITE));
                        let label = if cont_key.is_empty() { "Continue ▶".to_string() } else { format!("Continue ▶ ({cont_key})") };
                        if ui.button(RichText::new(label).strong().color(OK)).clicked() {
                            cont = true;
                        }
                    }
                    Some(s) => {
                        ui.label(RichText::new(s.label()).small());
                    }
                    None => {}
                }
                if ui.small_button("Stop").on_hover_text("Stop the workflow; what was done stays (Undo takes it back step by step)").clicked() {
                    stop = true;
                }
            });
            if let Some(last) = run.notes.last() {
                ui.label(RichText::new(format!("✓ {last}")).small().color(MUTED));
            }
        });
        if cont {
            self.continue_workflow(&ctx);
        }
        if stop {
            self.workflow = None;
            self.notify("Workflow stopped.");
        }
    }

    /// The Workflow menu: start it, and choose its steps and their order.
    pub fn workflow_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let start_key = self.key_label("workflow_start");
        ui.menu_button("Workflow ▾", |ui| {
            ui.set_min_width(330.0);
            let label = if start_key.is_empty() { "▶ Run on this page".to_string() } else { format!("▶ Run on this page ({start_key})") };
            if ui.button(RichText::new(label).strong()).clicked() {
                self.start_workflow(&ctx, false);
                ui.close();
            }
            if ui.button("▶▶ Run on this page and every later text page").on_hover_text("When a page is done, the workflow starts on the next page with text").clicked() {
                self.start_workflow(&ctx, true);
                ui.close();
            }
            ui.separator();
            ui.label(RichText::new("Steps (in order; untick to skip)").small().color(MUTED));
            let mut steps = complete(&self.settings.workflow);
            let mut changed = false;
            let mut swap: Option<(usize, usize)> = None;
            let len = steps.len();
            for (i, (s, on)) in steps.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() {
                        swap = Some((i, i - 1));
                    }
                    if ui.add_enabled(i + 1 < len, egui::Button::new("↓").small()).clicked() {
                        swap = Some((i, i + 1));
                    }
                    changed |= ui.checkbox(on, s.label()).changed();
                });
            }
            if let Some((a, b)) = swap {
                steps.swap(a, b);
                changed = true;
            }
            if ui.small_button("Usual steps and order").clicked() {
                steps = default_steps();
                changed = true;
            }
            if changed {
                self.settings.workflow = steps;
                self.settings.save();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_steps_are_completed_in_order() {
        let saved = vec![(Step::Reread, true), (Step::RemoveRuby, false), (Step::Reread, false)];
        let all = complete(&saved);
        assert_eq!(all.len(), Step::ALL.len());
        assert_eq!(all[0], (Step::Reread, true));
        assert_eq!(all[1], (Step::RemoveRuby, false));
        assert!(all[2..].iter().all(|(_, on)| !on));
        assert!(Step::EditBoxes.is_manual() && Step::Verify.is_manual() && !Step::FitLines.is_manual());
    }
}
