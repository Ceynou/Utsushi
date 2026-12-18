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
    /// The author's name or the kind of work set beside a title (さがら総　書き下ろし小説).
    Byline,
    Ruby,
    Caption,
    PageNumber,
    RunningHead,
    Ignore,
}

impl LineKind {
    pub const ALL: [LineKind; 9] = [
        LineKind::Body,
        LineKind::Heading,
        LineKind::Subheading,
        LineKind::Ruby,
        LineKind::Caption,
        LineKind::PageNumber,
        LineKind::RunningHead,
        LineKind::Ignore,
        LineKind::Byline,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LineKind::Body => "Body text",
            LineKind::Heading => "Chapter title",
            LineKind::Subheading => "Section title",
            LineKind::Byline => "Author / credit (著者・書き下ろし)",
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
            LineKind::Byline => "著",
            LineKind::Ruby => "ルビ",
            LineKind::Caption => "注",
            LineKind::PageNumber => "ノ",
            LineKind::RunningHead => "柱",
            LineKind::Ignore => "×",
        }
    }
    /// Does this kind end up as text in the book?
    pub fn in_book(self) -> bool {
        matches!(self, LineKind::Body | LineKind::Heading | LineKind::Subheading | LineKind::Caption | LineKind::Byline)
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            LineKind::Body => [80, 160, 255],
            LineKind::Heading => [235, 120, 220],
            LineKind::Subheading => [200, 140, 255],
            LineKind::Byline => [255, 150, 120],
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
    /// In the book, show this box's picture from the scan instead of its text (an ornament
    /// such as ✽, a logo or a character no font has). The text stays as its description.
    #[serde(default)]
    pub as_picture: bool,
    /// A picture file the person chose to stand in for this box in the book (instead of the
    /// scan's picture or the text). The text stays as its description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture_file: Option<String>,
    /// How big that picture is in the book.
    #[serde(default, skip_serializing_if = "PictureSize::is_box")]
    pub picture_size: PictureSize,
}

/// The file format of the book's pictures.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PicFormat {
    #[default]
    Jpeg,
    Png,
    WebP,
    Avif,
    Jxl,
    /// The scan's own file, kept as it is when the page shows it unchanged.
    Original,
}

impl PicFormat {
    pub const ALL: [PicFormat; 6] = [PicFormat::Jpeg, PicFormat::Png, PicFormat::WebP, PicFormat::Avif, PicFormat::Jxl, PicFormat::Original];
    pub fn label(self) -> &'static str {
        match self {
            PicFormat::Jpeg => "JPEG",
            PicFormat::Png => "PNG",
            PicFormat::WebP => "WebP",
            PicFormat::Avif => "AVIF",
            PicFormat::Jxl => "JPEG XL",
            PicFormat::Original => "same as the original",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            PicFormat::Jpeg => "Every reading app shows it; small files, slight loss",
            PicFormat::Png => "Every pixel kept; large files; every reading app shows it",
            PicFormat::WebP => "Smaller than JPEG at the same look, or lossless; an EPUB 3.3 format, newer reading apps show it",
            PicFormat::Avif => "Smallest files; not an EPUB standard format: check your reading app shows it",
            PicFormat::Jxl => "JPEG scans repacked without loss and about 20% smaller; not an EPUB standard format: check your reading app shows it",
            PicFormat::Original => "Each scan's own file (JPEG, PNG, GIF, WebP, AVIF, JPEG XL) put in as it is; split or cropped JPEG pages are cut without loss; anything else uses the fallback format",
        }
    }
    /// For a fallback: "same as the original" can't stand in for itself.
    pub fn or_jpeg(self) -> PicFormat {
        if self == PicFormat::Original {
            PicFormat::Jpeg
        } else {
            self
        }
    }
    /// Readers that follow the EPUB standard show it.
    pub fn in_epub_standard(self) -> bool {
        matches!(self, PicFormat::Jpeg | PicFormat::Png | PicFormat::WebP)
    }
}

/// How big a box shown as a picture is in the book.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub enum PictureSize {
    /// As big as the box's ink on the page, so it sits in the text like a character.
    #[default]
    Box,
    /// This many characters (em) on its longest side.
    Em(f32),
    /// The picture's own size, never wider or taller than the page.
    Own,
}

impl PictureSize {
    pub fn is_box(&self) -> bool {
        *self == PictureSize::Box
    }
}

/// A line that is only an ornament or symbol (✽, ◆, ＊…): one or two characters that are
/// neither letters, digits, kana, kanji nor punctuation. Such lines read best as pictures.
pub fn is_ornament(text: &str) -> bool {
    let t: Vec<char> = plain_text(text).chars().filter(|c| !c.is_whitespace()).collect();
    !t.is_empty()
        && t.len() <= 3
        && t.iter().all(|&c| {
            !c.is_alphanumeric()
                && !is_kanji(c)
                && !matches!(c as u32, 0x3040..=0x30FF | 0xFF66..=0xFF9F)
                && !matches!(c, '。' | '、' | '，' | '．' | '「' | '」' | '『' | '』' | '（' | '）' | '(' | ')' | '・' | '…' | '‥' | '―' | '─' | '-' | '！' | '？' | '!' | '?' | '〜' | '～' | '：' | '；')
        })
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
    /// The book shows a picture for this box (the scan's, or a file the person chose).
    pub fn shows_picture(&self) -> bool {
        self.as_picture || self.picture_file.is_some()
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
    /// The reader's guess behind each visible character. A guess can cover several characters
    /// (――, !?): each gets its share of its place. None once the text no longer matches.
    /// Editing operations use this exact form so a reader guess can never be applied to the wrong character.
    pub fn char_slots(&self) -> Option<Vec<Slot>> {
        (self.plain() == self.ocr_text).then(|| self.reader_slots()).flatten()
    }

    /// The reader's boxes before any corrections were typed.
    fn reader_slots(&self) -> Option<Vec<Slot>> {
        if self.chars.is_empty() {
            return None;
        }
        let joined: String = self.chars.iter().map(|c| c.ch.as_str()).collect();
        if joined != self.ocr_text {
            return None;
        }
        let n = joined.chars().count().max(1) as f32;
        let mut out = vec![];
        for (t, c) in self.chars.iter().enumerate() {
            let m = c.ch.chars().count();
            for j in 0..m {
                let share = |a: f32, b: f32| (a + (b - a) * j as f32 / m as f32, a + (b - a) * (j + 1) as f32 / m as f32);
                let bbox = c.bbox.map(|b| {
                    if self.vertical {
                        let (y0, y1) = share(b.y0, b.y1);
                        BBox::new(b.x0, y0, b.x1, y1)
                    } else {
                        let (x0, x1) = share(b.x0, b.x1);
                        BBox::new(x0, b.y0, x1, b.y1)
                    }
                });
                let pos = c.pos + (j as f32 - (m as f32 - 1.0) / 2.0) / n;
                out.push(Slot { token: t, first: j == 0, pos, bbox, p: c.p });
            }
        }
        Some(out)
    }

    /// Boxes for showing and checking the corrected text. Matching and replaced characters retain
    /// the box of the glyph that was actually read; inserted characters normally have no box.
    /// When one elongated dash or ellipsis box is corrected into several of the same character,
    /// its measured span is shared between them. Confidence is cleared on an edited line, just as
    /// `min_conf` does, while the geometry remains available for alignment and safe wrapping.
    pub fn review_slots(&self) -> Option<Vec<Slot>> {
        let current = self.plain();
        if current == self.ocr_text {
            return self.reader_slots();
        }
        let old = self.reader_slots()?;
        let old_text: Vec<char> = self.ocr_text.chars().collect();
        let new_text: Vec<char> = current.chars().collect();
        if old.len() != old_text.len() {
            return None;
        }
        let mapping = align_correction(&old_text, &new_text);
        let mut inserted = 0usize;
        let mut out: Vec<Slot> = mapping
            .iter()
            .map(|m| {
                if let Some(k) = m {
                    Slot { p: 1.0, ..old[*k] }
                } else {
                    let token = self.chars.len() + inserted;
                    inserted += 1;
                    Slot { token, first: true, pos: 0.0, bbox: None, p: 1.0 }
                }
            })
            .collect();

        // Give an inserted run a position between its measured neighbours. This is only a fallback:
        // square-grid fitting uses measured endpoints whenever they are available.
        let mut a = 0usize;
        while a < out.len() {
            if mapping[a].is_some() {
                a += 1;
                continue;
            }
            let b = (a..out.len()).find(|&k| mapping[k].is_some()).unwrap_or(out.len());
            let before = if a > 0 { out[a - 1].pos } else { 0.0 };
            let after = if b < out.len() { out[b].pos } else { 1.0 };
            for k in a..b {
                out[k].pos = before + (after - before) * (k - a + 1) as f32 / (b - a + 1) as f32;
            }
            a = b;
        }

        // A single OCR token often covers two printed dashes or dots even when its recognised text
        // contains only one. Split that existing measurement; never widen it or manufacture a box
        // for an ordinary inserted character such as the invisible 一 in the person's book.
        let typical = self.length_along() / old_text.len().max(1) as f32;
        let mut a = 0usize;
        while a < out.len() {
            let c = new_text[a];
            let elongated = matches!(c, '―' | '—' | '–' | 'ー' | '─' | '…');
            let b = if elongated { (a..out.len()).find(|&k| new_text[k] != c).unwrap_or(out.len()) } else { a + 1 };
            let mapped: Vec<usize> = (a..b).filter_map(|k| mapping[k]).collect();
            if elongated && b - a > 1 && mapped.len() == 1 {
                if let Some(box0) = old[mapped[0]].bbox {
                    let span = if self.vertical { box0.h() } else { box0.w() };
                    if span >= typical * 1.35 {
                        for k in a..b {
                            let j = k - a;
                            let m = b - a;
                            out[k].token = old[mapped[0]].token;
                            out[k].bbox = Some(if self.vertical {
                                let y0 = box0.y0 + box0.h() * j as f32 / m as f32;
                                let y1 = box0.y0 + box0.h() * (j + 1) as f32 / m as f32;
                                BBox::new(box0.x0, y0, box0.x1, y1)
                            } else {
                                let x0 = box0.x0 + box0.w() * j as f32 / m as f32;
                                let x1 = box0.x0 + box0.w() * (j + 1) as f32 / m as f32;
                                BBox::new(x0, box0.y0, x1, box0.y1)
                            });
                        }
                    }
                }
            }
            a = b;
        }
        Some(out)
    }

    /// The first visible character of guess `t` and how many characters it covers.
    pub fn token_span(&self, t: usize) -> (usize, usize) {
        let start = self.chars[..t.min(self.chars.len())].iter().map(|c| c.ch.chars().count()).sum();
        (start, self.chars.get(t).map(|c| c.ch.chars().count()).unwrap_or(0))
    }
    pub fn ruby_checked(&self, start: usize, reading: &str) -> bool {
        self.ruby_ok.iter().any(|(a, r)| *a == start && r == reading)
    }
}

/// One visible character as the reader saw it (see `Line::char_slots`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Which of the reader's guesses it comes from.
    pub token: usize,
    /// The first character of that guess.
    pub first: bool,
    pub pos: f32,
    pub bbox: Option<BBox>,
    pub p: f32,
}

/// Map each corrected character to the OCR character in the same place, or None for an insertion.
/// A replacement costs the same as one insertion or deletion, so unchanged neighbours win over a
/// shifted mapping. The diagonal-first tie break keeps substitutions instead of deleting and
/// reinserting a whole line. This is display geometry only: `text` and `ocr_text` are never changed.
fn align_correction(old: &[char], new: &[char]) -> Vec<Option<usize>> {
    let w = new.len() + 1;
    let mut cost = vec![u32::MAX / 4; (old.len() + 1) * w];
    let mut operation = vec![u8::MAX; cost.len()];
    cost[0] = 0;
    for i in 0..=old.len() {
        for j in 0..=new.len() {
            if i == 0 && j == 0 {
                continue;
            }
            let mut best = u32::MAX / 4;
            let mut op = u8::MAX;
            if i > 0 && j > 0 {
                let v = cost[(i - 1) * w + j - 1] + if old[i - 1] == new[j - 1] { 0 } else { 2 };
                if v < best {
                    best = v;
                    op = 0; // matching or replacement
                }
            }
            if i > 0 {
                let v = cost[(i - 1) * w + j] + 2;
                if v < best {
                    best = v;
                    op = 1; // deleted OCR character
                }
            }
            if j > 0 {
                let v = cost[i * w + j - 1] + 2;
                if v < best {
                    best = v;
                    op = 2; // inserted corrected character
                }
            }
            cost[i * w + j] = best;
            operation[i * w + j] = op;
        }
    }
    let mut out = vec![None; new.len()];
    let (mut i, mut j) = (old.len(), new.len());
    while i > 0 || j > 0 {
        match operation[i * w + j] {
            0 => {
                out[j - 1] = Some(i - 1);
                i -= 1;
                j -= 1;
            }
            1 => i -= 1,
            2 => j -= 1,
            _ => break, // only reachable for two empty strings
        }
    }
    out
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
    /// A comic (manga) page: kept as a picture, its speech bubbles are not book text.
    Comic,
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
    pub const ALL: [PageRole; 15] = [
        PageRole::Text,
        PageRole::Cover,
        PageRole::Frontispiece,
        PageRole::TitlePage,
        PageRole::FrontText,
        PageRole::Contents,
        PageRole::ChapterOpener,
        PageRole::Illustration,
        PageRole::Comic,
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
            PageRole::Comic => "Comic page (漫画, picture)",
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
            PageRole::Comic => "漫画",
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
    /// The person set the reading order: automatic sorting leaves it alone.
    #[serde(default)]
    pub manual_order: bool,
    /// The page's type came from the automatic guess (so a later guess may change it).
    #[serde(default)]
    pub role_guessed: bool,
    /// The part of the page kept when it goes into the book as a picture (0..1 of the page).
    #[serde(default)]
    pub crop: Option<BBox>,
    /// How far the scan is turned (degrees, clockwise) to set its text straight. Boxes are in
    /// the coordinates of the turned page.
    #[serde(default)]
    pub angle: f32,
    /// The person set the angle: automatic straightening leaves it alone.
    #[serde(default)]
    pub angle_by_person: bool,
}

impl Page {
    pub fn new(id: u64, source: PageSource) -> Self {
        Page { id, source, role: PageRole::Text, lines: vec![], status: PageStatus::New, size: None, folio: String::new(), role_by_person: false, stats: None, manual_order: false, role_guessed: false, crop: None, angle: 0.0, angle_by_person: false }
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
    /// When a page is read for the first time, measure how tilted its text is and turn the
    /// page straight first (pages whose angle the person set are left alone).
    pub auto_straighten: bool,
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
            auto_straighten: false,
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

/// The Dublin Core field used for an additional piece of book metadata.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MetadataProperty {
    Title,
    Creator,
    Subject,
    Description,
    Publisher,
    #[default]
    Contributor,
    Date,
    Type,
    Format,
    Identifier,
    Source,
    Language,
    Relation,
    Coverage,
    Rights,
}

impl MetadataProperty {
    pub const ALL: [MetadataProperty; 15] = [
        MetadataProperty::Title,
        MetadataProperty::Creator,
        MetadataProperty::Subject,
        MetadataProperty::Description,
        MetadataProperty::Publisher,
        MetadataProperty::Contributor,
        MetadataProperty::Date,
        MetadataProperty::Type,
        MetadataProperty::Format,
        MetadataProperty::Identifier,
        MetadataProperty::Source,
        MetadataProperty::Language,
        MetadataProperty::Relation,
        MetadataProperty::Coverage,
        MetadataProperty::Rights,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MetadataProperty::Title => "Title",
            MetadataProperty::Creator => "Creator",
            MetadataProperty::Subject => "Subject",
            MetadataProperty::Description => "Description",
            MetadataProperty::Publisher => "Publisher",
            MetadataProperty::Contributor => "Contributor / credit",
            MetadataProperty::Date => "Date",
            MetadataProperty::Type => "Type",
            MetadataProperty::Format => "Format",
            MetadataProperty::Identifier => "Identifier",
            MetadataProperty::Source => "Source",
            MetadataProperty::Language => "Language",
            MetadataProperty::Relation => "Relation",
            MetadataProperty::Coverage => "Coverage",
            MetadataProperty::Rights => "Rights",
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            MetadataProperty::Title => "title",
            MetadataProperty::Creator => "creator",
            MetadataProperty::Subject => "subject",
            MetadataProperty::Description => "description",
            MetadataProperty::Publisher => "publisher",
            MetadataProperty::Contributor => "contributor",
            MetadataProperty::Date => "date",
            MetadataProperty::Type => "type",
            MetadataProperty::Format => "format",
            MetadataProperty::Identifier => "identifier",
            MetadataProperty::Source => "source",
            MetadataProperty::Language => "language",
            MetadataProperty::Relation => "relation",
            MetadataProperty::Coverage => "coverage",
            MetadataProperty::Rights => "rights",
        }
    }

    pub fn takes_role(self) -> bool {
        matches!(self, MetadataProperty::Creator | MetadataProperty::Contributor)
    }
}

/// One editable metadata row. `name` is for the person organising the project; the EPUB
/// property and optional MARC relator role give it its standard meaning in the package.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct MetadataField {
    pub name: String,
    pub value: String,
    pub property: MetadataProperty,
    /// MARC relator such as `ill` (illustrator), `art` (artist), `edt` (editor) or `trl`.
    pub role: String,
}

impl MetadataField {
    pub fn new(name: &str, property: MetadataProperty, role: &str) -> Self {
        MetadataField { name: name.into(), value: String::new(), property, role: role.into() }
    }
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
    /// Pictures as lossless PNG files instead of JPEG.
    pub lossless_images: bool,
    /// Pictures as JPEG XL: JPEG scans repacked without loss, the rest encoded from pixels
    /// (losslessly when `lossless_images`).
    pub jxl_images: bool,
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
    /// Additional Dublin Core metadata. The two blank credit rows are included by default.
    pub extra_metadata: Vec<MetadataField>,
    /// Per-book CSS appended after the safe publisher-style defaults in EPUB and HTML export.
    pub custom_css: String,
    /// The stylesheet file the EPUB and HTML are written with; empty = the one that comes with
    /// Utsushi (`epub::BASE_CSS`). Read at each export.
    pub stylesheet: String,
    /// The pictures' format (None: from the older settings, JPEG XL / lossless / JPEG).
    pub pic_format: Option<PicFormat>,
    /// "Same as the original": the format used when a scan's own file can't be kept.
    pub original_fallback: PicFormat,
    /// PNG: 0 fast, 1 balanced, 2 smallest files.
    pub png_compression: u8,
    pub webp_quality: u8,
    pub avif_quality: u8,
    /// AVIF encoding speed, 0 (slowest, smallest) to 10 (fastest).
    pub avif_speed: u8,
    pub jxl_quality: u8,
    /// JPEG XL effort, 1 (fast) to 9 (smallest).
    pub jxl_effort: u8,
    /// JPEG XL: repack JPEG scans without loss instead of encoding their pixels.
    pub jxl_repack_jpeg: bool,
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
            lossless_images: false,
            jxl_images: false,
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
            extra_metadata: vec![
                MetadataField::new("Cover artist", MetadataProperty::Contributor, "art"),
                MetadataField::new("Illustrator", MetadataProperty::Contributor, "ill"),
            ],
            custom_css: String::new(),
            stylesheet: String::new(),
            pic_format: None,
            original_fallback: PicFormat::Jpeg,
            png_compression: 2,
            webp_quality: 82,
            avif_quality: 70,
            avif_speed: 6,
            jxl_quality: 90,
            jxl_effort: 7,
            jxl_repack_jpeg: true,
        }
    }
}

impl BookInfo {
    /// Copy bibliographic details for another volume in a series. Output choices, custom CSS
    /// and the unique identifier stay with this project so two books never share an EPUB id.
    /// Take everything a series shares from another volume (author, publisher, label,
    /// credits, styling and export choices), keeping this volume's own title, readings of the
    /// title, release date, copyright, original edition, colophon note and unique id.
    pub fn copy_series_from(&mut self, other: &BookInfo) {
        let own = (self.title.clone(), self.title_kana.clone(), self.release_date.clone(), self.identifier.clone(), self.copyright.clone(), self.original_edition.clone(), self.colophon_note.clone());
        *self = other.clone();
        (self.title, self.title_kana, self.release_date, self.identifier, self.copyright, self.original_edition, self.colophon_note) = own;
    }

    /// Take how another book is written — language, direction, stylesheet, punctuation,
    /// pictures — keeping this book's own details (title, author, publisher, credits…).
    pub fn copy_output_from(&mut self, o: &BookInfo) {
        self.language = o.language.clone();
        self.vertical = o.vertical;
        self.auto_tcy = o.auto_tcy;
        self.indent_paragraphs = o.indent_paragraphs;
        self.make_toc = o.make_toc;
        self.make_titlepage = o.make_titlepage;
        self.indent_style = o.indent_style;
        self.para_spacing = o.para_spacing;
        self.line_height = o.line_height;
        self.keep_ruby = o.keep_ruby;
        self.keep_emphasis = o.keep_emphasis;
        self.image_quality = o.image_quality;
        self.image_max = o.image_max;
        self.lossless_images = o.lossless_images;
        self.jxl_images = o.jxl_images;
        self.pic_format = o.pic_format;
        self.original_fallback = o.original_fallback;
        self.png_compression = o.png_compression;
        self.webp_quality = o.webp_quality;
        self.avif_quality = o.avif_quality;
        self.avif_speed = o.avif_speed;
        self.jxl_quality = o.jxl_quality;
        self.jxl_effort = o.jxl_effort;
        self.jxl_repack_jpeg = o.jxl_repack_jpeg;
        self.make_caution = o.make_caution;
        self.caution_text = o.caution_text.clone();
        self.tidy_text = o.tidy_text;
        self.split_spoken = o.split_spoken;
        self.keep_placement = o.keep_placement;
        self.custom_css = o.custom_css.clone();
        self.stylesheet = o.stylesheet.clone();
    }

    /// The pictures' format: the one chosen, else what the older settings meant.
    pub fn picture_format(&self) -> PicFormat {
        self.pic_format.unwrap_or(if self.jxl_images {
            PicFormat::Jxl
        } else if self.lossless_images {
            PicFormat::Png
        } else {
            PicFormat::Jpeg
        })
    }

    pub fn copy_metadata_from(&mut self, other: &BookInfo) {
        self.title = other.title.clone();
        self.title_kana = other.title_kana.clone();
        self.author = other.author.clone();
        self.author_kana = other.author_kana.clone();
        self.publisher = other.publisher.clone();
        self.language = other.language.clone();
        self.colophon_note = other.colophon_note.clone();
        self.label = other.label.clone();
        self.release_date = other.release_date.clone();
        self.copyright = other.copyright.clone();
        self.original_edition = other.original_edition.clone();
        self.publish_person = other.publish_person.clone();
        self.caution_text = other.caution_text.clone();
        self.extra_metadata = other.extra_metadata.clone();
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

/// Find a missing scan next to the saved project, returning true only when a real file was found.
/// This covers moving `book.pdf` and `book.utsushi.json` together without silently searching
/// unrelated folders or substituting a different name.
fn relocate_source(source: &mut PageSource, project_dir: &std::path::Path) -> bool {
    let path = match source {
        PageSource::File(p) | PageSource::Pdf { file: p, .. } | PageSource::Zip { archive: p, .. } => p,
        PageSource::Part { of, .. } => return relocate_source(of, project_dir),
        PageSource::Sample(_) => return false,
    };
    if path.exists() {
        return false;
    }
    let relative = (!path.is_absolute()).then(|| project_dir.join(&*path)).filter(|p| p.is_file());
    let sibling = path.file_name().map(|name| project_dir.join(name)).filter(|p| p.is_file());
    if let Some(found) = relative.or(sibling) {
        *path = found;
        true
    } else {
        false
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
        let mut p: Project = serde_json::from_str(&s)?;
        if let Some(dir) = path.parent() {
            for page in &mut p.pages {
                relocate_source(&mut page.source, dir);
            }
        }
        Ok(p)
    }
    pub fn save(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
    /// Sort again the reading order of every page whose order the person didn't set.
    /// Returns how many pages changed.
    pub fn resort_auto_pages(&mut self) -> usize {
        let mut fixed = 0;
        for i in 0..self.pages.len() {
            if self.pages[i].manual_order || self.pages[i].lines.is_empty() {
                continue;
            }
            let vb = self.page_vertical(&self.pages[i]);
            let before: Vec<u64> = self.pages[i].lines.iter().map(|l| l.id).collect();
            crate::ocr::reading_order(&mut self.pages[i].lines, vb);
            if self.pages[i].lines.iter().map(|l| l.id).ne(before) {
                fixed += 1;
            }
        }
        fixed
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

/// Japanese emphasis marks (圏点): the ten CSS shapes from the reference table, the
/// direction-dependent legacy default, or one custom character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EmphasisStyle {
    /// Sesame in vertical writing and a dot in horizontal writing (the original notation).
    #[default]
    Auto,
    FilledDot,
    OpenDot,
    FilledCircle,
    OpenCircle,
    FilledDoubleCircle,
    OpenDoubleCircle,
    FilledTriangle,
    OpenTriangle,
    FilledSesame,
    OpenSesame,
    Custom(char),
    /// Not a mark: a styling class from the book's custom CSS (`.num`, `.dot`…) put on
    /// these characters, written `《《#num｜…》》`.
    Class(ClassName),
}

/// A CSS class name kept inside the text notation (letters, digits, - and _; up to 23).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClassName([u8; 24]);

impl ClassName {
    pub fn new(name: &str) -> Option<ClassName> {
        let name = name.trim().trim_start_matches('.');
        let ok = !name.is_empty() && name.len() < 24 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && !name.starts_with(|c: char| c.is_ascii_digit());
        if !ok {
            return None;
        }
        let mut b = [0u8; 24];
        b[..name.len()].copy_from_slice(name.as_bytes());
        Some(ClassName(b))
    }
    /// The built-in style that keeps two marks such as ！？ apart, each upright in its own
    /// square, instead of sharing one square (縦中横). Needs no CSS.
    pub const APART: &'static str = "apart";
    pub fn is_apart(&self) -> bool {
        self.as_str() == Self::APART
    }
    pub fn as_str(&self) -> &str {
        let n = self.0.iter().position(|&c| c == 0).unwrap_or(24);
        std::str::from_utf8(&self.0[..n]).unwrap_or("")
    }
}

/// The class names a stylesheet defines (`.num { … }` → "num"), in order, without repeats.
pub fn css_classes(css: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut depth = 0i32;
    let chars: Vec<char> = css.chars().collect();
    let mut i = 0;
    let mut in_comment = false;
    while i < chars.len() {
        let c = chars[i];
        if in_comment {
            if c == '*' && chars.get(i + 1) == Some(&'/') {
                in_comment = false;
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            in_comment = true;
            i += 1;
        } else if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
        } else if c == '.' && depth <= 0 {
            let name: String = chars[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '-' || **c == '_').collect();
            if ClassName::new(&name).is_some() && !out.contains(&name) {
                out.push(name);
            }
        }
        i += 1;
    }
    out
}

impl EmphasisStyle {
    pub const STANDARD: [EmphasisStyle; 10] = [
        EmphasisStyle::FilledDot,
        EmphasisStyle::OpenDot,
        EmphasisStyle::FilledCircle,
        EmphasisStyle::OpenCircle,
        EmphasisStyle::FilledDoubleCircle,
        EmphasisStyle::OpenDoubleCircle,
        EmphasisStyle::FilledTriangle,
        EmphasisStyle::OpenTriangle,
        EmphasisStyle::FilledSesame,
        EmphasisStyle::OpenSesame,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EmphasisStyle::Auto => "Automatic (book direction)",
            EmphasisStyle::FilledDot => "• Filled dot (黒ビュレット)",
            EmphasisStyle::OpenDot => "◦ Open dot (白ビュレット)",
            EmphasisStyle::FilledCircle => "● Filled circle (黒丸)",
            EmphasisStyle::OpenCircle => "○ Open circle (白丸)",
            EmphasisStyle::FilledDoubleCircle => "◉ Filled double circle (蛇の目)",
            EmphasisStyle::OpenDoubleCircle => "◎ Open double circle (二重丸)",
            EmphasisStyle::FilledTriangle => "▲ Filled triangle (黒三角)",
            EmphasisStyle::OpenTriangle => "△ Open triangle (白三角)",
            EmphasisStyle::FilledSesame => "﹅ Filled sesame (黒ゴマ)",
            EmphasisStyle::OpenSesame => "﹆ Open sesame (白ゴマ)",
            EmphasisStyle::Custom(_) => "Custom character",
            EmphasisStyle::Class(_) => "Style class",
        }
    }

    /// Prefix inside 《《…》》. No prefix means the old, direction-dependent notation.
    fn prefix(self) -> String {
        match self {
            EmphasisStyle::Auto => String::new(),
            EmphasisStyle::Custom(c) => format!("={c}｜"),
            EmphasisStyle::Class(n) => format!("#{}｜", n.as_str()),
            _ => format!("{}｜", self.mark_char(true)),
        }
    }

    fn prefix_len(self) -> usize {
        match self {
            EmphasisStyle::Auto => 0,
            EmphasisStyle::Custom(_) => 3,
            EmphasisStyle::Class(n) => 2 + n.as_str().len(),
            _ => 2,
        }
    }

    /// Read a styled body, leaving ordinary legacy emphasis untouched.
    fn split_prefix(body: &str) -> (EmphasisStyle, String) {
        let c: Vec<char> = body.chars().collect();
        if c.first() == Some(&'#') {
            if let Some(bar) = c.iter().take(26).position(|&x| x == '｜') {
                let name: String = c[1..bar].iter().collect();
                if let Some(n) = ClassName::new(&name) {
                    return (EmphasisStyle::Class(n), c[bar + 1..].iter().collect());
                }
            }
        }
        if c.len() >= 3 && c[0] == '=' && c[2] == '｜' {
            return (EmphasisStyle::Custom(c[1]), c[3..].iter().collect());
        }
        if c.len() >= 2 && c[1] == '｜' {
            let style = match c[0] {
                '•' => EmphasisStyle::FilledDot,
                '◦' => EmphasisStyle::OpenDot,
                '●' => EmphasisStyle::FilledCircle,
                '○' => EmphasisStyle::OpenCircle,
                '◉' => EmphasisStyle::FilledDoubleCircle,
                '◎' => EmphasisStyle::OpenDoubleCircle,
                '▲' => EmphasisStyle::FilledTriangle,
                '△' => EmphasisStyle::OpenTriangle,
                '﹅' => EmphasisStyle::FilledSesame,
                '﹆' => EmphasisStyle::OpenSesame,
                _ => EmphasisStyle::Auto,
            };
            if style != EmphasisStyle::Auto {
                return (style, c[2..].iter().collect());
            }
        }
        (EmphasisStyle::Auto, body.to_string())
    }

    pub fn mark_char(self, vertical: bool) -> char {
        match self {
            EmphasisStyle::Auto if vertical => '﹅',
            EmphasisStyle::Auto => '•',
            EmphasisStyle::FilledDot => '•',
            EmphasisStyle::OpenDot => '◦',
            EmphasisStyle::FilledCircle => '●',
            EmphasisStyle::OpenCircle => '○',
            EmphasisStyle::FilledDoubleCircle => '◉',
            EmphasisStyle::OpenDoubleCircle => '◎',
            EmphasisStyle::FilledTriangle => '▲',
            EmphasisStyle::OpenTriangle => '△',
            EmphasisStyle::FilledSesame => '﹅',
            EmphasisStyle::OpenSesame => '﹆',
            EmphasisStyle::Custom(c) => c,
            // a style class draws no mark
            EmphasisStyle::Class(_) => ' ',
        }
    }

    /// A styling class rather than an emphasis mark.
    pub fn is_class(self) -> bool {
        matches!(self, EmphasisStyle::Class(_))
    }

    pub fn css_class(self) -> &'static str {
        match self {
            EmphasisStyle::Auto => "em-sesame",
            EmphasisStyle::FilledDot => "em-filled-dot",
            EmphasisStyle::OpenDot => "em-open-dot",
            EmphasisStyle::FilledCircle => "em-filled-circle",
            EmphasisStyle::OpenCircle => "em-open-circle",
            EmphasisStyle::FilledDoubleCircle => "em-filled-double-circle",
            EmphasisStyle::OpenDoubleCircle => "em-open-double-circle",
            EmphasisStyle::FilledTriangle => "em-filled-triangle",
            EmphasisStyle::OpenTriangle => "em-open-triangle",
            EmphasisStyle::FilledSesame => "em-filled-sesame",
            EmphasisStyle::OpenSesame => "em-open-sesame",
            EmphasisStyle::Custom(_) => "em-custom",
            EmphasisStyle::Class(_) => "styled",
        }
    }

    pub fn css_value(self) -> String {
        match self {
            EmphasisStyle::Auto => "filled sesame".into(),
            EmphasisStyle::FilledDot => "filled dot".into(),
            EmphasisStyle::OpenDot => "open dot".into(),
            EmphasisStyle::FilledCircle => "filled circle".into(),
            EmphasisStyle::OpenCircle => "open circle".into(),
            EmphasisStyle::FilledDoubleCircle => "filled double-circle".into(),
            EmphasisStyle::OpenDoubleCircle => "open double-circle".into(),
            EmphasisStyle::FilledTriangle => "filled triangle".into(),
            EmphasisStyle::OpenTriangle => "open triangle".into(),
            EmphasisStyle::FilledSesame => "filled sesame".into(),
            EmphasisStyle::OpenSesame => "open sesame".into(),
            EmphasisStyle::Custom(c) => format!("\"{}\"", c.to_string().replace('\\', "\\\\").replace('"', "\\\"")),
            EmphasisStyle::Class(_) => "none".into(),
        }
    }
}

/// An emphasis range over the reader-visible characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emphasis {
    pub a: usize,
    pub b: usize,
    pub style: EmphasisStyle,
}

pub fn emphasis_markup(text: &str, style: EmphasisStyle) -> String {
    format!("《《{}{}》》", style.prefix(), text)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Text(String),
    Ruby { base: String, reading: String },
    Emphasis { text: String, style: EmphasisStyle },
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
                let body: String = chars[i + 2..end].iter().collect();
                let (style, text) = EmphasisStyle::split_prefix(&body);
                out.push(Seg::Emphasis { text, style });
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
            Seg::Emphasis { text, .. } => text,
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
            Seg::Emphasis { text, style } => 4 + style.prefix_len() + text.chars().count(),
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
            Seg::Emphasis { text, style } => {
                let n = text.chars().count();
                if plain_index < plain + n {
                    return mark + 2 + style.prefix_len() + (plain_index - plain);
                }
                plain += n;
                mark += 4 + style.prefix_len() + n;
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
            Seg::Emphasis { text, style } => (text.chars().count(), 4 + style.prefix_len() + text.chars().count(), 2 + style.prefix_len()),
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
    pub emph: Vec<Emphasis>,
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
                Seg::Emphasis { text, style } => {
                    a.chars.extend(text.chars());
                    a.emph.push(Emphasis { a: start, b: a.chars.len(), style });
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
            if let Some(&Emphasis { a, b, style }) = self.emph.iter().find(|e| e.a == k && e.b > k) {
                // stop the emphasis where a ruby group begins
                let end = ruby.iter().map(|r| r.0).filter(|&s| s > a && s < b).min().unwrap_or(b).min(n);
                out.push_str(&emphasis_markup(&self.chars[a..end].iter().collect::<String>(), style));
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
                Seg::Emphasis { text: "強調".into(), style: EmphasisStyle::Auto },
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

    #[test]
    fn every_emphasis_style_round_trips_and_legacy_markup_stays_automatic() {
        assert_eq!(Annotated::parse("《《強調》》").render(), "《《強調》》");
        for style in EmphasisStyle::STANDARD.into_iter().chain([EmphasisStyle::Custom('※')]) {
            let marked = emphasis_markup("強調", style);
            let an = Annotated::parse(&marked);
            assert_eq!(an.chars, vec!['強', '調']);
            assert_eq!(an.emph, vec![Emphasis { a: 0, b: 2, style }]);
            assert_eq!(an.render(), marked, "style {} did not round-trip", style.css_class());
            assert_eq!(plain_text(&marked), "強調");
            assert_eq!(plain_to_markup_index(&marked, 1), 3 + style.prefix_len());
            assert_eq!(markup_to_plain_index(&marked, 2 + style.prefix_len()), 0);
        }
        // A bar in ordinary old emphasis text is content, not a style marker.
        assert_eq!(Annotated::parse("《《本｜文》》").render(), "《《本｜文》》");
    }

    #[test]
    fn corrected_text_reuses_only_the_matching_ocr_boxes() {
        // The exact correction in the person's booklet 3: the first 一 is invisible in the print,
        // and the lower strokes of 二 and 三 are deliberately absent. The corrected text is truth.
        let ocr = "足、一足、一足";
        let corrected = "　一足、二足、三足";
        let mut line = Line::new(164, BBox::new(100.0, 0.0, 140.0, 280.0), true);
        line.ocr_text = ocr.into();
        line.text = corrected.into();
        line.chars = ocr
            .chars()
            .enumerate()
            .map(|(k, ch)| CharGuess {
                ch: ch.to_string(),
                p: if k == 5 { 0.51 } else { 0.99 },
                pos: (k as f32 + 0.5) / 7.0,
                alts: vec![],
                bbox: Some(BBox::new(105.0, k as f32 * 40.0 + 5.0, 135.0, k as f32 * 40.0 + 35.0)),
            })
            .collect();

        assert!(line.char_slots().is_none(), "guess editing still requires an exact OCR match");
        let slots = line.review_slots().unwrap();
        assert_eq!(slots.len(), corrected.chars().count());
        assert_eq!(slots[0].bbox, None, "the inserted full-width space has no invented detection");
        assert_eq!(slots[1].bbox, None, "the invisible inserted 一 has no invented detection");
        for k in 2..slots.len() {
            assert_eq!(slots[k].token, k - 2, "each later glyph keeps its own OCR position");
            assert_eq!(slots[k].bbox.unwrap().cy(), (k - 2) as f32 * 40.0 + 20.0);
            assert_eq!(slots[k].p, 1.0, "old OCR doubt does not mark a corrected character");
        }
        assert_eq!(corrected.chars().nth(4), Some('二'));
        assert_eq!(corrected.chars().nth(7), Some('三'));
    }

    #[test]
    fn all_four_completed_books_keep_geometry_after_their_corrections() {
        let root = std::path::PathBuf::from("/home/user/Downloads/Mangas/pdf_transcription");
        let mut books = 0;
        let mut corrected = 0;
        for n in [14, 15, 16, 17] {
            let path = root.join(format!("{n}.utsushi.json"));
            if !path.exists() {
                continue;
            }
            let project = Project::load(&path).unwrap();
            books += 1;
            for line in project.pages.iter().flat_map(|p| &p.lines).filter(|l| !l.chars.is_empty() && l.plain() != l.ocr_text) {
                let text = line.text.clone();
                let ocr = line.ocr_text.clone();
                let slots = line.review_slots().unwrap_or_else(|| panic!("no corrected geometry for book {n}, line {}", line.id));
                assert_eq!(slots.len(), line.plain().chars().count(), "book {n}, line {}", line.id);
                if line.chars.iter().any(|c| c.bbox.is_some()) {
                    assert!(slots.iter().any(|s| s.bbox.is_some()), "book {n}, line {} lost every measured box", line.id);
                }
                assert_eq!(line.text, text);
                assert_eq!(line.ocr_text, ocr);
                corrected += 1;
            }
        }
        if books == 4 {
            // the person keeps correcting these books: at least the first baseline
            assert!(corrected >= 99, "the four finished books are the regression baseline ({corrected})");
        }
    }

    #[test]
    fn expanded_dashes_share_an_existing_two_cell_box() {
        let mut line = Line::new(35, BBox::new(100.0, 0.0, 140.0, 240.0), true);
        line.ocr_text = "あ―いうえお".into();
        line.text = "あ――いうえお".into();
        line.chars = "あ―いうえお"
            .chars()
            .enumerate()
            .map(|(k, ch)| CharGuess {
                ch: ch.to_string(),
                p: 0.9,
                pos: (k as f32 + 0.5) / 6.0,
                alts: vec![],
                bbox: Some(if k == 1 { BBox::new(105.0, 40.0, 135.0, 120.0) } else { BBox::new(105.0, k as f32 * 40.0, 135.0, (k + 1) as f32 * 40.0) }),
            })
            .collect();
        // Correct the box positions to the actual six old character cells (the dash occupies two).
        for (k, c) in line.chars.iter_mut().enumerate().filter(|(k, _)| *k > 1) {
            let y = (k + 1) as f32 * 40.0;
            c.bbox = Some(BBox::new(105.0, y, 135.0, y + 40.0));
        }
        let slots = line.review_slots().unwrap();
        assert_eq!(slots.len(), 7);
        assert_eq!(slots[1].bbox.unwrap().y0, 40.0);
        assert_eq!(slots[1].bbox.unwrap().y1, 80.0);
        assert_eq!(slots[2].bbox.unwrap().y0, 80.0);
        assert_eq!(slots[2].bbox.unwrap().y1, 120.0);
        assert_eq!(slots[3].bbox.unwrap().cy(), 140.0, "the following character is not shifted onto the dash");
    }

    #[test]
    fn moved_scan_is_found_beside_its_project() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut source = PageSource::Part {
            of: Box::new(PageSource::Pdf { file: std::path::PathBuf::from("/a/folder/that/is/not/here/Cargo.toml"), page: 1 }),
            rect: BBox::new(0.0, 0.0, 0.5, 1.0),
            label: "left".into(),
        };
        assert!(relocate_source(&mut source, &dir));
        let PageSource::Part { of, .. } = source else { unreachable!() };
        let PageSource::Pdf { file, .. } = *of else { unreachable!() };
        assert_eq!(file, dir.join("Cargo.toml"));
        assert!(!relocate_source(&mut PageSource::Pdf { file, page: 1 }, &dir), "an existing path is left alone");
    }

    #[test]
    fn metadata_has_editable_credit_defaults_and_copy_keeps_identity_and_style() {
        let mut source = BookInfo::default();
        assert_eq!(source.extra_metadata.len(), 2);
        assert_eq!(source.extra_metadata[0].name, "Cover artist");
        assert_eq!(source.extra_metadata[1].role, "ill");
        source.title = "Series, volume two".into();
        source.author = "Author".into();
        source.identifier = "source-unique-id".into();
        source.custom_css = "p { color: red; }".into();
        source.extra_metadata[0].value = "Cover Artist".into();

        let mut destination = BookInfo::default();
        destination.identifier = "destination-unique-id".into();
        destination.vertical = false;
        destination.copy_metadata_from(&source);
        assert_eq!(destination.title, "Series, volume two");
        assert_eq!(destination.author, "Author");
        assert_eq!(destination.extra_metadata[0].value, "Cover Artist");
        assert_eq!(destination.identifier, "destination-unique-id");
        assert!(destination.custom_css.is_empty());
        assert!(!destination.vertical);
    }
}
