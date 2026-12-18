#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Utsushi (写し): transcribe scanned Japanese books. Open scans (PDF, ZIP, pictures incl.
//! AVIF and JPEG XL), read them with PP-OCRv6 manga and Muscgab's CharSpot, check and correct
//! each line beside its picture, add ruby, and export a publisher-style EPUB 3.

mod app;
mod bookviews;
mod editor;
mod epub;
mod layout;
mod model;
mod ocr;
mod sample;
mod sources;
mod structure;
mod tools;
mod auto;
mod monoruby;
mod dict;
mod keys;
mod textmenu;
mod select;
mod jxl;
mod inkruby;
mod metadata;
mod workflow;
mod skew;
mod checkview;
mod views;
mod vtext;
mod worker;
mod shortcuts;
mod paths;
mod pictures;
mod profiles;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    // The Windows release opens no console window; when started from one with options
    // (--export, --read…), print there.
    #[cfg(all(windows, not(debug_assertions)))]
    {
        extern "system" {
            fn AttachConsole(process: u32) -> i32;
        }
        if std::env::args().len() > 1 {
            unsafe {
                AttachConsole(u32::MAX);
            }
        }
    }
    let mut screenshot = None;
    let mut open = vec![];
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => screenshot = args.next().map(PathBuf::from),
            "--view" => std::env::set_var("UTSUSHI_VIEW", args.next().unwrap_or_default()),
            "--read" => {
                // read one picture or scan from the command line and print the lines
                let p = PathBuf::from(args.next().unwrap_or_default());
                std::process::exit(cli_read(&p));
            }
            "--sample-epub" => {
                // write the sample book as an EPUB (and its text), to check the export
                let out = PathBuf::from(args.next().unwrap_or_else(|| "sample.epub".into()));
                let mut pr = sample::sample_project();
                // exercise the cover and picture pages too
                let mut cover = pr.pages[0].clone();
                cover.role = model::PageRole::Cover;
                cover.lines.clear();
                let mut pic = cover.clone();
                pic.role = model::PageRole::Illustration;
                pr.pages.insert(0, cover);
                pr.pages.push(pic);
                let book = structure::build(&pr);
                let load = |i: usize| sources::load_picture(&pr.pages[i], 300);
                let r = epub::write(&pr, &book, &out, &load, &|_| {});
                let _ = std::fs::write(out.with_extension("txt"), structure::to_aozora(&pr, &book));
                let _ = std::fs::write(out.with_extension("html"), epub::html(&pr, &book));
                match r {
                    Ok(w) => println!("{} chapters, {} pictures ({} kept from the scan without loss), {} bytes", w.chapters, w.pictures, w.jxl_transcoded, w.bytes),
                    Err(e) => eprintln!("{e:#}"),
                }
                std::process::exit(0);
            }
            "--find-details" => {
                // for testing: the book details found on a project's pages, beside what it has
                let prj = PathBuf::from(args.next().unwrap_or_default());
                match model::Project::load(&prj) {
                    Ok(pr) => {
                        for x in metadata::metadata_from_pages(&pr) {
                            println!("p.{:<3} {:<28} {}   (now: {})", x.page + 1, x.field.label(), x.value, x.field.current(&pr.info));
                        }
                        std::process::exit(0);
                    }
                    Err(e) => {
                        eprintln!("{e:#}");
                        std::process::exit(1);
                    }
                }
            }
            "--find-ruby" => {
                // for testing: each read page's measured angle, and the furigana Nearby ink
                // would add (ink outside every box); with a third argument, a picture of one page
                let prj = PathBuf::from(args.next().unwrap_or_default());
                let pick: Option<usize> = args.next().and_then(|s| s.parse().ok());
                let out = args.next().map(PathBuf::from);
                std::process::exit(cli_find_ruby(&prj, pick, out.as_deref()));
            }
            "--make-project" => {
                // read scans with the default settings and save them as a project (for testing)
                let out = PathBuf::from(args.next().unwrap_or_else(|| "project.json".into()));
                let scans: Vec<PathBuf> = args.by_ref().map(PathBuf::from).collect();
                std::process::exit(make_project(&out, &scans));
            }
            "--export" => {
                // guess page types, mark titles and write an EPUB from a project (for testing)
                let prj = PathBuf::from(args.next().unwrap_or_default());
                let out = PathBuf::from(args.next().unwrap_or_else(|| "book.epub".into()));
                let mut pr = match model::Project::load(&prj) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("{e:#}");
                        std::process::exit(1);
                    }
                };
                let resorted = pr.resort_auto_pages();
                println!("{resorted} page(s) sorted again");
                let changed = auto::guess_roles(&mut pr);
                let toc = auto::toc_entries(&pr);
                for i in 0..pr.pages.len() {
                    let others: Vec<model::Page> = pr.pages.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.clone()).collect();
                    let refs: Vec<&model::Page> = others.iter().collect();
                    auto::mark_page(&mut pr.pages[i], &toc, &refs);
                }
                println!("{changed} page type(s) guessed:");
                for (i, p) in pr.pages.iter().enumerate() {
                    println!("  {}: {:?} {:?}", i + 1, p.role, p.stats.map(|s| (s.ink, s.color)));
                }
                let book = structure::build(&pr);
                for c in &book.chapters {
                    println!("chapter 「{}」 {} blocks{}", c.title, c.blocks.len(), if c.afterword { " (afterword)" } else { "" });
                }
                let load = |i: usize| sources::load_picture(&pr.pages[i], 300);
                match epub::write(&pr, &book, &out, &load, &|_| {}) {
                    Ok(w) => println!("{} chapters, {} pictures ({} kept from the scan without loss), {} bytes", w.chapters, w.pictures, w.jxl_transcoded, w.bytes),
                    Err(e) => eprintln!("{e:#}"),
                }
                let _ = std::fs::write(out.with_extension("txt"), structure::to_aozora(&pr, &book));
                std::process::exit(0);
            }
            "--order" => {
                // print each page's reading order as the automatic sort gives it (read-only)
                let prj = PathBuf::from(args.next().unwrap_or_default());
                let pr = match model::Project::load(&prj) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("{e:#}");
                        std::process::exit(1);
                    }
                };
                for (i, p) in pr.pages.iter().enumerate().filter(|(_, p)| !p.lines.is_empty()) {
                    let mut lines = p.lines.clone();
                    ocr::reading_order(&mut lines, pr.page_vertical(p));
                    let ids: Vec<String> = lines
                        .iter()
                        .filter(|l| l.kind.in_book())
                        .map(|l| (p.lines.iter().position(|x| x.id == l.id).unwrap_or(0) + 1).to_string())
                        .collect();
                    println!("page {}: {}", i + 1, ids.join(" "));
                }
                std::process::exit(0);
            }
            "--write-sample" => {
                let p = PathBuf::from(args.next().unwrap_or_else(|| "sample.png".into()));
                let ok = sample::sample_page(1).save(&p).is_ok();
                std::process::exit(if ok { 0 } else { 1 });
            }
            "-h" | "--help" => {
                println!("Utsushi: transcribe scanned Japanese books into EPUB.\n\nUsage: utsushi [project.utsushi.json | scans…] [--screenshot out.png]\n       utsushi --read <picture>   (print what the OCR reads)");
                return Ok(());
            }
            other => open.push(PathBuf::from(other)),
        }
    }
    if screenshot.is_some() && std::env::var_os("DISPLAY").is_some() {
        // a screenshot run must not depend on the screen being shown: use X11 without vsync
        unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
    }
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Utsushi — book scan transcription")
            .with_inner_size([1366.0, 768.0])
            .with_min_inner_size([960.0, 540.0]),
        ..Default::default()
    };
    if screenshot.is_some() {
        options.glow_options.vsync = false;
        options.viewport = options.viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            options.viewport = options.viewport.with_window_level(eframe::egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    eframe::run_native("Utsushi", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, open)))))
}

fn make_project(out: &std::path::Path, scans: &[PathBuf]) -> i32 {
    // a project file is read again as it is (its pages may be split spreads)
    let mut pr = match scans.first().filter(|p| p.extension().is_some_and(|e| e == "json")) {
        Some(p) => match model::Project::load(p) {
            Ok(pr) => pr,
            Err(e) => {
                eprintln!("{e:#}");
                return 1;
            }
        },
        None => model::Project::default(),
    };
    if pr.pages.is_empty() {
        let (srcs, problems) = sources::import_paths(scans);
        for e in problems {
            eprintln!("{e}");
        }
        for s in srcs {
            let id = pr.new_id();
            pr.pages.push(model::Page::new(id, s));
        }
    }
    let cfg = worker::Config { settings: pr.detect.clone(), zones: vec![], vertical_book: true, model_dir: String::new(), charspot_dir: String::new(), pdf_dpi: 300, replace_all_ruby: false };
    let (mut engine, mut charspot) = (None, None);
    for i in 0..pr.pages.len() {
        let job = worker::Job { page_index: i, page_id: pr.pages[i].id, source: pr.pages[i].source.clone(), angle: pr.pages[i].angle, find_angle: pr.detect.auto_straighten && !pr.pages[i].angle_by_person, keep_boxes: None };
        match worker::read_page(&mut engine, &mut charspot, &job, &cfg, &|_| {}) {
            Ok((mut lines, size, _, stats, angle)) => {
                for l in lines.iter_mut() {
                    l.id = pr.new_id();
                }
                let v = model::lines_vertical(&lines);
                println!("page {}: {} lines, text runs {}", i + 1, lines.len(), match v { Some(true) => "vertically", Some(false) => "horizontally", None => "?" });
                for l in &lines {
                    println!("  [{:?} {} {:.0},{:.0} {:.0}x{:.0}] {}", l.kind, if l.vertical { "V" } else { "H" }, l.bbox.x0, l.bbox.y0, l.bbox.w(), l.bbox.h(), l.text);
                }
                let p = &mut pr.pages[i];
                p.lines = lines;
                p.size = Some(size);
                p.status = model::PageStatus::Read;
                p.stats = Some(stats);
                p.angle = angle;
            }
            Err(e) => eprintln!("page {}: {e:#}", i + 1),
        }
    }
    match pr.save(out) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e:#}");
            1
        }
    }
}

fn cli_read(p: &std::path::Path) -> i32 {
    let (srcs, problems) = sources::import_paths(&[p.to_path_buf()]);
    for e in problems {
        eprintln!("{e}");
    }
    let Some(src) = srcs.first() else { return 2 };
    let img = match sources::load_page(src, 300) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("{e:#}");
            return 2;
        }
    };
    let cfg = worker::Config {
        settings: model::DetectSettings::default(),
        zones: vec![],
        vertical_book: true,
        model_dir: String::new(),
        charspot_dir: String::new(),
        pdf_dpi: 300,
        replace_all_ruby: false,
    };
    let mut engine = None;
    let t = std::time::Instant::now();
    let mut lines = match worker::find_lines(&mut engine, &img, &cfg, 0) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e:#}");
            return 1;
        }
    };
    let Some(e) = engine.as_mut() else { return 1 };
    for l in lines.iter_mut().filter(|l| l.kind != model::LineKind::Ignore) {
        if let Ok((t, c)) = e.recognize(&img, &l.bbox) {
            l.text = t.clone();
            l.ocr_text = t;
            l.chars = c;
        }
    }
    let n = ocr::attach_ruby(&mut lines);
    ocr::reading_order(&mut lines, true);
    println!("{}x{} page, {} lines, {} ruby placed, {:.1}s", img.width(), img.height(), lines.len(), n, t.elapsed().as_secs_f32());
    for l in &lines {
        println!("[{:?} {:.0},{:.0} {:.0}x{:.0} min {:.2}] {}", l.kind, l.bbox.x0, l.bbox.y0, l.bbox.w(), l.bbox.h(), l.min_conf(), l.text);
    }
    0
}

/// Print, for each read page of a project, its measured angle and the furigana boxes that
/// "Nearby ink" would propose. With `out`, draw page `pick` (1-based) with the proposals.
fn cli_find_ruby(prj: &std::path::Path, pick: Option<usize>, out: Option<&std::path::Path>) -> i32 {
    let pr = match model::Project::load(prj) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e:#}");
            return 1;
        }
    };
    for (i, page) in pr.pages.iter().enumerate() {
        if pick.is_some_and(|n| n != i + 1) || page.lines.is_empty() {
            continue;
        }
        let Ok(raw) = sources::load_page(&page.source, 300) else { continue };
        let mut img = sources::load_page_turned(&page.source, 300, page.angle).unwrap_or(raw.clone());
        layout::apply_levels(&mut img, pr.detect.levels_black, pr.detect.levels_white);
        // UTSUSHI_DROP_RUBY=1: take the furigana boxes away first, to see how many come back
        let drop = std::env::var("UTSUSHI_DROP_RUBY").is_ok_and(|v| v == "1");
        let lines: Vec<model::Line> = page.lines.iter().filter(|l| !drop || l.kind != model::LineKind::Ruby).cloned().collect();
        let found = inkruby::find(&img, &lines, None);
        if drop {
            let old: Vec<&model::Line> = page.lines.iter().filter(|l| l.kind == model::LineKind::Ruby).collect();
            let back = old.iter().filter(|r| found.iter().any(|f| f.bbox.overlap_x(&r.bbox) * f.bbox.overlap_y(&r.bbox) > 0.5 * r.bbox.w() * r.bbox.h())).count();
            println!("  {back} of {} removed furigana boxes found again", old.len());
        }
        let angle = skew::estimate(&raw, pr.page_vertical(page));
        let ruby = page.lines.iter().filter(|l| l.kind == model::LineKind::Ruby).count();
        println!("page {}: angle now {:+.2}°, measured {:?}; {} furigana box(es) already; {} proposed", i + 1, page.angle, angle, ruby, found.len());
        for f in &found {
            println!("  [{:.0},{:.0} {:.0}x{:.0}] beside line {}{}", f.bbox.x0, f.bbox.y0, f.bbox.w(), f.bbox.h(), f.parent_id, if f.parent_trim.is_some() { " (line box trimmed)" } else { "" });
        }
        if let Some(out) = out {
            let mut pic = img.clone();
            let mut rect = |b: &model::BBox, c: [u8; 3]| {
                let (w, h) = (pic.width() as i32, pic.height() as i32);
                let (x0, y0, x1, y1) = (b.x0 as i32, b.y0 as i32, b.x1 as i32, b.y1 as i32);
                for t in 0..2 {
                    for x in x0..=x1 {
                        for y in [y0 + t, y1 - t] {
                            if x >= 0 && y >= 0 && x < w && y < h {
                                pic.put_pixel(x as u32, y as u32, image::Rgb(c));
                            }
                        }
                    }
                    for y in y0..=y1 {
                        for x in [x0 + t, x1 - t] {
                            if x >= 0 && y >= 0 && x < w && y < h {
                                pic.put_pixel(x as u32, y as u32, image::Rgb(c));
                            }
                        }
                    }
                }
            };
            for l in &lines {
                rect(&l.bbox, if l.kind == model::LineKind::Ruby { [0, 160, 0] } else { [60, 120, 255] });
            }
            for f in &found {
                rect(&f.bbox, [240, 40, 40]);
            }
            let _ = pic.save(out);
        }
    }
    0
}
