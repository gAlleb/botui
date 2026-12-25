mod annotation_editor;
mod annotation_sync;
mod appearance;
mod cache;
mod catalog;
mod connection;
mod cover;
mod cover_viewer;
mod diagnostic;
mod inspect;
mod keymap;
mod launch;
mod leader;
mod live_progress;
mod live_search;
mod lookup;
mod named_marks;
mod offline;
mod opds_settings;
mod overlay;
mod passage;
mod picker;
mod preferences;
mod print;
mod prompt;
mod reader;
mod reader_footer;
mod scan;
mod settings;
mod shelf;
mod shell_theme;
mod splitter;
mod stats;
mod synctex;
mod terminal_frame;
mod terminal_input;
mod text_menu;
mod theme;
mod vim;

use std::env;

// The system allocator in static musl builds serializes concurrent EPUB layout
// allocations. Keep the distribution binaries responsive during reflow.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;
use std::error::Error;
use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;

use crossterm::{
    cursor::{Hide, Show},
    event::{DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture},
    execute,
    style::ResetColor,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::layout::Rect;

use terminal_frame::AppTerminal;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

const HELP: &str = "\
Usage: botui [FILE | DIRECTORY]
       botui [OPTION]

With no arguments, choose a book source.

Options:
  --local [DIRECTORY]      open the local library
  --library DIRECTORY      open DIRECTORY as the local library
  --page N FILE            open a physical page (starting at 1)
  --chapter N|TITLE FILE   open a numbered contents entry or a unique title
  --no-images FILE         hide inline images for this reading session
  --info FILE              print title, authors, format and file size
  --toc FILE               print the numbered outline (page numbers for PDF and DjVu)
  --marks                  browse named bookmarks across local books
  --mark NAME              open a named bookmark directly
  --open LINK              open a local botui:// citation link
  --resume                 reopen the last unfinished local book or download
  --server URL             open a BookOrbit server
  --opds URL               open an OPDS catalog
  --config-path            print the location of config.toml
  --check-bookmarks TITLE  inspect server bookmarks without editing them
  --synctex-forward LINE:COLUMN:SOURCE OUTPUT.pdf
                           show a LaTeX source position in an open PDF
  --license                print license texts
  -h, --help               print this help
  -V, --version            print the version
  -- PATH                  open PATH even if it starts with -

In the program: F1 lists the keys of every screen, F2 opens settings,
Space opens the command menu. See README.md and docs/guide.md.
";

struct Screen;

impl Screen {
    fn enter() -> io::Result<(Self, AppTerminal)> {
        offline::reconnect::start();
        Self::local()
    }

    fn local() -> io::Result<(Self, AppTerminal)> {
        crate::settings::detect_terminal();
        enable_raw_mode()?;
        // Keep the guard alive through partial setup, input errors and unwinding.
        let guard = Self;
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            Hide,
            EnableMouseCapture,
            crossterm::event::EnableFocusChange,
            EnableBracketedPaste
        )?;
        // Keep resize events arriving between the first size query and the first input read.
        terminal_input::listen_for_resize()?;
        let terminal = AppTerminal::new()?;
        Ok((guard, terminal))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            crossterm::event::DisableFocusChange,
            DisableBracketedPaste,
            DisableMouseCapture,
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BookExit {
    Close,
    Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibraryExit {
    Back,
    Home,
    Quit,
}

enum Start {
    Shelf(Option<String>),
    Opds(String),
    Local(Option<PathBuf>),
    File(PathBuf),
    Open(PathBuf, launch::Options),
    Resume,
    Citation(String),
    Marks(Option<String>),
    Inspect(PathBuf, bool),
    SyncTex(String, PathBuf),
    Help,
    Version,
    License,
    ConfigPath,
    CheckBookmarks(String),
}

fn arguments() -> Result<Start> {
    let mut args = env::args_os().skip(1);
    let start = match args.next() {
        None => Start::Shelf(None),
        Some(v) if v == "--resume" => Start::Resume,
        Some(v) if v == "--marks" => Start::Marks(None),
        Some(v) if v == "--mark" => Start::Marks(Some(
            args.next()
                .and_then(|v| v.into_string().ok())
                .ok_or("Supply a bookmark name")?,
        )),
        Some(v) if v == "--open" => Start::Citation(
            args.next()
                .and_then(|v| v.into_string().ok())
                .ok_or("Supply a BOTUI citation link")?,
        ),
        Some(v) if v == "--page" || v == "--chapter" || v == "--no-images" => {
            let (path, options) = launch::parse(std::iter::once(v).chain(&mut args))?;
            Start::Open(path, options)
        }
        Some(v) if v == "--info" || v == "--toc" => Start::Inspect(
            args.next().map(PathBuf::from).ok_or("Supply a book file")?,
            v == "--toc",
        ),
        Some(v) if v == "--synctex-forward" => Start::SyncTex(
            args.next()
                .and_then(|v| v.into_string().ok())
                .ok_or("Expected LINE:COLUMN:SOURCE")?,
            args.next()
                .map(PathBuf::from)
                .ok_or("Expected the path to an open local PDF")?,
        ),
        Some(v) if v == "--check-bookmarks" => Start::CheckBookmarks(
            args.next()
                .ok_or("Supply a book title after --check-bookmarks")?
                .into_string()
                .map_err(|_| "Invalid title")?,
        ),
        Some(v) if v == "--license" => Start::License,
        Some(v) if v == "--config-path" => Start::ConfigPath,
        Some(v) if v == "--help" || v == "-h" => Start::Help,
        Some(v) if v == "--version" || v == "-V" => Start::Version,
        Some(v) if v == "--opds" => Start::Opds(
            args.next()
                .ok_or("Supply the OPDS feed URL")?
                .into_string()
                .map_err(|_| "Invalid address")?,
        ),
        Some(v) if v == "--local" => Start::Local(args.next().map(PathBuf::from)),
        Some(v) if v == "--library" => Start::Local(Some(PathBuf::from(
            args.next().ok_or("Supply a library directory")?,
        ))),
        Some(v) if v == "--server" => {
            let server = args.next().ok_or("Supply the server URL after --server")?;
            Start::Shelf(Some(
                server.into_string().map_err(|_| "Invalid server address")?,
            ))
        }
        Some(v) if v == "--" => {
            let path = PathBuf::from(args.next().ok_or("Supply a file or directory after --")?);
            if path.is_dir() {
                Start::Local(Some(path))
            } else {
                Start::File(path)
            }
        }
        Some(v) if v.to_string_lossy().starts_with('-') => {
            return Err(format!("Unknown option {}. See botui --help", v.to_string_lossy()).into());
        }
        Some(v) if PathBuf::from(&v).is_dir() => Start::Local(Some(PathBuf::from(v))),
        Some(v) => Start::File(PathBuf::from(v)),
    };
    if args.next().is_some() {
        return Err("Unexpected extra argument. Quote paths containing spaces.".into());
    }
    Ok(start)
}

#[derive(Default, Clone, Copy)]
struct ReadingStart<'a> {
    server: Option<&'a botui_bookorbit::progress::Progress>,
    annotation: Option<&'a shelf::NoteId>,
    jump: Option<botui_core::Anchor>,
    scan_offset: u16,
    no_images: bool,
}

fn open_book(
    term: &mut AppTerminal,
    path: &std::path::Path,
    notices: &mut Vec<String>,
) -> Result<BookExit> {
    open_local_doc(term, path, None, notices, ReadingStart::default())
}

fn open_local_doc(
    term: &mut AppTerminal,
    path: &std::path::Path,
    document: Option<botui_core::Document>,
    notices: &mut Vec<String>,
    launch: ReadingStart<'_>,
) -> Result<BookExit> {
    let open = || -> Result<botui_core::Document> {
        match document {
            Some(doc) => Ok(doc),
            None => botui_formats::open_document(path),
        }
    };
    let absolute = path.canonicalize()?;
    let path = absolute.as_path();
    let copy = offline::Copy::open(path)?;
    let base = copy.as_ref().map(offline::Copy::starting_position);
    let start = ReadingStart {
        server: base.as_ref(),
        ..launch
    };
    let position = || {
        crate::annotation_sync::store_for(path, None)
            .ok()
            .and_then(|store| store.load().ok().flatten())
            .map(|s| (s.anchor, s.scan_offset))
    };
    let before = launch.jump.and_then(|_| position());
    let (change, percent, exit) =
        if let Some(kind) = botui_formats::FileKind::from_path(path).filter(|k| !k.readable()) {
            let source = if copy.is_some() {
                scan::Source::Catalog
            } else {
                scan::Source::Local
            };
            scan::read_pages(term, path, kind, notices, start, source, None)?
        } else {
            let (change, pct, exit) =
                reader::read_server(term, path, open()?, notices, start, None, None)?;
            (change, Some(pct), exit)
        };
    if let Some(p) = percent
        && (launch.jump.is_none() || position() != before)
        && let Err(e) = botui_store::HistoryEntry::record(path, p)
    {
        notices.push(e.to_string());
    }
    if let (Some(copy), Some(change)) = (copy, change) {
        copy.queue(path, change)?;
    }
    Ok(exit)
}

fn direct_book(
    term: &mut AppTerminal,
    path: &std::path::Path,
    doc: Option<botui_core::Document>,
    notices: &mut Vec<String>,
    resume: bool,
    launch: ReadingStart<'_>,
) -> Result<()> {
    if open_local_doc(term, path, doc, notices, launch)? == BookExit::Back && !resume {
        let mut picker = picker::Picker::at_file(path)?;
        if browse_picker(term, notices, &mut picker)? != LibraryExit::Quit {
            bookorbit_shelf(term, None, notices)?;
        }
    }
    Ok(())
}

fn local_library(
    term: &mut AppTerminal,
    notices: &mut Vec<String>,
    root: Option<PathBuf>,
) -> Result<LibraryExit> {
    let saved = settings::Settings::load()?.library_root;
    let dir = if let Some(path) = root {
        let path = path.canonicalize()?;
        if !path.is_dir() {
            return Err("Expected a library directory".into());
        }
        settings::Settings::update(|s| s.library_root = Some(path.clone()))?;
        path
    } else {
        saved
            .or_else(|| {
                env::var_os("HOME")
                    .map(|h| PathBuf::from(h).join("Books"))
                    .filter(|p| p.is_dir())
            })
            .unwrap_or(env::current_dir()?)
    };
    browse(term, notices, dir)
}

fn browse(term: &mut AppTerminal, notices: &mut Vec<String>, dir: PathBuf) -> Result<LibraryExit> {
    let mut picker = match picker::Picker::new(dir.clone()) {
        Ok(p) => p,
        Err(e) => {
            let mut p = picker::Picker::new(env::current_dir()?)?;
            p.error = Some(format!("{} — {e}", dir.display()));
            p
        }
    };
    browse_picker(term, notices, &mut picker)
}

fn browse_downloads(
    term: &mut AppTerminal,
    notices: &mut Vec<String>,
    source: cache::Source,
) -> Result<LibraryExit> {
    let dir = cache::downloads()?;
    std::fs::create_dir_all(&dir)?;
    let mut picker = picker::Picker::downloads(dir, source)?;
    browse_picker(term, notices, &mut picker)
}

fn browse_picker(
    term: &mut AppTerminal,
    notices: &mut Vec<String>,
    picker: &mut picker::Picker,
) -> Result<LibraryExit> {
    loop {
        match picker.choose(term)? {
            picker::Choice::Leave(exit) => return Ok(exit),
            picker::Choice::Open(path) => {
                if let Err(err) = open_book(term, &path, notices) {
                    picker.error = Some(format!("{} — {err}", path.display()));
                }
            }
        }
    }
}

fn opds_shelf(
    term: &mut AppTerminal,
    url: String,
    notices: &mut Vec<String>,
) -> Result<LibraryExit> {
    let catalogs = settings::Settings::load()?.opds;
    let configured = if url.is_empty() && !catalogs.is_empty() {
        let mut rows: Vec<_> = catalogs.iter().map(|c| c.name.clone()).collect();
        rows.push("Other catalog…".into());
        let Some(i) = prompt::choose(term, "Open OPDS catalog", &rows, 0)? else {
            return Ok(LibraryExit::Back);
        };
        catalogs.get(i).cloned()
    } else {
        catalogs.into_iter().find(|c| c.url == url)
    };
    let mut shelf = shelf::Shelf::opds(url);
    if let Some(c) = configured {
        shelf.open_opds(c);
    }
    loop {
        let exit = match shelf.choose(term)? {
            shelf::Selection::Leave(exit) => return Ok(exit),
            shelf::Selection::Book(f, _) => {
                let read = (|| -> Result<()> {
                    match botui_formats::FileKind::from_path(&f) {
                        Some(k) if !k.readable() => {
                            scan::read_pages(
                                term,
                                &f,
                                k,
                                notices,
                                ReadingStart::default(),
                                scan::Source::Catalog,
                                None,
                            )?;
                        }
                        _ => {
                            reader::read_server(
                                term,
                                &f,
                                botui_formats::open_document(&f)?,
                                notices,
                                ReadingStart::default(),
                                None,
                                None,
                            )?;
                        }
                    }
                    Ok(())
                })();
                if let Err(e) = read {
                    shelf.set_error(e.to_string());
                }
                continue;
            }
            shelf::Selection::Downloads(source) => browse_downloads(term, notices, source)?,
            shelf::Selection::Local => local_library(term, notices, None)?,
            shelf::Selection::Annotations => {
                shelf.browse_annotations(term, notices)?;
                continue;
            }
            shelf::Selection::Opds => return Ok(LibraryExit::Back),
        };
        if exit != LibraryExit::Back {
            return Ok(exit);
        }
    }
}
fn bookorbit_shelf(
    term: &mut AppTerminal,
    server: Option<String>,
    notices: &mut Vec<String>,
) -> Result<()> {
    let connection = settings::Settings::load()?.bookorbit;
    let explicit_server = server.is_some();
    let address = server
        .or_else(|| env::var("BOTUI_SERVER").ok())
        .unwrap_or_else(|| connection.server.clone());
    let user = if address.trim_end_matches('/') == connection.server.trim_end_matches('/') {
        connection.username.clone()
    } else {
        String::new()
    };
    let mut shelf = shelf::Shelf::new(address, user);
    if explicit_server {
        shelf.focus_bookorbit();
    }
    shelf.grid_view = !connection.list_view;
    shelf.credentials = Some(connection);
    let mut pending = None;
    loop {
        let selection = match pending.take() {
            Some(selection) => selection,
            None => shelf.choose(term)?,
        };
        let exit = match selection {
            shelf::Selection::Leave(_) => {
                if let Some(message) = shelf.take_exit_warning() {
                    notices.push(message);
                }
                return Ok(());
            }
            shelf::Selection::Opds => opds_shelf(term, String::new(), notices)?,
            shelf::Selection::Downloads(source) => browse_downloads(term, notices, source)?,
            shelf::Selection::Local => local_library(term, notices, None)?,
            shelf::Selection::Annotations => {
                shelf.browse_annotations(term, notices)?;
                continue;
            }
            shelf::Selection::Book(file, base) => {
                if base.is_none() && offline::Copy::open(&file)?.is_some() {
                    if let Err(e) = open_book(term, &file, notices) {
                        shelf.set_error(e.to_string());
                    }
                    continue;
                }
                let mut base = base;
                loop {
                    let mut live = base.clone().and_then(|p| shelf.live_progress(&file, p));
                    let at = notices.len();
                    let read = (|| -> Result<Option<botui_bookorbit::progress::Move>> {
                        let (change, percent) = if let Some(k) =
                            botui_formats::FileKind::from_path(&file).filter(|k| !k.readable())
                        {
                            let (change, percent, _) = scan::read_pages(
                                term,
                                &file,
                                k,
                                notices,
                                ReadingStart {
                                    server: base.as_ref(),
                                    ..Default::default()
                                },
                                scan::Source::Catalog,
                                live.as_mut(),
                            )?;
                            (change, percent)
                        } else {
                            let (change, percent, _) = reader::read_server(
                                term,
                                &file,
                                botui_formats::open_document(&file)?,
                                notices,
                                ReadingStart {
                                    server: base.as_ref(),
                                    ..Default::default()
                                },
                                shelf.bookmarks.as_mut(),
                                live.as_mut(),
                            )?;
                            (change, Some(percent))
                        };
                        // Only an actual reading session belongs in --resume. Prefetching
                        // with D or refreshing an offline position must not reorder history.
                        if let shelf::EditionPath::Local(path) = &file
                            && let Some(percent) = percent
                            && let Err(e) = botui_store::HistoryEntry::record(path, percent)
                        {
                            notices.push(e.to_string());
                        }
                        Ok(change)
                    })();
                    let read = if let Some(mut sync) = live {
                        sync.collect()?;
                        if Some(&sync.base) != base.as_ref() {
                            shelf.synced(&sync.base);
                        }
                        base = Some(sync.base);
                        if sync.reopen {
                            continue;
                        }
                        read.map(|_| sync.pending)
                    } else {
                        read
                    };
                    match read {
                        Ok(Some(change)) => {
                            if let Some(p) = base {
                                shelf.save_move(file.to_path_buf(), p, change)
                            }
                        }
                        Ok(None) => {
                            if let Some(msg) = notices.get(at) {
                                shelf.set_error(msg.clone());
                            }
                        }
                        Err(e) => shelf.set_error(format!("Could not open book: {e}")),
                    }
                    break;
                }
                continue;
            }
        };
        pending = shelf.library_exit(exit);
    }
}

fn run() -> Result<()> {
    let start = arguments()?;
    if matches!(start, Start::License) {
        print!(
            "BOTUI · GPL-3.0-or-later\n\n{}\nFormulary\n{}\nSTIX Two Math\n{}",
            include_str!("../../../LICENSE"),
            include_str!("../../../docs/licenses/formulary-MIT.txt"),
            include_str!("../assets/stix/OFL.txt")
        );
        return Ok(());
    }
    if matches!(start, Start::Help) {
        print!("{HELP}");
        return Ok(());
    }
    if matches!(start, Start::Version) {
        println!("botui {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let Start::SyncTex(position, pdf) = &start {
        return Ok(synctex::forward(position, pdf)?);
    }
    if let Start::Inspect(path, toc) = &start {
        return inspect::print(path, *toc, io::stdout().lock());
    }
    if let Start::Marks(name) = &start {
        return named_marks::open(name.as_deref());
    }
    if let Start::Citation(link) = &start {
        return passage::open(link);
    }
    settings::Settings::initialize()?;
    if let Start::CheckBookmarks(title) = &start {
        return diagnostic::bookmarks(title).map_err(|e| -> Box<dyn Error> { e });
    }
    if matches!(start, Start::ConfigPath) {
        println!("{}", settings::path()?.display());
        return Ok(());
    }
    let resume = matches!(start, Start::Resume);
    let start = if resume {
        let entry = botui_store::HistoryEntry::last_unfinished()?
            .ok_or("No unfinished local books. Open a file or choose a local library first.")?;
        Start::File(entry.path)
    } else {
        start
    };
    let (path, options) = match &start {
        Start::File(p) => (Some(p.clone()), None),
        Start::Open(p, options) => (Some(p.clone()), Some(options)),
        _ => (None, None),
    };
    if let Some((file, kind)) = path.as_deref().and_then(|p| {
        botui_formats::FileKind::from_path(p)
            .filter(|k| !k.readable())
            .map(|k| (p, k))
    }) {
        let metadata = std::fs::metadata(file).map_err(|e| format!("{} — {e}", file.display()))?;
        if !metadata.is_file() {
            return Err("Expected a book file".into());
        }
        let launch = options
            .map(|o| o.resolve(file, None))
            .transpose()?
            .unwrap_or_default();
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            let (_screen, mut terminal) = Screen::enter()?;
            let mut notices = vec![];
            direct_book(&mut terminal, file, None, &mut notices, resume, launch)?;

            drop(_screen);
            for n in notices {
                eprintln!("botui: {n}");
            }
        } else {
            println!(
                "{} · {} · {} bytes. Open in a terminal to read.",
                file.display(),
                kind.label(),
                metadata.len()
            );
        }
        return Ok(());
    }
    // Report book errors even if the process was launched without a terminal.
    let opened = path
        .map(|p| {
            let doc =
                botui_formats::open_document(&p).map_err(|e| format!("{} — {e}", p.display()))?;
            let launch = options
                .map(|o| o.resolve(&p, Some(&doc)))
                .transpose()?
                .unwrap_or_default();
            Ok::<_, Box<dyn Error>>((p, doc, launch))
        })
        .transpose()?;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Open botui in an interactive terminal to read.".into());
    }

    let mut notices = Vec::new();
    {
        let (_screen, mut terminal) = Screen::enter()?;
        match opened {
            Some((path, doc, launch)) => direct_book(
                &mut terminal,
                &path,
                Some(doc),
                &mut notices,
                resume,
                launch,
            )?,
            None => match start {
                Start::Shelf(server) => bookorbit_shelf(&mut terminal, server, &mut notices)?,
                Start::Opds(url) => {
                    if opds_shelf(&mut terminal, url, &mut notices)? != LibraryExit::Quit {
                        bookorbit_shelf(&mut terminal, None, &mut notices)?;
                    }
                }
                Start::Local(root) => {
                    if local_library(&mut terminal, &mut notices, root)? != LibraryExit::Quit {
                        bookorbit_shelf(&mut terminal, None, &mut notices)?;
                    }
                }
                _ => unreachable!("file and help handled before entering terminal"),
            },
        }
    }
    for notice in notices {
        eprintln!("botui: {notice}");
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("botui: {err}");
            ExitCode::FAILURE
        }
    }
}
