//! The background reader: loads pages, levels their black and white points, finds lines
//! (model or layout detector), reads them (PP-OCRv6 manga and/or Muscgab's CharSpot),
//! tightens and normalizes boxes, links furigana and sends the result back to the window.

use crate::model::*;
use crate::ocr::{self, CharSpot, PpOcr};
use anyhow::{anyhow, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Clone)]
pub struct Job {
    pub page_index: usize,
    pub page_id: u64,
    pub source: PageSource,
    /// The page's angle: the scan is turned by it before anything else.
    pub angle: f32,
    /// Measure the angle from the text first (a fresh read with automatic straightening).
    pub find_angle: bool,
    /// Re-read these boxes instead of finding new ones.
    pub keep_boxes: Option<Vec<Line>>,
}

#[derive(Clone)]
pub struct Config {
    pub settings: DetectSettings,
    pub zones: Vec<Zone>,
    pub vertical_book: bool,
    pub model_dir: String,
    pub charspot_dir: String,
    pub pdf_dpi: u32,
    /// On a box re-read, discard every old ruby annotation before linking fresh furigana.
    pub replace_all_ruby: bool,
}

pub enum Msg {
    Status(String),
    PageDone { page_id: u64, lines: Vec<Line>, size: (u32, u32), note: Option<String>, stats: PageStats, replace_all_ruby: bool, angle: f32 },
    PageFailed { page_id: u64, error: String },
    Finished { cancelled: bool, pages: usize, skipped: usize, kept_boxes: bool },
}

pub struct Worker {
    tx: Sender<(Vec<Job>, Config)>,
    pub rx: Receiver<Msg>,
    pub cancel: Arc<AtomicBool>,
    pub total: usize,
    pub done: usize,
    /// Pages sent to the reader and not answered yet.
    pub queued: usize,
    pub status: String,
}

impl Worker {
    pub fn start(ctx: eframe::egui::Context) -> Worker {
        let (tx, jrx) = channel::<(Vec<Job>, Config)>();
        let (mtx, rx) = channel::<Msg>();
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        std::thread::Builder::new()
            .name("reader".into())
            .spawn(move || {
                let mut engine: Option<PpOcr> = None;
                let mut charspot: Option<CharSpot> = None;
                while let Ok((jobs, cfg)) = jrx.recv() {
                    let batch = jobs.len();
                    let kept_boxes = jobs.iter().all(|j| j.keep_boxes.is_some());
                    let mut n = 0;
                    let mut cancelled = false;
                    for job in jobs {
                        if c2.load(Ordering::SeqCst) {
                            cancelled = true;
                            break;
                        }
                        let send = |m: Msg| {
                            let _ = mtx.send(m);
                            ctx.request_repaint();
                        };
                        send(Msg::Status(format!("Reading {}", job.source.describe())));
                        // a crash on one page must not stop the reader (it would wait forever)
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_page(&mut engine, &mut charspot, &job, &cfg, &send)));
                        match r {
                            Ok(Ok((lines, size, note, stats, angle))) => send(Msg::PageDone { page_id: job.page_id, lines, size, note, stats, replace_all_ruby: cfg.replace_all_ruby, angle }),
                            Ok(Err(e)) => send(Msg::PageFailed { page_id: job.page_id, error: format!("{e:#}") }),
                            Err(p) => {
                                let why = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                                engine = None;
                                charspot = None;
                                send(Msg::PageFailed { page_id: job.page_id, error: format!("the reader stopped on this page ({why}); it was skipped") });
                            }
                        }
                        n += 1;
                    }
                    c2.store(false, Ordering::SeqCst);
                    let _ = mtx.send(Msg::Finished { cancelled, pages: n, skipped: batch - n, kept_boxes });
                    ctx.request_repaint();
                }
            })
            .expect("reader thread");
        Worker { tx, rx, cancel, total: 0, done: 0, queued: 0, status: String::new() }
    }

    pub fn submit(&mut self, jobs: Vec<Job>, cfg: Config) {
        if jobs.is_empty() {
            return;
        }
        if self.queued == 0 {
            self.total = 0;
            self.done = 0;
        }
        self.total += jobs.len();
        self.queued += jobs.len();
        let _ = self.tx.send((jobs, cfg));
    }

    pub fn is_busy(&self) -> bool {
        self.queued > 0
    }
}

fn ensure_engine<'a>(engine: &'a mut Option<PpOcr>, cfg: &Config) -> Result<&'a mut PpOcr> {
    if engine.is_none() {
        let dir = ocr::find_ppocr(&cfg.model_dir).ok_or_else(|| anyhow!("The PP-OCRv6_manga model was not found. Download Kellenok/PP-OCRv6_manga from Hugging Face or set its folder in Settings."))?;
        *engine = Some(PpOcr::load(&dir)?);
    }
    Ok(engine.as_mut().unwrap())
}

fn ensure_charspot<'a>(charspot: &'a mut Option<CharSpot>, cfg: &Config) -> Result<&'a mut CharSpot> {
    if charspot.is_none() {
        let dir = ocr::find_charspot(&cfg.charspot_dir).ok_or_else(|| anyhow!("The manga-ocr-charspot-small model was not found. Download muscgab/manga-ocr-charspot-small from Hugging Face or set its folder in Settings."))?;
        *charspot = Some(CharSpot::load(&dir)?);
    }
    Ok(charspot.as_mut().unwrap())
}

pub fn find_lines(engine: &mut Option<PpOcr>, img: &image::RgbImage, cfg: &Config, page_index: usize) -> Result<Vec<Line>> {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let s = &cfg.settings;
    let mut lines = vec![];
    match s.detector {
        Detector::Model => {
            let e = ensure_engine(engine, cfg)?;
            let found = e.detect(img, s)?;
            // boxes clearly taller or wider than square say which way the page reads
            let page_dir = s.scan_dir.forced().unwrap_or_else(|| {
                let (mut v, mut h) = (0.0f32, 0.0f32);
                for (b, _) in &found {
                    if b.h() >= b.w() * 1.6 {
                        v += b.h();
                    } else if b.w() >= b.h() * 1.6 {
                        h += b.w();
                    }
                }
                if v > 0.0 || h > 0.0 {
                    v >= h
                } else {
                    cfg.vertical_book
                }
            });
            for (b, score) in found {
                let vertical = match s.scan_dir.forced() {
                    Some(v) => v,
                    None if b.h() >= b.w() * 1.25 => true,
                    None if b.w() >= b.h() * 1.25 => false,
                    None => page_dir,
                };
                let mut l = Line::new(0, b, vertical);
                l.score = score;
                lines.push(l);
            }
        }
        Detector::Layout => {
            let gray = image::DynamicImage::ImageRgb8(img.clone()).to_luma8();
            let areas: Vec<BBox> = {
                let z: Vec<BBox> = cfg.zones.iter().filter(|z| z.enabled && z.kind == ZoneKind::TextArea && z.pages.applies(page_index)).map(|z| BBox::new(z.rect.x0 * w, z.rect.y0 * h, z.rect.x1 * w, z.rect.y1 * h)).collect();
                if z.is_empty() {
                    vec![BBox::new(w * 0.03, h * 0.03, w * 0.97, h * 0.97)]
                } else {
                    z
                }
            };
            // headings, page numbers and headers live outside the text area: look there too
            let mut extra: Vec<BBox> = cfg.zones.iter().filter(|z| z.enabled && z.kind != ZoneKind::TextArea && z.kind != ZoneKind::Ignore && z.pages.applies(page_index)).map(|z| BBox::new(z.rect.x0 * w, z.rect.y0 * h, z.rect.x1 * w, z.rect.y1 * h)).collect();
            extra.retain(|e| !areas.iter().any(|a| a.overlap_x(e) * a.overlap_y(e) > 0.9 * e.w() * e.h()));
            for a in areas.iter() {
                let vertical = s.scan_dir.forced().or_else(|| crate::layout::guess_vertical(&gray, a, s.ink_offset)).unwrap_or(cfg.vertical_book);
                for f in crate::layout::detect(&gray, a, vertical, s) {
                    let mut l = Line::new(0, f.bbox, vertical);
                    if f.ruby {
                        l.kind = LineKind::Ruby;
                    }
                    l.score = 1.0;
                    lines.push(l);
                }
            }
            for a in extra.iter() {
                // short labels: read the whole zone as one line when it has ink
                let found = crate::layout::detect(&gray, a, a.h() > a.w(), s);
                if let Some(u) = found.iter().map(|f| f.bbox).reduce(|x, y| x.union(&y)) {
                    let mut l = Line::new(0, u, u.h() > u.w() * 1.5);
                    l.score = 1.0;
                    lines.push(l);
                }
            }
        }
    }
    apply_zones(&cfg.zones, s.drop_outside_text_area, page_index, &mut lines, w, h);
    if s.auto_ruby {
        ocr::classify_ruby(&mut lines, s.ruby_ratio, s.infer_ruby_not_at_top);
    }
    Ok(lines)
}

pub fn read_page(engine: &mut Option<PpOcr>, charspot: &mut Option<CharSpot>, job: &Job, cfg: &Config, send: &dyn Fn(Msg)) -> Result<(Vec<Line>, (u32, u32), Option<String>, PageStats, f32)> {
    let mut img = crate::sources::load_page(&job.source, cfg.pdf_dpi)?;
    let stats = crate::auto::page_stats(&img);
    // Apply black-point and white-point leveling before any detection or OCR
    crate::layout::apply_levels(&mut img, cfg.settings.levels_black, cfg.settings.levels_white);
    // Turn the page straight: by its angle, or by the tilt measured from its text
    let mut angle = job.angle;
    if job.find_angle && job.keep_boxes.is_none() {
        let vertical = cfg.settings.scan_dir.forced().unwrap_or(cfg.vertical_book);
        if let Some(a) = crate::skew::estimate(&img, vertical) {
            angle = a;
        }
    }
    if angle.abs() >= crate::skew::MIN_ANGLE {
        img = crate::skew::rotate(&img, angle);
    }
    let size = (img.width(), img.height());
    let (pw, ph) = (size.0 as f32, size.1 as f32);
    let is_fresh = job.keep_boxes.is_none();
    let mut lines = match &job.keep_boxes {
        Some(l) => l.clone(),
        None => find_lines(engine, &img, cfg, job.page_index)?,
    };
    if is_fresh {
        if cfg.settings.auto_ruby {
            ocr::classify_ruby(&mut lines, cfg.settings.ruby_ratio, cfg.settings.infer_ruby_not_at_top);
        }
        if cfg.settings.auto_tighten {
            crate::layout::tighten_page_lines(&img, &mut lines, cfg.settings.pad, None, false);
        }
        if cfg.settings.auto_ruby {
            ocr::classify_ruby(&mut lines, cfg.settings.ruby_ratio, cfg.settings.infer_ruby_not_at_top);
        }
        if cfg.settings.uniform_thickness && !cfg.settings.auto_tighten {
            crate::layout::normalize_line_thickness(&mut lines, pw, ph);
        }
    }
    let mut note = None;
    let todo: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].kind != LineKind::Ignore).collect();
    let use_cs_primary = cfg.settings.recognizer == Recognizer::CharSpot;
    let use_cs_boxes = cfg.settings.use_charspot_boxes || use_cs_primary;
    let mut cs_available = use_cs_boxes && ensure_charspot(charspot, cfg).is_ok();
    if use_cs_primary && !cs_available {
        note = Some("CharSpot model was not found; PP-OCRv6 was used instead.".into());
    }
    for (k, &i) in todo.iter().enumerate() {
        if k % 8 == 0 {
            send(Msg::Status(format!("Reading line {} of {} — {}", k + 1, todo.len(), job.source.describe())));
        }
        let is_ruby = lines[i].kind == LineKind::Ruby;
        if use_cs_primary && cs_available && !is_ruby {
            let cs = ensure_charspot(charspot, cfg)?;
            let (t, chars) = cs.recognize(&img, &lines[i].bbox, lines[i].vertical)?;
            if !t.is_empty() || ensure_engine(engine, cfg).is_err() {
                lines[i].ocr_text = t.clone();
                lines[i].text = t;
                lines[i].chars = chars;
                lines[i].verified = false;
                continue;
            }
        }
        let e = ensure_engine(engine, cfg)?;
        let (t, mut chars) = e.recognize(&img, &lines[i].bbox)?;
        if cs_available && !is_ruby {
            if let Ok(cs) = ensure_charspot(charspot, cfg) {
                if let Ok((_, cs_chars)) = cs.recognize(&img, &lines[i].bbox, lines[i].vertical) {
                    ocr::attach_charspot_boxes(&mut chars, &cs_chars);
                }
            } else {
                cs_available = false;
            }
        }
        lines[i].ocr_text = t.clone();
        lines[i].text = t;
        lines[i].chars = chars;
        lines[i].verified = false;
    }
    if is_fresh {
        if cfg.settings.auto_ruby {
            ocr::classify_ruby(&mut lines, cfg.settings.ruby_ratio, cfg.settings.infer_ruby_not_at_top);
        }
        if cfg.settings.uniform_thickness && !cfg.settings.auto_tighten {
            crate::layout::normalize_line_thickness(&mut lines, pw, ph);
        }
        if cfg.settings.auto_tighten {
            crate::layout::tighten_page_lines(&img, &mut lines, cfg.settings.pad, None, false);
            if cfg.settings.auto_ruby {
                ocr::classify_ruby(&mut lines, cfg.settings.ruby_ratio, cfg.settings.infer_ruby_not_at_top);
            }
        }
    }
    if cfg.settings.auto_ruby {
        ocr::attach_ruby(&mut lines);
    }
    let page_vertical = cfg.settings.scan_dir.forced().or_else(|| lines_vertical(&lines)).unwrap_or(cfg.vertical_book);
    ocr::reading_order(&mut lines, page_vertical);
    Ok((lines, size, note, stats, angle))
}
