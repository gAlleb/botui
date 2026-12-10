# Reader verification checklist

**English** · [Русский](checklist.ru.md)

The table records how each reading or navigation scenario was checked. See the [README](../README.md) for the commands to run the checks.

| Scenario | Verification |
|---|---|
| Dictionary settings: empty restart, custom HTTP CRUD, JSON templates, masked headers, consistent nested palettes, aligned columns and small-window mouse navigation. | smoke-lookup-settings; unit tests for templates and response paths |
| Space menu, Normal yank operators, dictionary result, translation language switch, saved passage note and named OPDS credentials. | smoke-space-lookup with isolated local HTTP server |
| Select PDF words with mouse and keyboard, copy exact quotes, edit/delete comments, export, rotate/zoom and reopen. | smoke-pdf-text; normalized geometry and persistence tests |
| Sign in to BookOrbit with no personal collections. Choose a library, book and edition, then navigate back. | smoke-shelf |
| Find a book beyond the first batch of results. Check progress on the current shelf, recent additions and continuous navigation in list and grid views. | smoke-shelf |
| Open a shelf from the dashboard. Find an author or series beyond the first batch. Check counts before opening the index and verify volume order. | smoke-shelf and a separate Kitty session |
| Hold the second page of Authors and Series in grid and list view. Check that the first 24 entries keep their coordinates, click a card at its original position, and use F6 to move from Series to Authors. | smoke-shelf |
| Hold the thumbnail response, then release it. Only the book with a missing cover gets a generated jacket. Delay a directory request, cancel it and check that the shelf, rail and cached cover stayed visible. | smoke-shelf and a pixel check in headless Kitty |
| Delay sign-in and the first dashboard response with saved credentials. Check that both show Loading and that a rejected password opens the sign-in form. | smoke-config |
| Press a shelf shortcut and immediately press Enter. Close a book and click another edition while progress is being saved. Check which book and edition open. | smoke-shelf and smoke-progress |
| Change the Kitty font size with a cover grid open. Compare the settled grid with a fresh launch at the same font size. | Pixel comparison in headless Kitty |
| Check a portrait cover in adjacent cards of odd and even widths. Measure both side margins and the gap above the caption on the rendered image. | Cover geometry test and a headless Kitty capture at 11 × 23 pixels per cell |
| Migrate settings to TOML, start two instances and check plaintext passwords, password commands and account isolation. | smoke-config |
| Adjust page width and gutter independently. Check shortcut alignment and rounded, square and hidden borders. | smoke-reader, smoke-library, layout tests and *Chaos and Amber* in Kitty |
| Paste a folder path with the mouse, find a book in a subfolder, switch views and restart. | smoke-library and a local folder containing *Sign of the Unicorn* |
| Enter folders and list views without waiting for unused image queries. Enter a cover folder, wait for all generated jackets, leave and return; check balanced synchronized frame updates. | smoke-local-startup in an isolated PTY with Kitty protocol replies |
| Change background and theme, switch between regular and Zen reading, use the mouse and restore a saved position. | smoke-reader and Kitty in regular and Zen modes |
| Switch between one page and a spread. Adjust the margins of both columns. Find a word rejoined across a line break and return to its original location. | botui-core and a Gesar EPUB |
| Search an OPDS catalog, authenticate with HTTP Basic, follow feeds and choose an edition. | smoke-sources |
| Display actual PDF and DjVu page images, open a spread, search the text layer and jump to a page. | smoke-sources |
| Create local notes and bookmarks, export Markdown and track time with the book open. | smoke-reader and smoke-sources |
| Synchronize BookOrbit range annotations: create, comment/color edit, delete, offline retry, conflicts, lost upload replies and edition isolation. Opening EPUB/PDF must stay in reading without sync messages or an extra Escape; inspect status through Space a s. | smoke-annotation-sync and annotation_sync tests |
| Select exact text in EPUB/FB2 by mouse and keyboard, including reverse drag and dragging beyond the viewport. Copy, color, comment, search, edit, delete and export; reopen after resizing. Check dictionary arguments and named marks. | smoke-annotations, core source-range and CSS mapping tests |
| Restore an exact BookOrbit file position, handle a conflict with another device and list a server bookmark without a location. | smoke-progress |
| Open an edition for the first time and reuse an older offline copy. Read an EPUB from chapter 5 online to chapter 7 offline, then resume in BookOrbit. Check that the file transfers once, the two download shelves stay separate, progress syncs on reconnect and 99% can reach 100% at the same location. | smoke-offline |
| Follow a link and return. Open a footnote and an illustration in EPUB and FB2. | smoke-resources |
| Turn forward and back across an illustration in a single page and a spread. Check that it appears once, the caption remains in order, and scrolling across either edge keeps its scale. | Core pagination, EPUB layout and image rendering tests |
| Choose independent themes, opacity and border style. Use help and connection settings, then restart to check persistence. | smoke-preferences |
| Fold the tree with mouse and keyboard, open book details without adding to reading history, put a book on hold, then cancel and confirm a reset. | smoke-details |
| Scroll text by one line. Show parts of two adjacent scanned pages and restore the saved scroll offset. | smoke-scroll |
| Hold the PDF renderer during each zoom step. Keep the previous raster visible in single, spread and scroll modes; reuse higher resolution when reducing and repeating zoom. Preserve a readable page if refinement fails. | smoke-scan-zoom (also fails on the previous binary) and page-cache tests |
| Jump to page 137, find text on pages 137 and 139, and see the boundary with page 138 at full width. | Release build in Kitty with a 140-page test PDF. [Page boundary screenshot](images/pdf-scroll.png) |
| Press Q twice to return to the source chooser after saving. Reopen the book without signing in again. | smoke-progress |
| Change the palette in a running terminal without pywal and compare the rendered background colors. | Isolated Kitty and Alacritty sessions |
| Find a phrase after reflow. Navigate between results, contents entries and anchors. | smoke-text-search, botui-core and botui-formats tests |
| Open the server reading log and related books. Delete a single bookmark, including one with an unresolved location, and cancel deletion. | smoke-details and smoke-bookorbit-bookmarks |
| Drag the sidebar edge on the shelf and in both readers. Cancel with Esc and check the saved width on reopening. | smoke-splitters |
| Reopen a PDF at page 111. With enough space, all 24 contents entries are visible and chapter 11 is selected. Shrink and restore the window height with the chapter still selected. | Contents tests and the installed executable with *How to Cook Your Life* in a separate profile |
| Click a PDF or DjVu edition to open it. Reduce page width from 100% to 90%, restore it and use the small page-number dialog. | smoke-shelf, smoke-sources, smoke-scan-controls and a Kitty pixel check |
| Download a 790 MiB EPUB through BookOrbit and OPDS without Content-Length. Cancel a stalled transfer, retry and compare SHA-256. | scripts/check-downloads.py using the original file and temporary local HTTP servers |
| Expand the local folder tree and open a book on the right. Collapse the tree, resize it and return to the book and reading history. | smoke-local-navigation and a Kitty session in Local library |
| Click the publisher’s footnote [1] in *Sign of the Unicorn* or follow it with F6. Return to the same passage using Esc or the publisher’s ↩ link. | The EPUB in an isolated profile. smoke-resources also checks glossary entries, backlinks and resizing. |
| Jump to a help section or search for a command with readable columns at 42 × 14 cells. | smoke-preferences |
| Open the reader description in About and the adjacent Legal tab. Follow the attribution link with the mouse and read the full licenses from the CLI. | smoke-about |
| Open a styled EPUB with a missing sheet, local imports, a media query, merged cells, code and equations at three widths. Search the visible text. | botui-formats |
| Open a BookOrbit position inside a long merged cell, scroll, close, remove the device position and open the server position again. | smoke-progress, using an independently authored UTF-16 EPUB CFI |
| Resolve BOTUI locations in the BookOrbit web engine and pass them back. Check exact characters and source offsets. | BookOrbit 3.6.0 Foliate in headless Chromium, 10 positions in a novel and 11 in a technical EPUB |
| Search an illustrated 790 MiB EPUB and jump to the matching passage. | *The Joy of Sanskrit*, isolated tmux |
| Open a Cyrillic novel, jump via the contents, turn a spread and reopen it. Check headings and paragraph gaps. | *Sign of the Unicorn* in isolated tmux, plus botui-formats |
| Advance in one window, then change the appearance of the stale window. Deliberately navigate back afterwards. | botui-store |

## Coverage limits

### Reader performance

Compare release binaries on the same machine, book and terminal dimensions, with separate temporary profiles. Include the last release before a rendering change, not just the broken build. Measure zen progress, sidebar, page modes, width, gap, themes, page turns and contents. Let image loading finish before measuring steady-state input; record cold image loading separately.

For a local EPUB or FB2, choose a word from a prose paragraph in a book with at least two spreads. The check uses a temporary copy, reader profile and clipboard.

```sh
python3 scripts/smoke-reader-frame.py --book "/path/to/book.epub" --word "lighthouse"
```

It finds the word, saves and reopens, turns away and back, resizes with a Vim selection, compares the copied paragraph, and checks the saved source address on reopen.

To check a whole illustrated EPUB or FB2, run the pagination check with the local files:

```sh
cargo run --locked -p botui-formats --example check-pagination -- "/path/to/book.epub" "/path/to/book.fb2"
```

For both pagination settings it walks every single page and two-page spread, then returns through the same views in reverse. It compares text, source positions and illustration rows to continuous scroll with the same column width. Use the terminal check above to exercise reopening, resizing and drawing actual images.

On Linux, add `--metrics` to run once with inline illustrations and once without them. Each run gets a fresh BOTUI profile. Choose an illustrated passage to exercise its cache. The script prints one JSON record per run with the executable and book hashes, time in milliseconds, reader RSS and process peak RSS in KiB, and bytes in the private disk cache. Decoded illustrations live in process memory. Compare RSS at the same steps with `--images on` and `--images off`; the difference includes reflow and rendering allocations.

For comparisons between machines, set `BOTUI_BINARY` to the same release, use identical book bytes and the same search word, run three times on each machine and compare medians per step. If comparing illustration modes, alternate which runs first. The terminal is 115×30 cells and shrinks to 79×23. Timings include tmux input, redraw and two matching screen captures polled 40 ms apart. Opening allows 60 s, search 30 s and individual turns/resizes 8 s. These are test timeouts. The first open uses an empty application profile with the regular OS page cache.

The core benchmark reports the time until the visible spread is laid out and the total time until the page count is ready. Terminal drawing and image decoding are measured separately.

When changing the release profile, compare uncompressed executables built for the same architecture and C library. Check page-width changes and sidebar opening on a novel and an illustrated textbook, and compare the rendered table and equation in a technical EPUB.

```sh
cargo run --locked --release -p botui-formats --example reflow-bench -- /path/to/book.epub
```

For distribution timings:

```sh
cargo zigbuild --locked --release -p botui-formats --example reflow-bench --target x86_64-unknown-linux-musl
target/x86_64-unknown-linux-musl/release/examples/reflow-bench /path/to/book.epub
```

Avoid concurrent builds or other benchmarks. Repeated layouts must match a fresh layout, including CSS media queries, table spans, equations, images, search and source positions. `smoke-reader` also checks that toggling zen progress leaves every text row unchanged.

The canvas regression compares grouped rendering with individual shaping clusters across widths, justification, word spacing, case transformations, Cyrillic, combining characters, CJK and bidirectional text. Compare text, styles and source addresses, not only page counts.

### Functional limits

- **BookOrbit.** Bookmark responses were checked against a personal server for specific EPUB and FB2 editions. A local HTTP fixture exercises status changes, resets and progress conflicts. A full web → iPhone → TUI check requires a physical device and the same edition file.
- **EPUB layout.** Tests cover local CSS, Grid, Flexbox, table spans, fractions, roots, scripts, matrices and marked TeX. The terminal supplies one font size and the reader supplies the palette. Static SVG inside XHTML and linked through `img`/`object` is displayed as illustrations. Arbitrary fixed HTML layout, JavaScript, SVG animation and `foreignObject` are not supported. FB2 has its own text and raster-image reader.
- **OPDS 1 and 2.** Tests cover direct file acquisition. DRM and separate lending workflows are unsupported.
- **PDF and DjVu.** Image-only pages are readable. Search requires an existing text layer. The server syncs the page number, and the device also saves the scroll offset.
- Local PDFs support forward and inverse SyncTeX navigation. [Commands and editor setup](guide.md#formats)

### BookOrbit annotation limits

Whole-page notes and ranges across PDF pages / EPUB spine documents remain local. Exact CFI ranges and single-page PDF text highlights sync through BookOrbit. The owner confirmed EPUB highlights in the basic colors and multiline comment exchange on the live server; PDF, offline and conflict checks use a test server.

### Terminal and device checks

- Foot/Sixel: native comic and PDF checks cover live theme previews, zoom dialogs, popup dismissal and facing-page alignment. `scripts/smoke-sixel.py` verifies full popup redraw after a raster update, no comic-image transfer on background changes, and pixel restoration when the popup closes. Image encoding runs on two workers with a bounded cache; large Sixel transfers still take time.

- Alacritty: checked supplied covers and generated jackets at 12 and 16 pt (10×19 and 13×26 pixel cells), including actual mouse clicks in Authors and Series before and after a delayed directory batch. Captions stay separate from artwork; the same coordinates open the same entry. `scripts/smoke-shelf.py` also checks both clicks in grid and list views.
- The user has completed the BOTUI → BookOrbit web reader → iPhone → BOTUI cycle approximately three times: BOTUI restores the same line start; the web reader opens nearby. Chapter pagination is a possible explanation, not a confirmed cause. Do not treat this cycle as untested.

### Outline, typography and generated jackets

- `scripts/smoke-typography.py`: actual italic/bold terminal attributes and three-level EPUB/FB2 folding.
- `scripts/smoke-outline.py`: actual PDF/DjVu outlines, nested folding, navigation and reopening with the current section selected. Requires the optional Poppler GI outline backend and DjVu tools.
- `scripts/smoke-scroll.py`: two physical sheets visible together, a dotted boundary and the same saved scroll position on reopen.
- `scripts/smoke-local-startup.py`: first usable shelf frame, six complete generated/embedded covers, selection without replacement uploads, a warm return and a new process reusing the disk cache. Run performance comparisons sequentially with no compilation running; separate caption latency from image latency.

- `scripts/smoke-native-scroll.py`: wide Kitty viewport above the old four-megapixel cutoff; scroll across page boundaries and back without repeated uploads. A private PTY captures completed synchronized frames, without opening a desktop terminal. Optional binary arguments allow sequential before/after comparisons.

### EPUB and Markdown formulas

Read the MathML and TeX samples in Single, Spread and Scroll. Check that an operand picked on the drawn formula copies the same digits before and after resizing. The native terminal comparison records the cases, timings, memory and cache checks. [Technical reading on 29 November 2026](benchmarks/2026-11-29-technical-reading.md)

### EPUB SVG

- `scripts/smoke-svg.py`: SVG in prose and image-only albums, actual label/path pixels sent to the terminal, scrolling without duplicate image uploads.
- Format tests: three reading layouts, source addresses around SVG, archive-local resources and size limits.
- `cargo run -p botui --example inspect-svg -- BOOK.epub OUTPUT_DIRECTORY`: export SVGs through the reader’s decoder for visual checks without desktop windows.
- Real editions: [Flatland, Standard Ebooks](https://github.com/standardebooks/edwin-a-abbott_flatland), with 13 SVGs, and *On the Nature of Mind*, with an SVG wrapper around an archive JPEG. Compare ordinary reading against the prior binary on the same books, without concurrent compilation.

- Command reference: Rust tests require every Space command and the complete TOML example in both READMEs and guides. `smoke-lookup-settings.py` checks definition/translation profile editing, defaults, testing, deletion and preserved settings. `smoke-config.py` checks upgrades of existing TOML files.

- `scripts/smoke-reader-navigation.py`: checks EPUB/FB2/PDF back navigation, Reading → Normal → Visual → Reading, each Space submenu, panel closing and restored position. Direct `q` closes a book in ordinary reading; in a menu it resumes reading.
