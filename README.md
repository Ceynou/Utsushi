# Utsushi (写し)

A desktop app for turning scanned Japanese books into a clean, publisher-style EPUB.
It reads the scans with OCR models, lets you check and correct every line quickly
(beside its picture), handles ruby (furigana), and builds the book's structure for you.

## What it does

- **Opens scans**: PDF, ZIP/CBZ, folders and pictures (PNG, JPEG, WebP, AVIF, JPEG XL, TIFF, BMP, GIF).
  Two-page spreads can be split into a left and a right page without touching your files.
- **Reads them**: PP-OCRv6 manga for text, Muscgab's CharSpot for character boxes.
  Text found by the model or by a layout detector you tune yourself (zones for text, titles,
  page numbers, headers; odd and even pages). Vertical and horizontal text are told apart per page.
  Image levels (black/white point) clean the scan before reading.
- **Checking**: each line's picture next to what was read, in the line's own direction.
  Unsure characters are coloured; the reader's other guesses are one key away.
  Square-grid alignment is anchored to the first and last useful spotted character boxes, ignoring
  punctuation and 一 whose ink-tight boxes do not show their full character squares. Everything
  between them returns to that monospace pitch; punctuation keeps its proper place in the square.
  Corrected text keeps the boxes of its matching printed characters through an edit-aware mapping:
  inserted characters get no invented detection, while an elongated dash or ellipsis box is shared
  when it is corrected into several characters. Safe wrapping also remains active after corrections.
  Filter and search lines by confidence across the whole book.
- **Ruby**: furigana boxes are found and attached to the kanji beside them; a ruby-only check
  mode; readings split per kanji automatically (using where the furigana sit, readings
  elsewhere in the book, and your Yomitan dictionaries), whole-word readings kept whole.
  Re-reading a line normally replaces box-backed automatic ruby and links it again from fresh
  measurements. An optional setting replaces and re-links **every** ruby group, including manual ones.
- **Boxes**: draw, move, resize (mouse or keyboard), tighten, expand, make uniform,
  cut in two (between characters or lengthwise) or at every wide gap. Join all matching boxes
  below in a column (or along a row), and preview expand-only nearby-ink boxing with its own
  button before applying it.
- **Book structure**: page types (cover, colour frontispieces, title page, credits, contents,
  chapter-opening pictures, illustrations, comic pages, afterword, jacket, colophon, ads) guessed for you;
  page numbers, running headers and chapter titles marked automatically; paragraphs rebuilt from
  indents, every spoken line 「…」 its own paragraph; scene breaks; punctuation check and tidy.
- **Export**: EPUB 3 in the layout Japanese publishers use (電書協 / EBPAJ guide: vertical,
  right to left, ruby, 縦中横, fixed-layout picture pages, notice page, colophon),
  plus HTML (one `<p>` per paragraph) and Aozora Bunko text. Pictures as JPEG, lossless PNG, or
  JPEG XL (JPEG scans, including PDF pages made of one JPEG, repacked without loss — needs libjxl's
  `cjxl` and libjpeg-turbo's `jpegtran`; JPEG XL isn't an EPUB standard format, so check your
  reader shows it). Export tidying keeps the exact count of existing … and ─ characters, and
  lone question marks stay upright in vertical books when upright text is enabled. Any page's
  picture can be cropped (Crop / Trim in the Page view; drag the crop's corners or edges to resize it).

## Building

Needs Rust (stable) and, for PDF files, Poppler's `pdftoppm` (`pdfinfo` too, for spread detection).
ImageMagick (`magick`) is used as a fallback for picture formats the app can't decode itself.

```sh
cargo build --release
./target/release/utsushi            # opens the last project, or the sample page
./target/release/utsushi scans.pdf  # starts a new book from scans
```

ONNX Runtime is fetched by the `ort` crate at build time.

## Models and dictionaries

- **PP-OCRv6 manga** (`Kellenok/PP-OCRv6_manga`) and **CharSpot**
  (`muscgab/manga-ocr-charspot-small`, or `-nano`) are found in the Hugging Face cache
  (`~/.cache/huggingface/hub`) automatically. Other folders can be set in Settings.
- **Yomitan dictionaries**: add the `.zip` files you imported into Yomitan in Settings → Dictionaries.
  Best is a kanji dictionary listing each kanji's readings (KANJIDIC for Yomitan, `kanji_bank` files);
  a word dictionary with readings (JMdict / Jitendex, `term_bank` files) also helps. Frequency,
  pitch-accent and definition-only dictionaries aren't used. A reading is split per kanji only
  when the kanji's readings fit it one way only, or the furigana clearly sit beside each kanji.

## Using it

1. **Book → Open scans…** Page types are guessed while the pages are looked at.
2. **▶▶ Read unread pages** (Shift+F5).
3. **② Check**: Enter marks a line correct and moves on; fix text in the editor on the right.
   Long lines wrap at the widest safe gap that fits, never through a spotted character box.
   Square grid ignores punctuation and 一 at its endpoints; punctuation, including corner brackets,
   keeps its intended position within a full character square.
   Tab switches to the ruby check. N jumps to the next unsure line anywhere in the book.
4. **③ Layout** if the detector needs tuning for your book.
5. **④ Book**: title, author, colophon details, output options, punctuation check, Export EPUB.

### Keyboard

Everything can be done from the keyboard; **Ctrl+P** lists every command, **F1** every key.

| Keys | What they do |
|---|---|
| Ctrl+P | Command palette (type to search, ↑↓, Enter) |
| Ctrl+1 … 4 | Page, Check, Layout, Book view |
| F5 / Shift+F5 | Read this page / every unread page |
| Enter | Line correct, next line |
| ← → ↑ ↓ | Previous / next line (← is next in vertical Check, as in the book) |
| F2 / Esc | Edit the line's text / leave the text box |
| 1 … 9 | Line type (body, title, section, furigana, caption, page number, header, ignore, author / credit) |
| N / Shift+N | Next / previous unsure line in the book |
| L | Show only lines below the confidence limit |
| Ctrl+U | Lines by confidence (range + text search) |
| Q | Other guesses for the line's unsure characters (←→, 1–9, Enter) |
| Ctrl+R / Ctrl+E | Ruby / emphasis dots on the selected characters |
| Tab | Check lines ↔ check ruby; in the ruby check M per kanji, W whole word |
| S / G / Ctrl+K | Cutting tool / cut at gaps / cut at the text cursor (Ctrl+click in the tool: cut anywhere) |
| Ctrl+click / Shift+drag | Pick several boxes; Ctrl+A every box on the page |
| J / Shift+J | Join the picked boxes (one box: with the next) / every matching box below in the column or along the row |
| O / , / . | Reading order tool (click boxes, or draw one stroke across them) / move the selected line earlier / later |
| Shift / Ctrl / Alt + arrows | Push out / pull in an edge / move the selected box |
| T, E, [, U, R | Tighten, expand, shrink, uniform width, infer ruby |
| Page Up / Page Down | Previous / next page (Ctrl+Page Down: next page to check) |
| Ctrl+S / Ctrl+Z / Ctrl+F | Save / undo / find and replace |
| Ctrl+Shift+E | Export EPUB |

## Files

- Projects are saved as `*.utsushi.json` (text, boxes, settings; the scans stay where they are).
  If a scan and its project are moved together, a missing scan with the same file name is found beside the project automatically.
- App settings: `~/.config/utsushi/settings.json`. Rendered PDF pages: `~/.cache/utsushi/`.
