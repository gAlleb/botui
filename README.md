<p align="center">
  <img src="docs/images/mascot.png" width="30%" alt="BOTUI’s owl perched on two books">
  <img src="docs/images/wordmark.svg" width="60%" alt="BOTUI">
</p>

# botui

**English** · [Русский](README.ru.md)

BOTUI is a terminal book reader for Linux. Read books, documents and comics from local folders, your [BookOrbit library](https://github.com/bookorbit/bookorbit) or OPDS catalogs. Supported formats are EPUB, FB2, Markdown, PDF, DjVu, CBZ and CBR.

[Highlights](#highlights) · [Screenshots](#screenshots) · [Installation](#installation) · [First run](#first-run) · [Formats](#formats) · [Reading](#reading) · [Controls](#controls) · [Configuration](#configuration) · [User guide](docs/guide.md)

## Highlights

- Cover grids, collections and library search as you type
- BookOrbit offline downloads and reading-position sync across devices
- Single pages, two-page spreads and continuous scrolling, with adjustable margins, spacing and zoom
- Independent interface and reading themes, live preview and a distraction-free zen mode
- Search highlights and notes across books, copy a Markdown citation with a link back to the passage, or export all annotations from one book
- Two-way BookOrbit sync for passage notes and highlights, including comment edits, colors and deletions
- Text selection and [named bookmarks](#return-to-a-passage) you can open from the command line
- Word definitions and translation through editable HTTP, OpenAI-compatible or local connections
- Mouse controls, a `Space` command menu, an optional Vim cursor and a searchable guide to all shortcuts with `F1`
- Math in EPUB and Markdown. Display fractions, roots and matrices use terminal graphics when available, with a text fallback. Select and copy a whole formula or just part of it
- EPUB illustrations and a full-width table view with pinned column headings
- Markdown with syntax highlighting, tables and inline TeX, including formulas in table cells. Press `F9` to switch between the formatted document and its source
- Local PDF auto-reload and SyncTeX navigation between a PDF and its LaTeX source. `Neovim · reuse window` mode: opens the missing editor or PDF window on the first jump, then reuses it in both directions.

## Screenshots

Click any image to open it at full size.

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/start.png"><img src="docs/images/start.png" alt="Start screen"></a><br>
      <strong>Start screen</strong><br><sub>Catppuccin Mocha · 16 pt</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/dashboard.png"><img src="docs/images/dashboard.png" alt="BookOrbit dashboard"></a><br>
      <strong>BookOrbit dashboard</strong><br><sub>Gruvbox Dark · 12 pt</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/bookorbit-search.png"><img src="docs/images/bookorbit-search.png" alt="BookOrbit search as you type"></a><br>
      <strong>BookOrbit search as you type</strong><br><sub>Tokyo Night · 13 pt</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/reading-spread.png"><img src="docs/images/reading-spread.png" alt="EPUB highlights and comment editor with color selection"></a><br>
      <strong>Highlights and notes</strong><br><sub>Color selection and editable comments</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/dictionary-lookup.png"><img src="docs/images/dictionary-lookup.png" alt="Dictionary definition over an EPUB spread"></a><br>
      <strong>Word definitions</strong><br><sub>Look up a selected word while reading</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/illustrated-spread.png"><img src="docs/images/illustrated-spread.png" alt="Two-page EPUB spread with an illustration of three riders on the left page"></a><br>
      <strong>Illustrated spread</strong><br><sub>Chapter progress above, book progress below</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/reading-contents.png"><img src="docs/images/reading-contents.png" alt="Contents sidebar and a selected passage in an illustrated book on Tibetan medicine"></a><br>
      <strong>Contents and text selection</strong><br><sub>Copy, highlight or translate the selected passage</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/bookorbit-shelf.png"><img src="docs/images/bookorbit-shelf.png" alt="BookOrbit library navigation and grid of book covers"></a><br>
      <strong>BookOrbit bookshelf</strong><br><sub>Browse libraries with book covers</sub>
    </td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/shelves-overview-en.jpg"><img src="docs/images/shelves-overview-en.jpg" alt="Home and libraries"></a><br>
      <strong>Home and libraries</strong>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/reading-overview-en.jpg"><img src="docs/images/reading-overview-en.jpg" alt="Reading modes"></a><br>
      <strong>Reading modes</strong>
    </td>
  </tr>
</table>

## Installation

### Prebuilt Linux binaries

Download the executable for your architecture (`botui-x86_64` or `botui-aarch64`). Each release includes `SHA256SUMS`. [Linux releases](https://github.com/gAlleb/botui/releases)

Branch builds contain the same files in `botui-linux.tar.gz`. [GitHub Actions](https://github.com/gAlleb/botui/actions/workflows/build.yml)

To install the downloaded binary for your user (substitute `botui-aarch64` on ARM64):

```sh
install -Dm755 ./botui-x86_64 "$HOME/.local/bin/botui"
```

Make sure `~/.local/bin` is on your `PATH`. You can also run the executable by its full path.

### With mise

To build from source, run the commands from the repository root. Install a C compiler, a linker and Python 3. The EPUB layout engine uses `python3` during compilation. mise supplies Rust and CMake.

```sh
mise trust
mise install rust cmake
mise run install
```

The install task puts the native build in `./dist/botui`. To build static binaries for **both x86_64 and aarch64**, run `mise install` and `mise run dist`. The two binaries and `SHA256SUMS` appear in `./dist/`.

Cargo caches the native build and each static target separately under `target/` by default. The first build of each target compiles its dependencies. Repeating the same task reuses that work.

### With Cargo

Install rustup, a C compiler, a linker, CMake and Python 3. From the repository root, Cargo uses the Rust version in `rust-toolchain.toml`.

```sh
cargo build --release --locked -p botui --target-dir target &&
  install -Dm755 target/release/botui ./dist/botui
```

## First run

```sh
botui                          # Choose a library
botui --library "$HOME/Books"  # Remember a local folder
botui ./examples/first-light.fb2
botui --resume                 # Continue your last unfinished local book or download
```

Press **Enter/L** for the local library, **B** for BookOrbit or **P** for OPDS. Use arrows and **Enter**, or click an item. **F1** opens the full BOTUI shortcut guide from the library, a book card or a reader. Press **/** in the guide to find a key or action across all sections. **F2** opens settings. The interface labels are in English.

When opening a file directly, **q** returns to its folder with the book selected. Press **q** again to move up one directory at a time to `/`, then to the source chooser. In the library, **Ctrl+Q** quits BOTUI and **M** opens the main menu, whether you started with a file or from the source chooser. The configured library path is preserved.

### Open a chapter or page

From the repository root, try the [sample book](examples/first-light.fb2). The first two commands print metadata and numbered contents without opening the reader. The third opens the second chapter.

```sh
botui --info examples/first-light.fb2
botui --toc examples/first-light.fb2
botui --chapter 2 examples/first-light.fb2
```

For EPUB, FB2 and Markdown, `--chapter` accepts a number from `--toc` or a unique title such as `--chapter "Верхнее окно"`. Add `--no-images` to hide inline illustrations for this session only.

For PDF, DjVu and comics, use a physical page number starting at 1, for example `botui --page 12 book.pdf`. Opening a chapter or page and immediately closing the book keeps your previous reading position.

### Create a desktop launcher

The [Kitty launcher](scripts/botui-open) uses Iosevka Term Slab. Adjust the font settings in the script, install it in a directory on your graphical session’s PATH, then save the desktop entry.

```sh
install -Dm755 scripts/botui-open "$HOME/.local/bin/botui-open"
```

```ini
[Desktop Entry]
Name=botui
Exec=botui-open %f
MimeType=application/pdf;application/epub+zip;
Type=Application
Terminal=false
Icon=books
Categories=Office;Viewer;
Keywords=books;reader;
```

<p align="center">
  <img src="docs/images/kitty-fonts.png" width="50%" alt="The Chronicles of Amber open in Kitty with an italic reading font">
</p>

## Libraries

All supported formats use the same readers regardless of their source. BookOrbit and OPDS must provide a downloadable edition in one of these formats.

| Source | How to use it |
| --- | --- |
| Local folders | Browse covers or filenames, search with **/** and manage collections. **P** chooses a folder; **R** makes the current folder your library root. |
| BookOrbit | Sign in, browse books, authors, series and collections, then open an edition from its card. **Read** keeps a downloaded copy; **D Save offline** prepares it for later. Reading position syncs with your account. |
| OPDS | Open an OPDS 1 or 2 catalog, browse or search, and choose a downloadable edition. Saved catalogs are managed in **F2 → Library → OPDS catalogs**. Reading positions stay on this device. |

On a shelf, **V** switches cover grid/list and **/** searches. **Q** goes back one step: from a BookOrbit reader to its card and original shelf, or from a local book to its folder and parent folders. BOTUI keeps the selection and scroll position. **Q** on the source chooser exits BOTUI.

`botui --resume` also works offline for a downloaded BookOrbit edition once you’ve started reading it. **Save offline** alone leaves your last read unchanged.

Offline copies are available through **D BookOrbit offline** and **O OPDS downloads** on the start screen. [Offline sync](docs/guide.md#offline-reading-and-sync) · [Managing collections](docs/guide.md#managing-collections)

## Formats

| Format | Reading features | Runtime requirements |
| --- | --- | --- |
| EPUB / FB2 | Reflowing text, contents, illustrations, search and passage annotations. EPUB also renders styled tables, MathML/marked TeX and static SVG. | Built in |
| Markdown (`.md`, `.markdown`) | Headings, lists, quotes, task lists, tables, code highlighting and local images. **F9** switches formatted/source views; selection and notes work in both. | Built in |
| PDF | Fixed pages, contents, zoom, rotation, search, selection, highlights and links. | Poppler utilities (`pdfinfo`, `pdftoppm`, `pdftotext`), or Python 3 with Poppler GI and Cairo |
| DjVu | Fixed pages, contents, zoom, rotation and page notes; search when a text layer is available. | DjVuLibre (`djvused`, `ddjvu`, `djvutxt`) |
| CBZ / CBR | Image pages in natural filename order, contents, zoom, rotation, bookmarks and page notes. | Built-in ZIP/RAR decoders; no external unpacker |

PDF contents, exact character selection and links require Python 3, PyGObject and the Poppler GI bindings. Without them, Poppler utilities still provide word selection and search. In Kitty and Ghostty, PDF mouse selection uses pixel coordinates. Click a PDF link, or move the Vim cursor onto it and press **Enter**; external links ask before opening the browser. Image-only EPUBs use the fixed-page reader. There is no OCR: scans and comic images do not provide word selection, definitions or translation.

When a local PDF is rebuilt, BOTUI reloads it at the current page and zoom. SyncTeX links the PDF to its LaTeX source. [Setup and editor commands](#synctex-and-vimtex)

Formatted Markdown distinguishes heading levels with numbers and colors, preserves list numbering and nesting, and uses reading-theme panels for code, quotes and table headers. NOTE/TIP/IMPORTANT/WARNING/CAUTION blocks have their own labels and colors. **F9** opens the source with Markdown highlighting.

Markdown reads local images within the document’s directory or its subdirectories; remote images are not downloaded. Raw HTML is shown as text, and MDX/Obsidian plugins are not executed. Notes keep their positions when switching views or resizing; external edits to the source file can shift them. Limits: 4 MiB of Markdown text and 16 MiB per image.

Comic pages may be JPEG, PNG or WebP, up to 16 MiB each. Password-protected and multi-volume RAR archives are not supported. Files with a `.cbz` or `.cbr` extension are recognized as ZIP or RAR by their contents, so mislabeled archives also open without renaming.

Kitty displays covers and pages as images, including inside tmux with graphics passthrough. Terminals without an image protocol can use colored half-blocks. [Detailed format limits](docs/checklist.md#coverage-limits)

### SyncTeX and VimTeX

[![PDF in BOTUI and its LaTeX source in Neovim, with the corresponding formula highlighted](docs/images/synctex-neovim.png)](docs/images/synctex-neovim.png)

The `synctex` executable must be on the `PATH` inherited by BOTUI and your editor. With a standalone TeX Live installation, add its binary directory to your shell's PATH before starting either application; for example:

```sh
export PATH="/opt/texlive/2026/bin/x86_64-linux:$PATH"
```

Compile from the document directory and keep the matching `.synctex.gz` beside the PDF:

```sh
pdflatex -synctex=1 hello.tex
```

**PDF → source:** right-click the page and choose **Go to source**, or hold **Ctrl** and click the left mouse button. Both use the clicked point, including diagrams without selectable text. **F8** uses the visible Vim cursor, highlighted line, or center of the first visible page. The context-menu item appears when the local PDF has a matching `.synctex` or `.synctex.gz` file.

**Neovim: open and reuse windows.** In **F2 → Reader → SyncTeX mode**, select **Neovim · reuse window**. You can start from either application:

- Open `botui hello.pdf` and use **Go to source**, **Ctrl + left click** or **F8**. BOTUI opens Neovim at the source location; later jumps reuse that editor.
- Open `nvim hello.tex` and use VimTeX's **`\lv`** with the configuration below. BOTUI opens the PDF if needed; later jumps reuse its window. Going back to the source returns to the Neovim that sent the jump.

No named socket or manual launch of the second application is needed in this mode. **SyncTeX Neovim terminal** and **SyncTeX BOTUI terminal** in F2 set the launch commands independently. Enter only a terminal prefix, such as `kitty`, `alacritty -e` or `foot`; BOTUI appends the application and its arguments. Leave a field blank for **Auto**, which chooses an available supported terminal. These settings affect new windows only.

**VimTeX setup, for either mode:** put these settings in the VimTeX plugin configuration, before VimTeX initializes:

```lua
vim.g.vimtex_view_method = "general"
vim.g.vimtex_view_general_viewer = "botui"
vim.g.vimtex_view_general_options = "--synctex-forward @line:@col:@tex @pdf"
```

Use **`\lv`** with the default local leader, or `:VimtexView`, to jump from the source cursor to the PDF. With `latexmk` installed, **`\ll`** starts VimTeX's continuous compilation: saving the source updates the PDF and SyncTeX map, and BOTUI reloads the PDF. `\lv` navigates; it does not compile the document. The forward command also works without VimTeX:

```sh
botui --synctex-forward 11:1:hello.tex hello.pdf
```

**Custom command, the default mode:** the existing command remains available under **F2 → Reader → SyncTeX editor command**. Switching to Neovim mode does not erase it. In Custom mode, forward search requires the PDF to be already open in BOTUI; inverse search runs your command:

| Desired behavior | Command to enter in F2 |
| --- | --- |
| Open Neovim in a new Kitty window | `kitty nvim +{line} -- "{file}"` |
| Open Neovim in a new Alacritty window | `alacritty -e nvim +{line} -- "{file}"` |
| Open a graphical editor, such as VS Code | `code --goto "{file}:{line}:{column}"` |

These commands can open the source without an existing editor window. BOTUI launches the configured command in the background; plain `nvim +{line} {file}` does **not** create a terminal or take over BOTUI's terminal. `{file}`, `{line}` and `{column}` are substituted by BOTUI. Leave the setting empty to show the source location only.

To reuse an existing Neovim window **in Custom mode**, start it in another terminal with a named socket:

```sh
nvim --listen /tmp/nvim.sock hello.tex
```

Then use this command in BOTUI's F2 field, without a `kitty` or `alacritty` prefix:

```text
nvim --server /tmp/nvim.sock --remote-send '<C-\><C-n>:execute "edit " . fnameescape("{file}")<CR>:{line}<CR>'
```

This connects to that editor and opens the source at the requested line. It does not start Neovim if the socket is absent. Installing VimTeX alone does not create `/tmp/nvim.sock`. This example handles spaces in paths; it is not intended for filenames containing double quotes or literal Neovim key notation.

SyncTeX maps typeset regions, not every source word individually. For example, a title or author printed by `\maketitle` can lead back to that command rather than to `\title` or `\author`. Several source lines can share one PDF line; a displayed formula may point to its closing command. BOTUI currently uses the first region when SyncTeX returns multiple forward matches.

If a jump does nothing:

- Check `:echo g:vimtex_view_method` — it must be `general`. A later plugin setting such as `zathura` overrides the earlier value. Use `general_viewer` and `general_options`, not `general_cmd`.
- Check `:echo executable('synctex')` — it must return `1`. An editor started before a PATH change retains the old environment.
- In Neovim mode, check the two terminal commands in F2. They should contain a terminal prefix, not `nvim`, `botui` or source placeholders. In Custom mode, check your editor command with a real path and line substituted.
- For the Custom mode named-socket setup, run `nvim --server /tmp/nvim.sock --remote-expr '1'` in a terminal. A connection error means that editor is not listening there.

## Reading

### Layout and text size

Use **1 / 2 / 3** for a single page, a two-page spread or continuous scroll. In Vim these digits are counts; use **Space l 1 / 2 / 3** to change layout. **Space o** opens contents, **Space z** toggles zen mode, and **Space p** toggles its frame and progress. Hiding them frees their space for reading; text reflows while keeping your place in the document.

In two-page text mode, each chapter starts on the left of a new spread. In scroll mode, you can read straight through chapter breaks. The upper border shows the book title and, when available, the current section and its progress. The lower border shows progress through the whole book.

**Space l w** adjusts text page width and the gap between columns. For PDF, DjVu, comics and image-only EPUBs, the same panel controls zoom and spread spacing. Its gap buttons or **[ / ]** set **0–32 terminal cells**; zero joins facing pages. `scan_gap` saves this independently of text spacing. **+ / −** zoom fixed pages, arrows pan, and **Space r 0** restores Fit page (Fit width in scroll mode). Enlarged pages fill the available margins and are clipped only at the reading pane edge.

For text, **F** uses the full available width and **A** aligns text, headings and display formulas. Enable **Heading rules** in **F2 → Reader** for a double line under H1 and a single line under H2.

Text size and typeface come from your terminal: use its font-size controls to enlarge or reduce text. BOTUI reflows the page. **F2 → Reader** controls first-line indentation, paragraph spacing and mouse-wheel step. Drag the contents divider to resize the sidebar.

In Foot/Sixel, fast wheel and touchpad gestures advance through bounded intermediate frames while preserving the requested scrolling distance. Opening a menu or using a navigation key stops queued motion. Large images still take longer to transmit than in Kitty.

A new profile opens text books at full width with Zen off, left alignment and no extra blank lines between paragraphs. **F2 → Reader** groups reading controls, text books, PDF and DjVu, comics and SyncTeX.

Open **F2 → Reader** to set the reading theme and layout for one edition. Text books also have alignment and heading rules. In EPUB and FB2 you can enable **Word hyphenation (EN/RU)** for ordinary prose, and adjust width, first-line indent and paragraph spacing. EPUB supports compact blocks. In the library, the same tab sets defaults. **Use global** restores inheritance for the selected setting. The quick theme and layout controls save the current book. **Space l w → A** previews alignment over the text. **Space l w → H** toggles hyphenation for the current EPUB or FB2. In continuous PDF reading, **Space l w → [ / ]** adjusts the vertical gap down to zero rows.

**F2 → Reader → Display formulas** controls standalone formulas in EPUB and Markdown. **Auto** uses terminal graphics when available, **Graphics** requests a graphical formula, and **Text** always uses the terminal text grid. Formulas remain readable as text when graphic output is unavailable. Inline math stays in the text in all three modes. BOTUI can prepare up to two display formulas on the next page or spread in advance. [Page-turn measurements](docs/benchmarks/2026-12-25-reading.md#first-turn-to-a-formula)

In a PDF, press **Ctrl+P**, **Space P** (uppercase P), or choose **Print document…** in the reading menu (**Space m**) to print the original document. The system print dialog uses Python GI, GTK 3, Cairo and Poppler.

### Themes

**F2 → Appearance → Interface theme** controls shelves, settings and other interface screens. **Space t** changes the reading palette over the open page: ↑/↓ preview a palette, ←/→ choose light/dark, Enter or a click applies, and Escape cancels. The interface starts in Catppuccin Mocha; **Terminal** follows your terminal’s colors.

For PDF, DjVu and image-only EPUB, the reading theme sets the palette for margins and dialogs. Choose page colors separately. **As in document** keeps the original colors, **Invert original** inverts them, and **Use reading theme** applies the selected palette to paper and ink. In **Space t**, press `[` or `]` or click a mode to preview it. **Enter** saves both choices and **Esc** cancels. **F2 → Reader** exposes **PDF reading theme** and **PDF page colors** separately.

**CBZ/CBR artwork always keeps its original colors.** In comics, **Space t** previews only the surrounding background; **F2 → Reader → Comic background** edits the same `comic_background` setting. PDF inversion and recoloring do not affect comics.

**Space l f** switches opaque/transparent page backgrounds; window opacity belongs to the terminal.

### Text, highlights and notes

Drag to select text, double-click a word or triple-click a paragraph (a text block in PDF). Right-click a word or selection for **Copy, Highlight, Search, Translate, Define, Add note** in a small menu beside the text. Right-clicking inside a selection keeps the whole passage. Escape or a click outside closes the menu.

**Define** and **Translate** use the connections selected in [Configuration](#dictionaries-and-translation). They send the chosen text only when requested. Keyboard equivalents and Vim motions are listed below.

Click a saved highlight to open its comment, or choose **Add note** from its context menu. Choose a color with the mouse, enter a comment and click **Save** or press **Ctrl+S**. Enter inserts a newline. Clearing a comment keeps the highlight; deleting both text and color removes the annotation.

Press **Space a r** in a text book or PDF to read the comment at the cursor or selection without editing it.

The highlight and comment editor offers all ten BookOrbit preset colors, with colored names and swatches. Imported custom RGB colors keep their exact value. Click a color or use Tab / Shift+Tab; **No fill** keeps a comment marked by an underline without a colored background.

**Space a a** opens the searchable list of highlights and notes in this book. Choose an entry to jump to it, edit it, change its color or delete it. **Export** saves the book’s annotations as Markdown. Use **Space a p** to add a note to a whole page in a fixed-page document.

From the start screen, press **A** for **Highlights & notes**. Type a book filename, quote or comment to find annotations saved on this device. Enter or click a result to open its passage in the matching edition. Annotations from unavailable files can still be read in the list.

### Return to a passage

**Named bookmarks.** Press **Space b m**, type a name such as `First trip` and press **Enter**. Run `botui --mark "First trip"` to reopen that passage or page. With `botui --marks`, **Enter** opens a bookmark and closing the book returns you to the list. **Delete** asks for confirmation. These bookmarks belong to this profile and require the original file at its saved path. Vim marks and BookOrbit bookmarks are separate.

**Markdown citations.** In **Space a a**, select an annotation and press **C** to copy the quote, its source and a local return link. The citation omits your comment. For a whole-page PDF note, **C** cites the page and **Y** copies the note as plain text.

Pass the full link to `botui --open 'botui://open/…'` in the same profile. Keep the annotation and the original file at its saved path. The link contains no file path or server address. For clickable links on Linux, register the optional [desktop entry](scripts/botui-url.desktop) for `x-scheme-handler/botui`.

### Sync notes with BookOrbit

Each BookOrbit account and edition has its own set of annotations, including in downloaded copies. Older entries with unclear ownership stay local. Back up your BOTUI data before switching to an older version.

Open the edition through BookOrbit to sync passage comments, colors and deletions in both directions, including changes made offline. BOTUI uses exact CFI ranges for text and page coordinates for PDF highlights.

Press **Space a s** to see how many annotations the server has acknowledged. Choose a **Go** row to visit a local, pending or unconfirmed annotation. Choose **Sync now / retry unconfirmed uploads** to send outstanding changes.

Concurrent edits keep both versions. A lost upload response is reconciled against the server before another create is attempted. An EPUB selection can span reader screens within one spine document. A PDF selection can span lines on one physical page. Whole-page PDF notes, selections across PDF pages or EPUB spine documents, and marks without an exact location stay local. **Space a s** shows their counts by reason. BOTUI displays BookOrbit `#RRGGBB` colors exactly and preserves the original color and style on the server when editing a comment.

## Controls

Press **Space**, then the command keys **in sequence**. Menu hints appear after 150 ms by default; commands work immediately. In a submenu, **q / Esc / Backspace** go back; Escape closes the root menu.

Books open without a cursor. **Space c** enables Vim navigation and selection; **v / V** select only in this mode. Escape cancels a pending command or selection, then returns from idle Normal mode to ordinary reading. **Space c** also returns to reading directly. Explicit `[keys]` overrides apply to ordinary EPUB/FB2 reading and do not replace Space commands or Vim motions.

<details>
<summary>All reading, Vim and panel commands</summary>

Commands depend on the document: text actions need selectable text; page zoom, rotation and page notes apply to PDF, DjVu, comics and image-only EPUBs. Text-reader commands below also apply to Markdown unless a format is named explicitly. In ordinary reading, q/Q returns to the source; in Vim use Space q.

| Keys | Action |
| --- | --- |
| `Space c` | Toggle Vim cursor (Normal ↔ reading) |
| `Space m` | Reading menu |
| `Space o` | Contents |
| `Space z` | Zen mode |
| `Space Z` | Toggle full-height Zen (selection controls overlay the last row) |
| `Space p` | Show/hide frame and progress in zen |
| `Space P` / `Ctrl+P` | Print the whole PDF |
| `Space f` | Find in book |
| `Space b a` | Add/remove bookmark |
| `Space b l` | Bookmark list |
| `Space b m` | Save a named bookmark for `botui --marks` or `botui --mark NAME` |
| `Space a y` | Copy selection; Normal: word under cursor |
| `Space a h` | Color highlight |
| `Space a n` | Comment on passage |
| `Space a r` | Read the comment at the cursor or selection without editing it (text books and PDFs) |
| `Space a a` | Highlights and notes |
| `Space a e` | Export annotations to Markdown |
| `Space a s` | BookOrbit annotation sync status / retry |
| `F9` / `Space r v` | Markdown: formatted view / original source |
| `Space a v` | Show/hide note body (text reader) |
| `Space a p` | Page note (PDF/DjVu/comics) |
| `Space d d` | Word definition |
| `Space d t` | Translate selected text |
| `Space l 1` | Single page |
| `Space l 2` | Two-page spread |
| `Space l 3` | Continuous scroll |
| `Space l w` | Text width / column gap; fixed-page zoom / spread gap |
| `Space l f` | Opaque/transparent background |
| `Space l u` | Border style |
| `Space t` | Preview reading theme and fixed-page colors |
| `Space s` | Settings |
| `Space K` | Reload key bindings from `config.toml` |
| `Space ?` | Help |
| `q` / `Q` / `Space q` | Close book and return to its source |
| `Space r c` | Open cover in external viewer |
| `Space r s` | Reading statistics |
| `Space r [` | Jump back |
| `Space r ]` | Jump forward |
| `Space r i` | Links and illustrations (text reader) |
| `Space r t` | Open a data table on this page (EPUB) |
| `+` / `-`, arrows | Zoom and pan an open illustration, or click its controls. |
| `Space r f` | Follow visible links (text reader) |
| `Space r p` | Go to page (PDF/DjVu/comics) |
| `Space r +` | Zoom in (PDF/DjVu/comics) |
| `Space r -` | Zoom out (PDF/DjVu/comics) |
| `Space r 0` | Fit page / fit width in scroll (PDF/DjVu/comics) |
| `Space r r` | Rotate clockwise (PDF/DjVu/comics) |
| `Space r R` | Rotate counterclockwise (PDF/DjVu/comics) |

**Direct navigation in ordinary reading**

| Keys | Action |
| --- | --- |
| `← → / PgUp PgDn` | Navigate pages; arrows also pan fixed pages |
| `↑ ↓ / j k` | Move through text; one line in continuous text scroll |
| `h l` | Previous/next page or horizontal movement |
| `1 / 2 / 3` | Single page / spread / scroll; in Vim: command count |
| `+ / = / -` | PDF/DjVu/comics: zoom in / zoom in / zoom out |
| `Home End` | Start/end (fixed pages: document; Vim: line) |
| `Tab` | Focus visible contents; arrows fold/expand, Enter opens |
| `F1 / F2` | Help / settings |
| `n` / `F3` · `N` / `F4` · `F5` | Next match / previous match / result list |
| `Esc` | Back/close panel; hide search highlight; otherwise reading menu |
| `Ctrl+C` | Copy selected text |

In ordinary reading, **Esc** hides the search highlight without opening the menu. The query and results remain available: `n` / `N`, F3/F4, or choosing a result with F5 shows a match again. Open dialogs, text selections and Vim commands handle Esc first; saved notes and highlights are unchanged.

PDF search highlights each occurrence and brings it into view, including multiple matches on one page. In Vim mode, `n` follows the search direction and `N` reverses it. Search requires an embedded text layer; image-only scans need OCR outside BOTUI.

**Vim — after Space c**

| Keys | Action |
| --- | --- |
| `Space c` | Enter Normal; repeat to return to reading from Normal or Visual |
| `v / V` | Visual / logical line selection |
| `Esc` | Cancel pending command or Visual; idle Normal → reading |
| `h j k l` | Cursor left/down/up/right; j/k follow visible lines |
| `w b e` | Next word / previous word / word end |
| `W B E` | Next / previous / end of a whitespace-separated WORD, keeping punctuation |
| `f / F / t / T` + character | Find forward/backward on the visible line, or stop just before/after the character |
| `; / ,` | Repeat the character search / repeat in the opposite direction |
| `0 ^ $` | Logical line start / first text / end |
| `{ }` | Previous/next paragraph (PDF: text block) |
| `gj gk / g0 g$` | Screen rows / screen row edges (text reader) |
| `gg / G` | Start/end of text (PDF: current page) |
| `y` | Copy selection in Visual; begin copy operator in Normal |
| `yw ye yy y$` | Copy to next word / word end / logical line / line end |
| `yiw yaw yip yap` | Copy inner word / word with space / paragraph |
| `yiW / yaW` | Copy a WORD / WORD with adjacent space |
| `yf… / yt… / yF… / yT…` | Copy through a character motion |
| `i… / a…` after `y` or `v` | Inner / around quotes (`"`, `'`, backtick) or brackets (`()`, `[]`, `{}`, `<>`); `b / B` mean `() / {}` |
| `3j / 3yw / y3w` | Repeat a motion or copy operation; counts can precede the operator or motion |
| `viw / vaw / vip / vap / gv` | Select inner word / word with space / paragraph / restore previous selection |
| `/ ? / n N` | Search forward/backward / next/previous match |
| ``ma / 'a / `a`` | Set named mark a / return to it |
| `Ctrl+O / Ctrl+I` | Jump back / forward |
| `K` | Definition of word/selection |

**Inside panels and editors**

| Keys | Action |
| --- | --- |
| `↑ ↓ / Enter / click` | Choose and activate an item |
| `Esc` | Close panel; editor offers to save/discard unsaved changes |
| `Ctrl+S / Enter` | Note editor: save / new line; clearing the comment keeps its highlight; no text and no color deletes the annotation |
| `Tab` or click a color | Note editor: highlight color; ✓ marks the current choice |
| `[ ] / { }` | Text layout panel: narrow/widen page / decrease/increase column gap |
| `/ / N / H / Y / C / Del / E` | Filter annotations / edit / color / copy text / copy Markdown citation / delete / export |
| `P / L / S / Y / N` | Lookup result: provider / target language / source language / copy / save as note |

</details>

<details>
<summary>Libraries, book cards and command-line options</summary>

| Screen | Keys |
| --- | --- |
| Home | Enter/L: local library; B: BookOrbit; P: OPDS; D: BookOrbit offline; O: OPDS downloads; Q: quit |
| Shelves | /: search; V: grid/list; U: borders; F: background; Enter/click: open; Q/Esc: back; F6: focus navigation |
| BookOrbit | 0: dashboard; 1: books; 2: reading; 3: recent; 4: libraries; 5: collections; 6: authors; 7: series |
| Local library | 1: folders; 2: reading; 3: recent; 4: collections; P: choose folder; R: use as root; A: collection membership; I: file details |
| Collections | BookOrbit: N creates; local: New collection in section 4; Del deletes the selected collection after confirmation |
| BookOrbit card | R: read; D: save; C/cover: external cover viewer; I: synopsis; H: hold/resume; X: reset reading; A: collections; L: reading log; B: related books |
| Offline downloads | Del: delete downloaded copy after confirmation |

```sh
botui [FILE | DIRECTORY]
botui --local [DIRECTORY]
botui --library DIRECTORY
botui --resume
botui --info FILE
botui --toc FILE
botui --chapter NUMBER_OR_TITLE FILE
botui --page N FILE
botui --no-images FILE
botui --open LINK
botui --marks
botui --mark NAME
botui --server URL
botui --opds URL
botui --config-path
botui --check-bookmarks TITLE
botui --help
botui --version
botui --license
```

</details>

## Configuration

**F2** edits settings in the same TOML file used for manual configuration. Run `botui --config-path` to locate it. Reader, appearance, library, BookOrbit and lookup settings are kept together; saving preserves unrelated values and comments.

In `[keymap.reading]`, `b = "Space b a"` makes **b** toggle a bookmark and `q = "nop"` disables lowercase **q** in that mode. Press **Space K** in the reader or library to reload key bindings. **F1** shows the active shortcuts and conflicts. If the bindings are invalid, the previous ones stay active.

### Dictionaries and translation

**F2 → Dictionaries** has separate **Word definitions** and **Translation** lists. Add, edit, test, delete or select a default connection, then choose **Save changes & back**. Free Dictionary and Google Translate are enabled as editable HTTP profiles in the default config. They are not hardcoded providers; you can replace or remove them. An explicitly empty list stays empty.

Choose the connection type that fits your service:

| Type | Configuration |
| --- | --- |
| HTTP API | `provider = "http"`, a URL, the request parameters and the path to text in the response |
| OpenAI-compatible API | `provider = "openai"`, the chat-completions URL and a model; optional key and explanation language |
| Local command | `provider = "command"` and a program/argument array; install the program and its dictionaries separately |

`[lookup]` holds the default `dictionary` and `translation` names and shared languages. Each `[[lookup.profiles]]` block defines one connection; its unique `name` is what the defaults refer to. An empty default name selects the first profile of that purpose. Remove `profiles = []` before adding profile blocks.

A short profile and a longer one use **the same schema**: the longer one supplies optional values or parameters required by that service. For HTTP:

| Field | Meaning |
| --- | --- |
| `name`, `provider`, `endpoint` | Connection name, `"http"`, full service URL |
| `purpose` | `"dictionary"` by default, or `"translation"` |
| `method`, `response_format` | `"GET"` and `"json"` by default; omit unless different |
| `response_path` | Path to JSON strings, such as `/translatedText` or `/*/shortdef/*`; `*` iterates arrays. Empty selects the root. |
| `response_separator` | Defaults to no separator; use `"\n"` for definitions on separate lines |
| `query`, `headers`, `body` | Only the request fields required by the service |
| `api_key` / `key_command` | A key value or a command returning it; the command takes precedence. HTTP sends it only where `{key}` appears. |
| `description` | Optional label for your reference |

Templates use `{text}`, `{source}`, `{target}` and `{key}`. URL/query values are encoded automatically; JSON body placeholders go inside strings. A language choice affects only templates that use it: selecting Russian does not turn an English-only dictionary into a translator. Plain-text responses use `response_format = "text"`.

The complete example below is identical to [config.example.toml](config.example.toml). Free Dictionary and Google Translate are active; Merriam-Webster Collegiate, a custom translator, an OpenAI-compatible server and `sdcv` are commented templates. Merriam-Webster needs a **Collegiate** API key; the template extracts short definitions (`shortdef`). Uncomment its block, supply your key and select its name in `lookup.dictionary`, or enter the same fields in F2. **Test connection with ‘hello’** sends a real request.

Older service-specific profiles are converted once to explicit HTTP fields. New settings are added to older configs without overwriting existing choices. Additional connection fields, language substitutions and credential examples are documented in the config itself.

<details>
<summary>Complete config.toml example</summary>

```toml
# Local library. Uncomment to use a specific folder.
# library_root = "/path/to/books"
local_grid = false
# Width of the navigation sidebar on the bookshelf, in cells. Omit for Auto.
# sidebar_width = 28
# Width of the contents sidebar in an open book, in cells. Omit for Auto.
# contents_width = 24
# Per downloaded edition, in MiB (BookOrbit and OPDS). 0 removes the limit.
max_download_mib = 4096

# Reader defaults. Use "terminal" to follow your terminal's colors.
theme = "terminal"
# Reading palette for PDF, DjVu and image-only EPUB.
scan_theme = "terminal"
# Page colors independently use the original pixels, their inverse, or the reading palette.
scan_page_colors = "original" # original | inverted | theme
# CBZ/CBR background only; artwork always retains its original colors.
# Use terminal or a reading palette ID. F2 and Space t save the same choice.
comic_background = "terminal"
interface_theme = "catppuccin-mocha"
# Optional override. By default, solid Terminal paper follows the active terminal background.
# opaque_color = "#1f2125"
zen = false
# Show frame and progress in zen; hiding them frees space for reading. Toggle with Space p.
zen_progress = false
# Space Z: full-height Zen, with controls over the bottom row.
zen_full_height = false
# PDF/DjVu zoom in percent. In scroll mode 100 fits the reading pane.
scan_zoom = 100
# Custom uses synctex_editor; Neovim opens missing windows and reuses them for jumps both ways.
synctex_mode = "custom" # custom | neovim
# Independent terminal prefixes for new Neovim/PDF windows in Neovim mode. [] means Auto.
# Examples: ["kitty"], ["alacritty", "-e"], ["foot"]. Existing windows are reused.
synctex_nvim_terminal = []
synctex_botui_terminal = []
# Local PDF to LaTeX source: executable and separate arguments. Line/column start at 1.
# synctex_editor = ["code", "--goto", "{file}:{line}:{column}"]
# Space between PDF/DjVu/comic pages in a spread (0–32 terminal cells).
scan_gap = 2
# Blank rows between continuous pages. Set 0 to join their edges.
scan_scroll_gap = 0
# Preferred width of one text page and the space between facing pages, in terminal cells.
page_width = 0 # 0 uses the full available column
text_alignment = "left" # book, left, right, center, justify
# heading_rules = false
# hyphenation = false # English and Russian prose
math_rendering = "auto" # standalone EPUB and Markdown formulas: auto, graphics, text
column_gap = 4
# First line of a prose paragraph in EPUB/FB2, in cells (0–8; 0 disables).
paragraph_indent = 0
# Preserve book spacing in compact EPUB blocks when a paragraph interval is set.
preserve_compact_spacing = true
# Blank lines between paragraphs (0, 1 or 2). Omit to follow the book.
paragraph_spacing = 0
# Default layout for books without a saved mode: auto, single, spread, scroll.
reading_layout = "auto"
# Pagination for text books in Single and Spread: chapter or keep_word.
pagination_mode = "chapter"
opaque_background = false
# Window frames, cover cards and jackets: "rounded", "square", or "none".
borders = "rounded"
preserve_printed_lines = false
hide_inline_images = false
# Lines per mouse-wheel tick in continuous scroll (EPUB/FB2/PDF/DjVu, 1–12).
scroll_lines = 1
# Delay before the Space command menu appears. Fast sequences execute immediately.
leader_delay_ms = 150
# Legacy lookup_command is still read; use lookup.profiles for new configurations.

[bookorbit]
# Remember which navigation groups are folded on a wide screen.
# libraries_collapsed = false
# collections_collapsed = false
server = ""
username = ""
list_view = false
# Uncomment one way to sign in with this account.
# password_command = ["pass", "show", "bookorbit"]
# password = "your password"

# Reader commands use Space; Space c toggles the optional Vim cursor.
# Direct reader navigation and Vim mappings are documented in README and F1.
# Optional explicit single-letter overrides for EPUB/FB2 reading only.
# They never override Space commands or Vim motions. No overrides by default.
[keys]
# x = "next"
# Supported action names:
# next, previous, menu, zen, zen-progress, background, borders, cover, resources,
# statistics, note, notes, export-notes, jump-back, jump-forward, theme, contents,
# search, search-results, next-match, previous-match, bookmark, bookmarks,
# single, spread, scroll, page-layout, wider-gap, narrower-gap,
# wider-margins (alias narrower-page), narrower-margins (alias wider-page), close

# Optional navigation aliases: physical key = existing key in that mode.
# Scope names: reading, pdf (PDF/DjVu), images (comics and illustrations),
# vim, library and dialogs. Letters are case-sensitive. Ctrl, Alt and Shift
# combine with +, for example "Alt+j" = "PageDown". Your aliases appear in F1.
# Text entry and the Space command sequence use their original keys.
# Bind a complete Space command or disable a key with "nop". Space K reloads
# bindings. F1 shows effective shortcuts and conflicts with [keys] or Space.
# [keymap.reading]
# x = "Right"
# b = "Space b a"
# q = "nop"
# [keymap.pdf]
# "Alt+j" = "PageDown"

# Multiple OPDS catalogs. Credentials are optional for public catalogs.
# [[opds]]
# name = "My catalog"
# url = "https://books.example.org/opds"
# username = "reader"
# password_command = ["pass", "show", "books/opds"]
# password = "plain-text alternative"

# F2 → Dictionaries has two independent lists: Word definitions and Translation.
# Add/edit/delete a profile in its list, then Save changes & back.
# These names select the default connection in each list; names must be unique.
[lookup]
dictionary = "English dictionary"
translation = "Google Translate"
source_language = "auto"
target_language = "ru"

# Active defaults are ordinary editable HTTP profiles, not built-in providers.
# Remove a block to remove a connection. Set profiles = [] under [lookup]
# only if there are no [[lookup.profiles]] blocks and you want an empty list.
[[lookup.profiles]]
name = "English dictionary"
purpose = "dictionary"
provider = "http"
endpoint = "https://api.dictionaryapi.dev/api/v2/entries/en/{text}"
response_path = "/*/meanings/*/definitions/*/definition"
response_separator = "\n"

[[lookup.profiles]]
name = "Google Translate"
purpose = "translation"
provider = "http"
endpoint = "https://translate.googleapis.com/translate_a/single"
query = { client = "gtx", sl = "{source}", tl = "{target}", dt = "t", q = "{text}" }
response_path = "/0/*/0"
# Translation segments must join without extra separators.
response_separator = ""

# Additional recipes below are inactive. Add your own in F2 > Dictionaries or below.
# The active Google endpoint is unofficial; availability is not guaranteed.
# Minimal HTTP profile: name, provider, endpoint, response_path for nested JSON.
# purpose defaults to "dictionary"; method defaults to GET; response_format to json.
# description, query, headers, body, api_key and key_command are optional.
# response_separator defaults to "" (concatenation); use "\n" for definitions.
# command profiles need name, provider = "command" and command instead of HTTP fields.
# OpenAI profiles need name, provider = "openai" and model; endpoint has a local default.
# name is unique; description is optional and editable. purpose selects the group.
# HTTP templates: {text}, {source}, {target}, {key}. URL/query values are encoded;
# JSON string values are escaped safely. Headers are passed as configured.
# response_path uses /object/key/0 and * for array items. Empty = JSON root.
# response_format = "text" reads a plain UTF-8 response instead of JSON.
# Supported methods: GET (default), POST, PUT, PATCH, DELETE.
# Optional JSON source: "{source?}" omits its object field for auto/empty source.
# {source:upper}/{target:upper} uppercase language codes; {source:upper?} combines both.

# Example only: an English definitions API, not an installed connection.
# [[lookup.profiles]]
# name = "My English dictionary"
# description = "English definitions"
# purpose = "dictionary"
# provider = "http"
# endpoint = "https://api.dictionaryapi.dev/api/v2/entries/en/{text}"
# method = "GET"
# response_format = "json"
# response_path = "/*/meanings/*/definitions/*/definition"
# response_separator = "\n"

# Merriam-Webster Collegiate: short definitions, not full entries or audio.
# Get a key for the Collegiate product: https://dictionaryapi.com/register/index
# Official schema: https://dictionaryapi.com/products/json#sec-2.shortdef
# [[lookup.profiles]]
# name = "Merriam-Webster Collegiate"
# purpose = "dictionary"
# provider = "http"
# endpoint = "https://www.dictionaryapi.com/api/v3/references/collegiate/json/{text}"
# query = { key = "{key}" }
# api_key = "YOUR-COLLEGIATE-API-KEY"
# response_path = "/*/shortdef/*"
# response_separator = "\n"
# Alternative to api_key: key_command = ["pass", "show", "dictionaries/collegiate"]
# If the API returns spelling suggestions instead of entries, this path has no text.
# It reports "No text at the configured response path"; try another spelling.

# Example only: a custom JSON translation API. Match your service's schema.
# [[lookup.profiles]]
# name = "My translator"
# purpose = "translation"
# provider = "http"
# endpoint = "http://localhost:5000/translate"
# method = "POST"
# query = { version = "1" }
# headers = { Authorization = "Bearer {key}" }
# body = '{"q":"{text}","source":"{source}","target":"{target}"}'
# response_format = "json"
# response_path = "/translatedText"
# response_separator = ""
# key_command = ["pass", "show", "translation/api"]
# api_key = "plain-text alternative"
# key_command takes precedence over api_key. Keep only the method you use.

# OpenAI-compatible chat completions, including a locally hosted server.
# [[lookup.profiles]]
# name = "My explanations"
# description = "Explain the selected word"
# purpose = "dictionary" # or "translation"
# provider = "openai"
# endpoint = "http://localhost:11434/v1/chat/completions"
# model = "your-installed-model"
# target_language = "ru" # Explanation language; empty uses lookup.target_language.
# api_key = "optional key"

# Offline dictionary program (install it and its dictionaries separately).
# [[lookup.profiles]]
# name = "My local dictionary"
# purpose = "dictionary"
# provider = "command"
# command = ["sdcv", "-n", "{text}"]
# Arguments are passed without a shell. Also available: {source}, {target}.
```

</details>

## Development

| Command | What it checks |
| --- | --- |
| `mise run check` | Formatting, Clippy and Rust tests |
| `mise run smoke` | Library and reader workflows in isolated terminal sessions |

Smoke tests need tmux, Python 3.11+, the PDF and DjVu helpers above, and `c44` and `djvm` for test fixtures.

GitHub Actions runs both checks before building the Linux binaries for branches and release tags.

[Architecture](docs/architecture.md) · [Verification checklist](docs/checklist.md) · [Coverage limits](docs/checklist.md#coverage-limits)

[Release notes](CHANGELOG.md)

## Acknowledgments

Thanks to [Bookokrat](https://github.com/bugzmanov/bookokrat) and [BookOrbit](https://github.com/bookorbit/bookorbit) for their ideas and great software.

## License

BOTUI and its generated book jackets use [GPL-3.0-or-later](LICENSE). Covers supplied by books and catalogs retain their original rights.

The RAR decoder [rars](https://github.com/bitplane/rars) uses [Apache-2.0](docs/licenses/rars-Apache-2.0.txt). Component notices are available in **F2 → Legal**, through `botui --license` and in [docs/licenses](docs/licenses/).

Display formulas use [Formulary](https://github.com/ophymx/formulary) and the bundled [STIX Two Math font](crates/app/assets/stix/OFL.txt).
