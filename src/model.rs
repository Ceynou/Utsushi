//! The project: pages of a scanned book, the text lines found on them, and how they
//! become a book. Ruby is kept inside the text in Aozora Bunko notation: `｜漢字《かんじ》`
//! (the `｜` may be left out after a run of kanji) and `《《強調》》` for emphasis dots.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct BBox {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl BBox {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self { x0: x0.min(x1), y0: y0.min(y1), x1: x0.max(x1), y1: y0.max(y1) }
    }
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn cx(&self) -> f32 {
        (self.x0 + self.x1) * 0.5
    }
    pub fn cy(&self) -> f32 {
        (self.y0 + self.y1) * 0.5
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    pub fn overlap_x(&self, o: &BBox) -> f32 {
        (self.x1.min(o.x1) - self.x0.max(o.x0)).max(0.0)
    }
    pub fn overlap_y(&self, o: &BBox) -> f32 {
        (self.y1.min(o.y1) - self.y0.max(o.y0)).max(0.0)
    }
    pub fn union(&self, o: &BBox) -> BBox {
        BBox::new(self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1))
    }
    pub fn clamp(&self, w: f32, h: f32) -> BBox {
        BBox::new(self.x0.clamp(0.0, w), self.y0.clamp(0.0, h), self.x1.clamp(0.0, w), self.y1.clamp(0.0, h))
    }
}

/// What a detected line is, which decides where (and whether) it goes in the book.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineKind {
    #[default]
    Body,
    Heading,
    Subheading,
    Ruby,
    Caption,
    PageNumber,
    RunningHead,
    Ignore,
}

impl LineKind {
    pub const ALL: [LineKind; 8] = [
        LineKind::Body,
        LineKind::Heading,
        LineKind::Subheading,
        LineKind::Ruby,
        LineKind::Caption,
        LineKind::PageNumber,
        LineKind::RunningHead,
        LineKind::Ignore,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LineKind::Body => "Body text",
            LineKind::Heading => "Chapter title",
            LineKind::Subheading => "Section title",
            LineKind::Ruby => "Furigana (ruby)",
            LineKind::Caption => "Caption / note",
            LineKind::PageNumber => "Page number",
            LineKind::RunningHead => "Running header",
            LineKind::Ignore => "Ignore",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            LineKind::Body => "本文",
            LineKind::Heading => "見出",
            LineKind::Subheading => "小見",
            LineKind::Ruby => "ルビ",
            LineKind::Caption => "注",
            LineKind::PageNumber => "ノ",
            LineKind::RunningHead => "柱",
            LineKind::Ignore => "×",
        }
    }
    /// Does this kind end up as text in the book?
    pub fn in_book(self) -> bool {
        matches!(self, LineKind::Body | LineKind::Heading | LineKind::Subheading | LineKind::Caption)
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            LineKind::Body => [80, 160, 255],
            LineKind::Heading => [235, 120, 220],
            LineKind::Subheading => [200, 140, 255],
            LineKind::Ruby => [255, 200, 70],
            LineKind::Caption => [110, 220, 200],
            LineKind::PageNumber => [150, 150, 150],
            LineKind::RunningHead => [150, 150, 150],
            LineKind::Ignore => [110, 110, 110],
        }
    }
}

/// One character the recogniser read, how sure it was, where it sits along the line
/// (0..1 from the start of the line), its 2D box on the page (when spotted), and the next best guesses.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CharGuess {
    pub ch: String,
    pub p: f32,
    pub pos: f32,
    #[serde(default)]
    pub alts: Vec<(String, f32)>,
    #[serde(default)]
    pub bbox: Option<BBox>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub id: u64,
    pub bbox: BBox,
    pub vertical: bool,
    #[serde(default)]
    pub kind: LineKind,
    /// The text as corrected by the person, with ruby notation.
    #[serde(default)]
    pub text: String,
    /// What the recogniser read (kept to show its confidence while it still matches).
    #[serde(default)]
    pub ocr_text: String,
    #[serde(default)]
    pub chars: Vec<CharGuess>,
    #[serde(default)]
    pub verified: bool,
    /// None: decided from the layout. Some(true/false): set by the person.
    #[serde(default)]
    pub new_paragraph: Option<bool>,
    /// An empty line (scene break) before this one.
    #[serde(default)]
    pub blank_before: bool,
    #[serde(default)]
    pub score: f32,
    /// Ruby groups the person checked in the ruby check: (first character, reading).
    #[serde(default)]
    pub ruby_ok: Vec<(usize, String)>,
}

impl Line {
    pub fn new(id: u64, bbox: BBox, vertical: bool) -> Self {
        Line { id, bbox, vertical, ..Default::default() }
    }
    /// Lowest character confidence (1.0 when nothing was read or the person changed it).
    pub fn min_conf(&self) -> f32 {
        if self.plain() != self.ocr_text {
            return 1.0;
        }
        self.chars.iter().map(|c| c.p).fold(1.0, f32::min)
    }
    pub fn plain(&self) -> String {
        plain_text(&self.text)
    }
    pub fn length_along(&self) -> f32 {
        if self.vertical {
            self.bbox.h()
        } else {
            self.bbox.w()
        }
    }
    pub fn thickness(&self) -> f32 {
        if self.vertical {
            self.bbox.w()
        } else {
            self.bbox.h()
        }
    }
    pub fn ruby_checked(&self, start: usize, reading: &str) -> bool {
        self.ruby_ok.iter().any(|(a, r)| *a == start && r == reading)
    }
}

/// Whether most text on a page runs top to bottom, judged from its lines (None: no lines).
pub fn lines_vertical(lines: &[Line]) -> Option<bool> {
    let pick = |min_ratio: f32| -> (usize, usize) {
        let mut v = 0;
        let mut n = 0;
        for l in lines.iter().filter(|l| l.kind != LineKind::Ignore && l.kind != LineKind::Ruby) {
            if l.length_along() >= min_ratio * l.thickness() {
                n += 1;
                if l.vertical {
                    v += 1;
                }
            }
        }
        (v, n)
    };
    let (mut v, mut n) = pick(2.0);
    if n == 0 {
        (v, n) = pick(0.0);
    }
    (n > 0).then_some(v * 2 >= n)
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageRole {
    #[default]
    Text,
    Cover,
    /// Colour pages at the front of the book (口絵), kept as fixed pictures.
    Frontispiece,
    /// The scanned title page (扉), kept as a picture instead of a generated one.
    TitlePage,
    /// Credits or notes before the story (イラスト・凡例・献辞…), kept line by line.
    FrontText,
    /// The scanned contents page: left out (a linked one is made), its entries name the chapters.
    Contents,
    /// A picture that opens a chapter (中扉): the chapter starts on it.
    ChapterOpener,
    Illustration,
    /// The afterword (あとがき・解説): starts its own section.
    Afterword,
    /// The whole dust jacket or a wide spread (全面カバー), kept as a picture.
    Jacket,
    Colophon,
    /// Advertisements (広告) at the end, kept as pictures after the colophon.
    Ad,
    Blank,
    Skip,
}

impl PageRole {
    pub const ALL: [PageRole; 14] = [
        PageRole::Text,
        PageRole::Cover,
        PageRole::Frontispiece,
        PageRole::TitlePage,
        PageRole::FrontText,
        PageRole::Contents,
        PageRole::ChapterOpener,
        PageRole::Illustration,
        PageRole::Afterword,
        PageRole::Jacket,
        PageRole::Colophon,
        PageRole::Ad,
        PageRole::Blank,
        PageRole::Skip,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PageRole::Text => "Text page",
            PageRole::Cover => "Cover (表紙)",
            PageRole::Frontispiece => "Colour frontispiece (口絵)",
            PageRole::TitlePage => "Title page (扉, kept as picture)",
            PageRole::FrontText => "Credits / notes (前付け text)",
            PageRole::Contents => "Contents (目次, names the chapters)",
            PageRole::ChapterOpener => "Chapter opening picture (中扉)",
            PageRole::Illustration => "Illustration (挿絵, picture)",
            PageRole::Afterword => "Afterword (あとがき)",
            PageRole::Jacket => "Full jacket / wide spread (全面カバー)",
            PageRole::Colophon => "Colophon (奥付)",
            PageRole::Ad => "Advertisement (広告, at the end)",
            PageRole::Blank => "Blank page",
            PageRole::Skip => "Leave out",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            PageRole::Text => "text",
            PageRole::Cover => "cover",
            PageRole::Frontispiece => "口絵",
            PageRole::TitlePage => "title",
            PageRole::FrontText => "credits",
            PageRole::Contents => "contents",
            PageRole::ChapterOpener => "中扉",
            PageRole::Illustration => "picture",
            PageRole::Afterword => "afterword",
            PageRole::Jacket => "jacket",
            PageRole::Colophon => "colophon",
            PageRole::Ad => "ad",
            PageRole::Blank => "blank",
            PageRole::Skip => "left out",
        }
    }
    /// Pages whose text the reader reads.
    pub fn is_read(self) -> bool {
        matches!(self, PageRole::Text | PageRole::Colophon | PageRole::Afterword | PageRole::FrontText | PageRole::Contents | PageRole::TitlePage | PageRole::ChapterOpener)
    }
    /// Pages whose text goes into the book as text that has to be checked.
    pub fn has_text(self) -> bool {
        matches!(self, PageRole::Text | PageRole::Afterword | PageRole::FrontText | PageRole::Colophon)
    }
}

/// What a page looks like, measured on a small copy of it (for guessing its type).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct PageStats {
    /// Share of dark pixels inside the margins.
    pub ink: f32,
    /// Share of clearly coloured pixels.
    pub color: f32,
    pub w: u32,
    pub h: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum PageSource {
    File(PathBuf),
    Zip { archive: PathBuf, entry: String },
    Pdf { file: PathBuf, page: u32 },
    Sample(u32),
    /// Part of another page (a virtually split two-page spread): `rect` is 0..1 of it.
    Part { of: Box<PageSource>, rect: BBox, label: String },
}

impl PageSource {
    pub fn describe(&self) -> String {
        let name = |p: &PathBuf| p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        match self {
            PageSource::File(p) => name(p),
            PageSource::Zip { archive, entry } => format!("{} › {}", name(archive), entry),
            PageSource::Pdf { file, page } => format!("{} › page {}", name(file), page),
            PageSource::Sample(n) => format!("sample page {n}"),
            PageSource::Part { of, label, .. } => format!("{} ({label})", of.describe()),
        }
    }
    /// The whole scan this page comes from, and where on it the page lies (0..1).
    pub fn whole(&self) -> (&PageSource, BBox) {
        match self {
            PageSource::Part { of, rect, .. } => (of.as_ref(), *rect),
            s => (s, BBox::new(0.0, 0.0, 1.0, 1.0)),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageStatus {
    #[default]
    New,
    Read,
    Checked,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Page {
    pub id: u64,
    pub source: PageSource,
    #[serde(default)]
    pub role: PageRole,
    #[serde(default)]
    pub lines: Vec<Line>,
    #[serde(default)]
    pub status: PageStatus,
    #[serde(default)]
    pub size: Option<(u32, u32)>,
    /// The printed page number, when the person or the page-number zone gives one.
    #[serde(default)]
    pub folio: String,
    /// The person chose this page's type (automatic guesses leave it alone).
    #[serde(default)]
    pub role_by_person: bool,
    #[serde(default)]
    pub stats: Option<PageStats>,
}

impl Page {
    pub fn new(id: u64, source: PageSource) -> Self {
        Page { id, source, role: PageRole::Text, lines: vec![], status: PageStatus::New, size: None, folio: String::new(), role_by_person: false, stats: None }
    }
    pub fn unchecked_lines(&self) -> usize {
        self.lines.iter().filter(|l| l.kind.in_book() && !l.verified).count()
    }
}

/// A region drawn by the person on the page template. Its kind is given to the lines whose
/// centre falls inside it; detection only looks inside "text area" zones when there are any.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Zone {
    pub name: String,
    pub kind: ZoneKind,
    /// Normalised 0..1 on the page.
    pub rect: BBox,
    pub pages: ZonePages,
    pub enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneKind {
    TextArea,
    Heading,
    PageNumber,
    RunningHead,
    Ignore,
}

impl ZoneKind {
    pub const ALL: [ZoneKind; 5] = [ZoneKind::TextArea, ZoneKind::Heading, ZoneKind::PageNumber, ZoneKind::RunningHead, ZoneKind::Ignore];
    pub fn label(self) -> &'static str {
        match self {
            ZoneKind::TextArea => "Text area",
            ZoneKind::Heading => "Chapter titles",
            ZoneKind::PageNumber => "Page numbers",
            ZoneKind::RunningHead => "Running header",
            ZoneKind::Ignore => "Ignore",
        }
    }
    pub fn line_kind(self) -> Option<LineKind> {
        match self {
            ZoneKind::TextArea => None,
            ZoneKind::Heading => Some(LineKind::Heading),
            ZoneKind::PageNumber => Some(LineKind::PageNumber),
            ZoneKind::RunningHead => Some(LineKind::RunningHead),
            ZoneKind::Ignore => Some(LineKind::Ignore),
        }
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            ZoneKind::TextArea => [80, 200, 120],
            ZoneKind::Heading => [235, 120, 220],
            ZoneKind::PageNumber => [240, 170, 60],
            ZoneKind::RunningHead => [120, 170, 240],
            ZoneKind::Ignore => [230, 80, 80],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZonePages {
    All,
    Odd,
    Even,
}

impl ZonePages {
    pub fn label(self) -> &'static str {
        match self {
            ZonePages::All => "every page",
            ZonePages::Odd => "odd pages (1, 3, 5…)",
            ZonePages::Even => "even pages (2, 4, 6…)",
        }
    }
    pub fn applies(self, page_index: usize) -> bool {
        match self {
            ZonePages::All => true,
            ZonePages::Odd => page_index % 2 == 0,
            ZonePages::Even => page_index % 2 == 1,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detector {
    /// PP-OCRv6 manga detection model.
    Model,
    /// Ink-projection columns, tuned by the person.
    Layout,
}

/// Which way the text on the scans runs (the book itself may be written either way).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextDir {
    /// Decided per page (and per box) from the shapes found.
    #[default]
    Auto,
    Vertical,
    Horizontal,
}

impl TextDir {
    pub fn label(self) -> &'static str {
        match self {
            TextDir::Auto => "Automatic (per page)",
            TextDir::Vertical => "Vertical (縦書き)",
            TextDir::Horizontal => "Horizontal (横書き)",
        }
    }
    pub fn forced(self) -> Option<bool> {
        match self {
            TextDir::Auto => None,
            TextDir::Vertical => Some(true),
            TextDir::Horizontal => Some(false),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recognizer {
    PpOcr,
    #[serde(alias = "Surya")]
    CharSpot,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct DetectSettings {
    pub detector: Detector,
    pub recognizer: Recognizer,
    /// Which way the text on the scans runs.
    pub scan_dir: TextDir,
    /// When using PP-OCRv6, also run Muscgab's CharSpot model to get 2D character boxes.
    pub use_charspot_boxes: bool,
    // image levels preprocessing before detection and reading
    /// Pixels darker than or equal to this become pure black (0..=180).
    pub levels_black: u8,
    /// Pixels brighter than or equal to this become pure white (100..=255).
    pub levels_white: u8,
    // model detector
    pub thresh: f32,
    pub box_thresh: f32,
    pub unclip: f32,
    pub long_side: u32,
    // layout detector
    /// Extra darkness needed for ink, added to the automatic threshold (-60..60).
    pub ink_offset: i32,
    /// Gaps narrower than this (in % of the median line thickness) join two columns.
    pub join_gap: f32,
    /// A gap this long (in line thicknesses) along a column splits it into two lines.
    pub split_gap: f32,
    /// Columns thinner than this share of the median are furigana.
    pub ruby_ratio: f32,
    /// Lines shorter than this many thicknesses are dropped (specks).
    pub min_len: f32,
    /// Margin added around each found line, in % of its thickness.
    pub pad: f32,
    // box post-processing & both detectors
    pub auto_ruby: bool,
    /// Infer that a box is furigana (ruby) if it sits next to a line and does not start at the top.
    pub infer_ruby_not_at_top: bool,
    pub drop_outside_text_area: bool,
    /// Tighten detected line boxes around their ink / character boxes.
    pub auto_tighten: bool,
    /// Prompt to expand if a box being tightened has characters or ink extending outside its edges.
    pub prompt_to_expand: bool,
    /// Give every detected body line box (not furigana) the same thickness.
    pub uniform_thickness: bool,
    /// After reading a page, mark its page number, running header and chapter titles.
    pub auto_mark: bool,
    /// Guess page types (cover, colour pages, pictures, contents, colophon…) by themselves.
    pub auto_roles: bool,
    /// After reading a page, give each kanji its own part of a reading when the scan or the
    /// rest of the book shows how it splits.
    pub auto_mono_ruby: bool,
}

impl DetectSettings {
    pub fn has_levels(&self) -> bool {
        self.levels_black > 0 || self.levels_white < 255
    }
}

impl Default for DetectSettings {
    fn default() -> Self {
        DetectSettings {
            detector: Detector::Model,
            recognizer: Recognizer::PpOcr,
            scan_dir: TextDir::Auto,
            use_charspot_boxes: true,
            levels_black: 0,
            levels_white: 255,
            thresh: 0.15,
            box_thresh: 0.25,
            unclip: 1.5,
            long_side: 1280,
            ink_offset: 0,
            join_gap: 25.0,
            split_gap: 1.6,
            ruby_ratio: 0.7,
            min_len: 0.6,
            pad: 8.0,
            auto_ruby: true,
            infer_ruby_not_at_top: true,
            drop_outside_text_area: true,
            auto_tighten: true,
            prompt_to_expand: true,
            uniform_thickness: false,
            auto_mark: true,
            auto_roles: true,
            auto_mono_ruby: true,
        }
    }
}

/// How a paragraph's first-line indent (字下げ) is written in the EPUB.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IndentStyle {
    /// A full-width space character, as printed books and the 電書協 guide do.
    #[default]
    Space,
    /// No character: the style sheet indents the first line by one character.
    Css,
    /// No indent at all.
    None,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParaSpacing {
    /// Paragraphs follow each other directly, as in printed Japanese books.
    #[default]
    None,
    /// A little room between paragraphs.
    Small,
    /// An empty line between paragraphs.
    Line,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct BookInfo {
    pub title: String,
    pub title_kana: String,
    pub author: String,
    pub author_kana: String,
    pub publisher: String,
    pub language: String,
    pub vertical: bool,
    /// Wrap two-character runs of half-width digits/letters and !? in 縦中横.
    pub auto_tcy: bool,
    /// Add a full-width space at the start of indented paragraphs that lack one.
    pub indent_paragraphs: bool,
    pub make_toc: bool,
    pub make_titlepage: bool,
    pub colophon_note: String,
    pub identifier: String,
    pub indent_style: IndentStyle,
    pub para_spacing: ParaSpacing,
    pub line_height: f32,
    pub keep_ruby: bool,
    pub keep_emphasis: bool,
    pub image_quality: u8,
    pub image_max: u32,
    /// Imprint (レーベル), e.g. ○○文庫.
    pub label: String,
    /// When this edition is published (発行日).
    pub release_date: String,
    pub copyright: String,
    /// The printed book this one is made from (底本) and its first printing.
    pub original_edition: String,
    /// 発行者.
    pub publish_person: String,
    /// A notice page (注意書き) after the title page, as commercial e-books have.
    pub make_caution: bool,
    pub caution_text: String,
    /// Tidy punctuation the reader often gets wrong (……, ──, spaces) when exporting.
    pub tidy_text: bool,
    /// Every spoken line (「…」) is its own paragraph, as Japanese novels print them.
    pub split_spoken: bool,
    /// Lines placed lower than the rest (signatures, dates) keep their place: right-aligned or indented.
    pub keep_placement: bool,
}

impl Default for BookInfo {
    fn default() -> Self {
        BookInfo {
            title: String::new(),
            title_kana: String::new(),
            author: String::new(),
            author_kana: String::new(),
            publisher: String::new(),
            language: "ja".into(),
            vertical: true,
            auto_tcy: true,
            indent_paragraphs: true,
            make_toc: true,
            make_titlepage: true,
            colophon_note: String::new(),
            identifier: String::new(),
            indent_style: IndentStyle::Space,
            para_spacing: ParaSpacing::None,
            line_height: 1.75,
            keep_ruby: true,
            keep_emphasis: true,
            image_quality: 88,
            image_max: 2400,
            label: String::new(),
            release_date: String::new(),
            copyright: String::new(),
            original_edition: String::new(),
            publish_person: String::new(),
            make_caution: true,
            caution_text: "本作品は縦書きでレイアウトされています。\nまた、ご覧になるリーディングシステムにより、表示の差が認められることがあります。".into(),
            tidy_text: true,
            split_spoken: true,
            keep_placement: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Project {
    pub info: BookInfo,
    pub pages: Vec<Page>,
    pub zones: Vec<Zone>,
    pub detect: DetectSettings,
    pub next_id: u64,
    /// Where the scanned files' cache (rendered PDF pages) lives, next to the project.
    #[serde(default)]
    pub replacements: Vec<(String, String)>,
}

impl Default for Project {
    fn default() -> Self {
        Project { info: BookInfo::default(), pages: vec![], zones: vec![], detect: DetectSettings::default(), next_id: 1, replacements: vec![] }
    }
}

impl Project {
    pub fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn load(path: &std::path::Path) -> anyhow::Result<Project> {
        let s = std::fs::read_to_string(path)?;
        let p: Project = serde_json::from_str(&s)?;
        Ok(p)
    }
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
    /// Whether the text on a page runs top to bottom: its lines decide, then the setting,
    /// then the book's own direction.
    pub fn page_vertical(&self, page: &Page) -> bool {
        if let Some(v) = self.detect.scan_dir.forced() {
            return v;
        }
        lines_vertical(&page.lines).unwrap_or(self.info.vertical)
    }
    pub fn zones_for(&self, page_index: usize) -> impl Iterator<Item = &Zone> {
        self.zones.iter().filter(move |z| z.enabled && z.pages.applies(page_index))
    }
    /// Give lines the kind of the zone their centre falls in.
    pub fn apply_zones(&self, page_index: usize, lines: &mut [Line], w: f32, h: f32) {
        apply_zones(&self.zones, self.detect.drop_outside_text_area, page_index, lines, w, h)
    }
}

pub fn apply_zones(all: &[Zone], drop_outside: bool, page_index: usize, lines: &mut [Line], w: f32, h: f32) {
    {
        let zones: Vec<&Zone> = all.iter().filter(|z| z.enabled && z.pages.applies(page_index)).collect();
        let text_areas: Vec<&&Zone> = zones.iter().filter(|z| z.kind == ZoneKind::TextArea).collect();
        for l in lines.iter_mut() {
            let (cx, cy) = (l.bbox.cx() / w, l.bbox.cy() / h);
            let mut assigned = false;
            for z in zones.iter().filter(|z| z.kind != ZoneKind::TextArea) {
                if z.rect.contains(cx, cy) {
                    if let Some(k) = z.kind.line_kind() {
                        if l.kind != LineKind::Ruby || k == LineKind::Ignore {
                            l.kind = k;
                        }
                        assigned = true;
                    }
                }
            }
            if !assigned && drop_outside && !text_areas.is_empty() && !text_areas.iter().any(|z| z.rect.contains(cx, cy)) {
                l.kind = LineKind::Ignore;
            }
        }
    }
}

// ---------------------------------------------------------------- ruby notation

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Text(String),
    Ruby { base: String, reading: String },
    Emphasis(String),
}

pub fn is_kanji(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF) || matches!(c, '々' | '〆' | 'ヶ' | '〇' | '仝' | '〻')
}

/// Split text with Aozora ruby notation into plain, ruby and emphasis segments.
pub fn parse_ruby(text: &str) -> Vec<Seg> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Seg> = vec![];
    let mut buf = String::new();
    let mut i = 0;
    let push_text = |out: &mut Vec<Seg>, s: &str| {
        if s.is_empty() {
            return;
        }
        if let Some(Seg::Text(t)) = out.last_mut() {
            t.push_str(s);
        } else {
            out.push(Seg::Text(s.to_string()));
        }
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '《' && i + 1 < chars.len() && chars[i + 1] == '《' {
            // emphasis 《《…》》
            if let Some(end) = find_seq(&chars, i + 2, &['》', '》']) {
                push_text(&mut out, &buf);
                buf.clear();
                out.push(Seg::Emphasis(chars[i + 2..end].iter().collect()));
                i = end + 2;
                continue;
            }
        }
        if c == '｜' || c == '|' {
            // explicit base start
            if let Some(open) = chars[i + 1..].iter().position(|&x| x == '《').map(|p| p + i + 1) {
                if let Some(close) = chars[open + 1..].iter().position(|&x| x == '》').map(|p| p + open + 1) {
                    let base: String = chars[i + 1..open].iter().collect();
                    if !base.is_empty() && !base.contains('｜') {
                        push_text(&mut out, &buf);
                        buf.clear();
                        out.push(Seg::Ruby { base, reading: chars[open + 1..close].iter().collect() });
                        i = close + 1;
                        continue;
                    }
                }
            }
        }
        if c == '《' {
            if let Some(close) = chars[i + 1..].iter().position(|&x| x == '》').map(|p| p + i + 1) {
                // implicit base: the run of kanji right before
                let bchars: Vec<char> = buf.chars().collect();
                let mut k = bchars.len();
                while k > 0 && is_kanji(bchars[k - 1]) {
                    k -= 1;
                }
                if k < bchars.len() {
                    let before: String = bchars[..k].iter().collect();
                    let base: String = bchars[k..].iter().collect();
                    push_text(&mut out, &before);
                    buf.clear();
                    out.push(Seg::Ruby { base, reading: chars[i + 1..close].iter().collect() });
                    i = close + 1;
                    continue;
                }
            }
        }
        buf.push(c);
        i += 1;
    }
    push_text(&mut out, &buf);
    out
}

fn find_seq(chars: &[char], from: usize, seq: &[char]) -> Option<usize> {
    (from..chars.len().saturating_sub(seq.len() - 1)).find(|&k| chars[k..k + seq.len()] == *seq)
}

/// The text a reader sees, without ruby readings or notation.
pub fn plain_text(text: &str) -> String {
    parse_ruby(text)
        .into_iter()
        .map(|s| match s {
            Seg::Text(t) => t,
            Seg::Ruby { base, .. } => base,
            Seg::Emphasis(t) => t,
        })
        .collect()
}

/// Wrap a base with ruby in notation. The explicit bar is always written, so it never
/// depends on the characters before it.
pub fn ruby_markup(base: &str, reading: &str) -> String {
    format!("｜{base}《{reading}》")
}

/// Character index ranges (in the notation text) of each ruby group, for highlighting.
pub fn ruby_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut pos = 0;
    for s in parse_ruby(text) {
        let n = match &s {
            Seg::Text(t) => t.chars().count(),
            Seg::Ruby { base, reading } => 3 + base.chars().count() + reading.chars().count(),
            Seg::Emphasis(t) => 4 + t.chars().count(),
        };
        if !matches!(s, Seg::Text(_)) {
            out.push((pos, pos + n));
        }
        pos += n;
    }
    out
}

/// Plain-text character index → index in the notation text (the base's own characters).
pub fn plain_to_markup_index(text: &str, plain_index: usize) -> usize {
    let mut plain = 0;
    let mut mark = 0;
    for s in parse_ruby(text) {
        match s {
            Seg::Text(t) => {
                let n = t.chars().count();
                if plain_index < plain + n {
                    return mark + (plain_index - plain);
                }
                plain += n;
                mark += n;
            }
            Seg::Ruby { base, reading } => {
                let n = base.chars().count();
                if plain_index < plain + n {
                    return mark + 1 + (plain_index - plain);
                }
                plain += n;
                mark += 3 + n + reading.chars().count();
            }
            Seg::Emphasis(t) => {
                let n = t.chars().count();
                if plain_index < plain + n {
                    return mark + 2 + (plain_index - plain);
                }
                plain += n;
                mark += 4 + n;
            }
        }
    }
    mark
}

/// Index in the notation text → index of the reader-visible character it belongs to.
pub fn markup_to_plain_index(text: &str, markup_index: usize) -> usize {
    let mut plain = 0;
    let mut mark = 0;
    for s in parse_ruby(text) {
        let (pn, mn, lead) = match &s {
            Seg::Text(t) => (t.chars().count(), t.chars().count(), 0),
            Seg::Ruby { base, reading } => (base.chars().count(), 3 + base.chars().count() + reading.chars().count(), 1),
            Seg::Emphasis(t) => (t.chars().count(), 4 + t.chars().count(), 2),
        };
        if markup_index < mark + mn {
            let inside = markup_index.saturating_sub(mark + lead);
            return plain + inside.min(pn);
        }
        plain += pn;
        mark += mn;
    }
    plain
}

/// A line as its visible characters plus ruby and emphasis ranges over them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Annotated {
    pub chars: Vec<char>,
    /// (start, end, reading) over `chars`; a reading with "・" gives each character its own.
    pub ruby: Vec<(usize, usize, String)>,
    pub emph: Vec<(usize, usize)>,
}

impl Annotated {
    pub fn parse(text: &str) -> Self {
        let mut a = Annotated::default();
        for s in parse_ruby(text) {
            let start = a.chars.len();
            match s {
                Seg::Text(t) => a.chars.extend(t.chars()),
                Seg::Ruby { base, reading } => {
                    a.chars.extend(base.chars());
                    a.ruby.push((start, a.chars.len(), reading));
                }
                Seg::Emphasis(t) => {
                    a.chars.extend(t.chars());
                    a.emph.push((start, a.chars.len()));
                }
            }
        }
        a
    }
    /// Back to notation. Ruby wins where ruby and emphasis overlap.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let mut k = 0;
        let mut ruby = self.ruby.clone();
        ruby.sort_by_key(|r| r.0);
        let n = self.chars.len();
        while k < n {
            if let Some(r) = ruby.iter().find(|r| r.0 == k && r.1 > k) {
                let base: String = self.chars[r.0..r.1.min(n)].iter().collect();
                out.push_str(&ruby_markup(&base, &r.2));
                k = r.1.min(n);
                continue;
            }
            if let Some(&(a, b)) = self.emph.iter().find(|e| e.0 == k && e.1 > k) {
                // stop the emphasis where a ruby group begins
                let end = ruby.iter().map(|r| r.0).filter(|&s| s > a && s < b).min().unwrap_or(b).min(n);
                out.push_str(&format!("《《{}》》", self.chars[a..end].iter().collect::<String>()));
                k = end;
                continue;
            }
            out.push(self.chars[k]);
            k += 1;
        }
        out
    }
    /// The ruby group covering character `k`.
    pub fn ruby_at(&self, k: usize) -> Option<usize> {
        self.ruby.iter().position(|r| k >= r.0 && k < r.1)
    }
}

/// Split a reading into one part per base character when it is written that way.
pub fn reading_parts(reading: &str, n: usize) -> Option<Vec<String>> {
    let parts: Vec<String> = reading.split(['・', ' ', '　', '.']).filter(|p| !p.is_empty()).map(|p| p.to_string()).collect();
    (parts.len() == n && n > 1).then_some(parts)
}

pub fn char_slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ruby_parse() {
        let s = parse_ruby("私の｜鼓膜《こまく》に漢字《かんじ》と《《強調》》");
        assert_eq!(
            s,
            vec![
                Seg::Text("私の".into()),
                Seg::Ruby { base: "鼓膜".into(), reading: "こまく".into() },
                Seg::Text("に".into()),
                Seg::Ruby { base: "漢字".into(), reading: "かんじ".into() },
                Seg::Text("と".into()),
                Seg::Emphasis("強調".into()),
            ]
        );
        assert_eq!(plain_text("私の｜鼓膜《こまく》に"), "私の鼓膜に");
        assert_eq!(plain_to_markup_index("私の｜鼓膜《こまく》に", 2), 3);
        assert_eq!(plain_to_markup_index("私の｜鼓膜《こまく》に", 4), 10);
        assert_eq!(markup_to_plain_index("私の｜鼓膜《こまく》に", 4), 3);
        assert_eq!(markup_to_plain_index("私の｜鼓膜《こまく》に", 10), 4);
        let a = Annotated::parse("私の｜鼓膜《こ・まく》に《《強調》》");
        assert_eq!(a.render(), "私の｜鼓膜《こ・まく》に《《強調》》");
        assert_eq!(reading_parts("こ・まく", 2), Some(vec!["こ".to_string(), "まく".to_string()]));
    }
}
