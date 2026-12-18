//! Doing by itself what a typesetter would otherwise fix by hand: guessing each page's type
//! (cover, colour frontispieces, pictures, contents, colophon, ads…), marking page numbers,
//! running headers and chapter titles, and tidying the punctuation an OCR reader gets wrong.

use crate::model::*;
use image::RgbImage;

// ---------------------------------------------------------------- page measurements

/// Ink and colour of a page, measured on a small copy inside its margins.
pub fn page_stats(img: &RgbImage) -> PageStats {
    let (w, h) = img.dimensions();
    let s = (360.0 / w.max(h).max(1) as f32).min(1.0);
    let small = if s < 1.0 { image::imageops::resize(img, ((w as f32 * s) as u32).max(1), ((h as f32 * s) as u32).max(1), image::imageops::FilterType::Triangle) } else { img.clone() };
    let (sw, sh) = small.dimensions();
    let (mx, my) = (sw / 25, sh / 25);
    let (mut n, mut ink, mut color) = (0u32, 0u32, 0u32);
    for y in my..sh.saturating_sub(my) {
        for x in mx..sw.saturating_sub(mx) {
            let p = small.get_pixel(x, y).0;
            let (mn, mx2) = (p.iter().min().copied().unwrap_or(0) as i32, p.iter().max().copied().unwrap_or(0) as i32);
            let luma = (p[0] as u32 * 3 + p[1] as u32 * 6 + p[2] as u32) / 10;
            n += 1;
            if luma < 140 {
                ink += 1;
            }
            if mx2 - mn > 45 && mx2 > 50 {
                color += 1;
            }
        }
    }
    let n = n.max(1) as f32;
    PageStats { ink: ink as f32 / n, color: color as f32 / n, w, h }
}

fn joined_text(p: &Page) -> String {
    p.lines.iter().filter(|l| l.kind != LineKind::Ignore).map(|l| l.plain()).collect::<Vec<_>>().join("\n")
}

const COLOPHON_WORDS: &[&str] = &["発行所", "発行者", "印刷所", "印刷・製本", "製本", "ISBN", "初版", "第1刷", "第一刷", "©", "Printed in Japan", "乱丁", "落丁", "定価", "発行　", "編集人"];
const AFTERWORD_WORDS: &[&str] = &["あとがき", "後書き", "後記", "解説", "文庫版あとがき"];

fn is_contents(text: &str) -> bool {
    let t = text.replace([' ', '　'], "");
    let head: String = t.chars().take(30).collect();
    head.contains("目次") || head.to_lowercase().contains("contents") || head.contains("もくじ")
}

/// Guess the type of every page the person hasn't set by hand. Returns how many changed.
pub fn guess_roles(pr: &mut Project) -> usize {
    let n = pr.pages.len();
    if n == 0 {
        return 0;
    }
    let text_of: Vec<String> = pr.pages.iter().map(joined_text).collect();
    let in_book_lines: Vec<usize> = pr.pages.iter().map(|p| p.lines.iter().filter(|l| l.kind == LineKind::Body || l.kind == LineKind::Heading).count()).collect();
    // where the story's text runs: first and last page with plenty of body text
    // (pictures and coloured pages often give the reader a few lines of noise)
    let plain_page = |i: usize| pr.pages[i].stats.is_none_or(|s| s.color < 0.08 && s.ink < 0.15);
    let texty = |i: usize| in_book_lines[i] >= 6 && plain_page(i) && COLOPHON_WORDS.iter().filter(|w| text_of[i].contains(**w)).count() < 2;
    let first_text = (0..n).find(|&i| texty(i));
    let last_text = (0..n).rev().find(|&i| texty(i));
    let colophon_at = (0..n).rev().find(|&i| COLOPHON_WORDS.iter().filter(|w| text_of[i].contains(**w)).count() >= 2);
    let body_med = {
        let mut v: Vec<f32> = pr.pages.iter().flat_map(|p| p.lines.iter().filter(|l| l.kind == LineKind::Body && l.length_along() > 6.0 * l.thickness()).map(|l| l.thickness())).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let mut guesses: Vec<Option<PageRole>> = vec![None; n];
    for i in 0..n {
        let p = &pr.pages[i];
        let st = p.stats;
        let read = p.status != PageStatus::New;
        let lines = in_book_lines[i];
        let text = &text_of[i];
        let wide = st.is_some_and(|s| s.w as f32 > s.h as f32 * 1.2);
        let colour = st.is_some_and(|s| s.color > 0.10);
        let ink = st.map(|s| s.ink).unwrap_or(0.05);
        let before_text = first_text.is_none_or(|f| i < f);
        let after_text = last_text.is_some_and(|l| i > l);
        let g = if ink < 0.004 && lines == 0 && !colour {
            PageRole::Blank
        } else if i == 0 && (colour || ink > 0.22) {
            PageRole::Cover
        } else if wide && colour {
            PageRole::Jacket
        } else if colophon_at == Some(i) {
            PageRole::Colophon
        } else if colophon_at.is_some_and(|c| i > c) && (colour || ink > 0.12 || lines > 0) {
            PageRole::Ad
        } else if colour && before_text {
            PageRole::Frontispiece
        } else if colour && after_text {
            PageRole::Jacket
        } else if read && is_contents(text) && lines >= 3 {
            PageRole::Contents
        } else if read && AFTERWORD_WORDS.iter().any(|w| p.lines.iter().filter(|l| l.kind.in_book()).take(2).any(|l| l.plain().trim_matches(['　', ' ']).starts_with(w))) {
            PageRole::Afterword
        } else if (ink > 0.16 && lines <= 3) || colour {
            // mostly picture: does a chapter start right after it?
            let next_heading = pr.pages.get(i + 1).is_some_and(|q| q.lines.iter().filter(|l| l.kind.in_book()).take(3).any(|l| l.kind == LineKind::Heading));
            if next_heading && !before_text {
                PageRole::ChapterOpener
            } else {
                PageRole::Illustration
            }
        } else if read && before_text && lines > 0 && lines <= 6 {
            // a few big lines early on: the title page; a few small ones: credits
            let big = body_med > 0.0 && p.lines.iter().any(|l| l.kind.in_book() && l.thickness() > body_med * 1.5);
            if big && i <= 4 {
                PageRole::TitlePage
            } else {
                PageRole::FrontText
            }
        } else {
            PageRole::Text
        };
        guesses[i] = Some(g);
    }
    let mut changed = 0;
    for (i, g) in guesses.iter().enumerate() {
        let g = *g;
        let p = &mut pr.pages[i];
        // only pages still plain text, or typed by an earlier guess: a type set any other way
        // (by the person, or before guessing existed) stays
        if p.role_by_person || (p.role != PageRole::Text && !p.role_guessed) {
            continue;
        }
        if let Some(g) = g {
            if p.role != g {
                p.role = g;
                p.role_guessed = true;
                changed += 1;
            }
        }
    }
    fill_info(pr);
    changed
}

/// Fill the book's details the person left empty from the scanned title page and colophon.
pub fn fill_info(pr: &mut Project) {
    let mut title_lines: Vec<(f32, String)> = vec![];
    for p in pr.pages.iter().filter(|p| p.role == PageRole::TitlePage) {
        for l in p.lines.iter().filter(|l| l.kind.in_book()) {
            let t = l.plain().trim_matches(['　', ' ']).to_string();
            if !t.is_empty() {
                title_lines.push((l.thickness(), t));
            }
        }
    }
    title_lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    if pr.info.title.trim().is_empty() {
        if let Some((_, t)) = title_lines.first() {
            pr.info.title = t.clone();
        }
    }
    if pr.info.author.trim().is_empty() && title_lines.len() >= 2 {
        pr.info.author = title_lines[1].1.clone();
    }
    let colophon: Vec<String> = pr.pages.iter().filter(|p| p.role == PageRole::Colophon).flat_map(|p| p.lines.iter().filter(|l| l.kind.in_book()).map(|l| l.plain().trim().to_string())).collect();
    let after = |l: &str, key: &str| -> Option<String> {
        let i = l.find(key)?;
        let rest = l[i + key.len()..].trim_matches(|c: char| c.is_whitespace() || c == '　' || c == '：' || c == ':');
        (!rest.is_empty()).then(|| rest.to_string())
    };
    for l in &colophon {
        if pr.info.publisher.trim().is_empty() {
            if let Some(v) = after(l, "発行所") {
                pr.info.publisher = v;
            }
        }
        if pr.info.publish_person.trim().is_empty() {
            if let Some(v) = after(l, "発行者") {
                pr.info.publish_person = v;
            }
        }
        if pr.info.copyright.trim().is_empty() && (l.starts_with('©') || l.starts_with("(C)") || l.starts_with("Ⓒ")) {
            pr.info.copyright = l.clone();
        }
        if pr.info.author.trim().is_empty() {
            if let Some(v) = after(l, "著者").or_else(|| after(l, "著　者")) {
                pr.info.author = v;
            }
        }
        if pr.info.original_edition.trim().is_empty() && l.contains("初版") && l.contains('年') {
            pr.info.original_edition = l.replace(' ', "　");
        }
    }
}

// ---------------------------------------------------------------- page numbers, headers, titles

fn digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '０'..='９' => Some(c as u32 - '０' as u32),
        _ => None,
    }
}

/// A folio as printed: digits (half or full width) or kanji numerals, nothing else.
pub fn folio_number(s: &str) -> Option<String> {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '-' | '—' | '・' | '－')).collect();
    if t.is_empty() || t.chars().count() > 5 {
        return None;
    }
    if t.chars().all(|c| digit_value(c).is_some()) {
        return Some(t.chars().filter_map(digit_value).map(|d| char::from_digit(d, 10).unwrap()).collect());
    }
    if t.chars().all(|c| "〇一二三四五六七八九十百".contains(c)) && t.chars().count() <= 4 {
        return Some(t);
    }
    None
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '・' | '…' | '─' | '―' | '-' | '－')).collect()
}

/// 「さがら総　書き下ろし小説」「山田花子 著」「文・絵　山田」: credits set beside a title.
pub fn is_byline(s: &str) -> bool {
    let t = s.trim_matches(['　', ' ']);
    let n = t.chars().count();
    if n == 0 || n > 28 || t.ends_with('。') || t.starts_with(['「', '『']) {
        return false;
    }
    ["書き下ろし", "描き下ろし", "書下ろし", "原作", "作画", "イラスト／", "イラスト・", "訳者", "翻訳"].iter().any(|w| t.contains(w))
        || (n <= 16 && (t.ends_with('著') || t.ends_with("訳") || t.ends_with("作") || t.ends_with("編")) && t.contains(['　', ' ']))
}

/// Section numbers and chapter-like titles: 「第三章」「プロローグ」「１」…
fn looks_like_title(s: &str) -> Option<u8> {
    let t = s.trim_matches(['　', ' ']);
    let n = t.chars().count();
    if n == 0 || n > 32 || t.ends_with('。') || t.starts_with(['「', '『', '（']) {
        return None;
    }
    for w in ["プロローグ", "エピローグ", "序章", "終章", "幕間", "間章", "あとがき", "序", "跋", "インターミッション", "Prologue", "Epilogue"] {
        if t.starts_with(w) && n <= w.chars().count() + 16 {
            return Some(1);
        }
    }
    let c: Vec<char> = t.chars().collect();
    if c[0] == '第' {
        let mut k = 1;
        while k < c.len() && (digit_value(c[k]).is_some() || "〇一二三四五六七八九十百".contains(c[k])) {
            k += 1;
        }
        if k > 1 && k < c.len() && "章話部幕節回巻".contains(c[k]) {
            return Some(if c[k] == '節' { 2 } else { 1 });
        }
    }
    // 「１．変態さんと…」 numbered titles
    if digit_value(c[0]).is_some() {
        let mut k = 0;
        while k < c.len() && digit_value(c[k]).is_some() {
            k += 1;
        }
        if k == c.len() && k <= 2 {
            // a lone number between scenes: a section number
            return Some(2);
        }
        if k < c.len() && matches!(c[k], '．' | '.' | '、' | '　' | ' ' | '：') && n >= k + 2 {
            return Some(1);
        }
    }
    None
}

/// After a page is read: mark its page number, running header and chapter titles.
/// `toc` holds the chapter names from a scanned contents page; `others` are the other
/// pages' lines, for headers repeated from page to page. Returns how many lines changed.
pub fn mark_page(page: &mut Page, toc: &[String], others: &[&Page]) -> usize {
    let Some((w, h)) = page.size.map(|(w, h)| (w as f32, h as f32)) else { return 0 };
    let med = crate::ocr::body_thickness(&page.lines).max(1.0);
    let mut changed = 0;
    let toc_n: Vec<String> = toc.iter().map(|t| norm(t)).filter(|t| t.chars().count() >= 2).collect();
    let page_vertical = lines_vertical(&page.lines).unwrap_or(true);
    let longest = page.lines.iter().filter(|l| l.kind == LineKind::Body).map(|l| l.length_along()).fold(0.0f32, f32::max);
    for l in page.lines.iter_mut() {
        if l.kind != LineKind::Body {
            continue;
        }
        let plain = l.plain();
        let (cx, cy) = (l.bbox.cx() / w, l.bbox.cy() / h);
        let in_margin = cy < 0.09 || cy > 0.91 || cx < 0.07 || cx > 0.93;
        // page number: a short number out in the margin
        if in_margin {
            if let Some(f) = folio_number(&plain) {
                l.kind = LineKind::PageNumber;
                page.folio = f;
                changed += 1;
                continue;
            }
        }
        // running header: short text in the margin seen at the same place on other pages
        let short = plain.chars().count() <= 30;
        let edge = if page_vertical { cy < 0.10 || cy > 0.90 || cx < 0.06 || cx > 0.94 } else { cy < 0.07 || cy > 0.93 };
        if short && edge && l.thickness() < med * 1.2 {
            let me = norm(&plain);
            let repeats = others.iter().filter(|o| o.lines.iter().any(|ol| norm(&ol.plain()) == me && (ol.bbox.cy() / h - cy).abs() < 0.06)).count();
            if repeats >= 2 || (repeats >= 1 && me.chars().count() >= 3) {
                l.kind = LineKind::RunningHead;
                changed += 1;
                continue;
            }
        }
        // the author's name and the kind of work beside a title
        if is_byline(&plain) {
            l.kind = LineKind::Byline;
            changed += 1;
            continue;
        }
        // chapter and section titles
        let n = norm(&plain);
        let in_toc = !n.is_empty() && toc_n.iter().any(|t| *t == n || (n.chars().count() >= 4 && t.starts_with(&n)) || (t.chars().count() >= 4 && n.starts_with(t.as_str())));
        // set bigger than the text and much shorter than a full line (lines that only look
        // thick because their box caught furigana are full length)
        let big = l.thickness() > med * 1.35 && plain.chars().count() <= 24 && !plain.ends_with('。') && l.length_along() < longest * 0.6 && !plain.contains('、');
        match (in_toc, looks_like_title(&plain), big) {
            (true, _, _) | (_, Some(1), _) => {
                l.kind = LineKind::Heading;
                changed += 1;
            }
            (_, Some(2), _) => {
                l.kind = LineKind::Subheading;
                changed += 1;
            }
            (_, None, true) => {
                l.kind = LineKind::Heading;
                changed += 1;
            }
            _ => {}
        }
    }
    changed
}

/// Chapter names listed on scanned contents pages, without their page numbers.
pub fn toc_entries(pr: &Project) -> Vec<String> {
    let mut out = vec![];
    for p in pr.pages.iter().filter(|p| p.role == PageRole::Contents) {
        for l in p.lines.iter().filter(|l| l.kind != LineKind::Ignore && l.kind != LineKind::Ruby) {
            let t = l.plain();
            let t = t.trim_end_matches(|c: char| digit_value(c).is_some() || c.is_whitespace() || matches!(c, '…' | '・' | '.' | '‥' | '─' | '―'));
            let t = t.trim();
            if t.chars().count() >= 2 && !is_contents(t) {
                out.push(t.to_string());
            }
        }
    }
    out
}

// ---------------------------------------------------------------- tidying text

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3000..=0x30FF | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FFFF)
}

/// ！ and ？ in any spelling (half-width, full-width, or two in one character).
pub fn is_mark(c: char) -> bool {
    matches!(c, '!' | '?' | '！' | '？' | '⁉' | '⁈' | '‼' | '⁇')
}

/// After ！ or ？ inside a sentence a full-width space comes before the text goes on
/// (「えっ！　なに？」). Not before a closing bracket, other punctuation, a space or the end.
pub fn wants_space_after_mark(next: char) -> bool {
    !(next.is_whitespace() || is_mark(next) || "」』）)〉》】〕］]｝}”’\"'、。，．,.…‥─―—ー～〜・：；:;♪☆★♥♡".contains(next))
}

/// How many ！/？ inside the line are followed straight by more text, with no full-width space.
pub fn missing_space_after_marks(text: &str) -> usize {
    let c = Annotated::parse(text).chars;
    (1..c.len()).filter(|&k| is_mark(c[k - 1]) && !is_mark(c[k]) && wants_space_after_mark(c[k]) || (is_mark(c[k - 1]) && c[k] == ' ' && c.get(k + 1).is_some_and(|&x| wants_space_after_mark(x)))).count()
}

fn japanese_letter(c: char) -> bool {
    matches!(c as u32, 0x3041..=0x30FF) || is_kanji(c)
}

fn katakana(c: char) -> bool {
    matches!(c as u32, 0x30A1..=0x30FA | 0x30FC | 0xFF66..=0xFF9D)
}

/// Fix what the reader commonly gets wrong in Japanese text, keeping ruby and emphasis:
/// stray spaces between Japanese characters, 「・・・」 or 「...」 for 「……」, dashes read as
/// 「ーー」 or 「--」, half-width brackets and quotes, half-width ! and ? (turned sideways in
/// vertical books) made full-width with a full-width space after them inside a sentence.
/// Existing … and ─ characters keep their count: tidying must never add another
/// punctuation mark just to make a pair.
pub fn tidy(text: &str) -> String {
    let an = Annotated::parse(text);
    let c = &an.chars;
    let n = c.len();
    let japanese = c.iter().any(|&x| japanese_letter(x));
    // new chars, and for each old index the new index it maps to
    let mut out: Vec<char> = Vec::with_capacity(n);
    let mut map: Vec<usize> = vec![0; n + 1];
    let in_ruby = |k: usize| an.ruby.iter().any(|r| k >= r.0 && k < r.1);
    let mut i = 0;
    while i < n {
        map[i] = out.len();
        let ch = c[i];
        // spaces between Japanese characters
        // (a half-width space never belongs inside Japanese text; full-width ones are kept)
        if ch == ' ' && i > 0 && i + 1 < n && is_cjk(c[i - 1]) && is_cjk(c[i + 1]) && !matches!(c[i - 1], '！' | '？') {
            i += 1;
            continue;
        }
        if in_ruby(i) {
            out.push(ch);
            i += 1;
            continue;
        }
        // runs of dots → ……
        let dotlike = |x: char| matches!(x, '・' | '･' | '.' | '．' | '…' | '‥');
        if dotlike(ch) && ch != '．' || (ch == '．' && i + 1 < n && c[i + 1] == '．') {
            let mut j = i;
            let mut dots: usize = 0;
            while j < n && dotlike(c[j]) {
                dots += match c[j] {
                    '…' => 3,
                    '‥' => 2,
                    _ => 1,
                };
                j += 1;
            }
            if dots >= 3 || c[i] == '…' {
                let start = out.len();
                if c[i..j].iter().all(|&x| x == '…') {
                    // One OCR ellipsis is one character in the corrected transcript. Do not
                    // silently turn … into …… (or ……… into …………) during export.
                    // Each … keeps its own place, so a style on one of them stays on that one.
                    for k in i..j {
                        map[k] = start + (k - i);
                    }
                    out.extend(std::iter::repeat_n('…', j - i));
                } else {
                    // Lookalikes such as ・・・ or ... still become Japanese ellipses.
                    let pairs = dots.div_ceil(6).max(1);
                    for k in i..j {
                        map[k] = start + ((k - i) * pairs * 2 / (j - i)).min(pairs * 2 - 1);
                    }
                    out.extend(std::iter::repeat_n('…', pairs * 2));
                }
                i = j;
                continue;
            }
        }
        // runs of dashes → ──, in pairs; ー only when not lengthening a katakana word
        let dash = |x: char| matches!(x, '―' | '─' | '—' | '－' | '━' | '-' | 'ー' | '一');
        if dash(ch) {
            let mut j = i;
            while j < n && dash(c[j]) {
                j += 1;
            }
            let len = j - i;
            let after_kana = i > 0 && (katakana(c[i - 1]) || c[i - 1] == 'ー');
            let only_long = c[i..j].iter().all(|&x| x == 'ー' || x == '一');
            let lone_kanji_one = c[i..j].iter().all(|&x| x == '一');
            if len >= 2 && !(after_kana && only_long) && !lone_kanji_one || (len >= 2 && c[i..j].iter().all(|&x| matches!(x, '―' | '─' | '—' | '━'))) {
                // each dash keeps its own place (a style on one stays on that one)
                for k in i..j {
                    map[k] = out.len() + (k - i);
                }
                // Normalize the dash shape without rounding an odd run up to an even one.
                out.extend(std::iter::repeat_n('─', len));
                i = j;
                continue;
            }
        }
        // ！ and ？ in Japanese text: full-width (the book sets a pair in one square itself),
        // and a full-width space after them when the sentence goes on
        if japanese && is_mark(ch) {
            let mut j = i;
            while j < n && is_mark(c[j]) && !in_ruby(j) {
                map[j] = out.len();
                let full = |x: char| match x {
                    '!' => '！',
                    '?' => '？',
                    o => o,
                };
                match c[j] {
                    '⁉' => out.extend(['！', '？']),
                    '⁈' => out.extend(['？', '！']),
                    '‼' => out.extend(['！', '！']),
                    '⁇' => out.extend(['？', '？']),
                    x => out.push(full(x)),
                }
                j += 1;
            }
            i = j;
            if i < n {
                if c[i] == ' ' && i + 1 < n && wants_space_after_mark(c[i + 1]) {
                    map[i] = out.len();
                    out.push('　');
                    i += 1;
                } else if wants_space_after_mark(c[i]) {
                    out.push('　');
                }
            }
            continue;
        }
        let fixed = match ch {
            '(' if i + 1 < n && is_cjk(c[i + 1]) => '（',
            ')' if i > 0 && is_cjk(c[i - 1]) => '）',
            '，' | ',' if i > 0 && is_cjk(c[i - 1]) => '、',
            '．' if i > 0 && is_cjk(c[i - 1]) && !(i + 1 < n && c[i + 1].is_ascii_digit()) => '。',
            '｢' => '「',
            '｣' => '」',
            '､' => '、',
            '｡' => '。',
            o => o,
        };
        // 。。 and 、、 read twice: keep one
        if matches!(fixed, '。' | '、') && out.last() == Some(&fixed) {
            i += 1;
            continue;
        }
        out.push(fixed);
        i += 1;
    }
    map[n] = out.len();
    let ruby = an.ruby.iter().map(|r| (map[r.0], map[r.1.min(n)], r.2.clone())).filter(|r| r.0 < r.1).collect();
    let emph = an.emph.iter().map(|e| Emphasis { a: map[e.a], b: map[e.b.min(n)], style: e.style }).filter(|e| e.a < e.b).collect();
    Annotated { chars: out, ruby, emph }.render()
}

// ---------------------------------------------------------------- in the window

impl crate::app::App {
    /// Measure the pages not measured yet in the background, then guess page types.
    pub fn start_page_survey(&mut self, announce: bool) {
        let todo: Vec<(u64, PageSource)> = self.pr.pages.iter().filter(|p| p.stats.is_none()).map(|p| (p.id, p.source.clone())).collect();
        if todo.is_empty() {
            let n = guess_roles(&mut self.pr);
            self.changed();
            if announce {
                self.notify(format!("{n} page type(s) changed (pages you set yourself are kept)"));
            }
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let dpi = self.settings.pdf_dpi;
        let total = todo.len();
        std::thread::spawn(move || {
            for (id, src) in todo {
                let st = std::panic::catch_unwind(|| crate::sources::load_page(&src, dpi).ok().map(|img| page_stats(&img))).ok().flatten();
                if tx.send((id, st)).is_err() {
                    return;
                }
            }
        });
        self.survey = Some((rx, total, 0));
        if announce {
            self.notify(format!("Looking at {total} page(s) to guess their types…"));
        }
    }

    pub fn poll_survey(&mut self) {
        let Some((rx, total, mut done)) = self.survey.take() else { return };
        let mut finished = false;
        loop {
            match rx.try_recv() {
                Ok((id, st)) => {
                    done += 1;
                    if let Some(p) = self.pr.pages.iter_mut().find(|p| p.id == id) {
                        p.stats = st;
                        if p.size.is_none() {
                            p.size = st.map(|s| (s.w, s.h));
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        if finished || done >= total {
            let n = guess_roles(&mut self.pr);
            self.changed();
            self.notify(format!("Page types guessed: {n} changed. Right-click a page in the list to correct one."));
        } else {
            self.worker.status = format!("Looking at pages {done}/{total}");
            self.survey = Some((rx, total, done));
        }
    }

    /// Page number, running header and chapter titles for page `pi`, from its own lines,
    /// the other pages and the scanned contents.
    pub fn mark_page_auto(&mut self, pi: usize) -> usize {
        let toc = toc_entries(&self.pr);
        let lo = pi.saturating_sub(6);
        let hi = (pi + 7).min(self.pr.pages.len());
        let others: Vec<Page> = (lo..hi).filter(|&j| j != pi && self.pr.pages[j].status != PageStatus::New).map(|j| self.pr.pages[j].clone()).collect();
        let refs: Vec<&Page> = others.iter().collect();
        let n = mark_page(&mut self.pr.pages[pi], &toc, &refs);
        // headers found now may also repeat on the pages read before
        if n > 0 {
            let me = self.pr.pages[pi].clone();
            for j in lo..hi {
                if j != pi && self.pr.pages[j].status != PageStatus::New {
                    let mut others2: Vec<&Page> = refs.iter().copied().filter(|o| o.id != self.pr.pages[j].id).collect();
                    others2.push(&me);
                    mark_page(&mut self.pr.pages[j], &toc, &others2);
                }
            }
        }
        n
    }

    pub fn mark_book_auto(&mut self) {
        self.snapshot();
        let mut n = 0;
        for pi in 0..self.pr.pages.len() {
            if self.pr.pages[pi].status != PageStatus::New && self.pr.pages[pi].role.is_read() {
                n += self.mark_page_auto(pi);
            }
        }
        self.book_cache = None;
        self.changed();
        self.notify(format!("{n} line(s) marked as page numbers, headers or titles"));
    }

    /// Tidy the punctuation of every text line in the book.
    pub fn tidy_book(&mut self) {
        let mut n = 0;
        let cur = self.cur;
        for pi in 0..self.pr.pages.len() {
            let changed: Vec<(usize, String)> = self.pr.pages[pi].lines.iter().enumerate().filter(|(_, l)| l.kind.in_book()).filter_map(|(k, l)| {
                let t = tidy(&l.text);
                (t != l.text).then_some((k, t))
            }).collect();
            self.apply_line_texts(pi, changed, &mut n);
        }
        self.cur = cur;
        self.book_cache = None;
        self.changed();
        self.notify(format!("Tidied {n} line(s) (Ctrl+Z undoes it page by page)"));
    }

    /// Give every line that lacks it the full-width space after ！ or ？ inside a sentence
    /// (with the rest of the punctuation tidy). Returns how many lines changed.
    pub fn add_mark_spaces(&mut self) -> usize {
        let mut n = 0;
        let cur = self.cur;
        for pi in 0..self.pr.pages.len() {
            let changed: Vec<(usize, String)> = self.pr.pages[pi].lines.iter().enumerate().filter(|(_, l)| l.kind.in_book() && missing_space_after_marks(&l.text) > 0).filter_map(|(k, l)| {
                let t = tidy(&l.text);
                (t != l.text).then_some((k, t))
            }).collect();
            self.apply_line_texts(pi, changed, &mut n);
        }
        self.cur = cur;
        self.book_cache = None;
        self.changed();
        n
    }

    /// Put new texts into lines of page `pi`, with one undo step for the page.
    fn apply_line_texts(&mut self, pi: usize, changed: Vec<(usize, String)>, n: &mut usize) {
        if changed.is_empty() {
            return;
        }
        let cur = self.cur;
        self.cur = pi;
        self.snapshot();
        self.cur = cur;
        for (k, t) in changed {
            self.pr.pages[pi].lines[k].text = t;
            *n += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidies_punctuation() {
        assert_eq!(tidy("そうか・・・"), "そうか……");
        assert_eq!(tidy("待って..."), "待って……");
        assert_eq!(tidy("それは…"), "それは…");
        assert_eq!(tidy("それは……"), "それは……");
        assert_eq!(tidy("それは………"), "それは………");
        assert_eq!(tidy("あの ひと"), "あのひと");
        assert_eq!(tidy("ーーそうだ"), "──そうだ");
        assert_eq!(tidy("コーヒー"), "コーヒー");
        assert_eq!(tidy("一つ"), "一つ");
        assert_eq!(tidy("彼は――走った"), "彼は──走った");
        assert_eq!(tidy("彼は─走った"), "彼は─走った");
        assert_eq!(tidy("彼は───走った"), "彼は───走った");
        assert_eq!(tidy("彼は-----走った"), "彼は─────走った");
        assert_eq!(tidy("本当!?"), "本当！？");
        assert_eq!(tidy("本当!"), "本当！");
        assert_eq!(tidy("本当！？"), "本当！？");
        assert_eq!(tidy("本当⁉"), "本当！？");
        assert_eq!(tidy("えっ!？"), "えっ！？");
        // after … and in runs of three, half-width marks still become full-width
        assert_eq!(tidy("「そう…!」"), "「そう…！」");
        assert_eq!(tidy("えっ!!!」"), "えっ！！！」");
        // inside a sentence a full-width space follows, never before a bracket or the end
        assert_eq!(tidy("なんとかなる!なんとな"), "なんとかなる！　なんとな");
        assert_eq!(tidy("「先生!?それとも"), "「先生！？　それとも");
        assert_eq!(tidy("あれ? いや"), "あれ？　いや");
        assert_eq!(tidy("あれ？　いや"), "あれ？　いや");
        assert_eq!(tidy("セーフ!?……という"), "セーフ！？……という");
        assert_eq!(tidy("見たか?｜猫《ねこ》だ"), "見たか？　｜猫《ねこ》だ");
        assert_eq!(tidy("Hello! World?"), "Hello! World?");
        assert_eq!(missing_space_after_marks("なる！なんとな、えっ？」"), 1);
        // a style on one … of a pair stays on that one
        assert_eq!(tidy("今日は《《#ellipsis｜…》》《《#ellipsis-c｜…》》風"), "今日は《《#ellipsis｜…》》《《#ellipsis-c｜…》》風");
        assert_eq!(tidy("この風《《#ellipsis｜…》》…泣いて"), "この風《《#ellipsis｜…》》…泣いて");
        assert_eq!(tidy("《《#ellipsis｜…》》…いいよ"), "《《#ellipsis｜…》》…いいよ");
        assert_eq!(tidy("彼は《《#a｜─》》─走った"), "彼は《《#a｜─》》─走った");
        assert_eq!(missing_space_after_marks("なる！　なんとな"), 0);
        assert_eq!(tidy("｜漢字《かんじ》・・・"), "｜漢字《かんじ》……");
        assert_eq!(tidy("　台詞"), "　台詞");
    }

    #[test]
    fn titles_and_folios() {
        assert_eq!(looks_like_title("第三章　雨の図書館"), Some(1));
        assert_eq!(looks_like_title("１．変態さんと笑わない猫"), Some(1));
        assert_eq!(looks_like_title("３"), Some(2));
        assert_eq!(looks_like_title("プロローグ"), Some(1));
        assert_eq!(looks_like_title("第一に言っておくが、これは嘘だ。"), None);
        assert_eq!(folio_number("１２３"), Some("123".into()));
        assert!(is_byline("さがら総　書き下ろし小説"));
        assert!(is_byline("山田花子 著"));
        assert!(!is_byline("彼は書き下ろしの原稿を読んだ。"));
        assert_eq!(folio_number("- 12 -"), Some("12".into()));
        assert_eq!(folio_number("雨"), None);
    }
}
