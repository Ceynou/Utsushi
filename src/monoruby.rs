//! Giving each kanji its own part of a ruby reading (mono-ruby: 鼓《こ》膜《まく》), by itself.
//! Evidence, strongest first:
//! 1. readings each kanji has in the person's Yomitan dictionaries (KANJIDIC: 悶 もだ.える)
//!    and elsewhere in this book, with the usual sound changes (が/か, ぱ/は, っ for a final
//!    つ・く・ち・き), when only one way of cutting the reading fits them all;
//! 2. where the furigana are printed on the scan, when each kana clearly sits beside one kanji;
//! 3. the book's readings with one kanji taking what is left over.
//! Words read as a whole (熟字訓: 今日《きょう》, 眼鏡《めがね》) are left whole, and a word
//! nothing explains is left as it is, so nothing is split on a blind guess.

use crate::app::App;
use crate::model::*;
use crate::dict::Dict;
use std::collections::HashMap;

/// Common words whose reading belongs to the whole word, never split.
const JUKUJIKUN: &[&str] = &[
    "今日", "明日", "昨日", "今朝", "今年", "去年", "一昨日", "明後日", "大人", "一人", "二人", "眼鏡", "時計", "部屋", "景色", "七夕", "素人", "玄人", "下手", "上手", "果物",
    "土産", "紅葉", "雪崩", "田舎", "息子", "吹雪", "浴衣", "為替", "煙草", "硝子", "風邪", "梅雨", "五月雨", "時雨", "海老", "蜻蛉", "紫陽花", "向日葵", "欠伸", "可笑", "流石",
    "美味", "相応", "所謂", "一寸", "暫く", "仰る", "八百屋", "手伝", "真面目", "真似", "日和", "火傷", "竹刀", "木綿", "太刀", "山車", "足袋", "相撲", "老舗", "心地",
    "数寄屋", "数珠", "清水", "白髪", "師走", "迷子", "眩暈", "陽炎", "従兄", "従姉", "叔父", "叔母", "伯父", "伯母", "母屋", "母さん", "父さん", "兄さん", "姉さん", "神楽",
    "河原", "川原", "砂利", "芝生", "三味線", "数多", "似非", "所為", "黄昏", "東雲", "長閑", "囲炉裏", "時鳥", "百舌",
];

fn flat(reading: &str) -> String {
    reading.chars().filter(|c| !matches!(c, '・' | ' ' | '　' | '.')).collect()
}

/// Kana counted as the same reading: katakana as hiragana.
fn hira(s: &str) -> String {
    s.chars().map(|c| if ('ァ'..='ヶ').contains(&c) { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c }).collect()
}

const PLAIN: &str = "かきくけこさしすせそたちつてとはひふへほ";
const VOICED: &str = "がぎぐげござじずぜぞだぢづでどばびぶべぼ";
const HALF: &str = "ぱぴぷぺぽ";

/// A reading as it may sound inside a word: 川(かわ)→がわ, 発(はつ)→ぱっ, 学(がく)→がっ.
fn variants(r: &str) -> Vec<String> {
    let mut out = vec![r.to_string()];
    let cs: Vec<char> = r.chars().collect();
    if cs.is_empty() {
        return out;
    }
    let plain: Vec<char> = PLAIN.chars().collect();
    let voiced: Vec<char> = VOICED.chars().collect();
    let half: Vec<char> = HALF.chars().collect();
    let first = cs[0];
    let rest: String = cs[1..].iter().collect();
    if let Some(k) = plain.iter().position(|&c| c == first) {
        out.push(format!("{}{rest}", voiced[k]));
        if k >= 15 {
            out.push(format!("{}{rest}", half[k - 15]));
        }
    }
    if let Some(k) = voiced.iter().position(|&c| c == first) {
        out.push(format!("{}{rest}", plain[k]));
    }
    if cs.len() >= 2 && matches!(cs[cs.len() - 1], 'つ' | 'く' | 'ち' | 'き') {
        let base: Vec<String> = out.clone();
        for v in base {
            let mut c: Vec<char> = v.chars().collect();
            *c.last_mut().unwrap() = 'っ';
            out.push(c.into_iter().collect());
        }
    }
    out
}

/// How each kanji is read elsewhere in the book: from readings already given one part per
/// kanji, and from ruby over a single kanji.
pub fn learned(pr: &Project) -> HashMap<char, HashMap<String, usize>> {
    let mut t: HashMap<char, HashMap<String, usize>> = HashMap::new();
    for p in &pr.pages {
        for l in p.lines.iter().filter(|l| l.kind.in_book()) {
            let an = Annotated::parse(&l.text);
            for (a, b, r) in &an.ruby {
                let (a, b) = (*a, (*b).min(an.chars.len()));
                if b <= a {
                    continue;
                }
                let parts = if b - a == 1 { Some(vec![flat(r)]) } else { reading_parts(r, b - a) };
                if let Some(ps) = parts {
                    for (k, part) in ps.iter().enumerate() {
                        let c = an.chars[a + k];
                        if is_kanji(c) && !part.is_empty() && !part.contains('？') {
                            *t.entry(c).or_default().entry(hira(part)).or_default() += 1;
                        }
                    }
                }
            }
        }
    }
    t
}

/// Every way of cutting `reading` over `base` where each kanji takes one of its known
/// readings (or, with `allow_unknown`, one kanji takes 1-4 kana nothing explains), with a
/// score: book readings weigh more than dictionary ones. At most 64 ways.
pub fn segmentations(base: &[char], reading: &str, known: &dyn Fn(char) -> Vec<(String, f32)>, allow_unknown: bool) -> Vec<(Vec<String>, f32)> {
    let r: Vec<char> = flat(reading).chars().collect();
    let rh: Vec<char> = hira(&r.iter().collect::<String>()).chars().collect();
    let n = base.len();
    let mut out = vec![];
    if n < 2 || r.len() < n {
        return out;
    }
    #[allow(clippy::too_many_arguments)]
    fn go(k: usize, pos: usize, base: &[char], rh: &[char], known: &dyn Fn(char) -> Vec<(String, f32)>, unknown_used: bool, allow_unknown: bool, cuts: &mut Vec<usize>, score: f32, out: &mut Vec<(Vec<usize>, f32)>) {
        if out.len() >= 64 {
            return;
        }
        if k == base.len() {
            if pos == rh.len() {
                out.push((cuts.clone(), score));
            }
            return;
        }
        let left = rh.len() - pos;
        let need = base.len() - k - 1;
        let mut tried: Vec<usize> = vec![];
        let mut try_len = |len: usize, w: f32, unknown: bool, cuts: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, f32)>| {
            if len == 0 || len + need > left {
                return;
            }
            cuts.push(pos + len);
            go(k + 1, pos + len, base, rh, known, unknown_used || unknown, allow_unknown, cuts, score + w, out);
            cuts.pop();
        };
        let mut cands: Vec<(String, f32)> = if base[k] == '々' && k > 0 {
            let start = if k >= 2 { cuts[k - 2] } else { 0 };
            vec![(rh[start..cuts[k - 1]].iter().collect(), 2.0)]
        } else {
            known(base[k])
        };
        cands.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (kr, w) in cands {
            for (vi, v) in variants(&kr).into_iter().enumerate() {
                let vc: Vec<char> = v.chars().collect();
                if vc.len() <= left && rh[pos..pos + vc.len()] == vc[..] && !tried.contains(&vc.len()) {
                    tried.push(vc.len());
                    // sound changes count a little less than the plain reading
                    try_len(vc.len(), if vi == 0 { w } else { w * 0.8 }, false, cuts, out);
                }
            }
        }
        if allow_unknown && !unknown_used && base[k] != '々' {
            for len in 1..=4usize {
                if !tried.contains(&len) {
                    try_len(len, 0.0, true, cuts, out);
                }
            }
        }
    }
    let mut raw = vec![];
    go(0, 0, base, &rh, known, false, allow_unknown, &mut vec![], 0.0, &mut raw);
    for (cuts, score) in raw {
        let mut parts = vec![];
        let mut s = 0;
        for c in cuts {
            parts.push(r[s..c].iter().collect::<String>());
            s = c;
        }
        out.push((parts, score));
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// Split `reading` over `base` with readings the book taught. One kanji the book never
/// read may take what is left over, if every other kanji is explained.
pub fn parts_from_learned(base: &[char], reading: &str, table: &HashMap<char, HashMap<String, usize>>) -> Option<Vec<String>> {
    let known = |c: char| table.get(&c).map(|m| m.iter().map(|(r, n)| (r.clone(), 2.0 + *n as f32)).collect()).unwrap_or_default();
    let all = segmentations(base, reading, &known, false);
    if let Some(best) = pick(&all) {
        return Some(best);
    }
    pick(&segmentations(base, reading, &known, true))
}

/// The best way when it clearly beats any different one.
fn pick(all: &[(Vec<String>, f32)]) -> Option<Vec<String>> {
    let first = all.first()?;
    match all.iter().find(|o| o.0 != first.0) {
        Some(second) if (first.1 - second.1).abs() < 0.5 => None,
        _ => Some(first.0.clone()),
    }
}

pub fn is_jukujikun(base: &str) -> bool {
    JUKUJIKUN.iter().any(|w| base == *w || (base.chars().count() >= 2 && w.starts_with(base) && w.chars().count() == base.chars().count()))
}

/// How a reading was split.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Dictionary,
    Position,
    Book,
}

/// The best split of the ruby group `a..b` of line `li`, and what decided it; None to keep it
/// whole (a whole-word reading, or nothing to go on).
pub fn best_split(lines: &[Line], li: usize, a: usize, b: usize, reading: &str, table: &HashMap<char, HashMap<String, usize>>, dict: &Dict) -> Option<(Vec<String>, How)> {
    let an = Annotated::parse(&lines[li].text);
    let b = b.min(an.chars.len());
    if b < a + 2 {
        return None;
    }
    let base: Vec<char> = an.chars[a..b].to_vec();
    let base_s: String = base.iter().collect();
    let r = flat(reading);
    if is_jukujikun(&base_s) || !base.iter().all(|c| is_kanji(*c)) {
        return None;
    }
    let known = |c: char| -> Vec<(String, f32)> {
        let mut v: Vec<(String, f32)> = table.get(&c).map(|m| m.iter().map(|(r, n)| (r.clone(), 2.0 + (*n as f32).min(5.0))).collect()).unwrap_or_default();
        for d in dict.kanji_readings(c) {
            if !v.iter().any(|x| &x.0 == d) {
                v.push((d.clone(), 1.0));
            }
        }
        v
    };
    let explained = segmentations(&base, &r, &known, false);
    let okurigana: String = an.chars[b..].iter().collect();
    // a word the dictionary lists with this reading, that no kanji reading explains: 熟字訓
    if explained.is_empty() && dict.word_reads(&base_s, &okurigana, &r) {
        return None;
    }
    let by_pos = crate::tools::parts_from_furigana(lines, li, a, b, &r);
    if !explained.is_empty() {
        if let Some(p) = by_pos.as_ref().filter(|p| explained.iter().any(|e| &e.0 == *p)) {
            return Some((p.clone(), How::Position));
        }
        if let Some(p) = pick(&explained) {
            return Some((p, How::Dictionary));
        }
    }
    if let Some(p) = by_pos {
        return Some((p, How::Position));
    }
    pick(&segmentations(&base, &r, &known, true)).map(|p| (p, How::Book))
}

/// What happened to the ruby of a page or book.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct MonoReport {
    pub by_dictionary: usize,
    pub by_position: usize,
    pub by_book: usize,
    pub whole_words: usize,
}

impl MonoReport {
    pub fn add(&mut self, o: MonoReport) {
        self.by_dictionary += o.by_dictionary;
        self.by_position += o.by_position;
        self.by_book += o.by_book;
        self.whole_words += o.whole_words;
    }
}

/// Split the ruby of one page per character wherever the evidence allows.
pub fn split_page(page: &mut Page, table: &HashMap<char, HashMap<String, usize>>, dict: &Dict) -> MonoReport {
    let mut rep = MonoReport::default();
    for li in 0..page.lines.len() {
        if !page.lines[li].kind.in_book() {
            continue;
        }
        let mut an = Annotated::parse(&page.lines[li].text);
        let mut changed = false;
        for g in 0..an.ruby.len() {
            let (a, b, r) = an.ruby[g].clone();
            let b = b.min(an.chars.len());
            if b < a + 2 || reading_parts(&r, b - a).is_some() || flat(&r).chars().count() < b - a {
                continue;
            }
            match best_split(&page.lines, li, a, b, &r, table, dict) {
                Some((ps, how)) => {
                    match how {
                        How::Dictionary => rep.by_dictionary += 1,
                        How::Position => rep.by_position += 1,
                        How::Book => rep.by_book += 1,
                    }
                    an.ruby[g].2 = ps.join("・");
                    changed = true;
                }
                None => rep.whole_words += 1,
            }
        }
        if changed {
            page.lines[li].text = an.render();
        }
    }
    rep
}

impl App {
    /// Split ruby per character on this page (`whole_book`: on every page).
    pub fn split_ruby_auto(&mut self, whole_book: bool) {
        let table = learned(&self.pr);
        let dict = self.dict.clone();
        let mut rep = MonoReport::default();
        let cur = self.cur;
        let range: Vec<usize> = if whole_book { (0..self.pr.pages.len()).collect() } else { vec![cur] };
        for pi in range {
            let before = self.pr.pages[pi].lines.clone();
            let mut page = self.pr.pages[pi].clone();
            let r = split_page(&mut page, &table, &dict);
            if page.lines != before {
                self.undo.push((page.id, before));
                self.pr.pages[pi] = page;
            }
            rep.add(r);
        }
        self.book_cache = None;
        self.changed();
        let mut msg = format!("Ruby split per character: {} by dictionary readings, {} by the furigana's places, {} by readings elsewhere in the book", rep.by_dictionary, rep.by_position, rep.by_book);
        if rep.whole_words > 0 {
            msg.push_str(&format!(" · {} kept whole (whole-word readings, or nothing to go on)", rep.whole_words));
        }
        if dict.is_empty() {
            msg.push_str(" · add Yomitan dictionaries in Settings for better results");
        }
        self.notify(msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(pairs: &[(char, &str)]) -> HashMap<char, HashMap<String, usize>> {
        let mut t: HashMap<char, HashMap<String, usize>> = HashMap::new();
        for (c, r) in pairs {
            *t.entry(*c).or_default().entry(r.to_string()).or_default() += 1;
        }
        t
    }

    #[test]
    fn splits_from_what_the_book_knows() {
        let t = table(&[('学', "がく"), ('校', "こう"), ('川', "かわ"), ('発', "はつ")]);
        let s = |b: &str, r: &str| parts_from_learned(&b.chars().collect::<Vec<_>>(), r, &t);
        assert_eq!(s("学校", "がっこう"), Some(vec!["がっ".into(), "こう".into()]));
        assert_eq!(s("小川", "おがわ"), Some(vec!["お".into(), "がわ".into()]));
        assert_eq!(s("出発", "しゅっぱつ"), Some(vec!["しゅっ".into(), "ぱつ".into()]));
        assert_eq!(s("鼓膜", "こまく"), None);
        assert!(is_jukujikun("今日"));
        assert!(!is_jukujikun("学校"));
    }

    #[test]
    fn dictionary_beats_ambiguous_furigana() {
        // 身悶えさせて: the reading みもだ must split み・もだ, not みも・だ
        let mut dict = Dict::default();
        dict.kanji.insert('身', vec!["み".into(), "しん".into()]);
        dict.kanji.insert('悶', vec!["もん".into(), "もだ".into()]);
        dict.words.insert("今日".into(), vec!["きょう".into()]);
        dict.words.insert("明後日".into(), vec!["あさって".into()]);
        let mut l = Line::new(1, BBox::new(0.0, 0.0, 30.0, 300.0), true);
        l.kind = LineKind::Body;
        l.text = "｜身悶《みもだ》えさせて".into();
        let lines = vec![l];
        let got = best_split(&lines, 0, 0, 2, "みもだ", &HashMap::new(), &dict);
        assert_eq!(got, Some((vec!["み".to_string(), "もだ".to_string()], How::Dictionary)));
        // a dictionary word no kanji reading explains stays whole
        let mut l2 = lines[0].clone();
        l2.text = "｜明後日《あさって》".into();
        assert_eq!(best_split(&[l2], 0, 0, 3, "あさって", &HashMap::new(), &dict), None);
    }

    #[test]
    fn learns_from_the_book_and_splits_a_page() {
        let mut pr = Project::default();
        let mut p = Page::new(1, PageSource::Sample(1));
        let mut l = Line::new(2, BBox::new(0.0, 0.0, 30.0, 300.0), true);
        l.kind = LineKind::Body;
        l.text = "｜学校《がっ・こう》と｜校庭《こうてい》と｜今日《きょう》".into();
        p.lines.push(l);
        pr.pages.push(p);
        let t = learned(&pr);
        assert_eq!(t[&'校'].get("こう"), Some(&1));
        let mut page = pr.pages[0].clone();
        let rep = split_page(&mut page, &t, &Dict::default());
        assert_eq!(page.lines[0].text, "｜学校《がっ・こう》と｜校庭《こう・てい》と｜今日《きょう》");
        assert_eq!(rep.whole_words, 1);
    }

    #[test]
    fn reads_a_yomitan_zip() {
        let dir = std::env::temp_dir().join(format!("utsushi-dict-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zp = dir.join("kanjidic.zip");
        {
            use std::io::Write;
            let f = std::fs::File::create(&zp).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("index.json", o).unwrap();
            z.write_all(br#"{"title":"KANJIDIC","format":3,"revision":"1"}"#).unwrap();
            z.start_file("kanji_bank_1.json", o).unwrap();
            z.write_all("[[\"悶\",\"モン\",\"もだ.える\",\"\",[\"agony\"],{}]]".as_bytes()).unwrap();
            z.start_file("term_bank_1.json", o).unwrap();
            z.write_all("[[\"身\",\"み\",\"\",\"\",0,[\"body\"],1,\"\"],[\"身悶え\",\"みもだえ\",\"\",\"\",0,[\"writhing\"],2,\"\"]]".as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let (d, problems) = Dict::load(&[zp]);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(d.sources, vec!["KANJIDIC".to_string()]);
        assert_eq!(d.kanji_readings('悶'), &["もん".to_string(), "もだ".to_string()]);
        assert_eq!(d.kanji_readings('身'), &["み".to_string()]);
        assert!(d.word_reads("身悶", "えさせて", "みもだ"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
