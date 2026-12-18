//! PP-OCRv6 manga (detection + recognition) through ONNX Runtime, and the geometry that
//! links furigana to the text it reads.

use crate::model::{plain_text, BBox, CharGuess, DetectSettings, Line, LineKind};
use anyhow::{anyhow, Context, Result};
use image::{imageops, RgbImage};
use ort::session::Session;
use ort::value::Tensor;
use std::path::{Path, PathBuf};

pub fn hf_hub_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(p) = std::env::var_os("HUGGINGFACE_HUB_CACHE") {
        v.push(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("HF_HOME") {
        v.push(PathBuf::from(p).join("hub"));
    }
    if let Some(h) = crate::paths::home() {
        v.push(h.join(".cache/huggingface/hub"));
    }
    v
}

/// Where "Download the reading models" puts them.
pub fn models_home() -> PathBuf {
    crate::paths::data_dir().join("models")
}

/// Model folders of Utsushi's own: downloaded ones, and a `models` folder beside the program.
fn own_model_dirs(sub: &str) -> Vec<PathBuf> {
    let mut v = vec![models_home().join(sub)];
    if let Some(d) = crate::paths::exe_dir() {
        v.push(d.join("models").join(sub));
    }
    v
}

/// The files reading needs, as (Hugging Face repository, file, Utsushi's model folder).
pub const MODEL_FILES: &[(&str, &str, &str)] = &[
    ("Kellenok/PP-OCRv6_manga", "det/manga_det.onnx", "ppocr"),
    ("Kellenok/PP-OCRv6_manga", "rec/manga_rec.onnx", "ppocr"),
    ("Kellenok/PP-OCRv6_manga", "ppocrv6_dict.txt", "ppocr"),
    ("muscgab/manga-ocr-charspot-small", "model.onnx", "charspot"),
    ("muscgab/manga-ocr-charspot-small", "vocab.json", "charspot"),
    ("muscgab/manga-ocr-charspot-small", "config.json", "charspot"),
];

/// Download the reading models of the folders in `which` ("ppocr", "charspot") that are
/// missing, from Hugging Face into `models_home()` (about 65 MB), with curl. Returns how many
/// files were fetched.
pub fn download_models(which: &[&str], progress: &dyn Fn(String)) -> Result<usize> {
    let todo: Vec<&(&str, &str, &str)> = MODEL_FILES.iter().filter(|f| which.contains(&f.2)).collect();
    let mut n = 0;
    for (k, (repo, file, sub)) in todo.iter().enumerate() {
        let dest = models_home().join(sub).join(file);
        if dest.exists() {
            continue;
        }
        std::fs::create_dir_all(dest.parent().unwrap())?;
        progress(format!("Downloading the reading models: {file} ({}/{})…", k + 1, todo.len()));
        let part = dest.with_file_name(format!("{}.part", dest.file_name().unwrap().to_string_lossy()));
        let url = format!("https://huggingface.co/{repo}/resolve/main/{file}");
        let out = crate::paths::command("curl")
            .args(["-L", "--fail", "--silent", "--show-error", "--retry", "2", "-o"])
            .arg(&part)
            .arg(&url)
            .output()
            .context("curl is needed to download the models")?;
        if !out.status.success() {
            let _ = std::fs::remove_file(&part);
            return Err(anyhow!("{url}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        std::fs::rename(&part, &dest)?;
        n += 1;
    }
    Ok(n)
}

/// The snapshot folder of a model in the Hugging Face cache that holds `must_have`.
pub fn find_hf_model(repo_folder: &str, must_have: &str) -> Option<PathBuf> {
    for hub in hf_hub_dirs() {
        let base = hub.join(repo_folder);
        if !base.exists() {
            continue;
        }
        if let Ok(r) = std::fs::read_to_string(base.join("refs/main")) {
            let snap = base.join("snapshots").join(r.trim());
            if snap.join(must_have).exists() {
                return Some(snap);
            }
        }
        if let Ok(rd) = std::fs::read_dir(base.join("snapshots")) {
            for e in rd.flatten() {
                if e.path().join(must_have).exists() {
                    return Some(e.path());
                }
            }
        }
    }
    None
}

pub fn find_ppocr(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.join("ppocrv6_dict.txt").exists() {
            return Some(p);
        }
    }
    if let Some(p) = own_model_dirs("ppocr").into_iter().find(|p| p.join("ppocrv6_dict.txt").exists() && p.join("rec/manga_rec.onnx").exists() && p.join("det/manga_det.onnx").exists()) {
        return Some(p);
    }
    find_hf_model("models--Kellenok--PP-OCRv6_manga", "ppocrv6_dict.txt")
}

pub fn find_charspot(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim());
        if p.join("model.onnx").exists() && p.join("vocab.json").exists() {
            return Some(p);
        }
    }
    if let Some(p) = own_model_dirs("charspot").into_iter().find(|p| p.join("model.onnx").exists() && p.join("vocab.json").exists()) {
        return Some(p);
    }
    find_hf_model("models--muscgab--manga-ocr-charspot-small", "model.onnx")
        .or_else(|| find_hf_model("models--muscgab--manga-ocr-charspot-nano", "model.onnx"))
}

/// ONNX Runtime allows one environment per process: make it once and share it, so the
/// models can be loaded again (after a crash, or with another model folder).
fn environment() -> Result<ort::environment::Environment> {
    static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = ENV.get() {
        return Ok(e.clone());
    }
    let e = ort::init().with_name("utsushi").build().map_err(|e| anyhow!("ONNX Runtime: {e}"))?;
    let _ = ENV.set(e.clone());
    Ok(e)
}

pub struct PpOcr {
    _env: ort::environment::Environment,
    det: Session,
    rec: Session,
    vocab: Vec<String>,
    pub dir: PathBuf,
}

fn pick(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|n| dir.join(n)).find(|p| p.exists())
}

impl PpOcr {
    pub fn load(dir: &Path) -> Result<Self> {
        let env = environment()?;
        let det_p = pick(dir, &["det/manga_det.onnx", "det/manga_det_fp16.onnx"]).ok_or_else(|| anyhow!("no detection model in {}", dir.display()))?;
        let rec_p = pick(dir, &["rec/manga_rec.onnx", "rec/manga_rec_fp16.onnx"]).ok_or_else(|| anyhow!("no recognition model in {}", dir.display()))?;
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
        let mk = |p: &Path| -> Result<Session> {
            let mut b = Session::builder(&env).map_err(|e| anyhow!("{e}"))?.with_intra_threads(threads).map_err(|e| anyhow!("{e}"))?;
            b.commit_from_file(p).map_err(|e| anyhow!("{}: {e}", p.display()))
        };
        let det = mk(&det_p)?;
        let rec = mk(&rec_p)?;
        let dict = std::fs::read_to_string(dir.join("ppocrv6_dict.txt")).context("dictionary")?;
        let mut vocab = vec!["".to_string()];
        vocab.extend(dict.lines().map(|l| l.trim_end_matches('\r').to_string()));
        vocab.push(" ".into());
        Ok(PpOcr { _env: env, det, rec, vocab, dir: dir.to_path_buf() })
    }

    /// Text-line boxes on the page, in page pixels, with the detector's score.
    pub fn detect(&mut self, img: &RgbImage, s: &DetectSettings) -> Result<Vec<(BBox, f32)>> {
        let (w, h) = (img.width() as f32, img.height() as f32);
        let l = s.long_side.clamp(480, 2560) as f32;
        let ratio = if w.max(h) / w.min(h) > 2.0 { (0.75 * l * l / (h * w)).sqrt().min(1.0) } else { l / w.max(h) };
        let rh = (((h * ratio / 32.0).round() * 32.0) as u32).max(32);
        let rw = (((w * ratio / 32.0).round() * 32.0) as u32).max(32);
        let small = imageops::resize(img, rw, rh, imageops::FilterType::Triangle);
        let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
        let plane = (rw * rh) as usize;
        let mut data = vec![0f32; 3 * plane];
        for (i, p) in small.pixels().enumerate() {
            // BGR order, as OpenCV loads it for the model
            for c in 0..3 {
                let v = p.0[2 - c] as f32 / 255.0;
                data[c * plane + i] = (v - mean[c]) / std[c];
            }
        }
        let t = Tensor::from_array(([1usize, 3, rh as usize, rw as usize], data)).map_err(|e| anyhow!("{e}"))?;
        let out = self.det.run(ort::inputs![t]).map_err(|e| anyhow!("detection: {e}"))?;
        let (_, pred) = out[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let (pw, ph) = (rw as usize, rh as usize);
        if pred.len() < pw * ph {
            return Err(anyhow!("unexpected detection output"));
        }
        let pred = &pred[..pw * ph];
        let mut boxes = vec![];
        for comp in components(pw, ph, |i| pred[i] > s.thresh) {
            if comp.count < 4 {
                continue;
            }
            let score = comp.sum_over(pred, pw) / comp.count as f32;
            if score < s.box_thresh {
                continue;
            }
            let bw = (comp.x1 - comp.x0 + 1) as f32;
            let bh = (comp.y1 - comp.y0 + 1) as f32;
            let d = bw * bh * s.unclip / (2.0 * (bw + bh));
            if bw.min(bh) + 2.0 * d < 3.0 {
                continue;
            }
            let sx = w / rw as f32;
            let sy = h / rh as f32;
            let b = BBox::new((comp.x0 as f32 - d) * sx, (comp.y0 as f32 - d) * sy, (comp.x1 as f32 + 1.0 + d) * sx, (comp.y1 as f32 + 1.0 + d) * sy).clamp(w, h);
            boxes.push((b, score));
        }
        Ok(boxes)
    }

    /// Read one line. Vertical crops are turned a quarter left, as the model was trained.
    pub fn recognize(&mut self, img: &RgbImage, b: &BBox) -> Result<(String, Vec<CharGuess>)> {
        let b = b.clamp(img.width() as f32, img.height() as f32);
        if img.width() < 2 || img.height() < 2 {
            return Ok((String::new(), vec![]));
        }
        // boxes on the very edge of the page must still give a crop of at least 2×2 pixels
        let x0 = (b.x0.floor() as u32).min(img.width() - 2);
        let y0 = (b.y0.floor() as u32).min(img.height() - 2);
        let cw = (b.x1.ceil() as u32).saturating_sub(x0).clamp(2, img.width() - x0);
        let ch = (b.y1.ceil() as u32).saturating_sub(y0).clamp(2, img.height() - y0);
        let mut crop = imageops::crop_imm(img, x0, y0, cw, ch).to_image();
        if crop.height() > crop.width() {
            crop = imageops::rotate270(&crop);
        }
        let tw = ((48.0 * crop.width() as f32 / crop.height().max(1) as f32).round() as u32).clamp(16, 4000);
        let r = imageops::resize(&crop, tw, 48, imageops::FilterType::Triangle);
        let plane = (tw * 48) as usize;
        let mut data = vec![0f32; 3 * plane];
        for (i, p) in r.pixels().enumerate() {
            for c in 0..3 {
                data[c * plane + i] = (p.0[2 - c] as f32 / 255.0 - 0.5) / 0.5;
            }
        }
        let t = Tensor::from_array(([1usize, 3, 48, tw as usize], data)).map_err(|e| anyhow!("{e}"))?;
        let out = self.rec.run(ort::inputs![t]).map_err(|e| anyhow!("recognition: {e}"))?;
        let (shape, probs) = out[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let dims: Vec<i64> = shape.iter().copied().collect();
        let probs = probs.to_vec();
        drop(out);
        if dims.len() != 3 {
            return Err(anyhow!("unexpected recognition output {dims:?}"));
        }
        let (steps, v) = (dims[1] as usize, dims[2] as usize);
        let mut rows: Vec<Vec<f32>> = (0..steps).map(|t| probs[t * v..(t + 1) * v].to_vec()).collect();
        let is_prob = rows.iter().take(3).all(|r| r.iter().all(|&x| (-0.01..=1.01).contains(&x)));
        if !is_prob {
            for r in rows.iter_mut() {
                let m = r.iter().cloned().fold(f32::MIN, f32::max);
                let mut sum = 0.0;
                for x in r.iter_mut() {
                    *x = (*x - m).exp();
                    sum += *x;
                }
                for x in r.iter_mut() {
                    *x /= sum;
                }
            }
        }
        let mut chars: Vec<CharGuess> = vec![];
        let mut prev = 0usize;
        for (t, r) in rows.iter().enumerate() {
            let (idx, p) = r.iter().enumerate().fold((0, f32::MIN), |a, (i, &x)| if x > a.1 { (i, x) } else { a });
            if idx != 0 && idx < self.vocab.len() {
                let pos = (t as f32 + 0.5) / steps as f32;
                if idx != prev {
                    chars.push(CharGuess { ch: self.vocab[idx].clone(), p, pos, alts: self.alts(r, idx), bbox: None });
                } else if let Some(c) = chars.last_mut() {
                    if p > c.p {
                        c.p = p;
                        c.alts = self.alts(r, idx);
                    }
                }
            }
            prev = idx;
        }
        let text: String = chars.iter().map(|c| c.ch.as_str()).collect();
        Ok((text.trim().to_string(), chars))
    }

    fn alts(&self, row: &[f32], best: usize) -> Vec<(String, f32)> {
        let mut top: Vec<(usize, f32)> = row.iter().enumerate().filter(|(i, &p)| *i != best && *i != 0 && p > 0.005).map(|(i, &p)| (i, p)).collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        top.into_iter().take(4).filter(|(i, _)| *i < self.vocab.len()).map(|(i, p)| (self.vocab[i].clone(), p)).collect()
    }
}

/// Muscgab's manga-ocr-charspot-small (or nano): single ONNX graph that spots each
/// character's 2D box, filters out ruby, reads the character and orders the line.
pub struct CharSpot {
    _env: ort::environment::Environment,
    sess: Session,
    vocab: Vec<String>,
    cell: u32,
    budget_cells: u32,
    pub dir: PathBuf,
}

fn pad_grid(height: u32, width: u32, cell: u32, budget: u32) -> (f32, u32, u32) {
    let (h, w, c, b) = (height.max(1) as f32, width.max(1) as f32, cell.max(1) as f32, budget.max(1) as f32);
    let (mut lo, mut hi) = (1e-4f32, 1000.0f32);
    for _ in 0..60 {
        let mid = (lo + hi) * 0.5;
        let hc = (h * mid / c).ceil();
        let wc = (w * mid / c).ceil();
        if hc * wc <= b {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let hc = ((h * lo / c).ceil() as u32).max(1);
    let wc = ((w * lo / c).ceil() as u32).max(1);
    (lo, hc, wc)
}

fn median_u8(mut v: Vec<u8>) -> u8 {
    if v.is_empty() {
        return 255;
    }
    v.sort_unstable();
    v[v.len() / 2]
}

impl CharSpot {
    pub fn load(dir: &Path) -> Result<Self> {
        let env = environment()?;
        let model_p = dir.join("model.onnx");
        if !model_p.exists() {
            return Err(anyhow!("no model.onnx in {}", dir.display()));
        }
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
        let mut b = Session::builder(&env).map_err(|e| anyhow!("{e}"))?.with_intra_threads(threads).map_err(|e| anyhow!("{e}"))?;
        let sess = b.commit_from_file(&model_p).map_err(|e| anyhow!("{}: {e}", model_p.display()))?;
        let vj: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("vocab.json")).context("charspot vocab.json")?)?;
        let vocab: Vec<String> = vj
            .get("characters")
            .and_then(|c| c.as_array())
            .ok_or_else(|| anyhow!("missing characters in charspot vocab.json"))?
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        let (mut cell, mut budget_cells) = (16u32, 256u32);
        if let Ok(s) = std::fs::read_to_string(dir.join("config.json")) {
            if let Ok(cj) = serde_json::from_str::<serde_json::Value>(&s) {
                if let Some(inp) = cj.get("input") {
                    cell = inp.get("cell").and_then(|x| x.as_u64()).unwrap_or(16) as u32;
                    budget_cells = inp.get("budget_cells").and_then(|x| x.as_u64()).unwrap_or(256) as u32;
                }
            }
        }
        Ok(CharSpot { _env: env, sess, vocab, cell, budget_cells, dir: dir.to_path_buf() })
    }

    /// Spot and read the characters inside `b`, returning the text and one `CharGuess`
    /// (with its 2D page bounding box `bbox`) per character in reading order.
    pub fn recognize(&mut self, img: &RgbImage, b: &BBox, vertical: bool) -> Result<(String, Vec<CharGuess>)> {
        let b = b.clamp(img.width() as f32, img.height() as f32);
        if img.width() < 2 || img.height() < 2 {
            return Ok((String::new(), vec![]));
        }
        let x0 = (b.x0.floor() as u32).min(img.width() - 2);
        let y0 = (b.y0.floor() as u32).min(img.height() - 2);
        let cw = (b.x1.ceil() as u32).saturating_sub(x0).clamp(2, img.width() - x0);
        let ch = (b.y1.ceil() as u32).saturating_sub(y0).clamp(2, img.height() - y0);
        let crop = imageops::crop_imm(img, x0, y0, cw, ch).to_image();

        let (s, hc, wc) = pad_grid(ch, cw, self.cell, self.budget_cells);
        let (pw, ph) = (wc * self.cell, hc * self.cell);
        let rw = ((cw as f32 * s).round() as u32).clamp(1, pw);
        let rh = ((ch as f32 * s).round() as u32).clamp(1, ph);
        let small = imageops::resize(&crop, rw, rh, imageops::FilterType::CatmullRom);

        // Pad remainder with median border colour
        let (mut br, mut bg, mut bb) = (vec![], vec![], vec![]);
        for x in 0..rw {
            for y in [0, rh - 1] {
                let p = small.get_pixel(x, y).0;
                br.push(p[0]);
                bg.push(p[1]);
                bb.push(p[2]);
            }
        }
        for y in 0..rh {
            for x in [0, rw - 1] {
                let p = small.get_pixel(x, y).0;
                br.push(p[0]);
                bg.push(p[1]);
                bb.push(p[2]);
            }
        }
        let pad_rgb = [median_u8(br) as f32, median_u8(bg) as f32, median_u8(bb) as f32];
        let plane = (pw * ph) as usize;
        let mut data = vec![0f32; 3 * plane];
        for c in 0..3 {
            data[c * plane..(c + 1) * plane].fill(pad_rgb[c]);
        }
        for y in 0..rh {
            for x in 0..rw {
                let p = small.get_pixel(x, y).0;
                let idx = (y * pw + x) as usize;
                data[idx] = p[0] as f32;
                data[plane + idx] = p[1] as f32;
                data[2 * plane + idx] = p[2] as f32;
            }
        }

        let t = Tensor::from_array(([1usize, 3, ph as usize, pw as usize], data)).map_err(|e| anyhow!("{e}"))?;
        let out = self.sess.run(ort::inputs![t]).map_err(|e| anyhow!("charspot: {e}"))?;
        if out.len() < 4 {
            return Err(anyhow!("unexpected charspot output count {}", out.len()));
        }
        let (_, boxes) = out[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let (_, scores) = out[1].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        let (_, ids) = out[2].try_extract_tensor::<i64>().map_err(|e| anyhow!("{e}"))?;
        let (_, order) = out[3].try_extract_tensor::<i64>().map_err(|e| anyhow!("{e}"))?;
        let (boxes, scores, ids, order) = (boxes.to_vec(), scores.to_vec(), ids.to_vec(), order.to_vec());
        drop(out);

        let n = scores.len().min(ids.len()).min(boxes.len() / 4);
        let sx = cw as f32 / rw as f32;
        let sy = ch as f32 / rh as f32;
        let (start, len) = if vertical { (b.y0, b.h().max(1.0)) } else { (b.x0, b.w().max(1.0)) };

        let mut chars = Vec::with_capacity(order.len());
        for &oi in &order {
            if oi < 0 || (oi as usize) >= n {
                continue;
            }
            let i = oi as usize;
            let cid = ids[i];
            if cid < 0 || (cid as usize) >= self.vocab.len() {
                continue;
            }
            let ch_str = self.vocab[cid as usize].clone();
            let bx0 = x0 as f32 + boxes[i * 4].clamp(0.0, rw as f32) * sx;
            let by0 = y0 as f32 + boxes[i * 4 + 1].clamp(0.0, rh as f32) * sy;
            let bx1 = x0 as f32 + boxes[i * 4 + 2].clamp(0.0, rw as f32) * sx;
            let by1 = y0 as f32 + boxes[i * 4 + 3].clamp(0.0, rh as f32) * sy;
            let cbox = BBox::new(bx0, by0, bx1, by1);
            let center = if vertical { cbox.cy() } else { cbox.cx() };
            let pos = ((center - start) / len).clamp(0.0, 1.0);
            chars.push(CharGuess {
                ch: ch_str,
                p: scores[i].clamp(0.0, 1.0),
                pos,
                alts: vec![],
                bbox: Some(cbox),
            });
        }
        let text: String = chars.iter().map(|c| c.ch.as_str()).collect();
        Ok((text, chars))
    }
}

/// Attach CharSpot's 2D character boxes (and any alternative character guesses) to a line
/// read by PP-OCRv6.
pub fn attach_charspot_boxes(pp_chars: &mut [CharGuess], cs_chars: &[CharGuess]) {
    if pp_chars.is_empty() || cs_chars.is_empty() {
        return;
    }
    if pp_chars.len() == cs_chars.len() {
        for (p, c) in pp_chars.iter_mut().zip(cs_chars.iter()) {
            p.bbox = c.bbox;
            p.pos = c.pos;
            if c.ch != p.ch && !c.ch.trim().is_empty() && p.alts.iter().all(|(a, _)| a != &c.ch) {
                p.alts.insert(0, (c.ch.clone(), c.p));
            }
        }
        return;
    }
    // When character counts differ slightly, match each PP-OCR character to its nearest
    // CharSpot character along the line if within half a character step.
    let tol = (0.75 / pp_chars.len().max(cs_chars.len()) as f32).max(0.04);
    let mut used = vec![false; cs_chars.len()];
    for p in pp_chars.iter_mut() {
        if let Some((best_i, best_d)) = cs_chars
            .iter()
            .enumerate()
            .filter(|(i, _)| !used[*i])
            .map(|(i, c)| (i, (c.pos - p.pos).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            if best_d <= tol {
                used[best_i] = true;
                let c = &cs_chars[best_i];
                p.bbox = c.bbox;
                p.pos = c.pos;
                if c.ch != p.ch && !c.ch.trim().is_empty() && p.alts.iter().all(|(a, _)| a != &c.ch) {
                    p.alts.insert(0, (c.ch.clone(), c.p));
                }
            }
        }
    }
}

pub struct Comp {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    pub count: usize,
    pixels: Vec<u32>,
}

impl Comp {
    fn sum_over(&self, map: &[f32], _w: usize) -> f32 {
        self.pixels.iter().map(|&i| map[i as usize]).sum()
    }
}

/// 8-connected components of the cells where `on` is true.
pub fn components(w: usize, h: usize, on: impl Fn(usize) -> bool) -> Vec<Comp> {
    let mut seen = vec![false; w * h];
    let mut out = vec![];
    let mut stack = vec![];
    for start in 0..w * h {
        if seen[start] || !on(start) {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut c = Comp { x0: usize::MAX, y0: usize::MAX, x1: 0, y1: 0, count: 0, pixels: vec![] };
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            c.x0 = c.x0.min(x);
            c.x1 = c.x1.max(x);
            c.y0 = c.y0.min(y);
            c.y1 = c.y1.max(y);
            c.count += 1;
            c.pixels.push(i as u32);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if !seen[j] && on(j) {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        out.push(c);
    }
    out
}

// ---------------------------------------------------------------- reading order and ruby

/// Sort lines in reading order: vertical books right to left, column by column, top to
/// bottom inside a column; horizontal ones row by row. The book's text comes first; furigana
/// next; page numbers, running headers and ignored boxes last, each in their own order, so a
/// header lying across several columns can't pull them together.
pub fn reading_order(lines: &mut [Line], vertical_book: bool) {
    let rank = |l: &Line| if l.kind.in_book() { 0 } else if l.kind == LineKind::Ruby { 1 } else { 2 };
    let mut out: Vec<Line> = Vec::with_capacity(lines.len());
    for r in 0..3 {
        let mut part: Vec<Line> = lines.iter().filter(|l| rank(l) == r).cloned().collect();
        order_columns(&mut part, vertical_book);
        out.extend(part);
    }
    lines.clone_from_slice(&out);
}

fn order_columns(lines: &mut [Line], vertical_book: bool) {
    // Group lines into columns (rows for horizontal books) that overlap across, then read
    // the columns right to left and each column top to bottom. Every sort below compares
    // plain numbers, so it is always a consistent order (a mixed comparison is not, and
    // Rust stops the program when a sort finds that out).
    let across = |b: &BBox| if vertical_book { (b.x0, b.x1) } else { (b.y0, b.y1) };
    let along = |b: &BBox| if vertical_book { b.y0 } else { b.x0 };
    // a box much wider across than a line (a title set sideways, a caption) stands alone
    // instead of joining the columns it lies over
    let mut widths: Vec<f32> = lines.iter().map(|l| across(&l.bbox).1 - across(&l.bbox).0).collect();
    widths.sort_by(|a, b| a.total_cmp(b));
    let usual = widths.get(widths.len() / 2).copied().unwrap_or(0.0).max(1.0);
    let big = |b: &BBox| lines.len() >= 3 && across(b).1 - across(b).0 > usual * 2.2;
    let mut idx: Vec<usize> = (0..lines.len()).collect();
    idx.sort_by(|&a, &b| {
        let (ca, cb) = (across(&lines[a].bbox), across(&lines[b].bbox));
        let (ma, mb) = ((ca.0 + ca.1) / 2.0, (cb.0 + cb.1) / 2.0);
        if vertical_book { mb.total_cmp(&ma) } else { ma.total_cmp(&mb) }
    });
    // (low, high, members, stands alone) per group
    let mut groups: Vec<(f32, f32, Vec<usize>, bool)> = vec![];
    for i in idx {
        let (lo, hi) = across(&lines[i].bbox);
        let w = (hi - lo).max(1.0);
        let alone = big(&lines[i].bbox);
        let hit = if alone {
            None
        } else {
            groups.iter().position(|g| {
                let ov = hi.min(g.1) - lo.max(g.0);
                !g.3 && ov > 0.5 * w.min((g.1 - g.0).max(1.0))
            })
        };
        match hit {
            Some(g) => {
                groups[g].0 = groups[g].0.min(lo);
                groups[g].1 = groups[g].1.max(hi);
                groups[g].2.push(i);
            }
            None => groups.push((lo, hi, vec![i], alone)),
        }
    }
    // a lone wide box is read where its start lies (its right edge in vertical text)
    let key = |g: &(f32, f32, Vec<usize>, bool)| if g.3 { if vertical_book { g.1 } else { g.0 } } else { (g.0 + g.1) / 2.0 };
    groups.sort_by(|a, b| {
        let (ma, mb) = (key(a), key(b));
        if vertical_book { mb.total_cmp(&ma) } else { ma.total_cmp(&mb) }
    });
    let mut order: Vec<usize> = vec![];
    for (_, _, mut m, _) in groups {
        m.sort_by(|&a, &b| along(&lines[a].bbox).total_cmp(&along(&lines[b].bbox)));
        order.extend(m);
    }
    let sorted: Vec<Line> = order.iter().map(|&i| lines[i].clone()).collect();
    lines.clone_from_slice(&sorted);
}

fn median(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// The usual start coordinate (top in vertical writing, left in horizontal writing)
/// of body lines on a page.
fn column_top(lines: &[Line], med: f32) -> Option<f32> {
    let mut starts: Vec<f32> = lines
        .iter()
        .filter(|l| l.kind == LineKind::Body && l.length_along() >= 3.0 * med)
        .map(|l| if l.vertical { l.bbox.y0 } else { l.bbox.x0 })
        .collect();
    if starts.is_empty() {
        starts = lines
            .iter()
            .filter(|l| l.kind == LineKind::Body)
            .map(|l| if l.vertical { l.bbox.y0 } else { l.bbox.x0 })
            .collect();
    }
    if starts.is_empty() {
        return None;
    }
    starts.sort_by(|a, b| a.total_cmp(b));
    Some(starts[starts.len() / 3].min(starts[0] + med * 0.35))
}

/// The line a furigana line reads: beside it (right of a vertical line, above a horizontal one).
pub fn ruby_parent(lines: &[Line], r: usize, med: f32) -> Option<usize> {
    let rl = &lines[r];
    let mut best: Option<(usize, f32)> = None;
    for (i, l) in lines.iter().enumerate() {
        if i == r || matches!(l.kind, LineKind::Ruby | LineKind::Ignore | LineKind::PageNumber | LineKind::RunningHead) || l.thickness() < 0.70 * med {
            continue;
        }
        // A short 1-2 character ruby box may have a nearly-square bbox, so allow it to pair
        // with a line of the page's orientation when it is small.
        let small_box = rl.bbox.w().max(rl.bbox.h()) <= 2.4 * med;
        if l.vertical != rl.vertical && !small_box {
            continue;
        }
        let ref_t = l.thickness().max(med);
        let (gap, center_d, along_ov) = if l.vertical {
            (
                rl.bbox.x0 - l.bbox.x1,
                rl.bbox.cx() - l.bbox.cx(),
                rl.bbox.overlap_y(&l.bbox) / rl.bbox.h().max(1.0),
            )
        } else {
            (
                l.bbox.y0 - rl.bbox.y1,
                l.bbox.cy() - rl.bbox.cy(),
                rl.bbox.overlap_x(&l.bbox) / rl.bbox.w().max(1.0),
            )
        };
        if gap > -0.50 * ref_t && gap < 0.60 * ref_t && center_d > 0.22 * ref_t && center_d < 1.35 * ref_t && along_ov > 0.5 {
            // Make sure no other body column sits between `l` and `rl`
            let blocked = lines.iter().enumerate().any(|(k, other)| {
                if k == i || k == r || matches!(other.kind, LineKind::Ruby | LineKind::Ignore) || other.length_along() < 2.5 * med {
                    return false;
                }
                if l.vertical {
                    other.bbox.cx() > l.bbox.cx() + 0.1 * ref_t
                        && other.bbox.cx() < rl.bbox.cx() - 0.1 * ref_t
                        && rl.bbox.overlap_y(&other.bbox) > 0.3 * rl.bbox.h()
                } else {
                    other.bbox.cy() < l.bbox.cy() - 0.1 * ref_t
                        && other.bbox.cy() > rl.bbox.cy() + 0.1 * ref_t
                        && rl.bbox.overlap_x(&other.bbox) > 0.3 * rl.bbox.w()
                }
            });
            if blocked {
                continue;
            }
            let d = gap.abs();
            if best.map_or(true, |(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Whether box `r` sitting beside `parent_idx` should be inferred as furigana (ruby)
/// because it sits next to the line and does not start at the top.
pub fn is_ruby_not_at_top(lines: &[Line], r: usize, parent_idx: usize, med: f32, col_top: Option<f32>) -> bool {
    let rl = &lines[r];
    let pl = &lines[parent_idx];
    let ref_t = pl.thickness().max(med);
    let r_thick = if pl.vertical { rl.bbox.w() } else { rl.bbox.h() };
    // Even if widened to uniform body thickness or unclipped, a ruby box is not wider than a body line
    if r_thick > 1.15 * ref_t {
        return false;
    }
    let (r_start, r_end, r_len) = if pl.vertical {
        (rl.bbox.y0, rl.bbox.y1, rl.bbox.h())
    } else {
        (rl.bbox.x0, rl.bbox.x1, rl.bbox.w())
    };
    let (p_start, p_end, p_len) = if pl.vertical {
        (pl.bbox.y0, pl.bbox.y1, pl.bbox.h())
    } else {
        (pl.bbox.x0, pl.bbox.x1, pl.bbox.w())
    };
    // The parent line must be a multi-character line and longer than this box
    if p_len < 2.2 * ref_t || r_len >= 0.78 * p_len || r_end > p_end + 0.6 * ref_t {
        return false;
    }
    // Check that it does not start at the top:
    // either it starts noticeably below the top of its adjacent line `pl`,
    // or `pl` itself is indented/lowered and `rl` starts below the page's column top
    // while ending well before the bottom of `pl`.
    let below_parent_top = r_start - p_start >= 0.50 * ref_t;
    let below_col_top = col_top.is_some_and(|top| r_start - top >= 0.80 * ref_t && r_end + 1.5 * ref_t < p_end);
    if !below_parent_top && !below_col_top {
        return false;
    }
    // Make sure `rl` is not the lower half of a split body column that has an upper body segment at the top
    let split_body_column = lines.iter().enumerate().any(|(k, other)| {
        if k == r || k == parent_idx || matches!(other.kind, LineKind::Ruby | LineKind::Ignore) {
            return false;
        }
        if other.length_along() < 2.5 * ref_t {
            return false;
        }
        if pl.vertical {
            let same_col = rl.bbox.overlap_x(&other.bbox) > 0.45 * rl.bbox.w().min(other.bbox.w()).max(1.0);
            same_col && other.bbox.y0 < r_start - 0.5 * ref_t
        } else {
            let same_row = rl.bbox.overlap_y(&other.bbox) > 0.45 * rl.bbox.h().min(other.bbox.h()).max(1.0);
            same_row && other.bbox.x0 < r_start - 0.5 * ref_t
        }
    });
    !split_body_column
}

/// The usual thickness of body lines: measured on long lines, which furigana never are.
pub fn body_thickness(lines: &[Line]) -> f32 {
    let long: Vec<f32> = lines.iter().filter(|l| l.kind == LineKind::Body && l.length_along() >= 4.0 * l.thickness()).map(|l| l.thickness()).collect();
    if long.is_empty() {
        median(lines.iter().filter(|l| l.kind == LineKind::Body).map(|l| l.thickness()).collect())
    } else {
        median(long)
    }
}

/// Mark lines lying beside a body line as furigana (either because they are thinner than
/// `ratio * med`, or—when `infer_not_at_top` is true—because they sit next to a line and
/// do not start at the top), and join furigana the detector cut into pieces.
/// Returns the number of boxes newly marked as furigana.
pub fn classify_ruby(lines: &mut Vec<Line>, ratio: f32, infer_not_at_top: bool) -> usize {
    let med = body_thickness(lines);
    if med <= 0.0 {
        return 0;
    }
    let col_top = column_top(lines, med);
    let ruby: Vec<(usize, bool)> = (0..lines.len())
        .filter_map(|i| {
            if lines[i].kind != LineKind::Body {
                return None;
            }
            let p = ruby_parent(lines, i, med)?;
            let parent_vert = lines[p].vertical;
            let thick = if parent_vert { lines[i].bbox.w() } else { lines[i].bbox.h() };
            let by_thin = thick < ratio * med;
            let by_offset = infer_not_at_top && is_ruby_not_at_top(lines, i, p, med, col_top);
            if by_thin || by_offset {
                Some((i, parent_vert))
            } else {
                None
            }
        })
        .collect();
    let newly_marked = ruby.len();
    for (i, parent_vert) in ruby {
        lines[i].kind = LineKind::Ruby;
        lines[i].vertical = parent_vert;
    }
    // join pieces lying end to end in the same furigana column
    loop {
        let mut joined = false;
        'outer: for a in 0..lines.len() {
            if lines[a].kind != LineKind::Ruby {
                continue;
            }
            for b in 0..lines.len() {
                if a == b || lines[b].kind != LineKind::Ruby || lines[a].vertical != lines[b].vertical {
                    continue;
                }
                let (la, lb) = (&lines[a], &lines[b]);
                let t = la.thickness().max(lb.thickness()).min(med * 0.65);
                let (across, gap) = if la.vertical {
                    (la.bbox.overlap_x(&lb.bbox) / la.bbox.w().min(lb.bbox.w()).max(1.0), lb.bbox.y0 - la.bbox.y1)
                } else {
                    (la.bbox.overlap_y(&lb.bbox) / la.bbox.h().min(lb.bbox.h()).max(1.0), lb.bbox.x0 - la.bbox.x1)
                };
                if across > 0.3 && gap > -t && gap < 1.2 * t {
                    let u = la.bbox.union(&lb.bbox);
                    lines[a].bbox = u;
                    lines.remove(b);
                    joined = true;
                    break 'outer;
                }
            }
        }
        if !joined {
            break;
        }
    }
    newly_marked
}

/// One furigana (ruby) box and the parent line / kanji span it links to.
#[derive(Clone, Debug, PartialEq)]
pub struct RubyLinkDetail {
    pub ruby_id: u64,
    pub ruby_bbox: BBox,
    pub parent_id: u64,
    pub parent_bbox: BBox,
    pub target_bbox: BBox,
    /// Visible-character span on the parent line (`usize::MAX` when no kanji span fits).
    pub base_start: usize,
    pub base_end: usize,
    pub base_text: String,
    pub reading_text: String,
    pub newly_inferred: bool,
    pub newly_linked: bool,
}

/// Put the reading of each furigana line into its parent line as ruby notation, over the
/// kanji it sits beside, and return `(newly_linked_count, details_for_all_ruby_boxes)`.
/// When `apply_text` is false, computes the preview details without modifying `lines[p].text`.
pub fn attach_ruby_with_details(
    lines: &mut [Line],
    prev_ruby_ids: &std::collections::HashSet<u64>,
    apply_text: bool,
) -> (usize, Vec<RubyLinkDetail>) {
    let med = body_thickness(lines);
    let mut per_parent: std::collections::HashMap<usize, Vec<(usize, usize, usize, String, BBox)>> = Default::default();
    let mut details: Vec<RubyLinkDetail> = Vec::new();

    for r in 0..lines.len() {
        if lines[r].kind != LineKind::Ruby {
            continue;
        }
        let rl = &lines[r];
        let newly_inferred = !prev_ruby_ids.contains(&rl.id);
        let reading: String = rl.text.chars().filter(|c| !c.is_whitespace()).collect();
        let Some(p) = ruby_parent(lines, r, med) else {
            details.push(RubyLinkDetail {
                ruby_id: rl.id,
                ruby_bbox: rl.bbox,
                parent_id: 0,
                parent_bbox: rl.bbox,
                target_bbox: rl.bbox,
                base_start: usize::MAX,
                base_end: usize::MAX,
                base_text: String::new(),
                reading_text: reading,
                newly_inferred,
                newly_linked: false,
            });
            continue;
        };
        let pl = &lines[p];
        let default_target = if pl.vertical {
            BBox::new(pl.bbox.x0, rl.bbox.y0.clamp(pl.bbox.y0, pl.bbox.y1), pl.bbox.x1, rl.bbox.y1.clamp(pl.bbox.y0, pl.bbox.y1))
        } else {
            BBox::new(rl.bbox.x0.clamp(pl.bbox.x0, pl.bbox.x1), pl.bbox.y0, rl.bbox.x1.clamp(pl.bbox.x0, pl.bbox.x1), pl.bbox.y1)
        };
        let plain: Vec<char> = plain_text(&pl.text).chars().collect();
        if plain.is_empty() || reading.is_empty() {
            details.push(RubyLinkDetail {
                ruby_id: rl.id,
                ruby_bbox: rl.bbox,
                parent_id: pl.id,
                parent_bbox: pl.bbox,
                target_bbox: default_target,
                base_start: usize::MAX,
                base_end: usize::MAX,
                base_text: String::new(),
                reading_text: reading,
                newly_inferred,
                newly_linked: false,
            });
            continue;
        }
        let n = plain.len();
        let (start, len) = if pl.vertical { (pl.bbox.y0, pl.bbox.h()) } else { (pl.bbox.x0, pl.bbox.w()) };
        let slots = pl.review_slots().filter(|s| s.len() == n);
        let use_pos = slots.is_some();
        let centre = |k: usize| -> f32 {
            match &slots {
                Some(s) => match s[k].bbox {
                    Some(cb) => {
                        if pl.vertical {
                            cb.cy()
                        } else {
                            cb.cx()
                        }
                    }
                    None => start + len * s[k].pos,
                },
                None => start + len * (k as f32 + 0.5) / n as f32,
            }
        };
        let (ra, rb) = if pl.vertical { (rl.bbox.y0, rl.bbox.y1) } else { (rl.bbox.x0, rl.bbox.x1) };
        let pitch = len / n as f32;
        let mut idx: Vec<usize> = (0..n).filter(|&k| centre(k) >= ra - 0.15 * pitch && centre(k) <= rb + 0.15 * pitch).collect();
        if idx.is_empty() {
            let mid = (ra + rb) * 0.5;
            idx = vec![(0..n).min_by(|&a, &b| (centre(a) - mid).abs().total_cmp(&(centre(b) - mid).abs())).unwrap()];
        }
        // keep the kanji: furigana reads kanji, and the edges often catch a kana
        let (mut a, mut b) = (idx[0], *idx.last().unwrap() + 1);
        while a < b && !crate::model::is_kanji(plain[a]) {
            a += 1;
        }
        while b > a && !crate::model::is_kanji(plain[b - 1]) {
            b -= 1;
        }
        if a >= b {
            details.push(RubyLinkDetail {
                ruby_id: rl.id,
                ruby_bbox: rl.bbox,
                parent_id: pl.id,
                parent_bbox: pl.bbox,
                target_bbox: default_target,
                base_start: usize::MAX,
                base_end: usize::MAX,
                base_text: String::new(),
                reading_text: reading,
                newly_inferred,
                newly_linked: false,
            });
            continue;
        }
        let target_bbox = if use_pos {
            (a..b)
                .filter_map(|k| slots.as_ref().and_then(|s| s.get(k)).and_then(|c| c.bbox))
                .reduce(|u, cb| u.union(&cb))
                .unwrap_or(default_target)
        } else if pl.vertical {
            BBox::new(pl.bbox.x0, start + (a as f32 / n as f32) * len, pl.bbox.x1, start + (b as f32 / n as f32) * len)
        } else {
            BBox::new(start + (a as f32 / n as f32) * len, pl.bbox.y0, start + (b as f32 / n as f32) * len, pl.bbox.y1)
        };
        per_parent.entry(p).or_default().push((r, a, b, reading, target_bbox));
    }

    let mut placed = 0;
    for (p, mut groups) in per_parent {
        groups.sort_by_key(|g| g.1);
        let plain: Vec<char> = plain_text(&lines[p].text).chars().collect();
        let mut ann = crate::model::Annotated::parse(&lines[p].text);
        let mut changed = false;
        for (r, a, b, reading, target_bbox) in groups {
            let base_text: String = plain.get(a..b).map(|s| s.iter().collect()).unwrap_or_default();
            let newly_inferred = !prev_ruby_ids.contains(&lines[r].id);
            let can_place = ann.ruby.iter().all(|(ea, eb, _)| b <= *ea || a >= *eb);
            if can_place {
                ann.ruby.push((a, b, reading.clone()));
                placed += 1;
                changed = true;
            }
            details.push(RubyLinkDetail {
                ruby_id: lines[r].id,
                ruby_bbox: lines[r].bbox,
                parent_id: lines[p].id,
                parent_bbox: lines[p].bbox,
                target_bbox,
                base_start: a,
                base_end: b,
                base_text,
                reading_text: reading,
                newly_inferred,
                newly_linked: can_place,
            });
        }
        if changed && apply_text {
            ann.ruby.sort_by_key(|r| r.0);
            lines[p].text = ann.render();
        }
    }
    (placed, details)
}

/// Remove ruby groups that came from a furigana box, so a re-read can link that box again
/// from its new text and character measurements. Ruby without a matching box-backed span is
/// left alone: older projects did not record which groups were automatic, so geometry is the
/// available evidence. Call this before merging new OCR, then call `attach_ruby` afterwards.
pub fn detach_automatic_ruby(lines: &mut [Line]) -> usize {
    // Measure the box targets on plain text. This also makes old character measurements usable
    // when the existing ruby notation itself would otherwise hide their character slots.
    let mut probe = lines.to_vec();
    for l in probe.iter_mut() {
        let mut an = crate::model::Annotated::parse(&l.text);
        if !an.ruby.is_empty() {
            an.ruby.clear();
            l.text = an.render();
        }
    }
    let (_, details) = attach_ruby_with_details(&mut probe, &Default::default(), false);
    let mut spans_by_parent: std::collections::HashMap<u64, Vec<(usize, usize)>> = Default::default();
    for d in details {
        if d.parent_id != 0 && d.base_start != usize::MAX && d.base_start < d.base_end {
            spans_by_parent.entry(d.parent_id).or_default().push((d.base_start, d.base_end));
        }
    }

    let mut removed = 0;
    for l in lines.iter_mut() {
        let Some(spans) = spans_by_parent.get(&l.id) else { continue };
        let mut an = crate::model::Annotated::parse(&l.text);
        let old_len = an.ruby.len();
        let removed_starts: Vec<usize> = an
            .ruby
            .iter()
            .filter(|(a, b, _)| spans.contains(&(*a, *b)))
            .map(|(a, _, _)| *a)
            .collect();
        an.ruby.retain(|(a, b, _)| !spans.contains(&(*a, *b)));
        removed += old_len - an.ruby.len();
        if !removed_starts.is_empty() {
            l.ruby_ok.retain(|(a, _)| !removed_starts.contains(a));
            l.text = an.render();
        }
    }
    removed
}

/// Prepare old ruby for a box re-read. The default refreshes box-backed automatic readings
/// and preserves unboxed manual ones. When `replace_all` is on, every reading and ruby check
/// mark is removed so all furigana can be linked again from the new OCR measurements.
pub fn detach_ruby_for_reread(lines: &mut [Line], replace_all: bool) -> usize {
    if !replace_all {
        return detach_automatic_ruby(lines);
    }
    let mut removed = 0;
    for l in lines.iter_mut() {
        let mut an = crate::model::Annotated::parse(&l.text);
        removed += an.ruby.len();
        if !an.ruby.is_empty() {
            an.ruby.clear();
            l.text = an.render();
        }
        l.ruby_ok.clear();
    }
    removed
}

/// Put the reading of each furigana line into its parent line as ruby notation, over the
/// kanji it sits beside. Returns how many were placed.
pub fn attach_ruby(lines: &mut [Line]) -> usize {
    attach_ruby_with_details(lines, &Default::default(), true).0
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_running_header_across_columns_does_not_mix_them() {
        use crate::model::*;
        // page 6 of the booklet: columns right to left, the header lying across three of them
        let col = |id: u64, x0: f32, y0: f32, y1: f32| {
            let mut l = Line::new(id, BBox::new(x0, y0, x0 + 38.0, y1), true);
            l.text = format!("{id}");
            l
        };
        let mut lines = vec![col(16, 637.0, 255.0, 1770.0), col(17, 574.0, 237.0, 1772.0), col(18, 455.0, 256.0, 638.0), col(19, 390.0, 256.0, 1770.0)];
        let mut head = Line::new(20, BBox::new(248.0, 118.0, 559.0, 146.0), false);
        head.kind = LineKind::RunningHead;
        lines.push(head);
        lines.push(col(21, 518.0, 237.0, 405.0));
        lines.push(col(22, 330.0, 244.0, 831.0));
        let mut furi = Line::new(30, BBox::new(612.0, 400.0, 626.0, 460.0), true);
        furi.kind = LineKind::Ruby;
        lines.push(furi);
        super::reading_order(&mut lines, true);
        let ids: Vec<u64> = lines.iter().map(|l| l.id).collect();
        assert_eq!(ids, vec![16, 17, 21, 18, 19, 22, 30, 20]);
    }

    #[test]
    fn models_load_twice_in_one_run() {
        let Some(dir) = super::find_ppocr("") else { return };
        drop(super::PpOcr::load(&dir).unwrap());
        super::PpOcr::load(&dir).unwrap();
    }

    #[test]
    fn boxes_on_the_page_edge_do_not_crash() {
        let Some(dir) = super::find_ppocr("") else { return };
        let mut e = super::PpOcr::load(&dir).unwrap();
        let img = crate::sample::sample_page(1);
        let (w, h) = (img.width() as f32, img.height() as f32);
        for b in [
            crate::model::BBox::new(w, 10.0, w, 200.0),
            crate::model::BBox::new(w - 1.0, h - 1.0, w, h),
            crate::model::BBox::new(0.0, 0.0, 0.0, 0.0),
            crate::model::BBox::new(w - 30.0, 0.0, w + 50.0, h + 50.0),
        ] {
            e.recognize(&img, &b).unwrap();
        }
    }

    #[test]
    fn charspot_spots_characters_and_boxes() {
        let Some(dir) = super::find_charspot("") else { return };
        let mut cs = super::CharSpot::load(&dir).unwrap();
        let img = crate::sample::sample_page(1);
        let pr = crate::sample::sample_project();
        for l in pr.pages[0].lines.iter().filter(|l| l.kind == crate::model::LineKind::Body).take(3) {
            let (text, chars) = cs.recognize(&img, &l.bbox, l.vertical).unwrap();
            eprintln!("CharSpot read: {text} ({} chars, expected {})", chars.len(), l.plain().chars().count());
            assert!(!chars.is_empty());
            assert!(chars.iter().all(|c| c.bbox.is_some()));
        }
    }

    #[test]
    fn infers_ruby_next_to_line_not_starting_at_top() {
        use crate::model::{BBox, Line, LineKind};
        // Parent body line (width 40, y = 200..1100) with one ruby already attached at the top
        let mut parent = Line::new(1, BBox::new(748.0, 246.0, 788.0, 1188.0), true);
        parent.text = "｜司書《ししょ》の老人は、眼鏡の奥で静かに微笑んでいる。".into();
        parent.ocr_text = "司書の老人は、眼鏡の奥で静かに微笑んでいる。".into();

        // Another full body line to the right (width 40, y = 200..1360)
        let col_right = Line::new(2, BBox::new(826.0, 200.0, 866.0, 1360.0), true);

        // A short body line at the end of a paragraph that DOES start at the top (y = 200..340)
        let short_top_col = Line::new(3, BBox::new(670.0, 200.0, 710.0, 340.0), true);

        // A ruby box ("めがね") next to `parent` that does NOT start at the top (y = 558..622),
        // even when its box width is 40 px (same thickness as a body line, so thickness < 0.7 * med is false)
        let mut wide_ruby = Line::new(4, BBox::new(782.0, 558.0, 822.0, 622.0), true);
        wide_ruby.text = "めがね".into();
        wide_ruby.ocr_text = "めがね".into();

        let mut lines = vec![parent, col_right, short_top_col, wide_ruby];

        // With `infer_not_at_top = false`, thickness alone (40 vs 40) does not mark `wide_ruby`
        assert_eq!(super::classify_ruby(&mut lines, 0.7, false), 0);
        assert_eq!(lines.iter().find(|l| l.id == 4).unwrap().kind, LineKind::Body);

        // With `infer_not_at_top = true`, `wide_ruby` is inferred as Ruby while `short_top_col` stays Body
        assert_eq!(super::classify_ruby(&mut lines, 0.7, true), 1);
        assert_eq!(lines.iter().find(|l| l.id == 4).unwrap().kind, LineKind::Ruby);
        assert_eq!(lines.iter().find(|l| l.id == 3).unwrap().kind, LineKind::Body);
        assert_eq!(lines.iter().find(|l| l.id == 2).unwrap().kind, LineKind::Body);

        // And `attach_ruby` links "めがね" onto "眼鏡" while keeping existing "｜司書《ししょ》"
        let placed = super::attach_ruby(&mut lines);
        assert_eq!(placed, 1);
        let p_text = &lines.iter().find(|l| l.id == 1).unwrap().text;
        assert_eq!(p_text, "｜司書《ししょ》の老人は、｜眼鏡《めがね》の奥で静かに微笑んでいる。");
    }

    #[test]
    fn reread_can_preserve_or_replace_all_ruby() {
        use crate::model::{BBox, CharGuess, Line, LineKind};
        let plain = "漢字と手動";
        let chars: Vec<char> = plain.chars().collect();
        let mut parent = Line::new(1, BBox::new(100.0, 0.0, 140.0, 200.0), true);
        parent.text = "｜漢字《ふるい》と｜手動《てどう》".into();
        parent.ocr_text = plain.into();
        parent.chars = chars
            .iter()
            .enumerate()
            .map(|(k, c)| CharGuess {
                ch: c.to_string(),
                p: 0.9,
                pos: (k as f32 + 0.5) / chars.len() as f32,
                alts: vec![],
                bbox: Some(BBox::new(105.0, k as f32 * 40.0 + 5.0, 135.0, k as f32 * 40.0 + 35.0)),
            })
            .collect();
        parent.ruby_ok = vec![(0, "ふるい".into()), (3, "てどう".into())];

        let mut ruby = Line::new(2, BBox::new(142.0, 0.0, 160.0, 80.0), true);
        ruby.kind = LineKind::Ruby;
        ruby.text = "かんじ".into();
        ruby.ocr_text = "かんじ".into();
        let mut lines = vec![parent, ruby];

        assert_eq!(super::detach_ruby_for_reread(&mut lines, false), 1);
        assert_eq!(lines[0].text, "漢字と｜手動《てどう》");
        assert_eq!(lines[0].ruby_ok, vec![(3, "てどう".into())]);
        assert_eq!(super::attach_ruby(&mut lines), 1);
        assert_eq!(lines[0].text, "｜漢字《かんじ》と｜手動《てどう》");

        // The explicit full-replacement option includes the hand-entered group and all check marks.
        assert_eq!(super::detach_ruby_for_reread(&mut lines, true), 2);
        assert_eq!(lines[0].text, "漢字と手動");
        assert!(lines[0].ruby_ok.is_empty());
        assert_eq!(super::attach_ruby(&mut lines), 1);
        assert_eq!(lines[0].text, "｜漢字《かんじ》と手動");
    }
}
