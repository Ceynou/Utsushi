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
| `vtext.rs` | Font discovery and vertical text drawing |
| `sample.rs` | Built-in sample page and project |

## Conventions

- Ruby and emphasis are stored inside line text in Aozora Bunko notation: `｜漢字《かんじ》`,
  per-kanji readings joined with `・` (`｜鼓膜《こ・まく》`), emphasis `《《…》》`. Use
  `Annotated::parse` / `render` to edit text without breaking the notation.
- Coordinates are page pixels of the page's own image (a split page's own crop).
- Edits that change lines call `self.snapshot()` first (undo) and `self.changed()` after.
- Pages the person typed (`role_by_person`) and lines they set are never overwritten by guesses.
- Automatic steps must not guess blindly: when evidence is missing, leave things as they are.
- Comments and UI text are plain words for a non-programmer; keep doc comments on modules and
  public functions. Keep new keys out of existing ones (see `keys.rs` and the Keyboard keys window).
- Add a unit test with each behaviour change; keep `cargo test` and `cargo build` warning-light.
