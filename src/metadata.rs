//! Book details read from the book's own pages: the colophon (奥付), credits, the author's
//! profile and the title page give the release date, publisher, label, credits and readings.

use crate::model::*;

// ---------------------------------------------------------------- book details from the pages

/// A book detail the scanned pages give (colophon 奥付, credits, author profile, title page).
#[derive(Clone, Debug, PartialEq)]
pub enum MetaField {
    Author,
    AuthorKana,
    Publisher,
    PublishPerson,
    Label,
    ReleaseDate,
    Copyright,
    /// A credit: its name in the list and its MARC role (ill, art, bkd, edt…).
    Credit(String, String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct MetaSuggestion {
    pub field: MetaField,
    pub value: String,
    /// The page it was read from (0-based).
    pub page: usize,
}

impl MetaField {
    pub fn label(&self) -> String {
        match self {
            MetaField::Author => "Author".into(),
            MetaField::AuthorKana => "Author reading".into(),
            MetaField::Publisher => "Publisher (発行所)".into(),
            MetaField::PublishPerson => "Publisher's person (発行者)".into(),
            MetaField::Label => "Label (レーベル)".into(),
            MetaField::ReleaseDate => "Release date (発行)".into(),
            MetaField::Copyright => "Copyright".into(),
            MetaField::Credit(name, _) => name.clone(),
        }
    }

    /// What the book's details hold for this field now.
    pub fn current(&self, info: &BookInfo) -> String {
        match self {
            MetaField::Author => info.author.clone(),
            MetaField::AuthorKana => info.author_kana.clone(),
            MetaField::Publisher => info.publisher.clone(),
            MetaField::PublishPerson => info.publish_person.clone(),
            MetaField::Label => info.label.clone(),
            MetaField::ReleaseDate => info.release_date.clone(),
            MetaField::Copyright => info.copyright.clone(),
            MetaField::Credit(name, role) => info.extra_metadata.iter().find(|f| (!role.is_empty() && f.role == *role) || f.name == *name).map(|f| f.value.clone()).unwrap_or_default(),
        }
    }

    /// Put a value into the book's details.
    pub fn apply(&self, info: &mut BookInfo, value: &str) {
        let v = value.to_string();
        match self {
            MetaField::Author => info.author = v,
            MetaField::AuthorKana => info.author_kana = v,
            MetaField::Publisher => info.publisher = v,
            MetaField::PublishPerson => info.publish_person = v,
            MetaField::Label => info.label = v,
            MetaField::ReleaseDate => info.release_date = v,
            MetaField::Copyright => info.copyright = v,
            MetaField::Credit(name, role) => match info.extra_metadata.iter_mut().find(|f| (!role.is_empty() && f.role == *role) || f.name == *name) {
                Some(f) => f.value = v,
                None => {
                    let mut f = MetadataField::new(name, MetadataProperty::Contributor, role);
                    f.value = v;
                    info.extra_metadata.push(f);
                }
            },
        }
    }
}

/// Full-width digits and letters to ordinary ones, runs of spaces to one.
fn half_width(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| match c as u32 {
            0xFF10..=0xFF19 | 0xFF21..=0xFF3A | 0xFF41..=0xFF5A => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first date written 2011年8月27日 in a text, as 2011-08-27.
pub fn find_date(s: &str) -> Option<String> {
    let s = half_width(s).replace(' ', "");
    let c: Vec<char> = s.chars().collect();
    for i in 0..c.len() {
        let year: String = c[i..].iter().take_while(|c| c.is_ascii_digit()).collect();
        if year.len() != 4 || (i > 0 && c[i - 1].is_ascii_digit()) {
            continue;
        }
        let mut k = i + 4;
        if c.get(k) != Some(&'年') {
            continue;
        }
        k += 1;
        let month: String = c[k..].iter().take_while(|c| c.is_ascii_digit()).collect();
        k += month.len();
        if month.is_empty() || c.get(k) != Some(&'月') {
            continue;
        }
        k += 1;
        let day: String = c[k..].iter().take_while(|c| c.is_ascii_digit()).collect();
        let (m, d): (u32, u32) = (month.parse().ok()?, day.parse().unwrap_or(0));
        if !(1..=12).contains(&m) {
            continue;
        }
        return Some(if (1..=31).contains(&d) && c.get(k + day.len()) == Some(&'日') { format!("{year}-{m:02}-{d:02}") } else { format!("{year}-{m:02}") });
    }
    None
}

fn hira_to_kata(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '・' | ' ' | '　')).map(|c| if ('\u{3041}'..='\u{3096}').contains(&c) { char::from_u32(c as u32 + 0x60).unwrap_or(c) } else { c }).collect()
}

fn is_kana_reading(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| matches!(c as u32, 0x3041..=0x309F | 0x30A0..=0x30FF) || matches!(c, '・' | ' ' | '　'))
}

/// Which detail a printed label names (発行所, 著者, カバーイラスト…).
fn key_field(key: &str) -> Option<MetaField> {
    let k: String = key.chars().filter(|c| !matches!(c, '【' | '】' | '［' | '］' | '[' | ']' | '　' | ' ' | '■' | '●' | '◆')).collect();
    let credit = |n: &str, r: &str| Some(MetaField::Credit(n.into(), r.into()));
    match k.as_str() {
        "著者" | "著" | "作" | "作者" | "文" => Some(MetaField::Author),
        "発行所" => Some(MetaField::Publisher),
        "発行者" | "発行人" => Some(MetaField::PublishPerson),
        "発行" | "発行日" | "初版発行" | "初版第1刷発行" | "第1刷発行" | "初版" => Some(MetaField::ReleaseDate),
        "カバーイラスト" | "表紙イラスト" | "カバー" | "表紙" => credit("Cover artist", "art"),
        "イラスト" | "イラストレーター" | "挿絵" | "本文イラスト" | "口絵・本文イラスト" | "画" | "絵" => credit("Illustrator", "ill"),
        "装丁" | "装幀" | "ブックデザイン" | "デザイン" | "カバーデザイン" => credit("Book design", "bkd"),
        "編集" | "担当編集" => credit("Editor", "edt"),
        "翻訳" | "訳" => credit("Translator", "trl"),
        _ => None,
    }
}

/// Split "カバーイラスト/カントク" or "発行所　株式会社…" into its label and value.
fn key_value(line: &str) -> Option<(MetaField, String)> {
    let seps = ['/', '／', '●', '：', ':', '　', ' ', '・', '】'];
    for (i, c) in line.char_indices() {
        if seps.contains(&c) && i > 0 {
            let (k, v) = (&line[..i], line[i + c.len_utf8()..].trim_matches(|c: char| c.is_whitespace() || seps.contains(&c)));
            if let Some(f) = key_field(k) {
                if !v.is_empty() {
                    return Some((f, v.to_string()));
                }
            }
        }
    }
    None
}

/// Read the book's details from its colophon, credits, author profile and title pages.
/// Pages of any type count when they look like a colophon (発行 with © or 発行所).
pub fn metadata_from_pages(pr: &Project) -> Vec<MetaSuggestion> {
    let mut out: Vec<MetaSuggestion> = vec![];
    let push = |out: &mut Vec<MetaSuggestion>, field: MetaField, value: String, page: usize| {
        let value = value.trim().to_string();
        if !value.is_empty() && !out.iter().any(|s| s.field == field) {
            out.push(MetaSuggestion { field, value, page });
        }
    };
    for (pi, p) in pr.pages.iter().enumerate() {
        let lines: Vec<String> = p.lines.iter().filter(|l| l.kind.in_book() || l.kind == LineKind::Ignore).map(|l| half_width(&plain_text(&l.text))).filter(|t| !t.is_empty()).collect();
        let all = lines.join("\n");
        let colophon = p.role == PageRole::Colophon || (all.contains("発行") && (all.contains('©') || all.contains("発行所") || all.contains("印刷")));
        let credits = matches!(p.role, PageRole::FrontText | PageRole::TitlePage | PageRole::Colophon) || colophon || all.contains("【著者】") || all.contains("イラスト");
        if !credits {
            continue;
        }
        for (k, t) in lines.iter().enumerate() {
            // a label on its own line, its value on the next one (発行 / 2011年8月27日)
            if let Some(f) = key_field(t) {
                if let Some(next) = lines.get(k + 1) {
                    if key_field(next).is_none() {
                        let v = if f == MetaField::ReleaseDate { find_date(next).unwrap_or_default() } else { next.clone() };
                        if f == MetaField::Author {
                            if let Some(r) = lines.get(k + 2).filter(|r| is_kana_reading(r)) {
                                push(&mut out, MetaField::AuthorKana, hira_to_kata(r), pi);
                            }
                        }
                        if f != MetaField::ReleaseDate || colophon {
                            push(&mut out, f, v, pi);
                        }
                    }
                }
                continue;
            }
            if let Some((f, v)) = key_value(t) {
                let v = if f == MetaField::ReleaseDate { find_date(&v).unwrap_or_default() } else { v };
                if f != MetaField::ReleaseDate || colophon {
                    push(&mut out, f, v, pi);
                }
                continue;
            }
            if colophon && (t.starts_with('©') || t.starts_with("(C)") || t.starts_with("(c)")) {
                push(&mut out, MetaField::Copyright, t.clone(), pi);
            }
            if colophon {
                if let Some(d) = find_date(t) {
                    push(&mut out, MetaField::ReleaseDate, d, pi);
                }
            }
            // a publisher's label printed on the title page or colophon (MF文庫J, 電撃文庫…)
            if matches!(p.role, PageRole::TitlePage | PageRole::Colophon) || colophon {
                let n = t.chars().count();
                if (2..=12).contains(&n) && ["文庫", "ノベルス", "ノベルズ", "ブックス", "BOOKS", "NOVELS"].iter().any(|w| t.contains(w)) {
                    push(&mut out, MetaField::Label, t.clone(), pi);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod metadata_tests {
    use super::*;

    fn page(role: PageRole, texts: &[&str]) -> Page {
        let mut p = Page::new(1, PageSource::Sample(1));
        p.role = role;
        p.lines = texts.iter().enumerate().map(|(i, t)| {
            let mut l = Line::new(i as u64 + 1, BBox::new(0.0, 0.0, 10.0, 10.0), true);
            l.text = t.to_string();
            l
        }).collect();
        p
    }

    #[test]
    fn details_come_from_the_colophon_credits_and_profile() {
        let mut pr = Project::default();
        pr.pages.push(page(PageRole::FrontText, &["【著者】", "さがら総", "さがら・そう", "第6回MF文庫J新人賞", "【イラストレーター】", "カントク", "カバーイラスト/カントク", "装丁/Kプラスアートワークス"]));
        pr.pages.push(page(PageRole::TitlePage, &["変態王子と笑わない猫。", "さがら総", "MF文庫J"]));
        pr.pages.push(page(PageRole::FrontText, &["表紙イラスト●カントク"]));
        // the person left the colophon as a text page: it is still found
        pr.pages.push(page(PageRole::Text, &["変態王子と笑わない猫。", "発行", "２０１１年８月２７日", "著者", "さがら総", "発行所", "株式会社 メディアファクトリー", "〒 104-0061 東京都中央区銀座 8-4-17", "©2011 Sou Sagara"]));
        let s = metadata_from_pages(&pr);
        let get = |f: MetaField| s.iter().find(|x| x.field == f).map(|x| x.value.clone()).unwrap_or_default();
        assert_eq!(get(MetaField::Author), "さがら総");
        assert_eq!(get(MetaField::AuthorKana), "サガラソウ");
        assert_eq!(get(MetaField::Credit("Illustrator".into(), "ill".into())), "カントク");
        assert_eq!(get(MetaField::Credit("Cover artist".into(), "art".into())), "カントク");
        assert_eq!(get(MetaField::Credit("Book design".into(), "bkd".into())), "Kプラスアートワークス");
        assert_eq!(get(MetaField::Label), "MF文庫J");
        assert_eq!(get(MetaField::ReleaseDate), "2011-08-27");
        assert_eq!(get(MetaField::Publisher), "株式会社 メディアファクトリー");
        assert_eq!(get(MetaField::Copyright), "©2011 Sou Sagara");
        // using them fills the book's details, credits included
        let mut info = BookInfo::default();
        for x in &s {
            x.field.apply(&mut info, &x.value);
        }
        assert_eq!(info.release_date, "2011-08-27");
        assert_eq!(info.extra_metadata.iter().find(|f| f.role == "ill").unwrap().value, "カントク");
        assert!(info.extra_metadata.iter().any(|f| f.role == "bkd" && f.value == "Kプラスアートワークス"));
    }
}
