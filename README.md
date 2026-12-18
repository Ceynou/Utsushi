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
  Filter and search lines by confidence across the whole book. Keyboard navigation keeps the active
  line, page and scan box visible, panning only when the box is outside the view; newly focused text
  editors scroll into view too.
- **Emphasis (圏点)**: apply filled/open dots, circles, double circles, triangles and sesame marks,
  or any custom single character. All ten standard shapes work in the Check and Book previews and
  export as standard, WebKit and EPUB CSS. Existing `《《…》》` emphasis stays direction-dependent;
  styled marks and ruby survive corrections, splitting and re-reading.
- **Ruby**: furigana boxes are found and attached to the kanji beside them; a ruby-only check
  mode; readings split per kanji automatically (using where the furigana sit, readings
  elsewhere in the book, and your Yomitan dictionaries), whole-word readings kept whole.
  Re-reading a line normally replaces box-backed automatic ruby and links it again from fresh
  measurements. An optional setting replaces and re-links **every** ruby group, including manual ones.
- **Boxes**: draw, move, resize (mouse or keyboard), tighten, expand, make uniform,
  cut in two (between characters or lengthwise) or at every wide gap. Join all matching boxes
  below in a column (or along a row). From the keyboard (Shift+arrow grows a side, Ctrl+arrow
  shrinks it, Alt+arrow moves the box) the step can be set in pixels, or X switches to 1-pixel
  fine steps; the page scrolls to follow the side being moved, even at the far end of a long
  column. Each side of the selected box is red while ink still touches it and green once clear,
  and the editor says which sides still touch ink.
- **Nearby ink → furigana**: groups of ink outside every box, beside a text line (right of a
  vertical column, above a horizontal row), are proposed as furigana boxes. Specks and body-sized
  marks are left out; readings spread along a word (beside kana) are joined, per-kanji readings
  stay apart. A line box reaching over its furigana is trimmed back. Apply adds the boxes, reads
  them and links each reading to its kanji.
- **Page angle**: each page can be turned straight (Page view → Angle): measured from the text,
  set by hand with straight guide lines, copied to every page, or measured automatically when a
  page is first read. Boxes, reading and the book's pictures all follow the turned page.
- **Page workflow** (Page view → Workflow ▾, Ctrl+W, Ctrl+Enter to continue): a saved chain of
  steps run on one page or on every later text page — remove furigana boxes, straighten, your
  rough box editing, fit every line to the same width, nearby ink, your check, then read the lines
  again keeping the boxes. Steps can be switched off and reordered.
- **Styles**: the editor's Style ▾ menu lists the classes in your custom CSS (or makes a new one)
  and applies one to the selected characters or to every occurrence in the book; the EPUB wraps
  them in `<span class="…">`, one span per styled place (two styled … side by side stay two).
  The built-in Keep apart style sets a ！？ pair as two upright marks instead of one shared square.
- **Boxes as pictures**: a box marked Picture (or every box with the same text, or all ornament
  boxes such as ✽ from Book → Before exporting) goes into the EPUB as a small transparent picture
  of its ink, sized to the text. Image… next to it (or "Your own image for 「✽」" in Before
  exporting) replaces the box with a picture file you choose (PNG, JPEG, GIF, WebP, SVG; others
  become PNG), kept in its own format in the EPUB (also when page pictures are JPEG XL). Its size:
  the box's ink (default), a number of characters on its longest side, or its own size (never
  larger than the reader's page). The project remembers the file's place on disk.
- **Stylesheet**: the EPUB and HTML are written with the stylesheet that comes with Utsushi
  (`src/book-style.css`), or with a CSS file of your own (Book → Book styling → Use a stylesheet
  file…; "Save the built-in one as a file…" gives you a copy to start from). The file is read at
  each export. Line spacing, paragraph spacing and the per-book custom rules come after it.
- **Profiles** (Edit → Profiles…): named sets of settings — keyboard keys, how books are written
  (language, writing direction, stylesheet, punctuation), reading and checking (PDF resolution,
  dictionaries, fonts), box editing, workflow. Japanese vertical and horizontal come with the app;
  save your own, switch with Use, apply one to the open book, or share one as a file.
- **Furigana boxes**: ✕ Furigana in the Page view (or the command palette) removes every furigana
  box on the page — the readings already in the text stay — so Nearby ink finds them all again.
- **Book details**: Book → Find details on the pages reads author, publisher, illustrator, design,
  label, date and © from the colophon, credits and profile pages; details shared by a series can be
  copied from another project, given to other projects, or kept for every new book.
- **Book structure**: page types (cover, colour frontispieces, title page, credits, contents,
  chapter-opening pictures, illustrations, comic pages, afterword, jacket, colophon, ads) guessed for you;
  page numbers, running headers and chapter titles marked automatically; paragraphs rebuilt from
  indents, every spoken line 「…」 its own paragraph; scene breaks; punctuation check and tidy.
- **Export**: EPUB 3 in the layout Japanese publishers use (電書協 / EBPAJ guide: vertical,
  right to left, ruby, 縦中横, fixed-layout picture pages, notice page, colophon),
  plus HTML (one `<p>` per paragraph) and Aozora Bunko text. Pictures (Book → Output → Pictures)
  as JPEG (quality), PNG (compression), WebP (lossless or quality; lossy needs `cwebp` or
  ImageMagick), AVIF (lossless or quality, speed; needs `avifenc` or ImageMagick), JPEG XL
  (JPEG scans repacked without loss, lossless or quality, effort; needs `cjxl`, and `jpegtran` for
  split pages), or the same as the original: each scan's own file put in as it is, split or
  cropped JPEG pages cut without loss, and the rest in a fallback format you choose. All share the
  largest picture side. AVIF and JPEG XL aren't EPUB standard formats, so check your reader shows them. Export tidying keeps the exact count of existing … and ─ characters, turns
  half-width ! and ? in Japanese text full-width (a pair such as ！？ shares one upright square, a
  lone mark or a run of three is set upright), and puts the full-width space after ！ or ？ inside
  a sentence, also where the scanned line ended on the mark; Before exporting lists the lines
  missing that space. Any page's
  picture can be cropped (Crop / Trim in the Page view; drag the crop's corners or edges to resize it).

## Installing

Download the file for your system from the project's GitHub Releases page.

- **Windows**: unzip `utsushi-windows-x64.zip` anywhere and run `utsushi.exe`. Poppler (for PDF
  files) is included.
- **Linux**: unpack `utsushi-linux-x64.tar.gz` and run `./install-linux.sh` (puts Utsushi in
  `~/.local/bin` and the app menu). For PDF files install Poppler (`poppler-utils`), and `curl`
  for the model download; the script says what is missing.
- **macOS**: build from source (below).

The first time, press **Download them** at the bottom right (or Edit → Settings → Download the
missing models): the reading models (about 65 MB) come from Hugging Face, once. Settings live in
`~/.config/utsushi` (`%APPDATA%\utsushi` on Windows), downloaded models in `~/.local/share/utsushi`
(`%LOCALAPPDATA%\utsushi`).

Very large PDF pages (posters, scans saved at 72 dpi with huge page sizes) are rendered at the size
of the scan inside them, at most 9000 pixels on the long side, so they open without running out of
memory.

Releases are built by `.github/workflows/release.yml`: push a tag such as `v0.2.0` and GitHub
builds Windows and Linux files and publishes them on a release (or run it by hand from the
Actions tab to get the files as artifacts).

## Building

Needs Rust (stable) and, for PDF files, Poppler's `pdftoppm` (`pdfinfo` too, for spread detection).
ImageMagick (`magick`) is used as a fallback for picture formats the app can't decode itself.
AVIF scans are read inside the app through the dav1d library (the default `avif` feature; build
with `--no-default-features` where dav1d isn't available, and AVIF then goes through ImageMagick).

```sh
cargo build --release
./target/release/utsushi            # opens the last project, or the sample page
./target/release/utsushi scans.pdf  # starts a new book from scans
```

ONNX Runtime is fetched by the `ort` crate at build time.

## Models and dictionaries

- **PP-OCRv6 manga** (`Kellenok/PP-OCRv6_manga`) and **CharSpot**
  (`muscgab/manga-ocr-charspot-small`, or `-nano`) are found in the Hugging Face cache
  (`~/.cache/huggingface/hub`) automatically, or downloaded by the app into its own folder.
  Other folders can be set in Settings; a `models/ppocr` and `models/charspot` folder beside the
  program is used too.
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

Everything can be done from the keyboard; **Ctrl+P** lists every command with its current key, and
**F1** opens the searchable shortcut editor. Click a binding and press a replacement, clear it, or
restore one/all defaults. Bindings are saved in the app settings; assigning an occupied combination
moves it from the old command. Directional cursor/box gestures are listed separately in that window.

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
| Ctrl+R / Ctrl+E | Ruby / automatic emphasis; the 圏点 menu offers all ten shapes, custom marks and removal |
| Tab | Check lines ↔ check ruby; in the ruby check M per kanji, W whole word |
| S / G / Ctrl+K | Cutting tool / cut at gaps / cut at the text cursor (Ctrl+click in the tool: cut anywhere) |
| Ctrl+click / Shift+drag | Pick several boxes; Ctrl+A every box on the page |
| J / Shift+J | Join the picked boxes (one box: with the next) / every matching box below in the column or along the row |
| O / , / . | Reading order tool (click boxes, or draw one stroke across them) / move the selected line earlier / later |
| Shift / Ctrl / Alt + arrows | Push out / pull in an edge / move the selected box |
| T, E, [, U, R | Tighten, expand, shrink, uniform width, infer ruby |
| Page Up / Page Down | Previous / next page (Ctrl+Page Down: next page to check) |
| Ctrl+S / Ctrl+Z / Ctrl+F | Save / undo / find and replace (while typing in a text box, Ctrl+A selects all its text and Ctrl+Z undoes the typing only) |
| Ctrl+W / Ctrl+Enter | Start the page workflow / continue to its next step |
| Ctrl+Shift+E | Export EPUB |

## Files

- Projects are saved as `*.utsushi.json` (text, boxes, settings; the scans stay where they are).
  If a scan and its project are moved together, a missing scan with the same file name is found beside the project automatically.
- App settings: `~/.config/utsushi/settings.json`. Rendered PDF pages: `~/.cache/utsushi/`.
