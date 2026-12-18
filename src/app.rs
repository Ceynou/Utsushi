//! The window: pages on the left, the work area in the middle (page, check, layout, book)
//! and the selected line's editor on the right.

use crate::model::*;
use crate::worker::{Config, Job, Msg, Worker};
use eframe::egui::{self, Color32, CornerRadius, Margin, Panel, RichText, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

pub const BG: Color32 = Color32::from_rgb(30, 31, 36);
pub const BG2: Color32 = Color32::from_rgb(39, 41, 48);
pub const BG3: Color32 = Color32::from_rgb(50, 53, 62);
pub const ACCENT: Color32 = Color32::from_rgb(232, 120, 84);
pub const OK: Color32 = Color32::from_rgb(110, 200, 120);
pub const WARN: Color32 = Color32::from_rgb(240, 180, 70);
pub const BAD: Color32 = Color32::from_rgb(235, 85, 85);
pub const MUTED: Color32 = Color32::from_rgb(150, 154, 166);

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AppSettings {
    pub model_dir: String,
    pub charspot_dir: String,
    pub pdf_dpi: u32,
    pub recent: Vec<PathBuf>,
    pub editor_font: f32,
    /// Size of the Check view's columns (1 = line pictures 54 px across).
    pub check_zoom: f32,
    /// Thickness of the close-up of the selected line, in pixels.
    pub closeup: f32,
    /// Put read characters on the book's square grid instead of where the reader saw them.
    pub grid_chars: bool,
    /// Read a box again after its size was changed.
    pub reread_after_resize: bool,
    /// Replace automatic and hand-entered ruby when boxes are read again.
    pub reread_replace_all_ruby: bool,
    /// Font files ("path|index"); empty = automatic.
    pub ui_font: String,
    pub book_font: String,
    /// Yomitan dictionaries (.zip files or unpacked folders) for ruby and reading checks.
    pub dicts: Vec<PathBuf>,
    /// Lines whose least sure character is below this count as unsure (0..1).
    pub conf_limit: f32,
    /// One character offered as a custom emphasis mark.
    pub emphasis_custom: String,
    /// Command-id → replacement shortcut; null means deliberately unassigned.
    pub shortcuts: crate::shortcuts::ShortcutMap,
    /// Book details every new book starts with (a series' author, label, credits, styling).
    pub default_info: Option<BookInfo>,
    /// The page workflow's steps, in order, each on or off.
    pub workflow: Vec<(crate::workflow::Step, bool)>,
    /// How far one arrow press moves a box edge, in page pixels (0 = 5% of the box's thickness).
    pub box_step: f32,
    /// Fine steps: one arrow press moves a box edge by a single pixel.
    pub fine_steps: bool,
    /// While a box edge is moved from the keyboard, keep that edge in view.
    pub follow_edge: bool,
    /// Colour each side of the selected box by whether ink still touches it.
    pub edge_ink: bool,
    /// The person's profiles (named sets of these settings).
    pub profiles: Vec<crate::profiles::Profile>,
    /// The profile last switched to ("" = none).
    pub profile: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            model_dir: String::new(),
            charspot_dir: String::new(),
            pdf_dpi: 300,
            recent: vec![],
            editor_font: 20.0,
            check_zoom: 0.50,
            closeup: 30.0,
            grid_chars: true,
            reread_after_resize: true,
            reread_replace_all_ruby: false,
            ui_font: String::new(),
            book_font: String::new(),
            dicts: vec![],
            conf_limit: 0.75,
            emphasis_custom: "※".into(),
            shortcuts: Default::default(),
            default_info: None,
            workflow: crate::workflow::default_steps(),
            box_step: 0.0,
            fine_steps: false,
            follow_edge: true,
            edge_ink: true,
            profiles: vec![],
            profile: String::new(),
        }
    }
}

impl AppSettings {
    fn path() -> PathBuf {
        crate::paths::config_dir().join("settings.json")
    }
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, serde_json::to_string_pretty(self).unwrap_or_default());
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Page,
    Check,
    Layout,
    Book,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drag {
    None,
    NewBox { x: f32, y: f32 },
    /// A rectangle that picks every box whose centre is inside it.
    Select { x: f32, y: f32 },
    /// A stroke across text boxes giving their reading order.
    OrderPath,
    /// The part of the page kept as its picture.
    Crop { x: f32, y: f32 },
    /// Changing the crop: a corner, an edge, or the whole of it moved.
    CropCorner { corner: u8 },
    CropEdge { edge: u8 },
    CropMove { dx: f32, dy: f32 },
    Move { id: u64, dx: f32, dy: f32 },
    Resize { id: u64, corner: u8 },
    Edge { id: u64, edge: u8 },
    NewZone { x: f32, y: f32 },
    MoveZone { idx: usize, dx: f32, dy: f32 },
    ResizeZone { idx: usize, corner: u8 },
    EdgeZone { idx: usize, edge: u8 },
}

/// Ruby being added: `a..b` are visible-character positions in the line.
pub struct RubyDialog {
    pub line_id: u64,
    pub a: usize,
    pub b: usize,
    pub reading: String,
    pub parts: Vec<String>,
    pub per_char: bool,
    pub just_opened: bool,
}

#[derive(Default)]
pub struct FindState {
    pub open: bool,
    pub find: String,
    pub replace: String,
    pub last: Option<(usize, u64)>,
    pub message: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BulkActionKind {
    TightenSingle(u64),
    TightenPage,
    InferRuby,
    InferRubyAndTighten,
}

#[derive(Clone, Debug)]
pub struct BulkActionReport {
    pub page_id: u64,
    pub kind: BulkActionKind,
    pub preview_only: bool,
    /// Furigana-from-ink proposals: new ruby boxes made from ink outside every box.
    pub nearby_ink: bool,
    pub ink_ruby: Vec<crate::inkruby::InkRuby>,
    pub outcomes: Vec<crate::layout::TightenOutcome>,
    pub ruby_links: Vec<crate::ocr::RubyLinkDetail>,
    pub newly_inferred_ruby: usize,
    pub total_ruby: usize,
    pub linked_readings: usize,
    pub shrunk_count: usize,
    pub unchanged_count: usize,
    pub past_ruby_count: usize,
    pub expandable_count: usize,
    pub show_overlay: bool,
    pub prompt_expand_open: bool,
}

impl BulkActionReport {
    pub fn summary_title(&self) -> String {
        let prefix = if self.preview_only { "Preview — " } else { "✓ " };
        if self.nearby_ink {
            let lines = {
                let mut ids: Vec<u64> = self.ink_ruby.iter().map(|r| r.parent_id).collect();
                ids.sort();
                ids.dedup();
                ids.len()
            };
            return if self.preview_only {
                format!("{prefix}Furigana from ink: {} new ruby box(es) beside {lines} line(s) · nothing changed yet", self.ink_ruby.len())
            } else {
                format!("{prefix}Furigana from ink: {} ruby box(es) added and sent to be read", self.ink_ruby.len())
            };
        }
        match self.kind {
            BulkActionKind::TightenSingle(_) => {
                if self.shrunk_count > 0 {
                    let ruby_note = if self.past_ruby_count > 0 { " (shrank past touching ruby)" } else { "" };
                    format!("{prefix}Tightened box: shrank to characters & ink{ruby_note}")
                } else {
                    format!("{prefix}Tighten box: already tight (no expansion)")
                }
            }
            BulkActionKind::TightenPage => {
                format!(
                    "{prefix}Bulk Tighten: {} shrank ({} past touching ruby) · {} unchanged · 0 expanded",
                    self.shrunk_count, self.past_ruby_count, self.unchanged_count
                )
            }
            BulkActionKind::InferRuby => {
                format!(
                    "{prefix}Infer Ruby: {} new ruby ({} total) · {} reading(s) linked · {} box(es) tightened ({} past ruby)",
                    self.newly_inferred_ruby,
                    self.total_ruby,
                    self.linked_readings.max(self.ruby_links.iter().filter(|r| !r.base_text.is_empty()).count()),
                    self.shrunk_count,
                    self.past_ruby_count
                )
            }
            BulkActionKind::InferRubyAndTighten => {
                format!(
                    "{prefix}Ruby & Bulk Tighten: {} new ruby ({} total) · {} box(es) shrank ({} past touching ruby)",
                    self.newly_inferred_ruby, self.total_ruby, self.shrunk_count, self.past_ruby_count
                )
            }
        }
    }

    pub fn ruby_pairs_summary(&self) -> String {
        let pairs: Vec<String> = self
            .ruby_links
            .iter()
            .filter(|r| !r.reading_text.is_empty())
            .map(|r| {
                let tag = if r.newly_inferred { "★" } else { "" };
                if r.base_text.is_empty() {
                    format!("{tag}《{}》", r.reading_text)
                } else {
                    format!("{tag}{}《{}》", r.base_text, r.reading_text)
                }
            })
            .collect();
        pairs.join("  ·  ")
    }
}

pub struct App {
    pub pr: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub last_change: Instant,
    pub settings: AppSettings,
    pub cur: usize,
    pub sel: Option<u64>,
    pub mode: Mode,
    pub images: HashMap<u64, Arc<RgbImage>>,
    pub image_order: Vec<u64>,
    pub loading: Option<(u64, Receiver<Result<RgbImage, String>>)>,
    pub load_error: Option<(u64, String)>,
    pub tex: Option<((u64, u8, u8), TextureHandle, [f32; 2])>,
    pub crops: HashMap<(u64, [i32; 7]), TextureHandle>,
    pub worker: Worker,
    pub zoom: f32,
    pub pan: Vec2,
    pub overlay_text: bool,
    pub show_char_boxes: bool,
    /// Straight guide lines over the page, to judge its angle.
    pub show_guides: bool,
    pub drag: Drag,
    pub ruby: Option<RubyDialog>,
    pub edit_sel: Option<(u64, usize, usize)>,
    pub find: FindState,
    pub toast: Option<(String, Instant, bool)>,
    pub log: Vec<String>,
    pub undo: Vec<(u64, Vec<Line>)>,
    pub zone_sel: Option<usize>,
    pub new_zone_kind: ZoneKind,
    pub preview: Option<(u64, DetectSettings, Vec<crate::layout::Found>)>,
    pub only_unchecked: bool,
    pub focus_editor: bool,
    /// Select the whole text of the line editor when it gets the focus.
    pub select_all_text: bool,
    /// The line whose typing already has its own undo step (until the editor is left).
    pub typing_undo_for: Option<u64>,
    /// A class name being typed in the editor's Style menu.
    pub new_class: String,
    /// Book details found on the book's pages, waiting to be used (Book view).
    pub meta_found: Option<Vec<crate::metadata::MetaSuggestion>>,
    /// The page workflow running now.
    pub workflow: Option<crate::workflow::Run>,
    /// The reader finished the page a workflow waits for: go on at the next frame.
    pub workflow_resume: Option<u64>,
    /// Keyboard navigation changed the selected box; reveal it if it is outside the page view.
    pub reveal_selection: bool,
    /// A part of the page (page pixels) to bring into view instead of the whole selected box:
    /// the edge being moved from the keyboard.
    pub reveal_area: Option<BBox>,
    /// Ink on each side of the selected box (left, top, right, bottom), for the box it was measured on.
    pub edge_ink_cache: Option<(u64, BBox, u8, u8, [usize; 4])>,
    /// The configurable focus-box command asks the canvas to zoom to the active line.
    pub zoom_selection: bool,
    pub book_cache: Option<(u64, crate::structure::Book)>,
    pub book_chapter: usize,
    pub book_spread: usize,
    pub show_settings: bool,
    pub show_keys: bool,
    pub show_profiles: bool,
    pub profiles_ui: crate::profiles::ProfilesUi,
    /// Reading models being downloaded: (finished, message) from the download thread.
    pub model_download: Option<std::sync::mpsc::Receiver<(bool, String)>>,
    pub model_download_msg: String,
    pub key_query: String,
    pub capture_binding: Option<String>,
    pub export_state: Arc<std::sync::Mutex<Option<(bool, String)>>>,
    pub exporting: bool,
    pub model_found: Option<PathBuf>,
    pub charspot_found: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub frame: u64,
    pub shot_requested: bool,
    pub shot_done: Arc<AtomicBool>,
    pub edit_gen: u64,
    pub check_first: usize,
    pub font_list: Option<Vec<crate::vtext::FontChoice>>,
    /// A box changed from the keyboard, read again once the keys rest.
    pub pending_reread: Option<(u64, Instant)>,
    pub preview_zone_sig: String,
    /// Visual diff and summary report for the last (or staged) bulk tightening / ruby inference.
    pub bulk_report: Option<BulkActionReport>,
    /// Live preview report while hovering over a tighten or ruby inference button.
    pub hover_report: Option<BulkActionReport>,
    /// The Check view lists ruby (furigana) only.
    pub check_ruby: bool,
    /// The ruby group picked in the ruby check: (line, first character; usize::MAX for a
    /// furigana box not linked to any line).
    pub ruby_sel: Option<(u64, usize)>,
    /// The page view's cutting tool is on: clicking the selected box splits it.
    pub split_tool: bool,
    /// The cut chosen from the keyboard (character boundary of the selected box).
    pub split_k: Option<usize>,
    pub split_opts: crate::tools::SplitPagesOpts,
    /// Pages being measured in the background for guessing their type: (results, total, done, guess when done).
    pub survey: Option<(Receiver<(u64, Option<PageStats>)>, usize, usize)>,
    /// The person's Yomitan dictionaries, loaded in the background.
    pub dict: Arc<crate::dict::Dict>,
    pub dict_loading: Option<Receiver<(crate::dict::Dict, Vec<String>)>>,
    pub palette: Option<crate::keys::Palette>,
    pub unsure: Option<crate::keys::UnsureList>,
    /// The guess picker: (line, character).
    pub alt_pick: Option<(u64, usize)>,
    /// Show only lines below the confidence limit.
    pub low_only: bool,
    /// Boxes picked together (Ctrl+click, Shift+drag).
    pub multi: Vec<u64>,
    /// The order tool is on: the next box clicked gets this place in the reading order.
    pub order_tool: Option<usize>,
    /// The stroke being drawn with the order tool (page pixels).
    pub order_path: Vec<(f32, f32)>,
    /// The crop tool is on: dragging sets the part of the page kept as its picture.
    pub crop_tool: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, open: Vec<PathBuf>) -> Self {
        let mut settings = if screenshot.is_some() { AppSettings::default() } else { AppSettings::load() };
        if (settings.editor_font - 24.0).abs() < 0.01 && (settings.closeup - 44.0).abs() < 0.01 {
            settings.editor_font = 20.0;
            settings.closeup = 30.0;
            settings.check_zoom = 0.50;
        }
        crate::vtext::install_fonts(&cc.egui_ctx, &settings.ui_font, &settings.book_font);
        setup_style(&cc.egui_ctx);
        std::thread::spawn(crate::paths::clean_cache_leftovers);
        let model_found = crate::ocr::find_ppocr(&settings.model_dir);
        let charspot_found = crate::ocr::find_charspot(&settings.charspot_dir);
        let mut app = App {
            pr: crate::sample::sample_project(),
            path: None,
            dirty: false,
            last_change: Instant::now(),
            settings,
            cur: 0,
            sel: None,
            mode: Mode::Check,
            images: HashMap::new(),
            image_order: vec![],
            loading: None,
            load_error: None,
            tex: None,
            crops: HashMap::new(),
            worker: Worker::start(cc.egui_ctx.clone()),
            zoom: 1.0,
            pan: Vec2::ZERO,
            overlay_text: false,
            show_char_boxes: true,
            show_guides: false,
            drag: Drag::None,
            ruby: None,
            edit_sel: None,
            find: FindState::default(),
            toast: None,
            log: vec![],
            undo: vec![],
            zone_sel: None,
            new_zone_kind: ZoneKind::TextArea,
            preview: None,
            only_unchecked: false,
            focus_editor: false,
            select_all_text: false,
            typing_undo_for: None,
            new_class: String::new(),
            meta_found: None,
            workflow: None,
            workflow_resume: None,
            reveal_selection: false,
            reveal_area: None,
            edge_ink_cache: None,
            zoom_selection: false,
            book_cache: None,
            book_chapter: 0,
            book_spread: 0,
            show_settings: false,
            show_keys: false,
            show_profiles: false,
            profiles_ui: Default::default(),
            model_download: None,
            model_download_msg: String::new(),
            key_query: String::new(),
            capture_binding: None,
            export_state: Arc::new(std::sync::Mutex::new(None)),
            exporting: false,
            model_found,
            charspot_found,
            screenshot: screenshot.clone(),
            frame: 0,
            shot_requested: false,
            shot_done: Arc::new(AtomicBool::new(false)),
            edit_gen: 0,
            check_first: 0,
            font_list: None,
            pending_reread: None,
            preview_zone_sig: String::new(),
            bulk_report: None,
            hover_report: None,
            check_ruby: false,
            ruby_sel: None,
            split_tool: false,
            split_k: None,
            split_opts: Default::default(),
            survey: None,
            dict: Arc::new(crate::dict::Dict::default()),
            dict_loading: None,
            palette: None,
            unsure: None,
            alt_pick: None,
            low_only: false,
            multi: vec![],
            order_tool: None,
            order_path: vec![],
            crop_tool: false,
        };
        app.load_dicts();
        let view_env = std::env::var("UTSUSHI_VIEW");
        let sample_only = open.is_empty();
        app.mode = match view_env.as_deref() {
            Ok("page") | Ok("preview") => Mode::Page,
            Ok("layout") => Mode::Layout,
            Ok("book") => Mode::Book,
            _ => Mode::Check,
        };
        app.check_ruby = view_env.as_deref() == Ok("ruby");
        if app.mode == Mode::Layout {
            app.pr.detect.detector = Detector::Layout;
        }
        // select an unsure line of the sample so the check view shows what it does
        app.sel = app.pr.pages[0].lines.iter().find(|l| l.min_conf() < 0.6).map(|l| l.id);
        if view_env.as_deref() == Ok("preview") {
            app.infer_ruby_and_tighten_page(&cc.egui_ctx);
        }
        // files named on the command line open even for a picture run; the last project
        // only opens for a normal start
        if let Some(p) = open.first().filter(|p| p.extension().is_some_and(|e| e == "json")) {
            app.open_project(p.clone());
            if let Ok(n) = std::env::var("UTSUSHI_PAGE").map(|s| s.parse::<usize>().unwrap_or(1)) {
                app.go_page(n.saturating_sub(1));
                app.sel = app.page().and_then(|p| p.lines.iter().find(|l| l.kind.in_book()).map(|l| l.id));
            }
        } else if !open.is_empty() {
            app.new_project_from(open);
        } else if screenshot.is_none() {
            if let Some(last) = app.settings.recent.first().cloned().filter(|p| p.exists()) {
                app.open_project(last);
            }
        }
        if let Ok(v) = view_env.as_deref() {
            app.mode = match v {
                "page" | "preview" | "cut" => Mode::Page,
                "layout" => Mode::Layout,
                "book" => Mode::Book,
                _ => Mode::Check,
            };
            app.split_tool = v == "cut";
            if app.split_tool {
                let cuts = app.sel_line().map(crate::tools::cut_points).unwrap_or_default();
                app.split_k = cuts.get(cuts.len() / 2).map(|c| c.0);
            }
            app.split_opts.open = v == "spread";
            match v {
                "palette" => app.palette = Some(crate::keys::Palette { query: "ruby".into(), just_opened: false, ..Default::default() }),
                "unsure" => app.open_unsure(),
                "alts" => app.open_alternatives(),
                "keys" | "shortcuts" => app.show_keys = true,
                "profiles" => app.show_profiles = true,
                _ => {}
            }
            if v == "spread" {
                app.mode = Mode::Page;
            }
            if v == "inkruby" {
                // the sample without its furigana boxes, and Nearby ink finding them again
                if screenshot.is_some() && sample_only {
                    app.pr.pages[0].lines.retain(|l| l.kind != LineKind::Ruby);
                }
                app.sel = None;
                app.preview_nearby_ink(&cc.egui_ctx, false);
                app.mode = Mode::Page;
            }
            if v == "edges" {
                // a box cutting its characters at the right and the far end, zoomed in on that end
                let cur = app.cur;
                if let Some(id) = app.sel {
                    if let Some(l) = app.pr.pages[cur].lines.iter_mut().find(|l| l.id == id) {
                        let b = l.bbox;
                        l.bbox = BBox::new(b.x0, b.y0, b.x1 - b.w() * 0.3, b.y1 - b.h() * 0.4);
                    }
                }
                app.zoom = 3.0;
                app.reveal_area = app.sel_line().map(|l| BBox::new(l.bbox.x0, l.bbox.y1 - 60.0, l.bbox.x1, l.bbox.y1 + 60.0));
                app.reveal_selection = true;
                app.mode = Mode::Page;
            }
            if v == "boxpicture" {
                // the selected box replaced by a picture file the person chose
                let pic = std::env::temp_dir().join("utsushi-box-picture.png");
                let img = image::RgbaImage::from_fn(48, 48, |x, y| {
                    let (dx, dy) = (x as f32 - 23.5, y as f32 - 23.5);
                    image::Rgba([180, 60, 60, if dx * dx + dy * dy < 400.0 { 255 } else { 0 }])
                });
                if img.save(&pic).is_ok() {
                    let cur = app.cur;
                    if let Some(id) = app.sel {
                        if let Some(l) = app.pr.pages[cur].lines.iter_mut().find(|l| l.id == id) {
                            l.as_picture = true;
                            l.picture_file = Some(pic.to_string_lossy().into_owned());
                        }
                    }
                }
                app.mode = Mode::Page;
            }
                        if v == "workflow" {
                // the page workflow waiting at its first step for the person
                app.start_workflow(&cc.egui_ctx, false);
            }
            if v == "angle" {
                // a tilted page with straight guide lines
                let cur = app.cur;
                app.set_page_angle(cur, 2.0, true);
                app.show_guides = true;
                app.mode = Mode::Page;
            }
        }
        app
    }

    // ------------------------------------------------------------ bookkeeping

    pub fn notify(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.log.push(s.clone());
        self.toast = Some((s, Instant::now(), false));
    }
    pub fn warn(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.log.push(format!("⚠ {s}"));
        self.toast = Some((s, Instant::now(), true));
    }
    pub fn changed(&mut self) {
        self.dirty = true;
        self.last_change = Instant::now();
        self.edit_gen += 1;
    }
    pub fn snapshot(&mut self) {
        if let Some(p) = self.pr.pages.get(self.cur) {
            self.undo.push((p.id, p.lines.clone()));
            if self.undo.len() > 80 {
                self.undo.remove(0);
            }
        }
    }
    pub fn undo(&mut self) {
        if let Some((pid, lines)) = self.undo.pop() {
            if let Some(i) = self.pr.pages.iter().position(|p| p.id == pid) {
                self.pr.pages[i].lines = lines;
                self.cur = i;
                self.crops.clear();
                self.bulk_report = None;
                self.hover_report = None;
                self.changed();
                self.notify("Undone");
            }
        }
    }
    pub fn page(&self) -> Option<&Page> {
        self.pr.pages.get(self.cur)
    }
    pub fn page_mut(&mut self) -> Option<&mut Page> {
        self.pr.pages.get_mut(self.cur)
    }
    pub fn sel_line(&self) -> Option<&Line> {
        let id = self.sel?;
        self.page()?.lines.iter().find(|l| l.id == id)
    }
    pub fn sel_line_mut(&mut self) -> Option<&mut Line> {
        let id = self.sel?;
        self.pr.pages.get_mut(self.cur)?.lines.iter_mut().find(|l| l.id == id)
    }
    pub fn go_page(&mut self, i: usize) {
        if i < self.pr.pages.len() && i != self.cur {
            self.cur = i;
            self.sel = None;
            self.crops.clear();
            self.zone_sel = None;
            self.edit_sel = None;
            self.bulk_report = None;
            self.hover_report = None;
            self.multi.clear();
            self.order_tool = None;
        }
    }

    pub fn next_unchecked_page(&mut self) {
        let n = self.pr.pages.len();
        let found = (1..=n).map(|d| (self.cur + d) % n).find(|&i| self.pr.pages[i].role.has_text() && self.pr.pages[i].status == PageStatus::Read);
        match found {
            Some(i) => {
                self.go_page(i);
                self.sel = self.pr.pages[i].lines.iter().find(|l| l.kind.in_book() && !l.verified).map(|l| l.id);
                self.reveal_selection = true;
            }
            None => self.notify("No page is waiting to be checked."),
        }
    }

    pub fn config(&self) -> Config {
        Config {
            settings: self.pr.detect.clone(),
            zones: self.pr.zones.clone(),
            vertical_book: self.pr.info.vertical,
            model_dir: self.settings.model_dir.clone(),
            charspot_dir: self.settings.charspot_dir.clone(),
            pdf_dpi: self.settings.pdf_dpi,
            replace_all_ruby: self.settings.reread_replace_all_ruby,
        }
    }

    /// Compute a non-destructive preview of `kind` (`TightenSingle`, `TightenPage`, `InferRuby`, or
    /// `InferRubyAndTighten`) on the current page, returning the resulting lines and visual report.
    pub fn compute_bulk_action(&mut self, ctx: &egui::Context, kind: BulkActionKind, preview_only: bool) -> Option<(Vec<Line>, BulkActionReport)> {
        let img = self.leveled_page_image_blocking(ctx)?;
        let page = self.page()?;
        let page_id = page.id;
        let mut lines = page.lines.clone();
        let manual = page.manual_order;
        let em = crate::views::page_em(page);
        let (ratio, not_top, pad, auto_attach, vb, prompt_to_expand) = (
            self.pr.detect.ruby_ratio,
            self.pr.detect.infer_ruby_not_at_top,
            self.pr.detect.pad,
            self.pr.detect.auto_ruby,
            self.pr.page_vertical(page),
            self.pr.detect.prompt_to_expand,
        );

        let prev_ruby: std::collections::HashSet<u64> = lines.iter().filter(|l| l.kind == LineKind::Ruby).map(|l| l.id).collect();
        let mut newly_inferred_ruby = 0usize;
        let mut outcomes: Vec<crate::layout::TightenOutcome> = Vec::new();
        let mut linked_readings = 0usize;
        let ruby_links: Vec<crate::ocr::RubyLinkDetail>;

        match kind {
            BulkActionKind::TightenSingle(id) => {
                let body_cboxes: Vec<BBox> = lines
                    .iter()
                    .filter(|l| l.kind != LineKind::Ruby && l.kind != LineKind::Ignore && l.id != id)
                    .flat_map(|l| l.chars.iter().filter_map(|c| c.bbox))
                    .collect();
                // Compute tightened ruby boxes so if `id` is a body line touching a ruby box, it shrinks past the tight ruby edge
                let mut ruby_boxes = Vec::new();
                for rl in lines.iter().filter(|l| l.kind == LineKind::Ruby && l.id != id) {
                    let mut tmp = rl.clone();
                    crate::layout::tighten_line_with_ruby(&img, &mut tmp, pad, em, &[], &body_cboxes, false);
                    ruby_boxes.push(tmp.bbox);
                }
                if let Some(l) = lines.iter_mut().find(|l| l.id == id) {
                    let out = crate::layout::tighten_line_with_ruby(&img, l, pad, em, &ruby_boxes, &body_cboxes, false);
                    outcomes.push(out);
                }
                let (_, all_links) = crate::ocr::attach_ruby_with_details(&mut lines, &prev_ruby, false);
                ruby_links = all_links.into_iter().filter(|r| r.ruby_id == id || r.parent_id == id).collect();
            }
            BulkActionKind::TightenPage => {
                outcomes = crate::layout::tighten_page_lines(&img, &mut lines, pad, em, false);
                let (_, all_links) = crate::ocr::attach_ruby_with_details(&mut lines, &prev_ruby, false);
                ruby_links = all_links;
            }
            BulkActionKind::InferRuby => {
                newly_inferred_ruby = crate::ocr::classify_ruby(&mut lines, ratio, not_top);
                // Tighten all ruby boxes first, and also shrink any body line box that is touching or overlapping a ruby box
                let body_cboxes: Vec<BBox> = lines
                    .iter()
                    .filter(|l| l.kind != LineKind::Ruby && l.kind != LineKind::Ignore)
                    .flat_map(|l| l.chars.iter().filter_map(|c| c.bbox))
                    .collect();
                for l in lines.iter_mut().filter(|l| l.kind == LineKind::Ruby) {
                    outcomes.push(crate::layout::tighten_line_with_ruby(&img, l, pad, em, &[], &body_cboxes, false));
                }
                let ruby_boxes: Vec<BBox> = lines.iter().filter(|l| l.kind == LineKind::Ruby).map(|l| l.bbox).collect();
                for l in lines.iter_mut().filter(|l| l.kind != LineKind::Ruby && l.kind != LineKind::Ignore) {
                    let touches = ruby_boxes.iter().any(|rb| {
                        if l.vertical {
                            l.bbox.overlap_y(rb) > 1.0 && (l.bbox.x0.max(rb.x0) - l.bbox.x1.min(rb.x1)) <= 3.0
                        } else {
                            l.bbox.overlap_x(rb) > 1.0 && (l.bbox.y0.max(rb.y0) - l.bbox.y1.min(rb.y1)) <= 3.0
                        }
                    });
                    if touches {
                        outcomes.push(crate::layout::tighten_line_with_ruby(&img, l, pad, em, &ruby_boxes, &[], false));
                    }
                }
                let (placed, links) = crate::ocr::attach_ruby_with_details(&mut lines, &prev_ruby, auto_attach);
                linked_readings = placed;
                ruby_links = links;
                if !manual {
                    crate::ocr::reading_order(&mut lines, vb);
                }
            }
            BulkActionKind::InferRubyAndTighten => {
                newly_inferred_ruby = crate::ocr::classify_ruby(&mut lines, ratio, not_top);
                outcomes = crate::layout::tighten_page_lines(&img, &mut lines, pad, em, false);
                newly_inferred_ruby += crate::ocr::classify_ruby(&mut lines, ratio, not_top);
                let (placed, links) = crate::ocr::attach_ruby_with_details(&mut lines, &prev_ruby, auto_attach);
                linked_readings = placed;
                ruby_links = links;
                if !manual {
                    crate::ocr::reading_order(&mut lines, vb);
                }
            }
        }

        let total_ruby = lines.iter().filter(|l| l.kind == LineKind::Ruby).count();
        let shrunk_count = outcomes.iter().filter(|o| o.shrank).count();
        let unchanged_count = outcomes.len().saturating_sub(shrunk_count);
        let past_ruby_count = outcomes.iter().filter(|o| o.shrank_past_ruby).count();
        let expandable_count = outcomes.iter().filter(|o| o.could_expand).count();

        let report = BulkActionReport {
            page_id,
            kind,
            preview_only,
            nearby_ink: false,
            ink_ruby: vec![],
            outcomes,
            ruby_links,
            newly_inferred_ruby,
            total_ruby,
            linked_readings,
            shrunk_count,
            unchanged_count,
            past_ruby_count,
            expandable_count,
            show_overlay: true,
            prompt_expand_open: !preview_only && prompt_to_expand && expandable_count > 0,
        };
        Some((lines, report))
    }

    pub fn update_hover_preview(&mut self, ctx: &egui::Context, kind: Option<BulkActionKind>) {
        match kind {
            None => self.hover_report = None,
            Some(k) => {
                let page_id = self.page().map(|p| p.id).unwrap_or(0);
                if self.hover_report.as_ref().is_some_and(|r| r.page_id == page_id && r.kind == k) {
                    return;
                }
                if let Some((_, rep)) = self.compute_bulk_action(ctx, k, true) {
                    self.hover_report = Some(rep);
                }
            }
        }
    }

    pub fn active_report_for_current_page(&self) -> Option<&BulkActionReport> {
        let pid = self.page()?.id;
        if let Some(h) = &self.hover_report {
            if h.page_id == pid {
                return Some(h);
            }
        }
        if let Some(b) = &self.bulk_report {
            if b.page_id == pid {
                return Some(b);
            }
        }
        None
    }

    pub fn tighten_selected_box(&mut self, ctx: &egui::Context) {
        let Some(id) = self.sel else { return };
        let Some((new_lines, report)) = self.compute_bulk_action(ctx, BulkActionKind::TightenSingle(id), false) else { return };
        self.snapshot();
        if let Some(p) = self.page_mut() {
            p.lines = new_lines;
        }
        self.crops.retain(|k, _| k.0 != id);
        if self.settings.reread_after_resize && report.shrunk_count > 0 {
            self.pending_reread = Some((id, Instant::now()));
        }
        let msg = report.summary_title();
        self.log.push(msg);
        self.bulk_report = Some(report);
        self.hover_report = None;
        self.changed();
    }

    pub fn tighten_page_boxes(&mut self, ctx: &egui::Context) {
        let Some((new_lines, report)) = self.compute_bulk_action(ctx, BulkActionKind::TightenPage, false) else { return };
        self.snapshot();
        if let Some(p) = self.page_mut() {
            p.lines = new_lines;
        }
        self.crops.clear();
        let msg = report.summary_title();
        self.log.push(msg);
        self.bulk_report = Some(report);
        self.hover_report = None;
        self.changed();
    }

    /// Infer furigana (ruby) boxes on the current page (by thickness and, when enabled, when a
    /// box sits next to a line and does not start at the top), tighten ruby boxes and shrink
    /// touching parent line boxes past them, and attach their readings to the parent line.
    pub fn infer_ruby_page(&mut self, ctx: &egui::Context) {
        let Some((new_lines, report)) = self.compute_bulk_action(ctx, BulkActionKind::InferRuby, false) else { return };
        self.snapshot();
        if let Some(p) = self.page_mut() {
            p.lines = new_lines;
        }
        self.crops.clear();
        let msg = report.summary_title();
        self.log.push(msg);
        self.bulk_report = Some(report);
        self.hover_report = None;
        self.changed();
    }

    /// Run both ruby inference and bulk line tightening on the current page with visual preview/diff.
    pub fn infer_ruby_and_tighten_page(&mut self, ctx: &egui::Context) {
        let Some((new_lines, report)) = self.compute_bulk_action(ctx, BulkActionKind::InferRubyAndTighten, false) else { return };
        self.snapshot();
        if let Some(p) = self.page_mut() {
            p.lines = new_lines;
        }
        self.crops.clear();
        let msg = report.summary_title();
        self.log.push(msg);
        self.bulk_report = Some(report);
        self.hover_report = None;
        self.changed();
    }

    /// Button-only furigana from ink: look for groups of ink outside every box, beside the
    /// selected line (or every line on the page), and show them as proposed furigana boxes.
    /// Nothing in the project changes until the person presses Apply.
    pub fn preview_nearby_ink(&mut self, ctx: &egui::Context, selected_only: bool) {
        let only = if selected_only {
            match self.sel {
                Some(id) => Some(id),
                None => {
                    self.notify("Pick a line box first, or use Nearby ink for the whole page.");
                    return;
                }
            }
        } else {
            None
        };
        let Some(img) = self.leveled_page_image_blocking(ctx) else { return };
        let Some(page) = self.page() else { return };
        if !page.lines.iter().any(|l| l.kind.in_book()) {
            self.notify("Furigana are found beside text lines: read or draw the line boxes first.");
            return;
        }
        let page_id = page.id;
        let found = crate::inkruby::find(&img, &page.lines, only);
        if found.is_empty() {
            self.notify(if only.is_some() {
                "No furigana-sized ink lies outside the boxes beside this line."
            } else {
                "No furigana-sized ink lies outside the boxes on this page."
            });
            return;
        }
        self.bulk_report = Some(BulkActionReport {
            page_id,
            kind: BulkActionKind::InferRuby,
            preview_only: true,
            nearby_ink: true,
            ink_ruby: found,
            outcomes: vec![],
            ruby_links: vec![],
            newly_inferred_ruby: 0,
            total_ruby: 0,
            linked_readings: 0,
            shrunk_count: 0,
            unchanged_count: 0,
            past_ruby_count: 0,
            expandable_count: 0,
            show_overlay: true,
            prompt_expand_open: false,
        });
        self.hover_report = None;
        self.mode = Mode::Page;
    }

    /// From a tightening report, grow each clipped box just enough to hold the characters
    /// that stick out of it. A box moved since the report is left alone.
    pub fn expand_clipped_in_report(&mut self) {
        let Some(mut rep) = self.bulk_report.clone() else { return };
        let Some(pi) = self.pr.pages.iter().position(|p| p.id == rep.page_id) else { return };
        let changes: Vec<(u64, BBox)> = rep
            .outcomes
            .iter()
            .filter(|o| o.could_expand)
            .filter_map(|o| {
                let l = self.pr.pages[pi].lines.iter().find(|l| l.id == o.line_id)?;
                (l.bbox == o.after).then(|| (l.id, l.bbox.union(&o.expanded)))
            })
            .collect();
        if changes.is_empty() {
            self.notify("Nothing to expand: the boxes changed since tightening.");
            return;
        }
        self.snapshot();
        for (id, b) in &changes {
            if let Some(l) = self.pr.pages[pi].lines.iter_mut().find(|l| l.id == *id) {
                l.bbox = *b;
                crate::layout::refresh_char_positions(l);
            }
        }
        for o in rep.outcomes.iter_mut() {
            if let Some((_, b)) = changes.iter().find(|(id, _)| *id == o.line_id) {
                o.after = *b;
                o.could_expand = false;
            }
        }
        rep.expandable_count = 0;
        rep.prompt_expand_open = false;
        self.bulk_report = Some(rep);
        self.crops.clear();
        self.changed();
        self.notify(format!("Expanded {} clipped box(es). Text was not read again.", changes.len()));
    }

    /// Add the proposed furigana boxes, then read them and link them to the kanji beside them.
    /// A proposal whose line moved, or that now overlaps a box, is left out.
    pub fn apply_nearby_ink_preview(&mut self) {
        let Some(mut rep) = self.bulk_report.clone().filter(|r| r.nearby_ink && r.preview_only) else { return };
        let pid = rep.page_id;
        let Some(pi) = self.pr.pages.iter().position(|p| p.id == pid) else { return };
        let keep: Vec<crate::inkruby::InkRuby> = rep
            .ink_ruby
            .iter()
            .filter(|r| {
                let lines = &self.pr.pages[pi].lines;
                lines.iter().any(|l| l.id == r.parent_id && l.bbox == r.parent_bbox)
                    && !lines.iter().any(|l| l.id != r.parent_id && l.bbox.overlap_x(&r.bbox) * l.bbox.overlap_y(&r.bbox) > 1.0)
            })
            .cloned()
            .collect();
        let skipped = rep.ink_ruby.len() - keep.len();
        if keep.is_empty() {
            self.notify("The preview is out of date because the boxes changed. Press Nearby ink again.");
            return;
        }
        self.snapshot();
        let mut ids = vec![];
        for r in &keep {
            if let Some(t) = r.parent_trim {
                if let Some(l) = self.pr.pages[pi].lines.iter_mut().find(|l| l.id == r.parent_id) {
                    l.bbox = t;
                    crate::layout::refresh_char_positions(l);
                }
            }
        }
        for r in &keep {
            let id = self.pr.new_id();
            let mut l = Line::new(id, r.bbox, r.vertical);
            l.kind = LineKind::Ruby;
            l.score = 1.0;
            ids.push(id);
            self.pr.pages[pi].lines.push(l);
        }
        let page = &mut self.pr.pages[pi];
        if !page.manual_order {
            let pv = self.pr.detect.scan_dir.forced().or_else(|| lines_vertical(&page.lines)).unwrap_or(self.pr.info.vertical);
            crate::ocr::reading_order(&mut page.lines, pv);
        }
        let job = Job { page_index: pi, page_id: pid, source: page.source.clone(), angle: page.angle, find_angle: false, keep_boxes: Some(page.lines.iter().filter(|l| ids.contains(&l.id)).cloned().collect()) };
        let mut cfg = self.config();
        cfg.settings.auto_ruby = false;
        self.worker.submit(vec![job], cfg);
        rep.ink_ruby = keep;
        rep.preview_only = false;
        let msg = rep.summary_title();
        self.log.push(msg);
        self.bulk_report = Some(rep);
        self.hover_report = None;
        self.crops.clear();
        self.changed();
        let n = ids.len();
        self.notify(if skipped > 0 {
            format!("Added {n} furigana box(es) ({skipped} out-of-date proposal(s) left out); reading them and linking them to their kanji…")
        } else {
            format!("Added {n} furigana box(es); reading them and linking them to their kanji…")
        });
    }

    /// Run bulk tightening (and optionally ruby inference) across every read page in the book.
    pub fn apply_bulk_action_all_pages(&mut self, ctx: &egui::Context, include_infer_ruby: bool) {
        let cur_idx = self.cur;
        let dpi = self.settings.pdf_dpi;
        let (lb, lw, ratio, not_top, pad, auto_attach, vb) = (
            self.pr.detect.levels_black,
            self.pr.detect.levels_white,
            self.pr.detect.ruby_ratio,
            self.pr.detect.infer_ruby_not_at_top,
            self.pr.detect.pad,
            self.pr.detect.auto_ruby,
            self.pr.info.vertical,
        );
        self.snapshot();
        let mut pages_done = 0usize;
        let mut total_shrunk = 0usize;
        let mut total_past_ruby = 0usize;
        let mut total_new_ruby = 0usize;
        let mut total_linked = 0usize;

        for i in 0..self.pr.pages.len() {
            if self.pr.pages[i].lines.is_empty() {
                continue;
            }
            let pid = self.pr.pages[i].id;
            let raw_img = if let Some(im) = self.images.get(&pid).cloned() {
                im
            } else if let Ok(im) = crate::sources::load_page_turned(&self.pr.pages[i].source, dpi, self.pr.pages[i].angle) {
                Arc::new(im)
            } else {
                continue;
            };
            let img = if lb > 0 || lw < 255 {
                Arc::new(crate::layout::leveled(&raw_img, lb, lw))
            } else {
                raw_img
            };
            let em = crate::views::page_em(&self.pr.pages[i]);
            let p = &mut self.pr.pages[i];
            let prev_ruby: std::collections::HashSet<u64> = p.lines.iter().filter(|l| l.kind == LineKind::Ruby).map(|l| l.id).collect();
            if include_infer_ruby {
                total_new_ruby += crate::ocr::classify_ruby(&mut p.lines, ratio, not_top);
            }
            let outs = crate::layout::tighten_page_lines(&img, &mut p.lines, pad, em, false);
            total_shrunk += outs.iter().filter(|o| o.shrank).count();
            total_past_ruby += outs.iter().filter(|o| o.shrank_past_ruby).count();
            if include_infer_ruby {
                total_new_ruby += crate::ocr::classify_ruby(&mut p.lines, ratio, not_top);
                if auto_attach {
                    let (placed, _) = crate::ocr::attach_ruby_with_details(&mut p.lines, &prev_ruby, true);
                    total_linked += placed;
                }
                let pv = self.pr.detect.scan_dir.forced().or_else(|| lines_vertical(&p.lines)).unwrap_or(vb);
                if !p.manual_order {
                    crate::ocr::reading_order(&mut p.lines, pv);
                }
            }
            pages_done += 1;
        }
        self.cur = cur_idx;
        self.crops.clear();
        if include_infer_ruby {
            if let Some((_, rep)) = self.compute_bulk_action(ctx, BulkActionKind::InferRubyAndTighten, false) {
                self.bulk_report = Some(rep);
            }
            self.notify(format!(
                "Bulk Ruby & Tighten on {pages_done} page(s): {total_new_ruby} new ruby, {total_linked} linked, {total_shrunk} boxes shrank ({total_past_ruby} past ruby)"
            ));
        } else {
            if let Some((_, rep)) = self.compute_bulk_action(ctx, BulkActionKind::TightenPage, false) {
                self.bulk_report = Some(rep);
            }
            self.notify(format!(
                "Bulk Tighten on {pages_done} page(s): {total_shrunk} boxes shrank ({total_past_ruby} shrank past touching ruby)"
            ));
        }
        self.changed();
    }

    pub fn expand_selected_box(&mut self, pct: f32) {
        let Some(id) = self.sel else { return };
        let size = self.page().and_then(|p| p.size).map(|(w, h)| (w as f32, h as f32)).unwrap_or((f32::MAX, f32::MAX));
        if self.pending_reread.is_none() {
            self.snapshot();
        }
        if let Some(l) = self.sel_line_mut() {
            crate::layout::expand_line(l, pct, size.0, size.1);
        }
        self.crops.retain(|k, _| k.0 != id);
        if self.settings.reread_after_resize {
            self.pending_reread = Some((id, Instant::now()));
        }
        self.changed();
    }

    pub fn expand_page_boxes(&mut self, pct: f32) {
        let size = self.page().and_then(|p| p.size).map(|(w, h)| (w as f32, h as f32)).unwrap_or((f32::MAX, f32::MAX));
        self.snapshot();
        if let Some(p) = self.page_mut() {
            for l in p.lines.iter_mut().filter(|l| l.kind != LineKind::Ignore) {
                crate::layout::expand_line(l, pct, size.0, size.1);
            }
        }
        self.crops.clear();
        self.bulk_report = None;
        self.changed();
        self.notify(if pct >= 0.0 { "Expanded all boxes on this page" } else { "Shrunk all boxes on this page" });
    }

    pub fn uniform_thickness_selected(&mut self) {
        let Some(id) = self.sel else { return };
        let size = self.page().and_then(|p| p.size).map(|(w, h)| (w as f32, h as f32)).unwrap_or((f32::MAX, f32::MAX));
        let Some(target) = self.page().and_then(|p| crate::layout::standard_body_thickness(&p.lines)) else { return };
        self.snapshot();
        if let Some(l) = self.sel_line_mut() {
            let half = target * 0.5;
            if l.vertical {
                let cx = l.bbox.cx();
                l.bbox = BBox::new(cx - half, l.bbox.y0, cx + half, l.bbox.y1).clamp(size.0, size.1);
            } else {
                let cy = l.bbox.cy();
                l.bbox = BBox::new(l.bbox.x0, cy - half, l.bbox.x1, cy + half).clamp(size.0, size.1);
            }
            crate::layout::refresh_char_positions(l);
        }
        self.crops.retain(|k, _| k.0 != id);
        if self.settings.reread_after_resize {
            self.pending_reread = Some((id, Instant::now()));
        }
        self.changed();
        self.notify(format!("Set box thickness to {:.0} px", target));
    }

    pub fn uniform_thickness_page(&mut self) {
        let size = self.page().and_then(|p| p.size).map(|(w, h)| (w as f32, h as f32)).unwrap_or((f32::MAX, f32::MAX));
        let (auto_ruby, ratio, not_top) = (self.pr.detect.auto_ruby, self.pr.detect.ruby_ratio, self.pr.detect.infer_ruby_not_at_top);
        self.snapshot();
        let target = self.page_mut().and_then(|p| {
            if auto_ruby {
                crate::ocr::classify_ruby(&mut p.lines, ratio, not_top);
            }
            crate::layout::normalize_line_thickness(&mut p.lines, size.0, size.1)
        });
        self.crops.clear();
        self.bulk_report = None;
        self.changed();
        if let Some(t) = target {
            self.notify(format!("Set all body line boxes to the same thickness ({:.0} px)", t));
        }
    }

    /// Drop the cached picture of a page so it is loaded (and turned) again.
    pub fn forget_page_image(&mut self, page_id: u64) {
        self.images.remove(&page_id);
        self.image_order.retain(|i| *i != page_id);
        if self.loading.as_ref().is_some_and(|(i, _)| *i == page_id) {
            self.loading = None;
        }
        if self.load_error.as_ref().is_some_and(|(i, _)| *i == page_id) {
            self.load_error = None;
        }
        if self.tex.as_ref().is_some_and(|((i, _, _), _, _)| *i == page_id) {
            self.tex = None;
        }
        self.crops.clear();
        self.preview = None;
        if self.bulk_report.as_ref().is_some_and(|r| r.page_id == page_id) {
            self.bulk_report = None;
        }
        self.hover_report = None;
    }

    /// Set a page's angle (degrees). Its boxes turn with the page so they stay on their text.
    pub fn set_page_angle(&mut self, pi: usize, angle: f32, by_person: bool) {
        let angle = (angle.clamp(-45.0, 45.0) * 100.0).round() / 100.0;
        let Some(p) = self.pr.pages.get_mut(pi) else { return };
        let delta = angle - p.angle;
        if delta.abs() < crate::skew::MIN_ANGLE {
            p.angle_by_person |= by_person;
            return;
        }
        if let Some((w, h)) = p.size {
            crate::skew::turn_lines(&mut p.lines, delta, w as f32, h as f32);
        }
        p.angle = angle;
        p.angle_by_person = by_person;
        let id = p.id;
        self.forget_page_image(id);
        self.changed();
    }

    /// Measure the current page's tilt from its text and turn it straight.
    pub fn find_page_angle(&mut self, ctx: &egui::Context) {
        let Some(page) = self.page() else { return };
        let (src, old, vertical) = (page.source.clone(), page.angle, self.pr.page_vertical(page));
        let dpi = self.settings.pdf_dpi;
        let Ok(mut img) = crate::sources::load_page(&src, dpi) else {
            self.warn("The page could not be opened to measure its angle.");
            return;
        };
        if self.pr.detect.has_levels() {
            crate::layout::apply_levels(&mut img, self.pr.detect.levels_black, self.pr.detect.levels_white);
        }
        match crate::skew::estimate(&img, vertical) {
            Some(a) => {
                self.set_page_angle(self.cur, a, true);
                ctx.request_repaint();
                if (a - old).abs() < crate::skew::MIN_ANGLE {
                    self.notify(format!("This page's angle is already right ({a:+.2}°)."));
                } else {
                    self.notify(format!("Page turned {a:+.2}° to set its text straight; its boxes turned with it."));
                }
            }
            None => self.notify("Too little text on this page to measure its angle. Set it by hand."),
        }
    }

    /// Give every page the current page's angle (text is set the same way throughout a book).
    pub fn angle_to_all_pages(&mut self) {
        let Some(a) = self.page().map(|p| p.angle) else { return };
        let mut n = 0;
        for i in 0..self.pr.pages.len() {
            if (self.pr.pages[i].angle - a).abs() >= crate::skew::MIN_ANGLE {
                n += 1;
            }
            self.set_page_angle(i, a, true);
        }
        self.notify(format!("Every page now turns {a:+.2}° ({n} page(s) changed); their boxes turned with them."));
    }

    pub fn auto_level_current_page(&mut self, ctx: &egui::Context) {
        let Some(img) = self.page_image_blocking(ctx) else { return };
        let (b, w) = crate::layout::auto_levels(&img);
        self.pr.detect.levels_black = b;
        self.pr.detect.levels_white = w;
        self.tex = None;
        self.crops.clear();
        self.preview = None;
        self.changed();
        self.notify(format!("Auto-leveled image (black {b}, white {w})"));
    }

    pub fn read_pages(&mut self, idx: Vec<usize>) {
        let auto_straighten = self.pr.detect.auto_straighten;
        let jobs: Vec<Job> = idx
            .into_iter()
            .filter_map(|i| self.pr.pages.get(i).map(|p| (i, p)))
            .filter(|(_, p)| p.role.is_read())
            .map(|(i, p)| Job { page_index: i, page_id: p.id, source: p.source.clone(), angle: p.angle, find_angle: auto_straighten && !p.angle_by_person, keep_boxes: None })
            .collect();
        if jobs.is_empty() {
            self.warn("Nothing to read (only text and colophon pages are read).");
            return;
        }
        let n = jobs.len();
        let cfg = self.config();
        self.worker.submit(jobs, cfg);
        self.notify(format!("Reading {n} page(s)…"));
    }

    /// Read every existing line on the current page again, keeping every box exactly where it is.
    pub fn reread_page_lines(&mut self) {
        let ids: Vec<u64> = self.page().map(|p| p.lines.iter().map(|l| l.id).collect()).unwrap_or_default();
        if ids.is_empty() {
            self.warn("There are no line boxes to read again. Draw or detect some first.");
            return;
        }
        self.reread_lines(&ids);
        self.notify(format!("Re-reading {} line(s) without detection; boxes stay unchanged.", ids.len()));
    }

    /// Read all existing boxes in the book again. No detection, tightening, zone classification
    /// or re-ordering is done: only the text and character measurements inside the boxes change.
    pub fn reread_all_lines(&mut self) {
        let jobs: Vec<Job> = self.pr.pages.iter().enumerate()
            .filter(|(_, p)| p.role.is_read() && !p.lines.is_empty())
            .map(|(i, p)| Job { page_index: i, page_id: p.id, source: p.source.clone(), angle: p.angle, find_angle: false, keep_boxes: Some(p.lines.clone()) })
            .collect();
        if jobs.is_empty() {
            self.warn("No existing line boxes to read again. Read or draw some pages first.");
            return;
        }
        let lines: usize = jobs.iter().map(|j| j.keep_boxes.as_ref().map_or(0, Vec::len)).sum();
        let pages = jobs.len();
        for job in &jobs {
            if let Some(p) = self.pr.pages.iter().find(|p| p.id == job.page_id) {
                self.undo.push((p.id, p.lines.clone()));
            }
        }
        while self.undo.len() > 80 {
            self.undo.remove(0);
        }
        let mut cfg = self.config();
        cfg.settings.auto_ruby = false;
        self.worker.submit(jobs, cfg);
        self.notify(format!("Re-reading {lines} line(s) on {pages} page(s) without detection; every box stays unchanged."));
    }

    /// Link all recognised furigana boxes to their neighbouring lines, on this page or throughout
    /// the book. This only edits ruby notation: it never runs detection, OCR or box tightening.
    pub fn link_ruby_bulk(&mut self, whole_book: bool) {
        let mut placed = 0;
        let mut changed_pages = 0;
        if whole_book {
            for p in &mut self.pr.pages {
                if p.status == PageStatus::New {
                    continue;
                }
                let n = crate::ocr::attach_ruby(&mut p.lines);
                placed += n;
                changed_pages += usize::from(n > 0);
            }
        } else {
            self.snapshot();
            if let Some(p) = self.page_mut() {
                placed = crate::ocr::attach_ruby(&mut p.lines);
                changed_pages = usize::from(placed > 0);
            }
        }
        if placed > 0 {
            self.changed();
            self.notify(format!("Linked {placed} ruby reading(s) on {changed_pages} page(s); no detection or OCR run."));
        } else {
            self.notify("No unlinked ruby readings could be placed. Check that each furigana box has text and sits beside a line with kanji.");
        }
    }

    pub fn reread_lines(&mut self, ids: &[u64]) {
        self.snapshot();
        let Some(p) = self.page() else { return };
        let lines: Vec<Line> = p.lines.iter().filter(|l| ids.contains(&l.id)).cloned().collect();
        if lines.is_empty() {
            return;
        }
        let job = Job { page_index: self.cur, page_id: p.id, source: p.source.clone(), angle: p.angle, find_angle: false, keep_boxes: Some(lines) };
        let mut cfg = self.config();
        cfg.settings.auto_ruby = false;
        self.worker.submit(vec![job], cfg);
    }

    fn poll_worker(&mut self) {
        while let Ok(m) = self.worker.rx.try_recv() {
            match m {
                Msg::Status(s) => self.worker.status = s,
                Msg::PageDone { page_id, mut lines, size, note, stats, replace_all_ruby, angle } => {
                    self.workflow_resume = Some(page_id);
                    if let Some(p) = self.pr.pages.iter_mut().find(|p| p.id == page_id) {
                        p.stats = Some(stats);
                    }
                    self.worker.done += 1;
                    self.worker.queued = self.worker.queued.saturating_sub(1);
                    if let Some(n) = note {
                        self.warn(n);
                    }
                    let Some(pi) = self.pr.pages.iter().position(|p| p.id == page_id) else { continue };
                    let merging = lines.iter().all(|l| l.id != 0) && !lines.is_empty();
                    if merging {
                        // Re-read boxes: change only their text and character measurements.
                        if (self.pr.pages[pi].angle - angle).abs() >= crate::skew::MIN_ANGLE {
                            self.warn("This page's angle changed while it was being read, so the result was left out. Read the boxes again.");
                            continue;
                        }
                        if self.pr.pages[pi].size.is_some_and(|old| old != size) {
                            self.warn("This scan's pixel size changed, so its old boxes were not re-read. Use Read this page to detect the boxes again.");
                            continue;
                        }
                        let page = &mut self.pr.pages[pi];
                        // Refresh automatic ruby by default, or every ruby group when the person
                        // chose full replacement. Fresh furigana is linked again after the merge.
                        crate::ocr::detach_ruby_for_reread(&mut page.lines, replace_all_ruby);
                        let mut moved = 0;
                        for nl in lines {
                            if let Some(l) = page.lines.iter_mut().find(|l| l.id == nl.id) {
                                // A result belongs to the box snapshot sent to the worker. Never put
                                // it into a box the person moved or retyped while OCR was running.
                                if l.kind == LineKind::Ignore || l.bbox != nl.bbox || l.vertical != nl.vertical || l.kind != nl.kind {
                                    moved += usize::from(l.kind != LineKind::Ignore);
                                    continue;
                                }
                                let same_base = l.plain() == plain_text(&nl.text);
                                if !same_base {
                                    l.text = nl.text;
                                    l.ruby_ok.clear();
                                }
                                // If the visible base text is unchanged, keep the ruby selected
                                // above and hand-edited emphasis while accepting fresh measurements.
                                l.ocr_text = nl.ocr_text;
                                l.chars = nl.chars;
                                l.verified = false;
                            }
                        }
                        // Re-link from the current furigana boxes and the fresh character boxes,
                        // including after a body-only re-read where no ruby box was in the job.
                        crate::ocr::attach_ruby(&mut page.lines);
                        page.status = PageStatus::Read;
                        if moved > 0 {
                            self.warn(format!("{moved} OCR result(s) were left out because you moved or changed their box while reading."));
                        }
                    } else {
                        if pi == self.cur {
                            self.snapshot();
                        }
                        for l in lines.iter_mut() {
                            l.id = self.pr.new_id();
                        }
                        if (self.pr.pages[pi].angle - angle).abs() >= crate::skew::MIN_ANGLE {
                            // the reader straightened the page: show the turned picture
                            self.pr.pages[pi].angle = angle;
                            self.forget_page_image(page_id);
                        }
                        let page = &mut self.pr.pages[pi];
                        page.lines = lines;
                        page.manual_order = false;
                        page.size = Some(size);
                        page.status = PageStatus::Read;
                        if let Some(n) = page.lines.iter().find(|l| l.kind == LineKind::PageNumber) {
                            page.folio = n.plain().trim().to_string();
                        }
                        if self.pr.detect.auto_mark {
                            self.mark_page_auto(pi);
                        }
                        if self.pr.detect.auto_mono_ruby {
                            let table = crate::monoruby::learned(&self.pr);
                            let dict = self.dict.clone();
                            crate::monoruby::split_page(&mut self.pr.pages[pi], &table, &dict);
                        }
                        if pi == self.cur {
                            self.sel = self.pr.pages[pi].lines.iter().find(|l| l.kind.in_book()).map(|l| l.id);
                            self.crops.clear();
                        }
                    }
                    self.changed();
                }
                Msg::PageFailed { page_id, error } => {
                    self.workflow_resume = Some(page_id);
                    self.worker.done += 1;
                    self.worker.queued = self.worker.queued.saturating_sub(1);
                    let name = self.pr.pages.iter().find(|p| p.id == page_id).map(|p| p.source.describe()).unwrap_or_default();
                    self.warn(format!("{name}: {error}"));
                }
                Msg::Finished { cancelled, pages, skipped, kept_boxes } => {
                    self.worker.queued = self.worker.queued.saturating_sub(skipped);
                    self.worker.done += skipped;
                    if !kept_boxes && self.pr.detect.auto_roles && pages > 1 {
                        let n = crate::auto::guess_roles(&mut self.pr);
                        if n > 0 {
                            self.log.push(format!("{n} page type(s) guessed after reading"));
                        }
                    }
                    if cancelled {
                        self.notify(format!("Stopped after {pages} page(s)."));
                    } else if pages > 1 {
                        self.notify(format!("Finished reading {pages} pages."));
                    }
                    self.worker.status.clear();
                }
            }
        }
    }

    // ------------------------------------------------------------ images

    pub fn page_image(&mut self, ctx: &egui::Context) -> Option<Arc<RgbImage>> {
        let page = self.pr.pages.get(self.cur)?;
        let id = page.id;
        if let Some(img) = self.images.get(&id) {
            return Some(img.clone());
        }
        if let Some((lid, rx)) = &self.loading {
            if *lid == id {
                match rx.try_recv() {
                    Ok(Ok(img)) => {
                        self.loading = None;
                        let img = Arc::new(img);
                        let size = (img.width(), img.height());
                        if let Some(p) = self.pr.pages.iter_mut().find(|p| p.id == id) {
                            p.size = Some(size);
                        }
                        self.images.insert(id, img.clone());
                        self.image_order.push(id);
                        while self.image_order.len() > 6 {
                            let old = self.image_order.remove(0);
                            self.images.remove(&old);
                        }
                        return Some(img);
                    }
                    Ok(Err(e)) => {
                        self.loading = None;
                        self.load_error = Some((id, e));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.loading = None;
                        self.load_error = Some((id, "the page could not be opened (the loader stopped)".into()));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
                return None;
            }
        }
        if self.load_error.as_ref().is_some_and(|(i, _)| *i == id) {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let src = page.source.clone();
        let angle = page.angle;
        let dpi = self.settings.pdf_dpi;
        let c = ctx.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(|| crate::sources::load_page_turned(&src, dpi, angle).map_err(|e| format!("{e:#}"))).unwrap_or_else(|_| Err("the picture could not be decoded".into()));
            let _ = tx.send(r);
            c.request_repaint();
        });
        self.loading = Some((id, rx));
        None
    }

    pub fn page_image_blocking(&mut self, ctx: &egui::Context) -> Option<Arc<RgbImage>> {
        if let Some(img) = self.page_image(ctx) {
            return Some(img);
        }
        let page = self.pr.pages.get(self.cur)?;
        let id = page.id;
        let src = page.source.clone();
        let dpi = self.settings.pdf_dpi;
        let img = crate::sources::load_page_turned(&src, dpi, page.angle).ok()?;
        let img = Arc::new(img);
        let size = (img.width(), img.height());
        if let Some(p) = self.pr.pages.iter_mut().find(|p| p.id == id) {
            p.size = Some(size);
        }
        self.loading = None;
        self.images.insert(id, img.clone());
        self.image_order.push(id);
        while self.image_order.len() > 6 {
            let old = self.image_order.remove(0);
            self.images.remove(&old);
        }
        Some(img)
    }

    pub fn leveled_page_image(&mut self, ctx: &egui::Context) -> Option<Arc<RgbImage>> {
        let img = self.page_image(ctx)?;
        if self.pr.detect.has_levels() {
            Some(Arc::new(crate::layout::leveled(&img, self.pr.detect.levels_black, self.pr.detect.levels_white)))
        } else {
            Some(img)
        }
    }

    pub fn leveled_page_image_blocking(&mut self, ctx: &egui::Context) -> Option<Arc<RgbImage>> {
        let img = self.page_image_blocking(ctx)?;
        if self.pr.detect.has_levels() {
            Some(Arc::new(crate::layout::leveled(&img, self.pr.detect.levels_black, self.pr.detect.levels_white)))
        } else {
            Some(img)
        }
    }

    pub fn page_texture(&mut self, ctx: &egui::Context) -> Option<(TextureHandle, [f32; 2])> {
        let id = self.page()?.id;
        let tkey = (id, self.pr.detect.levels_black, self.pr.detect.levels_white);
        if let Some((tid, t, s)) = &self.tex {
            if *tid == tkey {
                return Some((t.clone(), *s));
            }
        }
        let img = self.leveled_page_image(ctx)?;
        let (w, h) = img.dimensions();
        let s = (2600.0 / w.max(h) as f32).min(1.0);
        let small;
        let shown: &RgbImage = if s < 1.0 {
            small = image::imageops::resize(img.as_ref(), (w as f32 * s) as u32, (h as f32 * s) as u32, image::imageops::FilterType::Triangle);
            &small
        } else {
            img.as_ref()
        };
        let ci = egui::ColorImage::from_rgb([shown.width() as usize, shown.height() as usize], shown.as_raw());
        let t = ctx.load_texture(format!("page-{id}-{}-{}", tkey.1, tkey.2), ci, TextureOptions::LINEAR);
        self.tex = Some((tkey, t.clone(), [w as f32, h as f32]));
        Some((t, [w as f32, h as f32]))
    }

    /// A line's picture, as a texture about `thick` pixels across.
    pub fn crop_texture(&mut self, ctx: &egui::Context, l: &Line, thick: f32) -> Option<TextureHandle> {
        // sharper pictures when zoomed in: one texture per size step
        let bucket = (thick / 24.0).ceil().clamp(1.0, 12.0);
        let thick = bucket * 24.0;
        let (lb, lw) = (self.pr.detect.levels_black as i32, self.pr.detect.levels_white as i32);
        let key = (l.id, [l.bbox.x0 as i32, l.bbox.y0 as i32, l.bbox.x1 as i32, l.bbox.y1 as i32, bucket as i32, lb, lw]);
        if let Some(t) = self.crops.get(&key) {
            return Some(t.clone());
        }
        let img = self.page_image(ctx)?;
        let b = l.bbox.clamp(img.width() as f32, img.height() as f32);
        let (x, y, w, h) = (b.x0 as u32, b.y0 as u32, (b.w() as u32).max(1), (b.h() as u32).max(1));
        if x + w > img.width() || y + h > img.height() {
            return None;
        }
        let mut crop = image::imageops::crop_imm(img.as_ref(), x, y, w, h).to_image();
        crate::layout::apply_levels(&mut crop, self.pr.detect.levels_black, self.pr.detect.levels_white);
        let across = if l.vertical { w } else { h } as f32;
        let s = ((thick * 1.5) / across).min(3.0);
        let crop = if (s - 1.0).abs() > 0.05 { image::imageops::resize(&crop, ((w as f32 * s) as u32).max(1), ((h as f32 * s) as u32).max(1), image::imageops::FilterType::Triangle) } else { crop };
        let ci = egui::ColorImage::from_rgb([crop.width() as usize, crop.height() as usize], crop.as_raw());
        let t = ctx.load_texture(format!("crop-{}-{}-{lb}-{lw}", l.id, bucket), ci, TextureOptions::LINEAR);
        if self.crops.len() > 400 {
            self.crops.clear();
        }
        self.crops.insert(key, t.clone());
        Some(t)
    }

    // ------------------------------------------------------------ files

    pub fn new_project_from(&mut self, paths: Vec<PathBuf>) {
        let (srcs, problems) = crate::sources::import_paths(&paths);
        for p in problems {
            self.warn(p);
        }
        if srcs.is_empty() {
            self.warn("No pages found in what was chosen.");
            return;
        }
        let mut pr = Project::default();
        // a new volume starts with the series' shared details: the saved defaults, or the
        // book that was open
        if let Some(d) = self.settings.default_info.as_ref() {
            pr.info.copy_series_from(d);
        } else if self.path.is_some() {
            pr.info.copy_series_from(&self.pr.info);
        }
        pr.info.title = paths.first().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // keep the person's tuned reading settings and zones from the open project
        if self.path.is_some() {
            pr.detect = self.pr.detect.clone();
            pr.zones = self.pr.zones.clone();
        }
        for s in srcs {
            let id = pr.new_id();
            pr.pages.push(Page::new(id, s));
        }
        if let Some(first) = pr.pages.first_mut() {
            first.role = PageRole::Cover;
            first.role_guessed = true;
        }
        let n = pr.pages.len();
        let auto = pr.detect.auto_roles;
        self.pr = pr;
        self.path = None;
        self.reset_view();
        self.cur = if n > 1 { 1 } else { 0 };
        self.mode = Mode::Page;
        self.changed();
        if auto {
            self.start_page_survey(false);
        }
        self.notify(format!("{n} pages opened. The first page is set as the cover; page types are being guessed. Save the project to keep your work."));
    }

    pub fn add_pages(&mut self, paths: Vec<PathBuf>) {
        let (srcs, problems) = crate::sources::import_paths(&paths);
        for p in problems {
            self.warn(p);
        }
        let n = srcs.len();
        for s in srcs {
            let id = self.pr.new_id();
            self.pr.pages.push(Page::new(id, s));
        }
        self.changed();
        self.notify(format!("{n} pages added at the end."));
    }

    fn reset_view(&mut self) {
        self.cur = 0;
        self.sel = None;
        self.images.clear();
        self.image_order.clear();
        self.tex = None;
        self.crops.clear();
        self.undo.clear();
        self.preview = None;
        self.book_cache = None;
        self.load_error = None;
        self.loading = None;
        self.bulk_report = None;
        self.hover_report = None;
    }

    pub fn open_project(&mut self, p: PathBuf) {
        match Project::load(&p) {
            Ok(mut pr) => {
                // pages sorted by an older, wrong rule get today's order (never one set by hand)
                let fixed = pr.resort_auto_pages();
                self.pr = pr;
                self.path = Some(p.clone());
                self.reset_view();
                self.dirty = fixed > 0;
                if fixed > 0 {
                    self.last_change = Instant::now();
                    self.log.push(format!("Reading order sorted again on {fixed} page(s)"));
                }
                self.remember(p);
                self.mode = Mode::Page;
                if let Some(i) = self.pr.pages.iter().position(|p| p.status != PageStatus::Checked && p.role.has_text()) {
                    self.cur = i;
                }
            }
            Err(e) => self.warn(format!("Could not open {}: {e}", p.display())),
        }
    }

    /// Choose another saved project and reuse its bibliographic details for a series.
    /// The scans, recognised lines, layout choices, CSS and unique EPUB identifier are untouched.
    /// Give other books (project files) this book's shared series details; their own titles,
    /// dates, copyright and pages stay as they are.
    pub fn copy_series_to_projects(&mut self) {
        let Some(paths) = rfd::FileDialog::new().set_title("Give these books this book's shared details").add_filter("Utsushi project", &["json"]).pick_files() else { return };
        let (mut done, mut failed) = (0, vec![]);
        for p in paths {
            if self.path.as_ref() == Some(&p) {
                continue;
            }
            match Project::load(&p).and_then(|mut other| {
                other.info.copy_series_from(&self.pr.info);
                other.save(&p)
            }) {
                Ok(()) => done += 1,
                Err(e) => failed.push(format!("{}: {e}", p.display())),
            }
        }
        for f in failed {
            self.warn(format!("Not changed — {f}"));
        }
        self.notify(format!("{done} other book(s) now share this book's author, label, credits, styling and export choices (their titles, dates and pages are unchanged)."));
    }

    pub fn copy_metadata_from_project(&mut self) {
        let Some(path) = rfd::FileDialog::new().set_title("Copy book details from another project").add_filter("Utsushi project", &["json"]).pick_file() else { return };
        match Project::load(&path) {
            Ok(other) => {
                self.pr.info.copy_metadata_from(&other.info);
                self.changed();
                self.notify(format!("Book details copied from {} (scans, styling and unique id kept).", path.display()));
            }
            Err(e) => self.warn(format!("Could not copy book details: {e}")),
        }
    }

    fn remember(&mut self, p: PathBuf) {
        self.settings.recent.retain(|r| r != &p);
        self.settings.recent.insert(0, p);
        self.settings.recent.truncate(8);
        self.settings.save();
    }

    pub fn save(&mut self, choose: bool) {
        if self.screenshot.is_some() {
            return;
        }
        let path = if choose || self.path.is_none() {
            let name = format!("{}.utsushi.json", if self.pr.info.title.is_empty() { "book" } else { &self.pr.info.title });
            match rfd::FileDialog::new().set_title("Save the project").set_file_name(name).add_filter("Utsushi project", &["json"]).save_file() {
                Some(p) => p,
                None => return,
            }
        } else {
            self.path.clone().unwrap()
        };
        match self.pr.save(&path) {
            Ok(()) => {
                self.dirty = false;
                if self.path.as_ref() != Some(&path) {
                    self.notify(format!("Saved as {}", path.display()));
                }
                self.path = Some(path.clone());
                self.remember(path);
            }
            Err(e) => self.warn(format!("Could not save: {e}")),
        }
    }

    fn autosave(&mut self) {
        if self.dirty && self.path.is_some() && self.last_change.elapsed().as_secs_f32() > 2.0 && self.screenshot.is_none() {
            let p = self.path.clone().unwrap();
            if self.pr.save(&p).is_ok() {
                self.dirty = false;
            }
        }
    }

    pub fn pick_scans(&mut self, add: bool) {
        let files = rfd::FileDialog::new()
            .set_title(if add { "Add pages" } else { "Open scans" })
            .add_filter("Scans (pictures, ZIP, PDF)", crate::sources::ALL_EXT)
            .pick_files();
        if let Some(f) = files {
            if add {
                self.add_pages(f);
            } else {
                self.new_project_from(f);
            }
        }
    }

    pub fn pick_folder(&mut self) {
        if let Some(d) = rfd::FileDialog::new().set_title("Open a folder of scans").pick_folder() {
            self.new_project_from(vec![d]);
        }
    }

    pub fn book(&mut self) -> &crate::structure::Book {
        if self.book_cache.as_ref().map(|(g, _)| *g) != Some(self.edit_gen) {
            self.book_cache = Some((self.edit_gen, crate::structure::build(&self.pr)));
        }
        &self.book_cache.as_ref().unwrap().1
    }

    pub fn export_epub(&mut self) {
        let name = format!("{}.epub", if self.pr.info.title.is_empty() { "book" } else { &self.pr.info.title });
        let Some(out) = rfd::FileDialog::new().set_title("Export EPUB").set_file_name(name).add_filter("EPUB", &["epub"]).save_file() else { return };
        let pr = self.pr.clone();
        let book = self.book().clone();
        let state = self.export_state.clone();
        let dpi = self.settings.pdf_dpi;
        self.exporting = true;
        *state.lock().unwrap() = Some((false, "Starting the export…".into()));
        std::thread::spawn(move || {
            let load = |i: usize| -> anyhow::Result<RgbImage> { crate::sources::load_picture(&pr.pages[i], dpi) };
            let st = state.clone();
            let progress = move |s: String| {
                *st.lock().unwrap() = Some((false, s));
            };
            let r = crate::epub::write(&pr, &book, &out, &load, &progress);
            *state.lock().unwrap() = Some((
                true,
                match r {
                    Ok(w) => {
                        let jxl = if w.jxl_transcoded > 0 { format!(", {} kept from the scan without loss", w.jxl_transcoded) } else { String::new() };
                        format!("EPUB written: {} ({} chapters, {} pictures{jxl}, {:.1} MB)", out.display(), w.chapters, w.pictures, w.bytes as f64 / 1e6)
                    }
                    Err(e) => format!("⚠ Export failed: {e:#}"),
                },
            ));
        });
    }

    pub fn export_text(&mut self) {
        let name = format!("{}.txt", if self.pr.info.title.is_empty() { "book" } else { &self.pr.info.title });
        let Some(out) = rfd::FileDialog::new().set_title("Export text (Aozora Bunko format)").set_file_name(name).add_filter("Text", &["txt"]).save_file() else { return };
        let book = self.book().clone();
        let s = crate::structure::to_aozora(&self.pr, &book);
        match std::fs::write(&out, s) {
            Ok(()) => self.notify(format!("Text written: {}", out.display())),
            Err(e) => self.warn(format!("Could not write: {e}")),
        }
    }

    pub fn export_html(&mut self) {
        let name = format!("{}.html", if self.pr.info.title.is_empty() { "book" } else { &self.pr.info.title });
        let Some(out) = rfd::FileDialog::new().set_title("Export HTML").set_file_name(name).add_filter("HTML", &["html", "htm"]).save_file() else { return };
        let book = self.book().clone();
        match std::fs::write(&out, crate::epub::html(&self.pr, &book)) {
            Ok(()) => self.notify(format!("HTML written: {}", out.display())),
            Err(e) => self.warn(format!("Could not write: {e}")),
        }
    }

    // ------------------------------------------------------------ frame

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("写").size(22.0).color(ACCENT).strong());
            ui.label(RichText::new("Utsushi").strong());
            ui.separator();
            ui.menu_button("Book", |ui| {
                if ui.button("Open scans (pictures, ZIP, PDF)…").clicked() {
                    ui.close();
                    self.pick_scans(false);
                }
                if ui.button("Open a folder of scans…").clicked() {
                    ui.close();
                    self.pick_folder();
                }
                if ui.button("Add pages to this book…").clicked() {
                    ui.close();
                    self.pick_scans(true);
                }
                ui.separator();
                if ui.button("Open project…").clicked() {
                    ui.close();
                    if let Some(p) = rfd::FileDialog::new().add_filter("Utsushi project", &["json"]).pick_file() {
                        self.open_project(p);
                    }
                }
                let recent = self.settings.recent.clone();
                if !recent.is_empty() {
                    ui.menu_button("Recent projects", |ui| {
                        for r in recent {
                            if ui.button(r.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).on_hover_text(r.display().to_string()).clicked() {
                                ui.close();
                                self.open_project(r);
                            }
                        }
                    });
                }
                if ui.button("Save project").clicked() {
                    ui.close();
                    self.save(false);
                }
                if ui.button("Save project as…").clicked() {
                    ui.close();
                    self.save(true);
                }
                ui.separator();
                if ui.button("✨ Guess page types").on_hover_text("Cover, colour pages, pictures, contents, afterword, colophon, ads… (pages you set yourself are kept)").clicked() {
                    ui.close();
                    self.start_page_survey(true);
                }
                if ui.button("Split two-page spreads…").on_hover_text("Cut scanned spreads into a left and a right page, without changing the files").clicked() {
                    ui.close();
                    self.split_opts.open = true;
                }
                ui.separator();
                if ui.button("Export EPUB…").clicked() {
                    ui.close();
                    self.export_epub();
                }
                if ui.button("Export HTML (paragraphs)…").clicked() {
                    ui.close();
                    self.export_html();
                }
                if ui.button("Export text (Aozora Bunko format)…").clicked() {
                    ui.close();
                    self.export_text();
                }
                ui.separator();
                if ui.button("Try the sample page").clicked() {
                    ui.close();
                    self.pr = crate::sample::sample_project();
                    self.path = None;
                    self.reset_view();
                    self.mode = Mode::Check;
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Undo (Ctrl+Z)").clicked() {
                    ui.close();
                    self.undo();
                }
                if ui.button("Find and replace… (Ctrl+F)").clicked() {
                    ui.close();
                    self.find.open = true;
                }
                ui.separator();
                if ui.button("Tidy punctuation in the whole book").on_hover_text("・・・ → ……, ーー → ──, stray spaces, half-width brackets; half-width ! and ? (laid sideways in vertical books) become full-width ！ ？, with a full-width space after them inside a sentence").clicked() {
                    ui.close();
                    self.tidy_book();
                }
                if ui.button("Split ruby per character in the whole book").on_hover_text("鼓膜《こまく》 → 鼓《こ》膜《まく》, from where the furigana sit on the scan or how the book reads each kanji elsewhere. Whole-word readings (今日《きょう》) are kept.").clicked() {
                    ui.close();
                    self.split_ruby_auto(true);
                }
                if ui.button("Link all ruby readings to their lines").on_hover_text("Bulk-link every recognised furigana box in the book. No OCR, detection or tightening; existing ruby is kept.").clicked() {
                    ui.close();
                    self.link_ruby_bulk(true);
                }
                if ui.button("Re-read all lines (keep every box)").on_hover_text("OCR every existing line in the book again without running detection (Ctrl+Shift+F5)").clicked() {
                    ui.close();
                    self.reread_all_lines();
                }
                if ui.button("Find page numbers, headers and chapter titles").on_hover_text("On every read page; lines you typed yourself as another kind are only changed if they are body text").clicked() {
                    ui.close();
                    self.mark_book_auto();
                }
                ui.separator();
                if ui.button("Settings…").clicked() {
                    ui.close();
                    self.show_settings = true;
                }
                if ui.button("Keyboard shortcuts").clicked() {
                    ui.close();
                    self.show_keys = true;
                }
                if ui.button("Profiles…").on_hover_text("Named sets of settings: keys, how books are written (language, direction, stylesheet), reading, box editing, workflow").clicked() {
                    ui.close();
                    self.show_profiles = true;
                }
            });
            ui.separator();
            for (m, label, tip) in [
                (Mode::Page, "① Page", "The scan with the lines found on it: draw, move, sort them"),
                (Mode::Check, "② Check", "Each line's picture next to what was read: check and correct quickly"),
                (Mode::Layout, "③ Layout", "Mark where text, titles and page numbers sit, and tune the detector"),
                (Mode::Book, "④ Book", "Title, chapters, paragraphs, preview and EPUB export"),
            ] {
                let on = self.mode == m;
                let b = egui::Button::new(RichText::new(label).strong().color(if on { Color32::WHITE } else { MUTED })).fill(if on { ACCENT.gamma_multiply(0.75) } else { BG3 });
                if ui.add(b).on_hover_text(tip).clicked() {
                    self.mode = m;
                }
            }
            ui.separator();
            let busy = self.worker.is_busy();
            if busy {
                let frac = if self.worker.total > 0 { self.worker.done as f32 / self.worker.total as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(frac).desired_width(110.0).text(format!("{}/{}", self.worker.done, self.worker.total)));
                if ui.button("Stop").clicked() {
                    self.worker.cancel.store(true, Ordering::SeqCst);
                }
                ui.spinner();
            } else {
                if ui.button("▶ Read this page").on_hover_text("Find the lines and read them (replaces this page's lines)").clicked() {
                    self.read_pages(vec![self.cur]);
                }
                ui.menu_button("▶▶ Read pages ▾", |ui| {
                    if ui.checkbox(&mut self.settings.reread_replace_all_ruby, "Replace ALL ruby when re-reading")
                        .on_hover_text("Discard automatic and hand-entered ruby, then link every furigana box again. Manual readings that are not found again are removed. Undo brings them back.")
                        .changed()
                    {
                        self.settings.save();
                    }
                    ui.separator();
                    if ui.button("Read every unread page (Shift+F5)").on_hover_text("Find and read lines only on pages not read yet").clicked() {
                        ui.close();
                        let idx: Vec<usize> = (0..self.pr.pages.len()).filter(|&i| self.pr.pages[i].status == PageStatus::New).collect();
                        self.read_pages(idx);
                    }
                    ui.separator();
                    if ui.button("Re-read this page's lines (keep boxes)").on_hover_text("OCR every existing line again without detection, tightening or re-ordering (Ctrl+F5)").clicked() {
                        ui.close();
                        self.reread_page_lines();
                    }
                    if ui.button("Re-read all lines in the book (keep boxes)").on_hover_text("OCR all lines on all pages again without detection; every corrected box stays exactly where it is (Ctrl+Shift+F5)").clicked() {
                        ui.close();
                        self.reread_all_lines();
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Export EPUB").clicked() {
                    self.export_epub();
                }
                let (txt, col) = if self.path.is_none() {
                    ("not saved yet", WARN)
                } else if self.dirty {
                    ("saving…", MUTED)
                } else {
                    ("saved", OK)
                };
                if ui.add(egui::Button::new(RichText::new(txt.to_string()).color(col)).frame(false)).on_hover_text("Save the project (Ctrl+S)").clicked() {
                    self.save(false);
                }
            });
        });
    }

    fn pages_panel(&mut self, ui: &mut Ui) {
        let total = self.pr.pages.len();
        let checked = self.pr.pages.iter().filter(|p| p.status == PageStatus::Checked).count();
        let read = self.pr.pages.iter().filter(|p| p.status != PageStatus::New).count();
        ui.add_space(2.0);
        ui.label(RichText::new(if self.pr.info.title.is_empty() { "Untitled book" } else { &self.pr.info.title }).strong().size(14.0));
        ui.label(RichText::new(format!("{total} pages · {read} read · {checked} checked")).color(MUTED).small());
        ui.add(egui::ProgressBar::new(if total > 0 { checked as f32 / total as f32 } else { 0.0 }).desired_height(5.0));
        ui.add_space(3.0);
        let mut go = None;
        let mut role_change = None;
        let mut split_this = None;
        let mut join_this = None;
        let track_id = egui::Id::unique("page-list-current");
        let previous = ui.data(|d| d.get_temp::<usize>(track_id));
        let page_changed = previous != Some(self.cur);
        ui.data_mut(|d| d.insert_temp(track_id, self.cur));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (i, p) in self.pr.pages.iter().enumerate() {
                let sel = i == self.cur;
                let (dot, tip) = match (p.role, p.status) {
                    (r, PageStatus::New) if r.has_text() => (MUTED, "not read yet"),
                    (r, PageStatus::Read) if r.has_text() => (WARN, "read, not checked"),
                    (r, PageStatus::Checked) if r.has_text() => (OK, "checked"),
                    (PageRole::Skip | PageRole::Blank, _) => (BG3, "left out"),
                    _ => (Color32::from_rgb(120, 160, 240), "kept as a picture"),
                };
                let frame = egui::Frame::new().fill(if sel { BG3 } else { Color32::TRANSPARENT }).corner_radius(5.0).inner_margin(Margin::symmetric(5, 2));
                let r = frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), egui::Sense::hover());
                            ui.painter().circle_filled(rect.center(), 4.0, dot);
                            ui.label(RichText::new(format!("{:>2}", i + 1)).monospace().color(if sel { Color32::WHITE } else { MUTED }));
                            let mut name = p.source.describe();
                            if name.chars().count() > 16 {
                                name = format!("…{}", name.chars().rev().take(15).collect::<Vec<_>>().into_iter().rev().collect::<String>());
                            }
                            ui.add(egui::Label::new(RichText::new(name).small()).truncate());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if p.role.has_text() && p.status != PageStatus::New {
                                    let left = p.unchecked_lines();
                                    ui.label(RichText::new(if left == 0 { "✓".to_string() } else { format!("{left}") }).small().color(if left == 0 { OK } else { WARN }));
                                } else if p.role != PageRole::Text {
                                    ui.label(RichText::new(p.role.short()).small().color(MUTED));
                                }
                            });
                        });
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_text(tip);
                if r.clicked() {
                    go = Some(i);
                }
                r.context_menu(|ui| {
                    ui.label(RichText::new(format!("Page {}", i + 1)).strong());
                    for role in PageRole::ALL {
                        if ui.selectable_label(p.role == role, role.label()).clicked() {
                            role_change = Some((i, role));
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("✂ Split this page in two…").clicked() {
                        split_this = Some(i);
                        ui.close();
                    }
                    if matches!(p.source, PageSource::Part { .. }) && ui.button("Join the halves back").clicked() {
                        join_this = Some(i);
                        ui.close();
                    }
                });
                if sel && (self.frame < 3 || page_changed) {
                    r.scroll_to_me(Some(egui::Align::Center));
                }
            }
        });
        if let Some(i) = go {
            self.go_page(i);
        }
        if let Some((i, r)) = role_change {
            self.pr.pages[i].role = r;
            self.pr.pages[i].role_by_person = true;
            self.changed();
        }
        if let Some(i) = split_this {
            self.go_page(i);
            self.split_opts.scope = crate::tools::SplitScope::ThisPage;
            self.split_opts.open = true;
            self.mode = Mode::Page;
        }
        if let Some(i) = join_this {
            self.join_split_page(i);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let n = self.pr.pages.len();
            if n > 0 {
                if ui.small_button("|◀").on_hover_text("First page (Home)").clicked() {
                    self.go_page(0);
                }
                if ui.small_button("◀").on_hover_text("Previous page (Page Up)").clicked() {
                    self.go_page(self.cur.saturating_sub(1));
                }
                ui.label(RichText::new("Page").color(MUTED));
                let mut k = self.cur + 1;
                if ui.add(egui::DragValue::new(&mut k).range(1..=n).speed(0.2)).on_hover_text("Type a page number, or drag").changed() {
                    self.go_page(k - 1);
                }
                ui.label(RichText::new(format!("of {n}")).color(MUTED));
                if ui.small_button("▶").on_hover_text("Next page (Page Down)").clicked() {
                    self.go_page((self.cur + 1).min(n - 1));
                }
                if ui.small_button("▶|").on_hover_text("Last page (End)").clicked() {
                    self.go_page(n - 1);
                }
                if ui.small_button("next to check").on_hover_text("The next page that was read but not checked (Ctrl+Page Down)").clicked() {
                    self.next_unchecked_page();
                }
                ui.separator();
            }
            if let Some(p) = self.page() {
                ui.label(RichText::new(p.source.describe()).color(MUTED).small());
                let lim = self.low_limit();
                let unsure = p.lines.iter().filter(|l| l.kind.in_book() && !l.verified && l.min_conf() < lim).count();
                if unsure > 0 {
                    ui.label(RichText::new(format!("{unsure} unsure line(s)")).color(WARN).small());
                }
            }
            if !self.worker.status.is_empty() {
                ui.separator();
                ui.label(RichText::new(&self.worker.status).small());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (txt, col) = match (&self.model_found, &self.charspot_found) {
                    (Some(_), Some(_)) => ("PP-OCRv6 + CharSpot ready", OK),
                    (Some(_), None) => ("PP-OCRv6 manga model ready", OK),
                    (None, Some(_)) => ("CharSpot model ready (PP-OCRv6 not found)", WARN),
                    (None, None) => ("OCR models not found", WARN),
                };
                if self.model_download.is_some() {
                    ui.label(RichText::new(&self.model_download_msg).small());
                    ui.spinner();
                } else {
                    if self.model_found.is_none() || self.charspot_found.is_none() {
                        if ui.small_button("Download them").on_hover_text("Fetch the reading models from Hugging Face (about 65 MB, once)").clicked() {
                            self.download_models();
                        }
                    }
                    ui.label(RichText::new(txt).small().color(col));
                }
            });
        });
    }

    /// Download the reading models that are missing, in the background.
    pub fn download_models(&mut self) {
        let mut which = vec![];
        if self.model_found.is_none() {
            which.push("ppocr");
        }
        if self.charspot_found.is_none() {
            which.push("charspot");
        }
        if which.is_empty() || self.model_download.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let t = tx.clone();
            let r = crate::ocr::download_models(&which, &move |m| {
                let _ = t.send((false, m));
            });
            let _ = tx.send(match r {
                Ok(n) => (true, format!("Downloaded {n} model file(s): ready to read.")),
                Err(e) => (true, format!("The download stopped: {e:#}")),
            });
        });
        self.model_download_msg = "Downloading the reading models…".into();
        self.model_download = Some(rx);
    }

    fn poll_model_download(&mut self) {
        let Some(rx) = self.model_download.take() else { return };
        loop {
            match rx.try_recv() {
                Ok((false, m)) => self.model_download_msg = m,
                Ok((true, m)) => {
                    self.model_found = crate::ocr::find_ppocr(&self.settings.model_dir);
                    self.charspot_found = crate::ocr::find_charspot(&self.settings.charspot_dir);
                    if m.starts_with("Downloaded") {
                        self.notify(m);
                    } else {
                        self.warn(m);
                    }
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
        self.model_download = Some(rx);
    }

    /// Remove every furigana box on this page (their readings stay in the text), e.g. before
    /// Nearby ink finds them all again. Returns how many were removed.
    pub fn remove_ruby_boxes(&mut self) -> usize {
        if !self.page().is_some_and(|p| p.lines.iter().any(|l| l.kind == LineKind::Ruby)) {
            return 0;
        }
        self.snapshot();
        let n = self.page_mut().map(|p| {
            let before = p.lines.len();
            p.lines.retain(|l| l.kind != LineKind::Ruby);
            before - p.lines.len()
        });
        if self.sel.is_some_and(|id| !self.page().is_some_and(|p| p.lines.iter().any(|l| l.id == id))) {
            self.sel = None;
        }
        self.bulk_report = None;
        self.crops.clear();
        self.changed();
        n.unwrap_or(0)
    }

    pub fn modal_open(&self) -> bool {
        self.palette.is_some() || self.unsure.is_some() || self.alt_pick.is_some()
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        self.global_keys(ctx);
    }

    fn windows(&mut self, ctx: &egui::Context) {
        // export progress
        let st = self.export_state.lock().unwrap().clone();
        if let Some((done, msg)) = st {
            if done && self.exporting {
                self.exporting = false;
                if msg.starts_with('⚠') {
                    self.warn(msg);
                } else {
                    self.notify(msg);
                }
                *self.export_state.lock().unwrap() = None;
            } else if !done {
                egui::Window::new("Exporting").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(msg);
                    });
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        let max_win_h = (ctx.content_rect().height() - 100.0).max(280.0);
        if self.find.open {
            let mut open = true;
            egui::Window::new("Find and replace").open(&mut open).resizable(false).constrain(true).default_pos([420.0, 90.0]).show(ctx, |ui| self.find_ui(ui));
            self.find.open = open;
        }
        if self.show_settings {
            let mut open = true;
            egui::Window::new("Settings").open(&mut open).resizable(false).constrain(true).default_width(500.0).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(max_win_h).show(ui, |ui| self.settings_ui(ui));
            });
            self.show_settings = open;
        }
        if self.show_profiles {
            let mut open = true;
            egui::Window::new("Profiles").open(&mut open).resizable(true).min_width(520.0).default_width(560.0).constrain(true).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(max_win_h).show(ui, |ui| self.profiles_ui(ui));
            });
            self.show_profiles = open;
        }
        if self.show_keys {
            let mut open = true;
            egui::Window::new("Keyboard shortcuts").open(&mut open).resizable(true).default_size([720.0, 620.0]).constrain(true).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(max_win_h).show(ui, |ui| self.shortcuts_ui(ui));
            });
            self.show_keys = open;
            if !open {
                self.capture_binding = None;
            }
        }
        self.ruby_window(ctx);
        self.split_pages_window(ctx);
    }

    fn find_ui(&mut self, ui: &mut Ui) {
        egui::Grid::new("find").num_columns(2).show(ui, |ui| {
            ui.label("Find");
            let fid = egui::Id::unique("find-text");
            let r = ui.add(egui::TextEdit::singleline(&mut self.find.find).id(fid).desired_width(260.0).font(egui::TextStyle::Heading));
            crate::textmenu::text_menu(ui, &r, fid, &mut self.find.find);
            ui.end_row();
            ui.label("Replace with");
            let rid = egui::Id::unique("replace-text");
            let r = ui.add(egui::TextEdit::singleline(&mut self.find.replace).id(rid).desired_width(260.0).font(egui::TextStyle::Heading));
            crate::textmenu::text_menu(ui, &r, rid, &mut self.find.replace);
            ui.end_row();
        });
        let needle = self.find.find.clone();
        let count: usize = if needle.is_empty() { 0 } else { self.pr.pages.iter().flat_map(|p| &p.lines).map(|l| l.text.matches(&needle).count()).sum() };
        ui.label(RichText::new(format!("{count} found in the book")).color(MUTED));
        ui.horizontal(|ui| {
            if ui.add_enabled(count > 0, egui::Button::new("Find next")).clicked() {
                let order: Vec<(usize, u64)> = self.pr.pages.iter().enumerate().flat_map(|(i, p)| p.lines.iter().filter(|l| l.text.contains(&needle)).map(move |l| (i, l.id))).collect();
                let next = match self.find.last {
                    Some(last) => order.iter().position(|x| *x == last).map(|k| order[(k + 1) % order.len()]).unwrap_or(order[0]),
                    None => order[0],
                };
                self.find.last = Some(next);
                self.go_page(next.0);
                self.sel = Some(next.1);
                self.reveal_selection = true;
            }
            if ui.add_enabled(count > 0, egui::Button::new(format!("Replace all ({count})"))).clicked() {
                let rep = self.find.replace.clone();
                for p in self.pr.pages.iter_mut() {
                    for l in p.lines.iter_mut() {
                        if l.text.contains(&needle) {
                            l.text = l.text.replace(&needle, &rep);
                        }
                    }
                }
                self.pr.replacements.push((needle.clone(), rep.clone()));
                self.changed();
                self.find.message = format!("Replaced {count} time(s).");
            }
        });
        if !self.find.message.is_empty() {
            ui.label(RichText::new(&self.find.message).color(OK));
        }
        if !self.pr.replacements.is_empty() {
            ui.separator();
            ui.label(RichText::new("Earlier replacements (click to run again on new pages)").small().color(MUTED));
            let reps = self.pr.replacements.clone();
            ui.horizontal_wrapped(|ui| {
                for (a, b) in reps.iter().rev().take(12) {
                    if ui.small_button(format!("{a} → {b}")).clicked() {
                        self.find.find = a.clone();
                        self.find.replace = b.clone();
                    }
                }
            });
        }
    }

    pub fn load_dicts(&mut self) {
        if self.settings.dicts.is_empty() {
            self.dict = Arc::new(crate::dict::Dict::default());
            return;
        }
        let paths = self.settings.dicts.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::dict::Dict::load(&paths));
        });
        self.dict_loading = Some(rx);
    }

    fn poll_dicts(&mut self) {
        let Some(rx) = &self.dict_loading else { return };
        match rx.try_recv() {
            Ok((d, problems)) => {
                self.dict_loading = None;
                for p in problems {
                    self.warn(p);
                }
                self.log.push(format!("Dictionaries: {}", crate::dict::summary(&d)));
                self.dict = Arc::new(d);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.dict_loading = None,
            Err(_) => {}
        }
    }

    fn dict_settings(&mut self, ui: &mut Ui) {
        ui.heading("Dictionaries (Yomitan)");
        ui.label(RichText::new("Yomitan dictionary files (.zip) tell the app how each kanji is read, so ruby is split per character correctly (身悶《みもだ》 → 身《み》悶《もだ》) and whole-word readings (今日《きょう》) stay whole.").small().color(MUTED));
        ui.label(RichText::new("Best: a kanji dictionary — one listing each kanji's on and kun readings (KANJIDIC / KANJIDIC2 for Yomitan: its zip holds kanji_bank files). Also useful: a word dictionary with readings (JMdict, Jitendex: term_bank files) — it recognises words read as a whole and adds single-kanji words. Not used: frequency, pitch-accent or definition-only dictionaries.").small().color(MUTED));
        ui.label(RichText::new("When: after a page is read (if \"Split ruby per character by itself\" is on in the Layout view), with \"Split all per kanji\" or M in the ruby check, and from the Edit menu. A reading is split only when the kanji's readings fit it one way only (or the furigana clearly sit beside each kanji); otherwise it is left whole.").small().color(MUTED));
        let mut remove = None;
        for (i, p) in self.settings.dicts.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("×").on_hover_text("Stop using this dictionary").clicked() {
                    remove = Some(i);
                }
                ui.label(RichText::new(p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).small()).on_hover_text(p.display().to_string());
            });
        }
        let mut reload = false;
        if let Some(i) = remove {
            self.settings.dicts.remove(i);
            reload = true;
        }
        ui.horizontal(|ui| {
            if ui.button("Add dictionary files…").clicked() {
                if let Some(fs) = rfd::FileDialog::new().add_filter("Yomitan dictionary", &["zip"]).pick_files() {
                    for f in fs {
                        if !self.settings.dicts.contains(&f) {
                            self.settings.dicts.push(f);
                        }
                    }
                    reload = true;
                }
            }
            if ui.button("Add a folder of dictionaries…").on_hover_text("Every .zip inside, or one unpacked dictionary").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    let zips: Vec<PathBuf> = std::fs::read_dir(&d).map(|it| it.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))).collect()).unwrap_or_default();
                    if zips.is_empty() {
                        self.settings.dicts.push(d);
                    } else {
                        for z in zips {
                            if !self.settings.dicts.contains(&z) {
                                self.settings.dicts.push(z);
                            }
                        }
                    }
                    reload = true;
                }
            }
        });
        if reload {
            self.settings.save();
            self.load_dicts();
        }
        if self.dict_loading.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Loading dictionaries…").small());
            });
        } else if !self.settings.dicts.is_empty() {
            ui.label(RichText::new(crate::dict::summary(&self.dict)).small().color(OK));
        }
        ui.label(RichText::new("In Yomitan: Settings → Dictionaries shows them; the files you imported are the ones to add here (e.g. KANJIDIC_english.zip, JMdict_english.zip).").small().color(MUTED));
        ui.separator();
    }

    fn settings_ui(&mut self, ui: &mut Ui) {
        self.dict_settings(ui);
        ui.heading("Reading models");
        ui.label(RichText::new("PP-OCRv6 manga runs inside the app. Its folder is found in the Hugging Face cache automatically; set it here if it lives elsewhere.").color(MUTED));
        ui.horizontal(|ui| {
            ui.label("Model folder");
            if ui.add(egui::TextEdit::singleline(&mut self.settings.model_dir).hint_text("automatic").desired_width(300.0)).changed() {
                self.model_found = crate::ocr::find_ppocr(&self.settings.model_dir);
                self.settings.save();
            }
            if ui.button("Choose…").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.settings.model_dir = d.display().to_string();
                    self.model_found = crate::ocr::find_ppocr(&self.settings.model_dir);
                    self.settings.save();
                }
            }
        });
        match &self.model_found {
            Some(p) => ui.label(RichText::new(format!("Found: {}", p.display())).color(OK).small()),
            None => ui.label(RichText::new("Not found").color(BAD).small()),
        };
        ui.add_space(8.0);
        ui.label(RichText::new("Muscgab's CharSpot (manga-ocr-charspot-small) runs inside the app via ONNX Runtime to spot each character's 2D box, tighten lines and read text.").color(MUTED));
        ui.horizontal(|ui| {
            ui.label("CharSpot folder");
            if ui.add(egui::TextEdit::singleline(&mut self.settings.charspot_dir).hint_text("automatic").desired_width(300.0)).changed() {
                self.charspot_found = crate::ocr::find_charspot(&self.settings.charspot_dir);
                self.settings.save();
            }
            if ui.button("Choose…").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.settings.charspot_dir = d.display().to_string();
                    self.charspot_found = crate::ocr::find_charspot(&self.settings.charspot_dir);
                    self.settings.save();
                }
            }
        });
        match &self.charspot_found {
            Some(p) => ui.label(RichText::new(format!("Found: {}", p.display())).color(OK).small()),
            None => ui.label(RichText::new("Not found").color(WARN).small()),
        };
        if self.model_found.is_none() || self.charspot_found.is_none() {
            ui.horizontal(|ui| {
                if ui.add_enabled(self.model_download.is_none(), egui::Button::new("Download the missing models")).on_hover_text("From Hugging Face, about 65 MB, into Utsushi's own folder").clicked() {
                    self.download_models();
                }
                if self.model_download.is_some() {
                    ui.spinner();
                    ui.label(RichText::new(&self.model_download_msg).small());
                }
            });
        }
        ui.label(RichText::new(format!("Downloaded models go to {}", crate::ocr::models_home().display())).small().color(MUTED));
        ui.separator();
        ui.heading("Fonts");
        if self.font_list.is_none() {
            self.font_list = Some(crate::vtext::japanese_fonts());
        }
        let fonts = self.font_list.clone().unwrap_or_default();
        let mut changed = false;
        let name = |spec: &str| if spec.is_empty() { "automatic".to_string() } else { fonts.iter().find(|f| f.spec == spec).map(|f| f.label.clone()).unwrap_or_else(|| spec.to_string()) };
        egui::Grid::new("fonts").num_columns(2).show(ui, |ui| {
            for (label, tip, which) in [
                ("Interface and editor", "The font of the menus and of the box where you type the text", 0),
                ("Book text", "The font of the text drawn beside the scans, in the close-up and in the book preview", 1),
            ] {
                ui.label(label).on_hover_text(tip);
                let cur = if which == 0 { self.settings.ui_font.clone() } else { self.settings.book_font.clone() };
                let mut pick = cur.clone();
                egui::ComboBox::from_id_salt(("font", which)).width(300.0).selected_text(name(&cur)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut pick, String::new(), "automatic");
                    for f in &fonts {
                        ui.selectable_value(&mut pick, f.spec.clone(), &f.label);
                    }
                });
                if pick != cur {
                    if which == 0 {
                        self.settings.ui_font = pick;
                    } else {
                        self.settings.book_font = pick;
                    }
                    changed = true;
                }
                ui.end_row();
            }
        });
        if fonts.is_empty() {
            ui.label(RichText::new("No Japanese fonts were listed by fontconfig (fc-list).").small().color(WARN));
        }
        if changed {
            self.settings.save();
            crate::vtext::install_fonts(ui.ctx(), &self.settings.ui_font, &self.settings.book_font);
        }
        ui.horizontal(|ui| {
            ui.label("Text size in the editor");
            if ui.add(egui::Slider::new(&mut self.settings.editor_font, 16.0..=40.0)).changed() {
                self.settings.save();
            }
        });
        ui.separator();
        ui.heading("Boxes");
        if ui.checkbox(&mut self.settings.reread_after_resize, "Read a box again after it is moved or resized").changed() {
            self.settings.save();
        }
        if self.box_step_controls(ui) {
            self.settings.save();
        }
        if ui.checkbox(&mut self.settings.follow_edge, "Follow the edge being moved with the keyboard").on_hover_text("When an arrow key moves one side of a box, the page scrolls to keep that side in view (even at the far end of a long column)").changed() {
            self.settings.save();
        }
        if ui.checkbox(&mut self.settings.edge_ink, "Show whether ink touches each side of the selected box").on_hover_text("Red side: ink still touches it (grow it). Green side: clear of ink").changed() {
            self.settings.save();
        }
        if ui.checkbox(&mut self.settings.reread_replace_all_ruby, "On re-read, replace and re-link every ruby (automatic and manual)")
            .on_hover_text("Useful after changing OCR models or ruby detection. Every old reading is discarded before furigana is linked again; unchecked manual readings can be lost. Undo brings them back.")
            .changed()
        {
            self.settings.save();
        }
        if self.settings.reread_replace_all_ruby {
            ui.label(RichText::new("Full ruby replacement is on: re-reading discards manual readings too.").small().color(WARN));
        }
        if ui
            .checkbox(
                &mut self.pr.detect.infer_ruby_not_at_top,
                "Infer that a box is ruby text if it is next to a line and doesn't start at the top",
            )
            .changed()
        {
            self.preview = None;
            self.changed();
        }
        if ui
            .checkbox(
                &mut self.pr.detect.prompt_to_expand,
                "Prompt to expand when tightening a box whose characters or ink extend outside its edges",
            )
            .changed()
        {
            self.changed();
        }
        ui.separator();
        ui.heading("Scans");
        ui.horizontal(|ui| {
            ui.label("PDF pages are rendered at");
            if ui.add(egui::DragValue::new(&mut self.settings.pdf_dpi).range(100..=600).suffix(" dpi")).changed() {
                self.settings.save();
            }
        });
    }

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        ctx.request_repaint();
        if self.shot_done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.frame >= 120 && !self.shot_requested {
            self.shot_requested = true;
            let done = self.shot_done.clone();
            let c = ctx.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let mut bytes = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    bytes.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
                }
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                match image::RgbaImage::from_raw(w as u32, h as u32, bytes).map(|i| i.save(&path)) {
                    Some(Ok(())) => eprintln!("saved screenshot to {}", path.display()),
                    other => eprintln!("could not save screenshot: {other:?}"),
                }
                done.store(true, Ordering::SeqCst);
                c.request_repaint();
            });
        }
    }

    fn frame_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.frame += 1;
        self.poll_worker();
        if let Some(id) = self.workflow_resume.take() {
            self.workflow_page_read(&ctx, id);
        }
        self.poll_survey();
        self.poll_model_download();
        self.poll_dicts();
        if let Some((id, at)) = self.pending_reread {
            if at.elapsed().as_secs_f32() > 0.7 {
                self.pending_reread = None;
                let vb = self.page().map(|p| self.pr.page_vertical(p)).unwrap_or(self.pr.info.vertical);
                if let Some(p) = self.page_mut() {
                    if !p.manual_order {
                    crate::ocr::reading_order(&mut p.lines, vb);
                }
                }
                if self.settings.reread_after_resize && self.page().is_some_and(|p| p.lines.iter().any(|l| l.id == id)) {
                    self.reread_lines(&[id]);
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
        self.handle_keys(&ctx);
        // the keyboard windows take their keys before the views do
        self.key_windows(&ctx);
        self.autosave();
        let bar = |fill: Color32, m: Margin| egui::Frame::new().fill(fill).inner_margin(m);
        Panel::top("top").frame(bar(BG, Margin::symmetric(8, 4))).show(ui, |ui| self.top_bar(ui));
        Panel::bottom("status").frame(bar(BG, Margin::symmetric(8, 3))).show(ui, |ui| self.status_bar(ui));
        Panel::left("pages").resizable(true).default_size(185.0).size_range(150.0..=320.0).frame(bar(BG, Margin::symmetric(6, 4))).show(ui, |ui| self.pages_panel(ui));
        match self.mode {
            Mode::Page | Mode::Check => {
                Panel::right("editor").resizable(true).default_size(340.0).size_range(280.0..=540.0).frame(bar(BG, Margin::symmetric(8, 4))).show(ui, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.line_editor(ui));
                });
            }
            Mode::Layout => {
                Panel::right("layout").resizable(true).default_size(345.0).size_range(290.0..=520.0).frame(bar(BG, Margin::symmetric(8, 4))).show(ui, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.layout_panel(ui));
                });
            }
            Mode::Book => {
                Panel::right("bookinfo").resizable(true).default_size(345.0).size_range(290.0..=520.0).frame(bar(BG, Margin::symmetric(8, 4))).show(ui, |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.book_panel(ui));
                });
            }
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().rect_filled(r, 0.0, BG2);
            match self.mode {
                Mode::Page => self.page_view(ui),
                Mode::Check => self.check_view(ui),
                Mode::Layout => self.layout_view(ui),
                Mode::Book => self.book_view(ui),
            }
        });
        self.windows(&ctx);
        // toast
        if let Some((msg, at, warn)) = self.toast.clone() {
            let age = at.elapsed().as_secs_f32();
            if age < 6.0 {
                egui::Area::new(egui::Id::unique("toast")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -40.0]).show(&ctx, |ui| {
                    egui::Frame::new().fill(if warn { Color32::from_rgb(90, 50, 40) } else { Color32::from_rgb(45, 70, 55) }).corner_radius(8.0).inner_margin(Margin::symmetric(14, 8)).stroke(Stroke::new(1.0, if warn { BAD } else { OK })).show(ui, |ui| {
                        ui.set_max_width(700.0);
                        ui.label(RichText::new(msg).color(Color32::WHITE));
                    });
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            } else {
                self.toast = None;
            }
        }
        self.screenshot_tick(&ctx);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.screenshot.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame_ui(ui);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if self.dirty && self.screenshot.is_none() {
            if let Some(p) = &self.path {
                let _ = self.pr.save(p);
            } else if self.pr.pages.iter().any(|p| !matches!(p.source, PageSource::Sample(_))) {
                let _ = self.pr.save(&crate::sources::cache_dir().join("unsaved-project.utsushi.json"));
            }
        }
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG2;
    v.extreme_bg_color = Color32::from_rgb(22, 23, 27);
    v.faint_bg_color = BG2;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.7);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(50, 53, 62));
    v.widgets.inactive.bg_fill = BG3;
    v.widgets.inactive.weak_bg_fill = BG3;
    v.widgets.hovered.bg_fill = Color32::from_rgb(64, 68, 80);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(64, 68, 80);
    v.widgets.active.bg_fill = Color32::from_rgb(76, 80, 100);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(5);
    }
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(7.0, 2.5);
        s.spacing.interact_size.y = 20.0;
    });
}
