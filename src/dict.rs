//! Yomitan dictionaries (the .zip files Yomitan imports, or their unpacked folders), read
//! for what ruby needs: each kanji's readings (kanji banks such as KANJIDIC: 悶 もん・もだ.える)
//! and words' readings (term banks such as JMdict: 身悶え みもだえ, 今日 きょう).

use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Default, Clone)]
pub struct Dict {
    /// Readings of each kanji, in hiragana (kun readings cut before their okurigana).
    pub kanji: HashMap<char, Vec<String>>,
    /// Readings of words written with kanji (and kana), in hiragana.
    pub words: HashMap<String, Vec<String>>,
    pub sources: Vec<String>,
}

pub fn hira(s: &str) -> String {
    s.chars().map(|c| if ('ァ'..='ヶ').contains(&c) { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c }).collect()
}

fn has_kanji(s: &str) -> bool {
    s.chars().any(crate::model::is_kanji)
}

impl Dict {
    pub fn is_empty(&self) -> bool {
        self.kanji.is_empty() && self.words.is_empty()
    }

    fn add_kanji(&mut self, c: char, r: &str) {
        let r = hira(r.trim_matches(['-', '－']));
        let r: String = r.split('.').next().unwrap_or("").chars().filter(|c| !matches!(c, '-' | '－' | ' ')).collect();
        if r.is_empty() || !r.chars().all(|c| ('ぁ'..='ゖ').contains(&c) || c == 'ー') {
            return;
        }
        let v = self.kanji.entry(c).or_default();
        if !v.contains(&r) {
            v.push(r);
        }
    }

    fn add_word(&mut self, term: &str, reading: &str) {
        if !has_kanji(term) || term.chars().count() > 8 {
            return;
        }
        let r = hira(if reading.is_empty() { term } else { reading });
        if has_kanji(&r) {
            return;
        }
        // a single kanji read alone is a kanji reading too (身 み)
        let cs: Vec<char> = term.chars().collect();
        if cs.len() == 1 {
            self.add_kanji(cs[0], &r);
        }
        let v = self.words.entry(term.to_string()).or_default();
        if !v.contains(&r) {
            v.push(r);
        }
    }

    /// Read one bank file's JSON array.
    fn add_bank(&mut self, name: &str, json: &str) {
        let Ok(serde_json::Value::Array(rows)) = serde_json::from_str::<serde_json::Value>(json) else { return };
        let base = name.rsplit('/').next().unwrap_or(name);
        if base.starts_with("kanji_bank") {
            // [kanji, onyomi, kunyomi, tags, meanings, stats]
            for row in rows {
                let Some(r) = row.as_array() else { continue };
                let Some(c) = r.first().and_then(|v| v.as_str()).and_then(|s| s.chars().next()) else { continue };
                for k in [1, 2] {
                    if let Some(s) = r.get(k).and_then(|v| v.as_str()) {
                        for rd in s.split_whitespace() {
                            self.add_kanji(c, rd);
                        }
                    }
                }
            }
        } else if base.starts_with("term_bank") {
            // [term, reading, definition tags, rules, score, glossary, sequence, term tags]
            for row in rows {
                let Some(r) = row.as_array() else { continue };
                let (Some(t), Some(rd)) = (r.first().and_then(|v| v.as_str()), r.get(1).and_then(|v| v.as_str())) else { continue };
                self.add_word(t, rd);
            }
        }
    }

    /// Load every dictionary given (zip files or folders); unreadable ones are reported.
    pub fn load(paths: &[PathBuf]) -> (Dict, Vec<String>) {
        let mut d = Dict::default();
        let mut problems = vec![];
        for p in paths {
            match d.load_one(p) {
                Ok(title) => d.sources.push(title),
                Err(e) => problems.push(format!("{}: {e:#}", p.display())),
            }
        }
        (d, problems)
    }

    fn load_one(&mut self, p: &Path) -> Result<String> {
        let mut title = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut found = false;
        if p.is_dir() {
            for e in std::fs::read_dir(p)?.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with("kanji_bank") || name.starts_with("term_bank") {
                    self.add_bank(&name, &std::fs::read_to_string(e.path())?);
                    found = true;
                } else if name == "index.json" {
                    title = index_title(&std::fs::read_to_string(e.path())?).unwrap_or(title);
                }
            }
        } else {
            let f = std::fs::File::open(p).with_context(|| "cannot open")?;
            let mut z = zip::ZipArchive::new(f).with_context(|| "not a zip file")?;
            for i in 0..z.len() {
                let mut e = z.by_index(i)?;
                let name = e.name().to_string();
                let base = name.rsplit('/').next().unwrap_or(&name).to_string();
                if base.starts_with("kanji_bank") || base.starts_with("term_bank") || base == "index.json" {
                    let mut s = String::new();
                    e.read_to_string(&mut s)?;
                    if base == "index.json" {
                        title = index_title(&s).unwrap_or(title);
                    } else {
                        self.add_bank(&base, &s);
                        found = true;
                    }
                }
            }
        }
        anyhow::ensure!(found, "no kanji or term bank inside (is it a Yomitan dictionary?)");
        Ok(title)
    }

    /// Readings of a kanji, from the dictionary.
    pub fn kanji_readings(&self, c: char) -> &[String] {
        self.kanji.get(&c).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// The word `base` (with `okurigana` after it in the text) is listed read as `reading`.
    pub fn word_reads(&self, base: &str, okurigana: &str, reading: &str) -> bool {
        let r = hira(reading);
        if self.words.get(base).is_some_and(|v| v.contains(&r)) {
            return true;
        }
        // 身悶え みもだえ: the reading plus the kana that follow
        let ok: Vec<char> = okurigana.chars().take_while(|c| ('ぁ'..='ゖ').contains(c)).collect();
        (1..=ok.len()).any(|n| {
            let tail: String = ok[..n].iter().collect();
            self.words.get(&format!("{base}{tail}")).is_some_and(|v| v.contains(&format!("{r}{tail}")))
        })
    }
}

fn index_title(json: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(json).ok()?.get("title")?.as_str().map(|s| s.to_string())
}

/// Every loaded dictionary's kanji, as a quick check that something useful is loaded.
pub fn summary(d: &Dict) -> String {
    let kanji: HashSet<&char> = d.kanji.keys().collect();
    format!("{} kanji, {} words from {}", kanji.len(), d.words.len(), if d.sources.is_empty() { "nothing".to_string() } else { d.sources.join(", ") })
}
