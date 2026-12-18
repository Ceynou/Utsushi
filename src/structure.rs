//! From checked lines to a book: chapters, headings, paragraphs (found from indents and short
//! lines, as a typesetter would), scene breaks, illustration pages and the colophon.

use crate::model::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// Paragraph text in ruby notation, and the first page it comes from.
    Para { text: String, page: usize },
    Heading { level: u8, text: String, page: usize },
    Blank,
    Image { page: usize },
    /// A chapter's opening picture (中扉), shown as its own fixed page.
    Opener { page: usize },
    /// A line kept where the page put it: `indent` characters lower, or pushed to the end
    /// of the line (a signature, a date: 地付き).
    Placed { text: String, page: usize, indent: u8, end: bool },
    /// A box shown as its picture from the scan (an ornament such as ✽): where it is on the
    /// page, the size of one character there, its text as a description, and its indent.
    LinePicture { page: usize, bbox: BBox, em: f32, alt: String, indent: u8, file: Option<String>, size: PictureSize },
}

#[derive(Clone, Debug, Default)]
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
    /// The afterword (あとがき), which gets its own landmark.
    pub afterword: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Book {
    pub cover: Option<usize>,
    /// Colour pages after the cover (口絵).
    pub frontis: Vec<usize>,
    /// A scanned title page used instead of a generated one.
    pub title_page: Option<usize>,
    /// Credits and notes before the story, line by line.
    pub front_text: Vec<String>,
    pub chapters: Vec<Chapter>,
    /// Full jackets and wide spreads, placed before the colophon.
    pub jackets: Vec<usize>,
    pub colophon: Vec<String>,
    /// Advertisement pages, after the colophon.
    pub ads: Vec<usize>,
}

impl Book {
    pub fn paragraph_count(&self) -> usize {
        self.chapters.iter().flat_map(|c| &c.blocks).filter(|b| matches!(b, Block::Para { .. } | Block::Placed { .. })).count()
    }
    pub fn image_count(&self) -> usize {
        self.chapters.iter().flat_map(|c| &c.blocks).filter(|b| matches!(b, Block::Image { .. } | Block::Opener { .. })).count() + self.frontis.len() + self.jackets.len() + self.ads.len() + self.cover.is_some() as usize + self.title_page.is_some() as usize
    }
}

const OPENERS: &[char] = &['「', '『', '（', '〈', '《', '【', '〔', '“', '‘', '(', '―', '─'];

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// For each body line of a page: (starts a paragraph by layout, ends short, is indented).
pub fn line_breaks(page: &Page, vertical: bool) -> Vec<(u64, bool, bool, bool)> {
    line_layout(page, vertical).into_iter().map(|l| (l.id, l.starts, l.short, l.indented)).collect()
}

/// Where a body line sits in the text block.
#[derive(Clone, Debug, PartialEq)]
pub struct LinePlace {
    pub id: u64,
    pub starts: bool,
    pub short: bool,
    pub indented: bool,
    /// How many characters below the block's top it starts.
    pub indent_em: f32,
    /// It ends at the bottom of the block and starts well below the top (地付き).
    pub at_end: bool,
    /// An empty line's worth of room before it (a scene break).
    pub gap_before: bool,
}

pub fn line_layout(page: &Page, vertical: bool) -> Vec<LinePlace> {
    let body: Vec<&Line> = page.lines.iter().filter(|l| l.kind == LineKind::Body).collect();
    if body.is_empty() {
        return vec![];
    }
    let pitch = median(body.iter().map(|l| l.thickness()).collect()).max(1.0);
    // the size of one character along the line, from long lines
    let em = median(body.iter().filter_map(|l| {
        let n = l.plain().chars().count();
        (n >= 8).then(|| l.length_along() / n as f32)
    }).collect()).max(pitch * 0.6);
    let start = |l: &Line| if vertical { l.bbox.y0 } else { l.bbox.x0 };
    let end = |l: &Line| if vertical { l.bbox.y1 } else { l.bbox.x1 };
    // the text block's edges: most lines start and end there
    let top = median(body.iter().map(|l| start(l)).collect()).min(body.iter().map(|l| start(l)).fold(f32::MAX, f32::min) + pitch * 0.3);
    let bottom = body.iter().map(|l| end(l)).fold(f32::MIN, f32::max);
    // the usual room between neighbouring lines (columns right to left, rows top to bottom)
    let gap = |a: &Line, b: &Line| if vertical { a.bbox.x0 - b.bbox.x1 } else { b.bbox.y0 - a.bbox.y1 };
    let gaps: Vec<f32> = body.windows(2).map(|w| gap(w[0], w[1])).filter(|g| *g > 0.0).collect();
    let usual = median(gaps.clone());
    body.iter()
        .enumerate()
        .map(|(k, l)| {
            let indented = start(l) - top > 0.55 * em.min(pitch * 1.2);
            let short = bottom - end(l) > 1.3 * em;
            let opener = l.plain().trim_start_matches('　').starts_with(OPENERS);
            let indent_em = ((start(l) - top) / em).max(0.0);
            let at_end = indent_em > 4.0 && bottom - end(l) < 0.8 * em;
            let gap_before = k > 0 && usual > 0.0 && gaps.len() >= 3 && gap(body[k - 1], l) > usual + pitch * 1.4;
            LinePlace { id: l.id, starts: indented || opener, short, indented, indent_em, at_end, gap_before }
        })
        .collect()
}

/// A column that carries on the sentence of a spoken line just closed: 「…」と言った.
fn continues_speech(next: &str) -> bool {
    let t = next.trim_start_matches(['　', ' ']);
    ["と", "って", "っと", "とか", "など", "なんて", "という", "といった", "の", "が", "は", "を", "も", "に", "で", "や", "か", "、", "。", "」", "』", "…", "─", "―"].iter().any(|p| t.starts_with(p)) && !t.starts_with(['「', '『'])
}

/// Cut a paragraph where spoken lines were joined to it: between 」 and 「, after a sentence
/// and before 「, and after 」 where an indented narration begins. Ruby and emphasis stay whole.
pub fn split_spoken(text: &str) -> Vec<String> {
    let an = Annotated::parse(text);
    let c = &an.chars;
    let inside = |k: usize| an.ruby.iter().any(|r| r.0 < k && k < r.1) || an.emph.iter().any(|e| e.a < k && k < e.b);
    let mut cuts = vec![];
    for k in 1..c.len() {
        let (p, n) = (c[k - 1], c[k]);
        let cut = (matches!(p, '」' | '』') && matches!(n, '「' | '『' | '　')) || (matches!(p, '。' | '！' | '？' | '!' | '?' | '…') && matches!(n, '「' | '『'));
        if cut && !inside(k) {
            cuts.push(k);
        }
    }
    if cuts.is_empty() {
        return vec![text.to_string()];
    }
    let mut out = vec![];
    let mut s = 0;
    for &k in cuts.iter().chain(std::iter::once(&c.len())) {
        let part = Annotated {
            chars: c[s..k].to_vec(),
            ruby: an.ruby.iter().filter(|r| r.0 >= s && r.1 <= k).map(|r| (r.0 - s, r.1 - s, r.2.clone())).collect(),
            emph: an.emph.iter().filter(|e| e.a >= s && e.b <= k).map(|e| Emphasis { a: e.a - s, b: e.b - s, style: e.style }).collect(),
        }
        .render();
        if !part.trim().is_empty() {
            out.push(part);
        }
        s = k;
    }
    out
}

/// Something about a paragraph's punctuation that may be a reading or joining mistake.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub page: usize,
    pub excerpt: String,
    pub problem: &'static str,
}

/// Check every paragraph's punctuation: brackets that don't pair up, paragraphs ending
/// without 。 or a closing bracket (a line missing, or two paragraphs run together), doubled
/// or half-width punctuation.
pub fn punctuation_issues(book: &Book) -> Vec<Issue> {
    let mut out = vec![];
    let ends_ok = |c: char| "。」』！？!?…─―）)〉》】〕・♪☆".contains(c);
    for ch in &book.chapters {
        for b in &ch.blocks {
            let (text, page) = match b {
                Block::Para { text, page } => (text, *page),
                _ => continue,
            };
            let p = plain_text(text);
            let t = p.trim();
            if t.chars().count() < 2 {
                continue;
            }
            let excerpt: String = t.chars().take(18).collect();
            let count = |c: char| t.chars().filter(|&x| x == c).count();
            let mut add = |problem: &'static str| out.push(Issue { page, excerpt: excerpt.clone(), problem });
            if count('「') != count('」') {
                add("「 and 」 don't pair up");
            }
            if count('『') != count('』') {
                add("『 and 』 don't pair up");
            }
            if count('（') != count('）') {
                add("（ and ） don't pair up");
            }
            if !t.chars().last().is_some_and(ends_ok) {
                add("ends without 。 or a closing bracket (a line missing, or cut too early?)");
            }
            if ["。。", "、、", "、。", "。、", "」」", "「「"].iter().any(|d| t.contains(d)) {
                add("doubled punctuation");
            }
            let cs: Vec<char> = t.chars().collect();
            if cs.windows(3).any(|w| matches!(w[1], ',' | '.') && crate::model::is_kanji(w[0]) | is_kana(w[0]) && (crate::model::is_kanji(w[2]) || is_kana(w[2]))) {
                add("half-width , or . inside Japanese text");
            }
            if crate::auto::missing_space_after_marks(t) > 0 {
                add("no full-width space after ！ or ？ inside a sentence");
            }
            if let Some(i) = cs.iter().position(|&c| c == '「') {
                if i > 0 && "。！？!?".contains(cs[i - 1]) {
                    add("a spoken line inside a paragraph (should start its own)");
                }
            }
        }
    }
    out
}

fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3041..=0x30FF)
}

pub fn build(pr: &Project) -> Book {
    let info = &pr.info;
    let mut book = Book::default();
    book.chapters.push(Chapter::default());
    let mut para: Option<(String, usize)> = None;
    let mut prev_short = true;
    // the current chapter so far holds only its opening picture and title lines
    let mut opener_title = false;
    fn flush(book: &mut Book, para: &mut Option<(String, usize)>) {
        if let Some((t, page)) = para.take() {
            book.chapters.last_mut().unwrap().blocks.push(Block::Para { text: t, page });
        }
    }
    let clean = |t: &str| if info.tidy_text { crate::auto::tidy(t) } else { t.to_string() };
    let ordered = |page: &Page| -> Vec<String> { page.lines.iter().filter(|l| l.kind.in_book()).map(|l| clean(l.text.trim_end())).collect() };
    let title_of = |page: &Page| -> String { page.lines.iter().filter(|l| l.kind == LineKind::Heading).map(|l| plain_text(&clean(&l.text)).replace('　', " ").trim().to_string()).collect::<Vec<_>>().join("　") };
    let mut in_afterword = false;
    for (pi, page) in pr.pages.iter().enumerate() {
        match page.role {
            PageRole::Skip | PageRole::Blank | PageRole::Contents => continue,
            PageRole::Cover => {
                if book.cover.is_none() {
                    book.cover = Some(pi);
                } else {
                    book.frontis.push(pi);
                }
                continue;
            }
            PageRole::Frontispiece => {
                book.frontis.push(pi);
                continue;
            }
            PageRole::TitlePage => {
                if book.title_page.is_none() {
                    book.title_page = Some(pi);
                }
                continue;
            }
            PageRole::FrontText => {
                book.front_text.extend(ordered(page));
                book.front_text.push(String::new());
                continue;
            }
            PageRole::Jacket => {
                book.jackets.push(pi);
                continue;
            }
            PageRole::Ad => {
                book.ads.push(pi);
                continue;
            }
            PageRole::Illustration | PageRole::Comic => {
                flush(&mut book, &mut para);
                book.chapters.last_mut().unwrap().blocks.push(Block::Image { page: pi });
                prev_short = true;
                continue;
            }
            PageRole::ChapterOpener => {
                flush(&mut book, &mut para);
                let title = title_of(page);
                let cur = book.chapters.last().unwrap();
                if !(cur.blocks.is_empty() && cur.title.is_empty()) {
                    book.chapters.push(Chapter::default());
                }
                let cur = book.chapters.last_mut().unwrap();
                cur.title = title;
                cur.blocks.push(Block::Opener { page: pi });
                opener_title = true;
                prev_short = true;
                in_afterword = false;
                continue;
            }
            PageRole::Colophon => {
                // kept as printed: only the half-width spaces become full-width ones
                book.colophon.extend(page.lines.iter().filter(|l| l.kind.in_book()).map(|l| l.text.trim().replace(' ', "　")));
                continue;
            }
            PageRole::Afterword => {
                if !in_afterword {
                    flush(&mut book, &mut para);
                    book.chapters.push(Chapter { afterword: true, ..Default::default() });
                    in_afterword = true;
                    prev_short = true;
                }
            }
            PageRole::Text => {}
        }
        let vertical = pr.page_vertical(page);
        let places = line_layout(page, vertical);
        // an author / credit line goes under the page's chapter title, wherever it sits
        let heading_at = page.lines.iter().filter(|l| l.kind.in_book()).position(|l| l.kind == LineKind::Heading);
        let mut pending: Vec<String> = vec![];
        let page_em = crate::views::page_em(page).unwrap_or_else(|| crate::inkruby::char_size(&page.lines)).max(1.0);
        for (k, l) in page.lines.iter().filter(|l| l.kind.in_book()).enumerate() {
            let text = clean(l.text.trim_end());
            if l.shows_picture() {
                // the scan's own picture (or the one the person chose) of this box, kept where the page put it
                flush(&mut book, &mut para);
                opener_title = false;
                let indent = places.iter().find(|b| b.id == l.id).map(|p| p.indent_em.round().clamp(0.0, 10.0) as u8).unwrap_or(0);
                book.chapters.last_mut().unwrap().blocks.push(Block::LinePicture { page: pi, bbox: l.bbox, em: page_em, alt: plain_text(&text).trim().to_string(), indent, file: l.picture_file.clone(), size: l.picture_size });
                prev_short = true;
                continue;
            }
            if l.kind != LineKind::Heading && !pending.is_empty() {
                for t in pending.drain(..) {
                    book.chapters.last_mut().unwrap().blocks.push(Block::Placed { text: t, page: pi, indent: 0, end: true });
                }
            }
            match l.kind {
                LineKind::Byline => {
                    flush(&mut book, &mut para);
                    let t = text.trim_matches(['　', ' ']).to_string();
                    if heading_at.is_some_and(|h| h > k) {
                        pending.push(t);
                    } else {
                        book.chapters.last_mut().unwrap().blocks.push(Block::Placed { text: t, page: pi, indent: 0, end: true });
                    }
                    prev_short = true;
                    continue;
                }
                LineKind::Heading => {
                    flush(&mut book, &mut para);
                    let title = plain_text(&text).replace('　', " ").trim().to_string();
                    let cur = book.chapters.last_mut().unwrap();
                    let only_titles = cur.blocks.iter().all(|b| matches!(b, Block::Heading { level: 1, .. } | Block::Opener { .. }));
                    if opener_title && only_titles {
                        // the opening picture's page named the chapter already: keep one copy
                        let same = cur.title.replace([' ', '　'], "") == title.replace([' ', '　'], "") || cur.title.replace([' ', '　'], "").contains(&title.replace([' ', '　'], ""));
                        if cur.title.is_empty() {
                            cur.title = title.clone();
                        } else if !same && cur.blocks.iter().any(|b| matches!(b, Block::Heading { .. })) {
                            cur.title.push('　');
                            cur.title.push_str(&title);
                        } else if !same {
                            cur.title = title.clone();
                        }
                    } else if !cur.blocks.is_empty() && only_titles {
                        // a title over two lines (「第一章」 then its name)
                        cur.title.push('　');
                        cur.title.push_str(&title);
                    } else if cur.blocks.is_empty() && cur.title.is_empty() {
                        cur.title = title.clone();
                    } else {
                        book.chapters.push(Chapter { title: title.clone(), blocks: vec![], afterword: in_afterword });
                    }
                    book.chapters.last_mut().unwrap().blocks.push(Block::Heading { level: 1, text, page: pi });
                    prev_short = true;
                }
                LineKind::Subheading => {
                    flush(&mut book, &mut para);
                    opener_title = false;
                    book.chapters.last_mut().unwrap().blocks.push(Block::Heading { level: 2, text, page: pi });
                    prev_short = true;
                }
                LineKind::Caption => {
                    flush(&mut book, &mut para);
                    opener_title = false;
                    book.chapters.last_mut().unwrap().blocks.push(Block::Para { text, page: pi });
                    prev_short = true;
                }
                _ => {
                    opener_title = false;
                    let place = places.iter().find(|b| b.id == l.id).cloned();
                    let (auto_start, short, indented) = place.as_ref().map(|b| (b.starts, b.short, b.indented)).unwrap_or((false, false, false));
                    if l.blank_before || (place.as_ref().is_some_and(|p| p.gap_before) && l.new_paragraph != Some(false)) {
                        flush(&mut book, &mut para);
                        book.chapters.last_mut().unwrap().blocks.push(Block::Blank);
                    }
                    // after a spoken line ends at the foot of a column, the next column starts a
                    // new paragraph unless it carries on the sentence (「…」と言った)
                    let after_speech = info.split_spoken && para.as_ref().is_some_and(|(p, _)| p.trim_end().ends_with(['」', '』'])) && !continues_speech(&plain_text(&text));
                    let start = l.new_paragraph.unwrap_or(auto_start || prev_short || after_speech) || para.is_none();
                    // a lone line set lower than a paragraph indent keeps its place
                    if info.keep_placement && start && l.new_paragraph.is_none() {
                        if let Some(p) = place.as_ref().filter(|p| p.at_end || (p.indent_em >= 2.6 && p.short)) {
                            flush(&mut book, &mut para);
                            let t = text.trim_start_matches('　').to_string();
                            book.chapters.last_mut().unwrap().blocks.push(Block::Placed { text: t, page: pi, indent: (p.indent_em.round() as u8).min(10), end: p.at_end });
                            prev_short = true;
                            continue;
                        }
                    }
                    if start {
                        flush(&mut book, &mut para);
                        let mut t = text.clone();
                        let opener = plain_text(&t).starts_with(OPENERS);
                        if info.indent_paragraphs && (indented || l.new_paragraph == Some(true)) && !opener && !t.starts_with('　') {
                            t.insert(0, '　');
                        }
                        para = Some((t, pi));
                    } else if let Some((p, _)) = para.as_mut() {
                        let next = text.trim_start_matches(|c: char| c == ' ');
                        // a ！ or ？ that ended the scanned line goes on inside the sentence:
                        // the full-width space the page dropped at the line end comes back
                        if info.tidy_text && p.ends_with(['！', '？']) && plain_text(next).chars().next().is_some_and(crate::auto::wants_space_after_mark) {
                            p.push('　');
                        }
                        p.push_str(next);
                    }
                    prev_short = short;
                }
            }
        }
        for t in pending.drain(..) {
            book.chapters.last_mut().unwrap().blocks.push(Block::Placed { text: t, page: pi, indent: 0, end: true });
        }
    }
    flush(&mut book, &mut para);
    if info.split_spoken {
        for ch in book.chapters.iter_mut() {
            let mut out = Vec::with_capacity(ch.blocks.len());
            for b in ch.blocks.drain(..) {
                match b {
                    Block::Para { text, page } => {
                        for (k, t) in split_spoken(&text).into_iter().enumerate() {
                            let mut t = t;
                            // a narration part cut out of a joined paragraph gets its indent
                            if k > 0 && info.indent_paragraphs && !plain_text(&t).starts_with(OPENERS) && !t.starts_with('　') {
                                t.insert(0, '　');
                            }
                            out.push(Block::Para { text: t, page });
                        }
                    }
                    o => out.push(o),
                }
            }
            ch.blocks = out;
        }
    }
    while book.front_text.last().is_some_and(|t| t.is_empty()) {
        book.front_text.pop();
    }
    for ch in book.chapters.iter_mut().filter(|c| c.afterword && c.title.is_empty()) {
        ch.title = "あとがき".into();
    }
    if book.chapters.len() > 1 && book.chapters[0].blocks.is_empty() && book.chapters[0].title.is_empty() {
        book.chapters.remove(0);
    }
    book
}

/// The whole text in Aozora Bunko format (plain text with ruby notation and annotations).
pub fn to_aozora(pr: &Project, book: &Book) -> String {
    let mut s = String::new();
    s.push_str(&pr.info.title);
    s.push('\n');
    s.push_str(&pr.info.author);
    s.push_str("\n\n-------------------------------------------------------\n【テキスト中に現れる記号について】\n\n《》：ルビ\n（例）｜漢字《かんじ》\n\n［＃］：入力者注　主に外字の説明や、傍点の位置の指定\n-------------------------------------------------------\n\n");
    for (ci, ch) in book.chapters.iter().enumerate() {
        if ci > 0 {
            s.push_str("［＃改ページ］\n");
        }
        for b in &ch.blocks {
            match b {
                Block::Heading { level, text, .. } => {
                    let (o, c) = if *level == 1 { ("［＃大見出し］", "［＃大見出し終わり］") } else { ("［＃中見出し］", "［＃中見出し終わり］") };
                    s.push_str(&format!("［＃３字下げ］{o}{text}{c}\n"));
                }
                Block::Para { text, .. } => {
                    let (_, t) = crate::epub::paragraph(&pr.info, text);
                    s.push_str(&t);
                    s.push('\n');
                }
                Block::Blank => s.push('\n'),
                Block::Image { page } | Block::Opener { page } => s.push_str(&format!("［＃挿絵（page-{:03}.jpg）入る］\n", page + 1)),
                Block::LinePicture { alt, indent, .. } => s.push_str(&format!("［＃{}字下げ］{alt}\n", indent)),
                Block::Placed { text, indent, end, .. } => {
                    if *end {
                        s.push_str(&format!("［＃地付き］{text}\n"));
                    } else {
                        s.push_str(&format!("［＃{}字下げ］{text}\n", indent));
                    }
                }
            }
        }
    }
    if !book.colophon.is_empty() {
        s.push_str("\n［＃改ページ］\n");
        for l in &book.colophon {
            s.push_str(l);
            s.push('\n');
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_lines_become_their_own_paragraphs() {
        assert_eq!(split_spoken("「おはよう」「ああ」"), vec!["「おはよう」", "「ああ」"]);
        assert_eq!(split_spoken("彼は振り返った。「誰だ」"), vec!["彼は振り返った。", "「誰だ」"]);
        assert_eq!(split_spoken("「誰だ」　彼は振り返った。"), vec!["「誰だ」", "　彼は振り返った。"]);
        assert_eq!(split_spoken("「はい」と彼女は答えた。"), vec!["「はい」と彼女は答えた。"]);
        assert_eq!(split_spoken("｜書架《しょか》の間で。「｜司書《ししょ》さん」"), vec!["｜書架《しょか》の間で。", "「｜司書《ししょ》さん」"]);
        assert!(continues_speech("と彼は言った"));
        assert!(!continues_speech("彼は言った"));
    }

    #[test]
    fn punctuation_questions() {
        let mut b = Book::default();
        b.chapters.push(Chapter {
            title: String::new(),
            afterword: false,
            blocks: vec![
                Block::Para { text: "　雨が降っていた。".into(), page: 0 },
                Block::Para { text: "「待って".into(), page: 1 },
                Block::Para { text: "　彼は走った".into(), page: 2 },
                Block::Para { text: "　そう言った。。".into(), page: 3 },
            ],
        });
        let is = punctuation_issues(&b);
        assert!(!is.iter().any(|i| i.page == 0));
        assert!(is.iter().any(|i| i.page == 1 && i.problem.contains("pair")));
        assert!(is.iter().any(|i| i.page == 2 && i.problem.contains("ends without")));
        assert!(is.iter().any(|i| i.page == 3 && i.problem.contains("doubled")));
        assert_eq!(crate::auto::tidy("そう言った。。"), "そう言った。");
        assert_eq!(crate::auto::tidy("雨，風"), "雨、風");
        b.chapters[0].blocks = vec![Block::Para { text: "　えっ！なに？」".into(), page: 4 }];
        assert!(punctuation_issues(&b).iter().any(|i| i.page == 4 && i.problem.contains("space after")));
    }
}
