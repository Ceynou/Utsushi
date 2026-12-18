# AGENTS.md

Notes for coding agents working on Utsushi. Read README.md first for what the app does.

## Stack

- Rust 2021, `eframe`/`egui` 0.37 (glow, x11 + wayland), `image` (incl. AVIF), `jxl-oxide`,
  `zip`, `ort` 2.0 rc (ONNX Runtime), `rfd`, `serde`/`serde_json`, `ab_glyph`, `rayon`.
- One binary, `utsushi`, entry `src/main.rs`. No async; background work runs on threads and
  reports through `std::sync::mpsc` channels polled each frame.

## Build and test

```sh
cargo build          # dev profile builds dependencies at opt-level 3
cargo test           # unit tests; some use the models in the Hugging Face cache when present
```

Never start anything that doesn't exit (no watchers). The app must keep these options working:

- `--screenshot out.png` — start without taking focus, draw ~120 frames, save the window, exit.
  Add `--view page|check|ruby|layout|book|cut|spread|palette|unsure|alts` to choose what is shown;
  `UTSUSHI_PAGE=n` picks the page when a project file is given.
- `--read picture` — print what the OCR reads.
- `--make-project out.json scans…|project.json` — read scans headless into a project.
- `--export project.json out.epub` — guess page types, mark titles, write EPUB + `.txt`.
- `--sample-epub out.epub` — the sample book as EPUB, `.txt` and `.html`.
- `--write-sample out.png` — the sample page picture.
- `--find-ruby project.json [page] [out.png]` — each page's measured angle and the furigana
  Nearby ink would add (`UTSUSHI_DROP_RUBY=1` removes existing furigana boxes first to measure
  recall). `--view inkruby` / `--view angle` / `--view edges` screenshot those features on the sample.
- `--find-details project.json` — book details (author, publisher, credits, date, ©) the
  metadata finder reads from the colophon, credits and profile pages. `--view workflow` shows the
  page workflow waiting at its first manual step. `--view boxpicture` shows a box replaced by a chosen
  picture file (`Line::picture_file`, exported by `epub::chosen_picture`).

- Release builds: `.github/workflows/release.yml` (tag `v*`): Windows without the `avif`
  feature (no dav1d), with Poppler bundled; Linux on ubuntu-24.04 with `install-linux.sh`.
- Run helper programs through `paths::command("pdftoppm")`, never `Command::new`, so bundled
  tools are found and Windows opens no console windows.
- PDF pages whose 300 dpi rendering would pass `sources::PDF_MAX_SIDE` are rendered at the size
  of their own scan (`pdf_render_cap`); other pages keep their size, so old projects still match.

Look at a screenshot after any UI change; the person's screen is 1366×768.

## Map of the code

| File | What lives there |
|---|---|
| `model.rs` | Project, Page, Line, BBox, kinds and page roles, settings structs, ruby notation (`Annotated`, `parse_ruby`) |
| `app.rs` | `App` state, settings, menus, page list, status bar, background job polling, windows |
| `views.rs` | Page view (canvas, boxes, cutting tool), key handling for lines and boxes, line geometry/layout |
| `checkview.rs` | Check view: line cards in each line's direction, ruby check cards |
| `editor.rs` | Right-hand line editor, ruby window |
| `bookviews.rs` | Layout view (zones, detector tuning) and Book view (preview, details, export) |
| `keys.rs` | Command palette, confidence list, unsure-line navigation, guess picker, global keys |
| `worker.rs` | Background reader: load, level, detect, recognise, tighten, link ruby |
| `ocr.rs` | PP-OCRv6 and CharSpot through ONNX Runtime, reading order, furigana ↔ line linking |
| `layout.rs` | Ink-profile line detector, levels, tightening, uniform thickness |
| `sources.rs` | Opening scans (pictures, ZIP, PDF via pdftoppm), `PageSource::Part` crops |
| `tools.rs` | Cutting boxes, page spreads split/join, furigana-position ruby split |
| `monoruby.rs` | Automatic per-kanji ruby split (dictionary, book readings, positions) |
| `dict.rs` | Yomitan dictionary loader (kanji_bank / term_bank in zips or folders) |
| `auto.rs` | Page-type guessing, page numbers / headers / titles, punctuation tidy |
| `structure.rs` | Lines → book: chapters, paragraphs, spoken lines, placement, punctuation check |
| `epub.rs` | EPUB 3 writer (電書協 layout), HTML export |
| `inkruby.rs` | Nearby ink: furigana boxes from ink outside every box, spread-reading joining |
| `metadata.rs` | Book details found on colophon / credits / profile pages (`metadata_from_pages`) |
| `workflow.rs` | Page workflow: saved list of steps (remove ruby, angle, boxes, fit, nearby ink, verify, re-read), banner and menu |
| `paths.rs` | Settings / cache / model folders per system; helper programs (`command`) found beside the program first (bundled Poppler on Windows) |
| `profiles.rs` | Profiles: named sets of settings (keys, book writing, reading, box editing, workflow), built-in Japanese vertical/horizontal, Profiles window |
| `book-style.css` | The built-in EPUB/HTML stylesheet (`epub::BASE_CSS`); a book can name its own file (`BookInfo::stylesheet`) |
| `skew.rs` | Page angle: turning pictures, moving boxes with the turn, measuring tilt from text |
| `select.rs` | Several boxes picked at once: join, remove, set type; reading order set by hand |
| `pictures.rs` | Page pictures in the chosen `PicFormat` (`BookInfo::picture_format`): JPEG/PNG/lossless WebP in-process, lossy WebP/AVIF via cwebp/avifenc/magick, JPEG XL via `jxl.rs`, originals kept as is |
| `jxl.rs` | JPEG XL export: original JPEG found (file, ZIP, `pdfimages -j`), cut with `jpegtran`, repacked with `cjxl --lossless_jpeg=1`; else from pixels |
| `textmenu.rs` | Right-click menu for text boxes (cut/copy/paste, clipboard preview via arboard) |
| `vtext.rs` | Font discovery and vertical text drawing |
| `sample.rs` | Built-in sample page and project |

## Conventions

- Ruby and emphasis are stored inside line text in Aozora Bunko notation: `｜漢字《かんじ》`,
  per-kanji readings joined with `・` (`｜鼓膜《こ・まく》`), emphasis `《《…》》`. Use
  `Annotated::parse` / `render` to edit text without breaking the notation.
- Coordinates are page pixels of the page's own image (a split page's own crop), after the
  page's `angle` turn: load pictures with `sources::load_page_turned` / `load_picture`.
- `ocr::reading_order` sorts text lines first, then furigana, then headers / page numbers, each
  on its own; `Project::resort_auto_pages` re-sorts pages whose order wasn't set by hand (done
  when a project is opened). `--order project.json` prints each page's automatic order.
- eframe must keep its `clipboard` feature (default features are off): without it copying never
  reaches the system clipboard.
- `Page::crop` (0..1) only applies when the page goes into the book as a picture
  (`sources::load_picture`); line boxes keep the page's own coordinates.
- A reader guess (`CharGuess`) may cover several characters (――, !?): go through
  `Line::char_slots` / `token_span`, never assume `chars.len()` equals the text length.
- `Page::manual_order`: the person set the reading order; never re-sort such a page automatically.
- Edits that change lines call `self.snapshot()` first (undo) and `self.changed()` after.
- Pages the person typed (`role_by_person`) and lines they set are never overwritten by guesses.
- Automatic steps must not guess blindly: when evidence is missing, leave things as they are.
- Comments and UI text are plain words for a non-programmer; keep doc comments on modules and
  public functions. Keep new keys out of existing ones (see `keys.rs` and the Keyboard keys window).
- Add a unit test with each behaviour change; keep `cargo test` and `cargo build` warning-light.
