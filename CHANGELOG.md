# Changelog

## 0.1.36 — 2026-12-25

### Reading and navigation

- Save a named bookmark with `Space b m` in any reader. Browse local bookmarks with `botui --marks` or open one with `botui --mark NAME`.
- Copy one Markdown citation with `C` in Highlights & notes and return to it with `botui --open LINK`. Links are local to the profile and check the edition.
- Print book metadata with `--info FILE` or the numbered contents with `--toc FILE` without opening the reader.
- Open a specific page or chapter with `--page` and `--chapter`, and temporarily hide inline illustrations with `--no-images`.
- Assign a key to a Space command or `nop` per mode. Reload bindings with `Space K` and check active shortcuts and conflicts in `F1`.
- Read a saved comment at the cursor or selection with `Space a r` in text books and PDFs without entering edit mode.
- Open Contents with `Space o` in a popup when a narrow terminal cannot fit the page sidebar.
- Point the duplicate bookmark warning to `Space b l`, the shortcut for choosing a bookmark.

### BookOrbit and offline reading

- Keep BookOrbit notes, highlights and deletions separate for each account and edition, including downloaded copies. Older notes without an unambiguous owner stay local.
- Show the number of acknowledged annotations in `Space a s` and jump to a local, pending or unconfirmed mark from its status row.
- Resume a downloaded edition after reading it through BookOrbit with `botui --resume`. Saving a copy in advance does not count as reading.
- Return previously finished books to Currently reading and `--resume` when you go back to an earlier passage or page.
- Keep the last reading position for offline use and offer both positions when another device updates BookOrbit just before the reader closes.
- Keep offline moves when the first BookOrbit download cannot retrieve progress. Show a warning and let the reader choose a position before uploading it.
- Continue syncing other offline positions when one BookOrbit edition is missing, inaccessible or has a damaged local record.
- Check a cached BookOrbit edition when Read is pressed before the book card finishes loading, including updates that keep the same file size.
- Sync EPUB and FB2 highlights ending at a formatting boundary before a space with BookOrbit.
- Accept BookOrbit comment updates on exact EPUB selections that cross CSS-hidden text. Check the visible quote in the same chapter when source text differs.

### EPUB, FB2 and Markdown

- Prepare up to two display formulas on the next page or spread after the visible frame is ready. Visible equations take priority.
- Exclude CSS-hidden EPUB text from search, previews, copy, notes and lookup while preserving original passage locations.
- Select, copy and highlight entire words rejoined across printed lines, including styled FB2 text.
- Keep FB2 table cells searchable and selectable across line wraps and narrow layouts.
- Make FB2 footnote numbers clickable at the actual link, even when the paragraph repeats the same digits.
- Make paragraph jumps in long Markdown files use a precomputed index in both views.
- Match and copy spaces at Markdown soft breaks and table cell boundaries without joining unrelated words.
- Keep Markdown search results on one row so a mouse click opens the numbered match.

### PDF, DjVu and comics

- Keep the reader responsive while PDF search fetches the exact position of a match, including jumps from the results list.
- Load precise character positions for the PDF search cursor even while the first page image is still rendering.
- Keep precise text selection and links aligned with PDF pages whose CropBox differs from the MediaBox, including rotated pages.
- Keep PDF search results, links, notes and SyncTeX targets visible when scrolling with space between pages.
- Restore the PDF text cursor to the saved character when jumping to a Vim mark, even after its page leaves the cache.
- Copy the body of a page note with `Y` in the PDF annotations list and keep the list open on clipboard errors.
- Resolve DjVu outline entries addressed by a page identifier, including identifiers with spaces.
- Allow Sixel mouse scrolling to continue through a full screen of space between pages.
- Show the same progress in reading statistics and the page frame, including the scroll position within a PDF, DjVu or comic page.

### Catalogs and settings

- List borrow-only and indirect acquisitions in OPDS 1 without offering an unusable direct download.
- Check the OPDS address before saving a connection. HTTP remains available on loopback hosts.
- Preserve comments and custom TOML fields in other OPDS and dictionary profiles when editing a connection.

## 0.1.35 — 2026-12-11

- Search PDFs with large text layers, such as illustrated dictionaries of over a thousand pages. Results appear from the plain text of each page; a match's exact position is read when its page is shown, so the match count can drop slightly at that moment.
- Report a slow or oversized external command as such instead of "Page rendering interrupted".
- Print the version with `botui --version`. `botui --help` lists the command-line options; F1 remains the keyboard reference.
- Reduce static Linux executable sizes by 2.49 MiB on x86_64 and 2.48 MiB on aarch64 with full link-time optimization.
- Redraw at the new terminal size when the window is resized during startup.

## 0.1.34 — 2026-11-29

- Keep BookOrbit card buttons in place when book details arrive, including the Reading log and Collections buttons.
- Show the full shortcut reference in F1 from every library and reader. Search across formats, shelf and book-card commands, and configured key bindings.
- Accept the displayed R shortcut to retry loading the next page of a catalog.
- Show the Back (Q) and Local library (O) shortcuts on catalog shelves and book cards.
- Preserve prices and inline code containing dollar signs on the same Markdown line. A malformed TeX delimiter can be followed by a working formula in the same paragraph.
- Keep Markdown links, emphasis and inline code between prices when the same paragraph also contains dollar-delimited math.
- Keep reading and keyboard input responsive at the first display equation while waiting for the terminal to report its graphics support. A resize during the query uses the new cell dimensions for the formula.
- Preserve stacked MathML operands with a zero-width fraction bar in both text and graphical views. Copying a whole stack retains its vertical arrangement in TeX.
- Apply the display-formula setting as soon as Reader settings close, including when switching back to text in the same book.
- Select and copy individual operands in EPUB formulas written in TeX, including partial numbers in a fraction. Copying the whole formula preserves its TeX.
- Open books with global reading settings if their edition preferences cannot be decoded. Keep the original preferences as a backup when the reader explicitly edits them.
- Read inline and display TeX in Markdown, including formulas in tables. Select operands by their original source positions and switch to the original Markdown with F9.
- Include the character under the mouse when a text selection ends between terminal motion events in reflowable books and PDFs.
- Preserve both ends of a PDF selection when the mouse crosses onto a page whose text layer is still loading.
- Find Greek words ending in sigma in PDF and DjVu text layers with either uppercase or lowercase queries.
- Typeset display MathML and marked TeX using STIX Two Math on graphical terminals, with source-addressed selection and a text fallback for unsupported expressions and terminals.
- Ignore interrupted history writes when listing recent books or reopening the last unfinished book.
- Repaint PDF selection highlights using the visible pages as a long selection grows.
- Keep long PDF text selections available for copying and Vim reselect, including passages that cross blank sheets after their page data leaves the cache.
- Copy complete native MathML radicals and nested fractions with their operators and grouping, including operands nested in publisher styling rows.
- Choose automatic, graphical or text display formulas in Reader settings, globally or for one EPUB or Markdown edition.

## 0.1.33 — 2026-11-24

- Preserve source line breaks when copying reconstructed PDF rows, including genuine blank lines.
- Follow printed lines when selecting or copying from PDFs whose text extractor interleaves fragments of different rows.
- Keep the PDF selection anchored when a drag starts in whitespace between letters or words.
- Fill inter-word gaps in PDF selections when OCR splits a printed line into separate text blocks.

## 0.1.32 — 2026-11-24

- Toggle full-height Zen with Space Z in text books, PDFs and comics. Selection controls overlay the last row.
- Include selected spaces between PDF words in the visible selection and saved highlights.
- Prepare the visible PDF text layer in the background so the first selection can start with measured letter positions.
- Show the dotted page divider in both margins when scrolling flush PDF and comic pages.
- Process queued wheel ticks together during continuous fixed-page scrolling while preserving the configured scroll distance.
- Preserve letter-by-letter selection on PDF pages with zero-width combining accents and copy each accent with its base letter.
- Update PDF text selection once per batch of mouse motion and use the release position for the final selection.
- Center the PDF and comic reading menu in the terminal window when the contents sidebar is open.

## 0.1.31 — 2026-11-24

- F2 Reader edits the open edition directly. From the library it edits defaults, which each book follows for settings it has not customized. Quick text width and column gap changes also stay with the edition.

## 0.1.30 — 2026-11-24

- Ship the reader improvements listed under 0.1.29. The terminal smoke test now verifies that returning from Spread and reopening Scroll preserve the original reading passage.

## 0.1.29 — 2026-11-24

- In Keep first word, briefly highlight the former top word when the first backward turn brings the overlapping text back into view in Single or Spread.
- Reuse ordinary page geometry after an exact-word resize, and recompute only the affected EPUB spine item when its surrounding rows still match.
- Reuse the displayed EPUB chapter's parsed layout when zooming, and apply paragraph settings before laying out its text.
- Reuse uploaded EPUB illustrations when the Kitty font size changes, including when a menu covers the picture.
- Keep the same reading word highlighted across repeated Single, Spread and Scroll switches in chapter pagination. Keep first word follows the visible top when switching away from a search result.
- Keep the selected search match visible during a resize and refresh responsive EPUB search results after the new page appears.
- Lay out the visible EPUB chapter immediately when an earlier background pagination job is still running.
- Rewrap just the current paragraph when keeping the first word in hyphenated EPUB prose.
- Reuse the confirmed graphics protocol when the terminal reports the exact new cell size. Recheck ambiguous sizes and multiplexer clients.
- Buffer the screen clear until the resized frame is ready, so changing the terminal font does not flash an empty reader.
- Show the current passage first at a new font size and reuse recently displayed pages while the full book index updates in the background.
- Skip superseded text layouts when another terminal font or window resize arrives during reflow.

## 0.1.28 — 2026-11-24

- Clear and redraw the terminal in one synchronized frame when changing the font or window size.
- Toggle word hyphenation for the current EPUB or FB2 with H in the Space l w layout panel.
- Keep the settings background stable while choosing a reading, PDF or comic theme in F2.

## 0.1.27 — 2026-11-24

- Highlight only the selected setting in F2 Reader.
- Show Main menu (M) and Quit (Ctrl+Q) in the library for direct files, normal launches and catalog shelves.
- Paginate Single and Spread from the chapter start by default. Briefly mark the target word after a mode switch, resize, search or BookOrbit resume. The optional Keep first word setting keeps the visible word at the top across mode and size changes, then returns to whole chapter pages on the first backward turn.
- Keep first word now preserves the current row of an equation taller than a page when switching from Scroll to Single or Spread.
- Start new reader profiles at full width with Zen off, left alignment and no extra blank lines between paragraphs. Group Reader settings by purpose and format. Keep EPUB table headers and data rows compact.
- Remember each book’s reading theme, layout, alignment and heading rules. Preview alignment over the book and optionally hyphenate English and Russian prose.
- Copy inline MathML fraction bars and select individual digits in exponents.
- Join scrolling PDF pages edge to edge by default at every zoom level. Center the divider in any added gap and label its controls with the matching bracket keys.
- Keep PDF text stationary while selecting, request sharper page images and adjust continuous page spacing down to zero.
- Open the system print dialog for the original PDF with Ctrl+P, Space P, or Print document near the top of the reading menu.
- Open PDF files from desktop applications with a launcher that preserves Kitty font settings and filenames containing spaces.

## 0.1.26 — 2026-11-21

- Keep the reading position when switching from continuous scroll to a two-page spread.

## 0.1.25 — 2026-11-20

- Fix release checks for exiting a book folder and returning from an EPUB footnote.

## 0.1.24 — 2026-11-20

- Add five text alignment modes, full-width reading and optional rules under headings.
- Keep EPUB subsections on the same page and open the correct spread when switching to two pages.
- Use theme colors for headings and formulas, with a blank line after chapter titles.
- Align EPUB fractions, exponents and matrices, and keep multi-line equations together at page breaks.
- Mark EPUB quotations and inline code, and preserve code spacing and math indices when copying.
- Keep EPUB table cells aligned and separate column headings from data.
- Reduce memory used by cached EPUB chapters.
- Add M for the main menu and Ctrl+Q to quit from a directly opened book’s folder.
- Clear stale PDF text selection after SyncTeX jumps.

## 0.1.23 — 2026-11-17

- Add optional Neovim/PDF window reuse with separate terminal launch commands.
- Open LaTeX source from the PDF context menu or Ctrl-click.
- Keep input text in place when moving the cursor.

## 0.1.22 — 2026-11-17

- Wait for terminal test processes before cleaning up temporary files.

## 0.1.21 — 2026-11-17

- Add Vim character searches, WORD motions and quote/bracket text objects.
- Bound disk caches and release unused Kitty images.
- Select PDF characters precisely, including rotated pages, and follow PDF links.
- Keep text selections readable and hide unused language controls in compact lookup dialogs.

## 0.1.20 — 2026-11-17

- Preserve key presses while detecting terminal image support.
- Group home screen buttons, show both help keys, and use MD in the format list.

## 0.1.19 — 2026-11-16

### Reading

- Show the book title, section number, title and progress above, with total book progress below.
- Reduce vertical margins in normal reading mode and toggle the Zen frame with `Space p`.
- Match reader frames to the theme, highlight the focused pane and mark the current chapter in the contents.
- Share clickable footer shortcuts across readers and keep the page still during selection and copying.
- Dim the page behind reading dialogs and fit footnote windows to the length of the note.
- Start each text chapter on a fresh two-page spread and scroll continuously across chapters.
- Keep EPUB addresses compact with custom paragraph spacing and preserve the book’s indent in centered text.
- Frame EPUB tables, separate their captions, and open them at full width with panning and pinned column headings.

### Search and annotations

- Search text by exact phrase or whole words and preview each match in context.
- Search local highlights and notes across books from the start screen.
- Show why an annotation stays local in BookOrbit sync status.
- Keep PDF page notes separate from comments on the first word.

### PDF and settings

- Reload edited local PDFs at the same page, zoom and scroll position.
- Jump between LaTeX source and a local PDF with SyncTeX and set the editor command in `F2`.
- Override text layout and fixed-page colors per edition.
- Configure navigation key aliases by screen and Vim mode.

## 0.1.18 — 2026-11-16

- Restore the same illustrated spread after reopening a book or turning back and forward.

## 0.1.17 — 2026-11-15

- Fill pages when turning back past chapter headings and illustrations.
- Keep book spreads steady while extending a Vim selection across pages.

## 0.1.16 — 2026-11-15

- Keep illustrations visible around open footnotes.
- Preload the two nearest illustrations in each reading direction.
- Leave one blank line above and below standalone illustrations.
- Zoom and pan an open illustration with the keyboard or on-screen buttons.
- Start chapters on a fresh page or column and separate them in scrolling mode.

## 0.1.15 — 2026-11-15

- Press `q` in a directly opened book to return to its folder with the file selected.
- Fix split EPUB footnote markers, blank lines after them, and half-empty pages before search hits or saved positions.
- Return from EPUB notes to the cited passage with a click or with `Tab` and `Enter`.

## 0.1.14 — 2026-11-14

- Theme footnote and illustration windows and add `o` to open illustrations externally.
- Choose PDF page colors independently of the reading theme.
- Show each bookmark’s position as a percentage of the book.

## 0.1.13 — 2026-11-13

- In ordinary reading, Esc hides the search highlight without opening the menu. Keep the query and results for n/N, F3/F4 and F5; preserve dialog, selection and Vim escape handling and saved annotations. Cover dismissing and resuming searches in PDF, EPUB, FB2 and Markdown terminal tests.

## 0.1.12 — 2026-11-13

- Restore `n` / `N` as next / previous search occurrence in ordinary reading, without entering Vim mode, for PDF, DjVu, EPUB, FB2 and Markdown. Keep F3/F4 and Vim search behavior.
- Keep notes on `Space a n`, including PDF text selections; update key hints and both language guides. Exercise ordinary n/N, wrapping, visible highlights and note access in terminal regression tests.

## 0.1.11 — 2026-11-13

- Navigate and highlight individual PDF search occurrences, including multiple hits on the same page. Bring the matching word into view in single-page, spread and scrolling layouts, including zoom and rotation. Preserve the Vim cursor while the new page loads.
- Show the current occurrence and total count, use F3/F4/F5 for next/previous/results, and keep search feedback visible in PDF text mode. Extract word coordinates through Poppler utilities or the existing Python/Poppler fallback without adding dependencies.
- Fix the initial direction of Vim n/N in EPUB, FB2 and Markdown, and follow the current Vim cursor after manual movement rather than the old page anchor.
- Update both READMEs and guides, and add regression coverage for occurrence navigation, highlighting and Vim across the supported text readers.

## 0.1.10 — 2026-11-12

- Synchronize passage notes and highlights with BookOrbit in both directions, including comment/color edits and deletions. Keep local annotations independent of the server, reconcile offline edits when reopening the connected edition, and preserve conflicting copies and uncertain upload records. Expose sync status and retry through Space a s without opening text controls during background updates.
- Offer all ten BookOrbit highlight colors with colored names and swatches; preserve exact custom RGB colors and upgrade older nearest-color imports. Keep comments visible with an underline when No fill is selected, including in PDF.
- Fix Foot/Sixel PDF selection overlays corrupting image-cell metadata. Encode selection patches off the input thread and keep command menus responsive over selected text.
- Pace fast Foot/Sixel touchpad gestures through completed intermediate frames while retaining the full requested scroll distance.

- Reuse prepared page palettes while scrolling or panning in Foot/Sixel, compact the image transfer without reducing its color count or resolution, and reserve the high-zoom cache for visible pages. Draw themed PDF paper with the exact surrounding background color instead of an approximated image-palette color.
- Detect ZIP/RAR comic archives by their contents, including files with swapped `.cbz` / `.cbr` extensions; use the same decoder for covers and every page.
- Keep comic artwork in its original colors. Space t and F2 → Reader → Comic background change only the surrounding background, saved independently of PDF colors in `comic_background`.
- Fix disappearing dialogs over Foot/Sixel images, avoid resending artwork when only its background changes, and encode/cache page images off the input thread. Align facing pages in Sixel without changing Kitty, Alacritty or Ghostty rendering. Prevent enlarged pages from scrolling the terminal and shifting their lower edges at the bottom of the viewport.
- Keep the complete Foot/Sixel spread visible at its previous position while a new zoom or pan is being encoded, instead of replacing it with a loading label. Preserve known PDF page dimensions during theme changes so asynchronous recoloring does not shift the spread in Kitty.
- Verify Alacritty covers and mouse hit areas at two font sizes; check the same author/series card before and after delayed pagination.

## 0.1.9 — 2026-11-12

- Give Markdown its own reading presentation: distinct heading levels, numbered and nested lists, theme-aware code/quote/table panels, horizontal rules and labeled GitHub-style alerts. Highlight Markdown examples and source view; retain source addresses for selections and annotations.
- Add the existing BOTUI wordmark beside the owl in both README headers, using a small vector asset.
- Reorganize the English and Russian READMEs and user guides around reading, controls and configuration; keep licensing separate from feature instructions.
- Make picker navigation tests independent of a user configuration file so clean package builds can run the full test suite.

## 0.1.8 — 2026-11-12

### Reading and formats

- Read Markdown with styled headings, lists, quotes, tables, code highlighting and local images. Switch between formatted text and the original source with F9, Space r v or the footer while retaining highlight and note addresses. Reuse the ebook layout engine with a small CommonMark parser; no external renderer or syntax package is required.
- Open CBZ and CBR comics with built-in ZIP/RAR decoding, natural page order, covers, contents, zoom, spreads, scrolling and saved page notes. No external unpacker is required.
- Set a persistent 0–32-cell gap between PDF/DjVu/comic pages in Space l w. Zero joins facing pages. Zoom single pages and spreads into the available margins, clipping only at the reading pane; keep PDF text hits, highlights and annotation jumps aligned.
- Keep PDF/DjVu pages visible while a sharper zoom renders. Reuse cached images when reducing or repeating a zoom level.
- Select PDF/image colors through Space t with live preview: Original, Inverted or a reading palette. F2 → Reader → PDF / image theme edits the same saved scan_theme setting. Reading and interface palettes remain independent; cancel restores the previous appearance.
- Add Graphite, Midnight, Pine and Plum dark interface themes, plus Parchment, Sage, Dusk and Slate reading palettes in light/dark variants.

### Selection, highlights and notes

- Select and copy text, create colored highlights and attach multiline comments in EPUB, FB2, Markdown and PDFs with embedded text. Source ranges survive reflow; PDF highlights follow page coordinates through zoom, rotation and reopening. Image-only scans are not OCRed.
- Right-click a word or selection for a compact menu beside the text: Copy, Highlight, Search, Translate, Define and Add note. Clicking inside a selection preserves it; Escape or an outside click closes the menu.
- Click a saved annotation to open it and attach a comment to an existing highlight. Choose colors with clickable buttons. Clearing a comment preserves its colored highlight.
- Search, edit, recolor, delete, navigate to and export annotations from Space a a. Lists show book/section progress or PDF page/total; filtered PDF exports match the visible list.
- Finish Visual selection after saving a note and restore it correctly with gv. Handle pasted searches and navigation keys consistently in annotation panels.

### Navigation and controls

- Space opens a contextual command menu with a configurable delay. Space c enables an optional Vim cursor with counts, motions, yank operators, Visual selection, search and named marks. The cursor stays hidden during ordinary reading; Escape clears a selection before returning to reading.
- Q goes back one step through BookOrbit cards and their source shelf, or through local folders to the library root. Keep selection and scroll position when returning, and finish outstanding progress saves before leaving.
- Restore direct q/Q reader navigation, PDF/DjVu +/=/- zoom and 1/2/3 page layouts in ordinary reading. Digits remain counts in Vim. Q, Escape and Backspace return one level within Space submenus.
- Scroll text and scans by one line per mouse-wheel tick by default; configure 1–12 lines in F2 → Reader → Mouse wheel step. Vim j/k follow visible text rows, and braces move by paragraphs.
- Keep settings on the interface palette and reader popups on the reading palette. Align dialog fields and clickable action buttons; show all supported formats on the source screen.

### Dictionaries and configuration

- Configure separate word-definition and translation connections using generic HTTP, OpenAI-compatible APIs or local commands. Edit connections, defaults, language parameters, keys or key commands in F2 and TOML; copy results or save them as passage notes.
- Remove hardcoded dictionary/translation adapters. Free Dictionary and Google Translate remain enabled as ordinary editable HTTP profiles in the default configuration and example. Migrate older named providers once; deleting the last connection keeps the list empty.
- Connection tests contact the provider instead of using cached responses. Preserve literal placeholder text in local commands and the selected language when reselecting the same connection.
- Configure named OPDS catalogs and credentials in [[opds]] and F2 → Library. Backfill missing configuration settings without overwriting existing values or comments.
- Synchronize both READMEs, user guides, help and configuration examples. Explain required versus optional dictionary fields and include a Merriam-Webster Collegiate template.

## 0.1.7 — 2026-11-10

- Fixed a regression in 0.1.6 that stretched spaces between words in justified EPUB prose, especially in narrow columns and two-page spreads. Words now keep their natural spacing across page widths. Headings, right-aligned passages and code retain their layout.
- Set the space between EPUB and FB2 paragraphs in **F2 → Reader → Paragraph spacing**. Choose **From book** or 0, 1 or 2 blank lines. The change applies to the open book, keeps your place and carries over to the next session.
- Settings now show the hint for the selected row. The sidebar width controls identify the divider you can drag in the reader or on the bookshelf.

## 0.1.6 — 2026-11-10

- EPUB displays static inline and linked SVG illustrations, including labels, shapes, transforms and embedded archive images, in the ordinary reader and image-only albums. Visible illustrations rasterize on existing background workers and reuse the image cache; source text addresses remain unchanged.

- Generated jackets reuse a bounded disk cache between launches. Font discovery uses the system font index when available, without blocking shelf navigation or flashing temporary artwork.
- PDF and DjVu contents retain nested sections and support folding with the mouse or arrow keys. Outline levels use shades from the active theme in text and scan readers; reopening a book keeps the current section selected without hiding a short outline above it.
- Continuous PDF/DjVu scrolling marks page boundaries across the reading pane with a muted dotted line. Kitty reuses bounded page uploads even in wide windows; neighboring pages prepare their graphics on render workers instead of blocking at page boundaries.
- FB2 preserves italic, bold and struck-through passages across wrapping and resume, using the lightweight text path and the original progress/link addresses.

- Release binaries use size optimization while EPUB reflow and image resizing retain speed optimization.
- Author and series cards keep their positions as more results arrive. F6 focuses the current BookOrbit section, including after navigation by number.
- Shelf cards center the cover itself and leave a small gap above its title. Downloaded covers and generated jackets use the same spacing across BookOrbit, OPDS and local grids.
- BookOrbit shows a single loading dialog during sign-in with saved credentials. A rejected password opens the form for retry.
- BookOrbit remembers Enter while a shelf loads and a click on an edition while the previous reading position is being saved. Clicking a book still visible during navigation opens that book.
- Visible thumbnails load continuously across two workers. When the shelf changes, queued thumbnails and generated jackets give way to the books now on screen. Cover art and scanned pages follow changes to the terminal font size.
- BookOrbit keeps the current shelf, navigation and covers visible while the next section loads. A book with an incoming cover shows its title immediately and displays the image as soon as it arrives. The local library and OPDS use the same cover behavior.
- Changing width or opening the contents sidebar in a multi-chapter EPUB lays out the visible spread first. BOTUI finishes the book-wide page count in the background and keeps the same reading position.
- Toggling zen progress leaves the text in place and no longer repaginates the book. EPUB resizing reuses parsed chapters and a bounded cache of recent layouts; chapter layout runs in parallel, with a faster allocator in static musl builds.
- Local folders and list views open without waiting for image protocol discovery. Switching to cover view still detects terminal graphics when needed.
- Generated jackets are prepared in the background while the shelf opens. Synchronized terminal updates present navigation and covers in one frame.
- Styled EPUB chapters use embedded CSS layout in the regular reader. Merged cells, equations in MathML or marked TeX, and preformatted listings share the book’s navigation, search, bookmarks and BookOrbit positions.
- Inline EPUB and FB2 illustrations grow with the reading pane. In single-page and two-page layouts, a picture that fits on a fresh page moves there whole. Continuous scroll reveals successive parts of the same picture at a constant scale.
- Changing appearance in a second local reader preserves the position saved by the window used for reading.
- Justified EPUB prose keeps words intact even when a word crosses a change of emphasis or falls on a half-cell boundary.

- Author and series lists align book counts in a separate column, including live search results.

## 0.1.5 — 2026-11-08

- Connected BookOrbit readers sync position after a pause in navigation and offer to resume changes from another device while the book stays open. The prompt refreshes while open and checks the latest position again when selected.

- The BookOrbit dashboard shares the shelf view. Press V or click the view button to switch between covers and book lists.

- Covers, illustrations and scanned pages use terminal graphics in supported tmux sessions, including Kitty.

## 0.1.4 — 2026-11-08

- Press `%` to toggle a dim page count and reading percentage in zen mode. The preference is shared by the text and scan readers and can also be changed in Settings → Reader.
- Text from a BookOrbit reading position starts on the first line in BOTUI, even when the saved word falls midway through a terminal line. Page turns that land between paragraphs save the first visible passage.
- The EPUB and FB2 bookmark list (`G`) shows a passage from the book alongside the BookOrbit bookmark title.

## 0.1.3 — 2026-11-08

- The text reader preserves nested EPUB and FB2 contents. Fold a book or part, jump to a chapter within it, or open supplementary EPUB notes directly from the outline.

## 0.1.2 — 2026-11-08

- Read image-only EPUBs as scanned books. Each scan fills its page, with spreads, continuous scrolling, zoom and local resume. Large albums no longer cycle through thumbnails while idle.
- Open EPUBs whose chapters use a self-closing XHTML title. These editions could appear empty even when they contained readable text.

## 0.1.1 — 2026-11-08

- Panel, dialog and book card outlines follow the active theme’s accent color. Focused navigation and selected cards use a stronger outline.
- In grid view, the selected title has an accent-colored background, including when borders are hidden.
- Create personal collections, add or remove books, and delete a collection with confirmation. BookOrbit saves changes to your account. Local collections work across folders on this device.
- BookOrbit offline downloads now shows progress in **Currently reading** even for books first opened in the connected library.
- When both the account and the offline copy have a new reading position, choose which one to keep when opening the edition in BookOrbit.
- Remove individual files from BookOrbit or OPDS downloads. Pending BookOrbit progress survives removal of the file.
- Native release builds strip symbols to reduce executable size. The guides use `botui` by name for reader commands.
- The architecture and verification checklist are available in English and Russian. Each README links to the matching language. The standalone upstream comparison has been removed.
- Publishing a tagged release triggers the BOTUI package build in omvoid-repo.

## 0.1.0 — 2026-11-07

Read EPUB, FB2, PDF and DjVu from a local library, an OPDS catalog or a BookOrbit account. Switch between a single page, a two-page spread and continuous scrolling.

- Browse books by cover or in a list, search local and BookOrbit libraries as you type and resume a saved reading position. The BookOrbit dashboard includes current reads, recent additions, authors and series.
- The first time you read a BookOrbit edition, BOTUI saves it on your device. Continue from **BookOrbit offline downloads** without a connection and sync your place when you reconnect.
- Navigate chapters and footnotes, search inside books, set bookmarks and export passage notes. For scanned documents, adjust page width, rotate pages and switch between original colors, inverted colors and paper matching the reading pane. Page turns prefetch both directions, and Kitty scrolling reuses the page image.
- Open cover art in your system image viewer from a book card or reading menu. Missing covers use BOTUI’s cloth jacket with a foil-stamped sprig. The source chooser selects the local library first and keeps shortcut hints in place as you browse. The pixel owl follows the interface palette, with Catppuccin Mocha as the default.
- Choose a terminal palette or a built-in theme and set page width, gutter, margins and first-line indentation. The keyboard guide and settings are also accessible with a mouse.
- Download static Linux binaries for x86_64 and aarch64, with SHA-256 checksums. For a native build, `mise run install` places the executable in `./dist/botui`. The English and Russian guides cover installation and reading controls.
