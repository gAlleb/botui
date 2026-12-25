mod annotations;
pub(crate) use annotations::NoteId;
pub(crate) mod background;
mod collections;
pub(crate) mod covers;
mod dashboard;
mod detail;
pub(crate) mod gallery;
mod home;
mod login;
use botui_bookorbit::browse::{Directory, DirectoryPage, Group};
mod native;
mod opds;
mod rail;
mod reading_log;
mod search;
mod view;

use crate::catalog::{Book, BookFile};
use botui_bookorbit::progress::{Move, Progress};
use botui_bookorbit::{BookOrbit, BooksPage, Collection, Library, Session};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use native::{book_rows, fetch_books};
use ratatui::{
    layout::{Position, Rect},
    widgets::ListState,
};
use std::{
    io,
    sync::{Arc, atomic::AtomicBool, mpsc::TryRecvError},
    time::{Duration, Instant},
};
use tempfile::TempPath;

use crate::{AppTerminal, cache::Source};
use background::{Ticket, Worker};

pub(crate) enum EditionPath {
    Temporary(TempPath),
    Local(std::path::PathBuf),
}

impl std::ops::Deref for EditionPath {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Temporary(path) => path,
            Self::Local(path) => path,
        }
    }
}

pub(crate) enum Selection {
    Annotations,
    Downloads(Source),
    Opds,
    Local,
    Book(EditionPath, Option<Progress>),
    Leave(crate::LibraryExit),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Dashboard,
    Groups(Directory),
    All,
    Libraries,
    Collections,
    Reading,
    Recent,
}

impl Tab {
    const ALL: [Self; 8] = [
        Self::Dashboard,
        Self::All,
        Self::Reading,
        Self::Recent,
        Self::Libraries,
        Self::Collections,
        Self::Groups(Directory::Authors),
        Self::Groups(Directory::Series),
    ];
    fn titles(self) -> [&'static str; 3] {
        match self {
            Self::Dashboard => ["Dashboard", "Home", "H"],
            Self::Groups(Directory::Authors) => ["Authors", "Authors", "A"],
            Self::Groups(Directory::Series) => ["Series", "Series", "S"],
            Self::All => ["All books", "Books", "All"],
            Self::Reading => ["Currently reading", "Reading", "R"],
            Self::Recent => ["Recently added", "New", "+"],
            Self::Libraries => ["Libraries", "Libs", "L"],
            Self::Collections => ["Collections", "Lists", "C"],
        }
    }
    fn adjacent(self, forward: bool) -> Self {
        let i = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(i + if forward { 1 } else { Self::ALL.len() - 1 }) % Self::ALL.len()]
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Scope {
    Group(Directory, Group),
    All,
    Library(Library),
    Collection(Collection),
    Reading,
    Recent,
}
impl Scope {
    fn name(&self) -> &str {
        match self {
            Self::Group(_, g) => &g.name,
            Self::All => "All books",
            Self::Reading => "Currently reading",
            Self::Recent => "Recently added",
            Self::Library(lib) => &lib.name,
            Self::Collection(c) => &c.name,
        }
    }
    fn tab(&self) -> Tab {
        match self {
            Self::Group(d, _) => Tab::Groups(*d),
            Self::Reading => Tab::Reading,
            Self::Recent => Tab::Recent,
            Self::All => Tab::All,
            Self::Library(_) => Tab::Libraries,
            Self::Collection(_) => Tab::Collections,
        }
    }
}

#[derive(Clone)]
enum Command {
    Annotations,
    Borders,
    Downloads(Source),
    Background,
    Opds,
    Feed(botui_opds::Address),
    InlineFeed(String, Arc<Vec<botui_opds::Entry>>),
    NoAcquisition,
    Membership {
        book: u64,
        collection: u64,
        add: bool,
    },
    SessionDetail(String),
    Connect,
    OpenTab(Tab),
    Books(Scope, u32),
    Files(Book),
    File(BookFile),
    Back,
    Local,
    Quit,
    Info,
}

struct Row {
    label: String,
    action: Command,
}

impl Row {
    fn new(label: impl Into<String>, action: Command) -> Self {
        Self {
            label: single_line(label.into()),
            action,
        }
    }
}

enum Section {
    Memberships(u64),
    ReadingLog {
        book: u64,
        next: Option<u32>,
        seen: std::collections::HashSet<u64>,
    },
    Dashboard(dashboard::Dashboard),
    Groups {
        directory: Directory,
        query: String,
        total: u64,
        next: Option<u32>,
    },
    Feed {
        next: Option<botui_opds::Address>,
        visited: std::collections::HashSet<botui_opds::Address>,
    },
    Home,
    Libraries,
    Collections,
    Books {
        scope: Scope,
        page: u32,
        has_next: bool,
    },
    Files(Book),
}

enum Tail {
    ReadingLog(botui_bookorbit::reading_log::ReadingLog),
    Groups(DirectoryPage),
    Books(BooksPage),
    Feed(botui_opds::Address, Box<botui_opds::Feed>),
}

struct Pane {
    collection_changed: bool,
    live_search: Option<Box<search::Panel>>,
    section: Section,
    title: String,
    rows: Vec<Row>,
    tail: Option<Ticket<botui_bookorbit::Result<Tail>>>,
    tail_error: bool,
    search: Option<botui_opds::Search>,
    selection: ListState,
}
impl Pane {
    fn new(section: Section, title: impl Into<String>, rows: Vec<Row>) -> Self {
        let selection = ListState::default().with_selected((!rows.is_empty()).then_some(0));
        Self {
            section,
            collection_changed: false,
            live_search: None,
            tail: None,
            tail_error: false,
            search: None,
            title: single_line(title.into()),
            rows,
            selection,
        }
    }
    fn home(connected: bool) -> Self {
        let mut rows = vec![
            Row::new("Browse local library…", Command::Local),
            Row::new(
                if connected {
                    "Dashboard"
                } else {
                    "Connect to BookOrbit"
                },
                if connected {
                    Command::OpenTab(Tab::Dashboard)
                } else {
                    Command::Connect
                },
            ),
            Row::new("Open OPDS catalog…", Command::Opds),
            Row::new(
                Source::BookOrbit.label(),
                Command::Downloads(Source::BookOrbit),
            ),
            Row::new(Source::Opds.label(), Command::Downloads(Source::Opds)),
            Row::new("Highlights & notes…", Command::Annotations),
        ];
        if connected {
            rows.push(Row::new("Change connection…", Command::Connect));
        }
        Self::new(Section::Home, "Library", rows)
    }
    fn move_by(&mut self, delta: isize) {
        if let Some(i) = self.selection.selected() {
            self.selection.select(Some(
                i.saturating_add_signed(delta).min(self.rows.len() - 1),
            ));
        }
    }
    fn action(&self) -> Option<Command> {
        self.selection
            .selected()
            .and_then(|i| self.rows.get(i))
            .map(|r| r.action.clone())
    }
    fn restore_position(&mut self, previous: Self) {
        let old_index = previous.selection.selected().unwrap_or(0);
        let (range, preferred_index) = match (&self.section, &previous.section) {
            (Section::Dashboard(current), Section::Dashboard(old)) => {
                current.restored_shelf(old, old_index)
            }
            _ => None,
        }
        .unwrap_or((0..self.rows.len(), old_index));
        let action = previous.action();
        let index = self
            .rows
            .iter()
            .enumerate()
            .filter(|(i, _)| range.contains(i))
            .filter(|(_, row)| match (&action, &row.action) {
                (Some(Command::Files(a)), Command::Files(b)) => a.id == b.id,
                (Some(Command::Books(a, _)), Command::Books(b, _)) => a == b,
                _ => false,
            })
            .min_by_key(|(i, _)| i.abs_diff(preferred_index))
            .map(|(i, _)| i)
            .or_else(|| (!self.rows.is_empty()).then(|| preferred_index.min(self.rows.len() - 1)));
        self.selection = previous.selection;
        self.selection.select(index);
        self.live_search = previous.live_search;
    }
}

enum Loaded {
    Memberships(u64, Vec<botui_bookorbit::collections::Membership>),
    CollectionChanged(Option<u64>),
    ReadingLog(u64, botui_bookorbit::reading_log::ReadingLog),
    Dashboard(dashboard::Dashboard, Vec<Row>),
    Groups(Directory, String, DirectoryPage),
    Feed(
        Arc<botui_opds::Catalog>,
        Box<botui_opds::Feed>,
        botui_opds::Address,
    ),
    Login {
        server: String,
        username: String,
        session: Session,
        offline_notice: Option<String>,
    },
    Collections(Vec<Collection>),
    Libraries(Vec<Library>),
    Books(Scope, BooksPage),
    File(TempPath, Option<Progress>, Option<String>),
    NativeFile(
        std::path::PathBuf,
        Option<Progress>,
        Option<String>,
        Option<crate::reader::bookmarks::ServerMarks>,
    ),
    Kept(Source, Option<String>),
    Status(
        u64,
        botui_bookorbit::detail::UserStatus,
        bool,
        Option<String>,
    ),
    Moved {
        saved: bool,
        file: u64,
        percent: u8,
    },
    LoggedOut {
        quit: bool,
        warning: Option<String>,
    },
}

#[derive(Clone, Copy)]
enum AfterSave {
    Back,
    Home,
    Quit,
}

struct Pending {
    started: Instant,
    tab: Option<Tab>,
    open_selection: bool,
    return_depth: Option<usize>,
    restore_view: bool,
    title: &'static str,
    closing: bool,
    saving: bool,
    transfer: Option<(Arc<botui_transfer::Progress>, &'static str)>,
    work: Ticket<botui_bookorbit::Result<Loaded>>,
}

pub(crate) struct Shelf {
    pub(crate) bookmarks: Option<crate::reader::bookmarks::ServerMarks>,
    is_opds: bool,
    pub(crate) credentials: Option<crate::connection::Connection>,
    links: opds::Links,
    catalog: Option<Arc<botui_opds::Catalog>>,
    server: String,
    username: String,
    session: Option<Arc<Session>>,
    stack: Vec<Pane>,
    login: Option<login::Login>,
    info: Option<String>,
    notice: Option<String>,
    exit_warning: Option<String>,
    after_save: Option<AfterSave>,
    worker: Worker,
    // A cancelled socket can still be waiting for its next read or timeout.
    // Catalog navigation remains available while that edition worker unwinds.
    downloads: Worker,
    pending: Option<Pending>,
    covers: covers::Covers,
    rail: rail::Rail,
    card: detail::Card,
    dirty_shelves: [bool; 2],
    grid: Option<gallery::Grid>,
    pub(crate) grid_view: bool,
    view_button: Rect,
    list_area: Rect,
    back_button: Rect,
    home_button: Rect,
    quit_button: Rect,
    file_button: Rect,
    keep_button: Rect,
    new_collection_button: Rect,
    delete_collection_button: Rect,
    tab_buttons: [Rect; Tab::ALL.len()],
    prefs_buttons: crate::preferences::Buttons,
    home_hits: Vec<(Rect, usize)>,
    home_controls: Vec<(Rect, Command)>,
    search_button: Rect,
}

const PAGE_SIZE: u32 = 24;

impl Shelf {
    pub fn new(server: String, username: String) -> Self {
        Self {
            server,
            username,
            is_opds: false,
            credentials: None,
            bookmarks: None,
            catalog: None,
            links: opds::Links::default(),
            session: None,
            stack: vec![Pane::home(false)],
            login: None,
            info: None,
            notice: None,
            exit_warning: None,
            after_save: None,
            worker: Worker::new(),
            downloads: Worker::new(),
            pending: None,
            covers: covers::Covers::new(),
            rail: rail::Rail::saved(),
            card: Default::default(),
            dirty_shelves: [false; 2],
            grid: None,
            grid_view: true,
            view_button: Rect::default(),
            list_area: Rect::default(),
            back_button: Rect::default(),
            home_button: Rect::default(),
            quit_button: Rect::default(),
            file_button: Rect::default(),
            keep_button: Rect::default(),
            new_collection_button: Rect::default(),
            delete_collection_button: Rect::default(),
            tab_buttons: [Rect::default(); Tab::ALL.len()],
            prefs_buttons: Default::default(),
            home_hits: vec![],
            home_controls: vec![],
            search_button: Rect::default(),
        }
    }

    pub fn set_error(&mut self, message: String) {
        self.notice = Some(message);
    }
    pub fn take_exit_warning(&mut self) -> Option<String> {
        self.exit_warning.take()
    }

    fn current(&self) -> &Pane {
        self.stack.last().expect("home always present")
    }
    fn current_mut(&mut self) -> &mut Pane {
        self.stack.last_mut().expect("home always present")
    }

    fn fetch(
        &mut self,
        title: &'static str,
        task: impl FnOnce(&AtomicBool) -> botui_bookorbit::Result<Loaded> + Send + 'static,
    ) {
        self.pending = Some(Pending {
            started: Instant::now(),
            tab: None,
            open_selection: false,
            return_depth: None,
            restore_view: false,
            title,
            closing: false,
            saving: false,
            transfer: None,
            work: self.worker.start(task),
        });
    }

    fn fetch_edition(
        &mut self,
        title: &'static str,
        advertised: Option<u64>,
        keep: bool,
        task: impl FnOnce(&AtomicBool, &botui_transfer::Progress) -> botui_bookorbit::Result<Loaded>
        + Send
        + 'static,
    ) {
        let progress = Arc::new(botui_transfer::Progress::new(advertised));
        let worker_progress = progress.clone();
        let finishing = if keep {
            "Saving offline…"
        } else {
            "Opening edition…"
        };
        self.pending = Some(Pending {
            started: Instant::now(),
            tab: None,
            open_selection: false,
            return_depth: None,
            restore_view: false,
            title,
            closing: false,
            saving: false,
            transfer: Some((progress, finishing)),
            work: self
                .downloads
                .start(move |cancel| task(cancel, &worker_progress)),
        });
    }

    fn login_screen(&mut self) {
        self.login = Some(login::Login::new(
            self.server.clone(),
            self.username.clone(),
        ));
    }

    fn submit(&mut self) {
        if self.is_opds {
            return self.submit_opds();
        }
        let Some(form) = &mut self.login else { return };
        let configured = self
            .credentials
            .as_ref()
            .filter(|c| c.has_credentials() && c.matches(&form.server, &form.username))
            .cloned();
        if form.server.trim().is_empty()
            || form.username.trim().is_empty()
            || (form.password.is_empty() && configured.is_none())
        {
            self.notice = Some("Enter the address, username and password.".into());
            return;
        }
        let server = form.server.trim().to_owned();
        let username = form.username.trim().to_owned();
        let password = std::mem::take(&mut form.password);
        form.focus_password();
        self.notice = None;
        self.fetch("Signing in to BookOrbit…", move |cancel| {
            let api = BookOrbit::new(&server)?;
            let password = if password.is_empty() {
                configured
                    .ok_or("Enter your BookOrbit password.")?
                    .resolve(cancel)?
            } else {
                password
            };
            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                return Err("Sign-in cancelled.".into());
            }
            let session = api.sign_in(&username, &password)?;
            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                let _ = session.logout();
                return Err("Sign-in cancelled.".into());
            }
            let offline_notice = crate::offline::sync(
                &session,
                &crate::offline::account(&server, &username),
                cancel,
            )
            .unwrap_or_else(|e| Some(format!("Offline progress is pending: {e}")));
            Ok(Loaded::Login {
                offline_notice,
                server,
                username,
                session,
            })
        });
    }

    fn view_available(&self) -> bool {
        matches!(
            self.current().section,
            Section::Dashboard(_)
                | Section::Feed { .. }
                | Section::Groups { .. }
                | Section::Libraries
                | Section::Collections
                | Section::Books { .. }
        )
    }

    fn active_tab(&self) -> Tab {
        self.stack
            .iter()
            .rev()
            .find_map(|pane| match &pane.section {
                Section::Books { scope, .. } => Some(scope.tab()),
                Section::Dashboard(_) => Some(Tab::Dashboard),
                Section::Groups { directory, .. } => Some(Tab::Groups(*directory)),
                Section::Libraries => Some(Tab::Libraries),
                Section::Collections => Some(Tab::Collections),
                _ => None,
            })
            .unwrap_or(Tab::All)
    }

    fn all_books_index(&self) -> Option<usize> {
        self.stack.iter().position(|p| {
            matches!(
                p.section,
                Section::Books {
                    scope: Scope::All,
                    ..
                }
            )
        })
    }

    fn root_depth(&self) -> usize {
        self.all_books_index().map_or_else(
            || {
                if self
                    .stack
                    .get(1)
                    .is_some_and(|p| matches!(p.section, Section::Dashboard(_)))
                {
                    2
                } else {
                    1
                }
            },
            |i| i + 1,
        )
    }
    fn open_tab(&mut self, tab: Tab) {
        let Some(session) = self.session.clone() else {
            self.login_screen();
            return;
        };
        self.pending = None;
        match tab {
            Tab::Dashboard => {
                self.fetch("Loading dashboard…", move |_| dashboard::load(&session))
            }
            Tab::Groups(d) => self.groups(d, String::new()),
            Tab::Reading => self.books(Scope::Reading, 0),
            Tab::Recent => self.books(Scope::Recent, 0),
            Tab::All => {
                if let Some(i) = self.all_books_index() {
                    self.stack.truncate(i + 1);
                } else {
                    self.books(Scope::All, 0);
                }
            }
            Tab::Libraries => self.fetch("Loading libraries…", move |_| {
                session
                    .with_token(|api, token| api.libraries(token))
                    .map(Loaded::Libraries)
            }),
            Tab::Collections => self.fetch("Loading collections…", move |_| {
                session
                    .with_token(|api, token| api.collections(token))
                    .map(Loaded::Collections)
            }),
        }
        if let Some(job) = &mut self.pending {
            job.tab = Some(tab);
        }
    }

    fn show_directory(&mut self, section: Section, title: &str, rows: Vec<Row>) {
        // Back from either directory restores the original page and selected book.
        self.stack.truncate(self.root_depth());
        self.stack.push(Pane::new(section, title, rows));
    }

    fn groups(&mut self, directory: Directory, query: String) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.fetch("Loading directory…", move |_| {
            let page =
                session.with_token(|api, t| api.directory(t, directory, &query, 0, PAGE_SIZE))?;
            Ok(Loaded::Groups(directory, query, page))
        });
    }

    fn books(&mut self, scope: Scope, page: u32) {
        let Some(session) = self.session.clone() else {
            self.login_screen();
            return;
        };
        let tab = scope.tab();
        self.fetch("Loading books…", move |_| {
            let result = fetch_books(&session, &scope, page)?;
            Ok(Loaded::Books(scope, result))
        });
        if let Some(job) = &mut self.pending {
            job.tab = Some(tab);
        }
    }

    fn open_files(&mut self, book: Book) {
        self.card = detail::Card::open(book.id, self.session.clone());
        let rows = book
            .files
            .iter()
            .cloned()
            .map(|file| Row::new(file_label(&file), Command::File(file)))
            .collect();
        self.stack.push(Pane::new(
            Section::Files(book.clone()),
            book.title.unwrap_or_else(|| "Untitled".into()),
            rows,
        ));
    }

    fn open_file(&mut self, file: BookFile) {
        if file
            .format
            .as_deref()
            .and_then(botui_formats::FileKind::from_extension)
            .is_some()
        {
            self.download(file);
        } else {
            self.info = Some(format!(
                "{}\n\n{}\n\nNo reader available for this format.",
                self.current().title,
                file_label(&file).trim(),
            ));
        }
    }
    fn request_covers(&mut self, ids: &[u64]) {
        for &id in ids {
            if let Some(session) = self.session.clone() {
                self.covers.request(id, move || {
                    session.with_token(|api, t| api.thumbnail(t, id))
                });
            } else if let Some(cat) = self.catalog.clone()
                && let Some(href) = self.links.covers.get(&id).cloned()
            {
                self.covers.request(id, move || cat.cover(href).map(Some));
            }
        }
    }
    fn download(&mut self, file: BookFile) {
        self.transfer(file, false);
    }
    fn transfer(&mut self, file: BookFile, keep: bool) {
        let title = self.current().title.clone();
        if let Some(cat) = self.catalog.clone()
            && let Some(href) = self.links.file(file.id)
        {
            let Some(kind) = file
                .format
                .as_deref()
                .and_then(botui_formats::FileKind::from_extension)
            else {
                return;
            };
            self.fetch_edition(
                "Downloading from OPDS…",
                file.size_bytes,
                keep,
                move |cancel, progress| {
                    let limit = crate::cache::download_limit()?;
                    if let Some(size) = file.size_bytes {
                        botui_transfer::check_size(size, limit)?;
                    }
                    let mut f = crate::cache::staging(kind)?;
                    cat.download(href, f.as_file_mut(), cancel, limit, progress)?;
                    if keep {
                        crate::cache::keep_opds(f.path(), &title, kind.label(), cancel)?;
                        Ok(Loaded::Kept(Source::Opds, None))
                    } else {
                        Ok(Loaded::File(f.into_temp_path(), None, None))
                    }
                },
            );
            return;
        }
        let Some(session) = self.session.clone() else {
            self.login_screen();
            return;
        };
        let book_id = match &self.current().section {
            Section::Files(b) => b.id,
            _ => return,
        };
        let account = crate::offline::account(&self.server, &self.username);
        let version = self
            .card
            .data
            .as_ref()
            .and_then(|d| d.files.iter().find(|v| v.id == file.id))
            .and_then(|v| v.content_version.clone());
        self.fetch_edition(
            "Opening edition…",
            file.size_bytes,
            keep,
            move |cancel, progress| {
                let path = crate::cache::native::Request {
                    account: &account,
                    file: &file,
                    title: &title,
                    version: version.as_deref(),
                    check_update: keep,
                }
                .open(&session, cancel, progress)?;
                // Re-entering a connected shelf can race the reconnect worker after offline reading.
                let sync_notice = crate::offline::sync(&session, &account, cancel)
                    .unwrap_or_else(|e| Some(format!("Offline progress is pending: {e}")));
                let (base, note) = match session.with_token(|api, t| api.progress(t, file.id)) {
                    Ok(p) => (Some(p), sync_notice),
                    Err(e)
                        if botui_bookorbit::is_forbidden(e.as_ref())
                            || botui_bookorbit::is_unauthorized(e.as_ref()) =>
                    {
                        return Err(e);
                    }
                    Err(_) => (
                        None,
                        Some("BookOrbit progress unavailable. Reopen online to sync.".into()),
                    ),
                };
                crate::offline::associate(&path, account, file.id, base.clone())?;
                if keep {
                    return Ok(Loaded::Kept(Source::BookOrbit, note));
                }
                if base.is_none() && crate::offline::Copy::open(&path)?.is_some() {
                    return Ok(Loaded::NativeFile(path, base, note, None));
                }
                let (marks, note) = if file
                    .format
                    .as_deref()
                    .and_then(botui_formats::FileKind::from_extension)
                    .is_some_and(botui_formats::FileKind::readable)
                {
                    match crate::reader::bookmarks::ServerMarks::load(
                        session.clone(),
                        book_id,
                        file.id,
                    ) {
                        Ok(m) => (Some(m), note),
                        Err(_) => (
                            None,
                            Some(
                                [
                                    note.as_deref(),
                                    Some("Server bookmarks unavailable. Showing local bookmarks."),
                                ]
                                .into_iter()
                                .flatten()
                                .collect::<Vec<_>>()
                                .join(" "),
                            ),
                        ),
                    }
                } else {
                    (None, note)
                };
                Ok(Loaded::NativeFile(path, base, note, marks))
            },
        );
    }

    pub fn live_progress(
        &self,
        path: &std::path::Path,
        base: Progress,
    ) -> Option<crate::live_progress::Live> {
        let session = self.session.clone()?;
        let file = base.file_id;
        let mut live = crate::live_progress::Live::new(session.clone(), path, base);
        if let Section::Files(book) = &self.current().section {
            live.annotations = Some(crate::annotation_sync::Context {
                session,
                account: crate::offline::account(&self.server, &self.username),
                book: book.id,
                file,
            });
        }
        Some(live)
    }
    pub fn synced(&mut self, p: &Progress) {
        self.complete(Loaded::Moved {
            saved: true,
            file: p.file_id,
            percent: p.percentage.round().clamp(0., 100.) as u8,
        });
    }
    pub fn save_move(&mut self, path: std::path::PathBuf, base: Progress, change: Move) {
        if let Some(session) = self.session.clone() {
            self.fetch("Saving position to BookOrbit…", move |_| {
                let saved = match session.with_token(|api, t| api.save_move(t, &base, &change)) {
                    Ok(saved) => saved,
                    Err(e) => {
                        crate::offline::queue_if_current(&path, &base, change, true)?;
                        return Err(e);
                    }
                };
                if saved {
                    match session.with_token(|api, t| api.progress(t, base.file_id)) {
                        Ok(current) => crate::offline::advance(&path, &base, current)?,
                        Err(_) => {
                            crate::offline::queue_if_current(&path, &base, change.clone(), true)?
                        }
                    }
                } else {
                    // Closing before the live debounce expires can be the first time
                    // we learn of a conflict. Keep both positions for the usual choice.
                    crate::offline::queue_if_current(&path, &base, change.clone(), false)?;
                }
                Ok(Loaded::Moved {
                    saved,
                    file: base.file_id,
                    percent: change.percentage.round().clamp(
                        0.0,
                        if change.percentage >= 100.0 {
                            100.0
                        } else {
                            99.0
                        },
                    ) as u8,
                })
            });
            if let Some(job) = &mut self.pending {
                job.saving = true;
            }
        }
    }
    pub(super) fn library_exit(&mut self, exit: crate::LibraryExit) -> Option<Selection> {
        match exit {
            crate::LibraryExit::Quit => self.end_session(true),
            crate::LibraryExit::Home
                if !matches!(self.current().section, Section::Home)
                    || self.login.is_some()
                    || self.info.is_some()
                    || self.pending.is_some() =>
            {
                self.source_home()
            }
            _ => None,
        }
    }
    fn source_home(&mut self) -> Option<Selection> {
        if self.pending.as_ref().is_some_and(|p| p.saving) {
            if self.after_save.is_none() {
                self.after_save = Some(AfterSave::Home);
            }
            return None;
        }
        if self.is_opds {
            return Some(Selection::Leave(crate::LibraryExit::Home));
        }
        if matches!(self.current().section, Section::Home)
            && self.pending.is_none()
            && self.login.is_none()
            && self.info.is_none()
        {
            return self.end_session(true);
        }
        self.pending = None;
        self.info = None;
        self.login = None;
        self.bookmarks = None;
        self.stack = vec![Pane::home(self.session.is_some())];
        None
    }
    fn back(&mut self) -> Option<Selection> {
        if self.pending.as_ref().is_some_and(|p| p.saving) {
            if self.after_save.is_none() {
                self.after_save = Some(AfterSave::Back);
            }
            return None;
        }
        self.notice = None;
        if self.pending.take().is_some() {
            return None;
        }
        if self.is_opds && (self.login.is_some() || self.stack.len() == 2 && self.info.is_none()) {
            return Some(Selection::Leave(crate::LibraryExit::Back));
        }
        if self.info.take().is_some() || self.login.take().is_some() {
            return None;
        }
        if self.stack.len() == 1 {
            return self.end_session(true);
        }
        self.stack.pop();
        if let Section::Files(book) = &self.current().section
            && self.card.id != book.id
        {
            self.card = detail::Card::open(book.id, self.session.clone());
        }
        if let Section::Books { scope, page, .. } = &self.current().section
            && (self.current().collection_changed
                || *scope == Scope::Reading && self.dirty_shelves[1])
        {
            if let Some(session) = self.session.clone() {
                let (scope, page) = (scope.clone(), *page);
                self.fetch("Updating shelf…", move |cancel| {
                    let books = native::refresh_books(&session, &scope, page, cancel)?;
                    Ok(Loaded::Books(scope, books))
                });
            }
        } else if self.current().collection_changed
            && matches!(self.current().section, Section::Collections)
        {
            self.open_tab(Tab::Collections);
        } else if self.dirty_shelves[0] && matches!(self.current().section, Section::Dashboard(_)) {
            self.open_tab(Tab::Dashboard);
        }
        if let Some(pending) = &mut self.pending {
            pending.restore_view = true;
        }
        None
    }

    fn end_session(&mut self, quit: bool) -> Option<Selection> {
        if self.pending.as_ref().is_some_and(|p| p.closing) {
            return None;
        }
        if quit && self.pending.as_ref().is_some_and(|p| p.saving) {
            self.after_save = Some(AfterSave::Quit);
            return None;
        }
        self.pending = None;
        self.covers.reset();
        self.rail = rail::Rail::saved();
        self.card = Default::default();
        self.dirty_shelves = [false; 2];
        let Some(session) = self.session.take() else {
            if quit {
                return Some(Selection::Leave(crate::LibraryExit::Quit));
            }
            self.login_screen();
            return None;
        };
        crate::offline::reconnect::signed_out();
        self.stack = vec![Pane::home(false)];
        // Logout must not wait behind a document download that is being cancelled.
        self.pending = Some(Pending {
            started: Instant::now(),
            tab: None,
            open_selection: false,
            return_depth: None,
            restore_view: false,
            title: "Signing out…",
            closing: true,
            saving: false,
            transfer: None,
            work: Worker::new().start(move |_| {
                let warning = session
                    .logout()
                    .err()
                    .map(|err| format!("Could not sign out on the server: {err}"));
                Ok(Loaded::LoggedOut { quit, warning })
            }),
        });
        None
    }

    fn apply(&mut self, cmd: Command) -> Option<Selection> {
        self.notice = None;
        match cmd {
            Command::Borders => {
                if let Err(e) = crate::appearance::cycle() {
                    self.notice = Some(e.to_string());
                }
            }
            Command::Background => {
                if let Err(e) = crate::settings::Settings::update(|s| {
                    s.opaque_background = !s.opaque_background
                }) {
                    self.notice = Some(e.to_string());
                }
            }
            Command::Annotations => return Some(Selection::Annotations),
            Command::Downloads(source) => return Some(Selection::Downloads(source)),
            Command::Opds => return Some(Selection::Opds),
            Command::Feed(href) => self.fetch_feed(href),
            Command::InlineFeed(name, items) => {
                let rows = self.feed_rows(items.as_ref().clone());
                self.stack.push(Pane::new(
                    Section::Feed {
                        next: None,
                        visited: Default::default(),
                    },
                    name,
                    rows,
                ));
            }
            Command::SessionDetail(detail) => {
                self.info = Some(detail);
            }
            Command::Membership {
                book,
                collection,
                add,
            } => self.change_membership(book, collection, add),
            Command::NoAcquisition => {
                self.notice =
                    Some("This catalog provides no direct download for this edition.".into())
            }
            Command::Back => return self.back(),
            Command::Local => {
                self.pending = None;
                return Some(Selection::Local);
            }
            Command::Quit => return self.end_session(true),
            Command::Connect
                if self.session.is_none()
                    && self.credentials.as_ref().is_some_and(|c| {
                        c.has_credentials() && c.matches(&self.server, &self.username)
                    }) =>
            {
                self.login_screen();
                self.submit();
            }
            Command::Connect => return self.end_session(false),
            Command::OpenTab(tab) => self.open_tab(tab),
            Command::Books(c, p) => self.books(c, p),
            Command::Files(book) => self.open_files(book),
            Command::File(file) => self.open_file(file),
            Command::Info => {
                self.info = None;
            }
        }
        None
    }

    fn complete(&mut self, loaded: Loaded) -> Option<Selection> {
        match loaded {
            Loaded::ReadingLog(book, log) => self.show_reading_log(book, log),
            Loaded::Feed(c, f, r) => self.show_feed(c, *f, r),
            Loaded::Login {
                offline_notice,
                server,
                username,
                session,
            } => {
                self.notice = offline_notice;
                self.server = server;
                self.username = username;
                self.login = None;
                let session = Arc::new(session);
                crate::offline::reconnect::connected(
                    crate::offline::account(&self.server, &self.username),
                    session.clone(),
                );
                self.session = Some(session);
                self.stack = vec![Pane::home(true)];
                if let Err(e) =
                    crate::connection::remember(&self.server, &self.username, !self.grid_view)
                {
                    self.notice = Some(format!("Could not save address and username: {e}"));
                }
                self.rail.refresh(self.session.as_ref().unwrap().clone());
                self.open_tab(Tab::Dashboard);
            }
            Loaded::Dashboard(d, rows) => {
                self.dirty_shelves[0] = false;
                self.stack.truncate(1);
                self.stack
                    .push(Pane::new(Section::Dashboard(d), "Dashboard", rows));
            }
            Loaded::Groups(directory, query, page) => {
                if query.is_empty() {
                    self.rail.set_total(directory, page.total);
                }
                let name = Tab::Groups(directory).titles()[0];
                let label = if query.is_empty() {
                    name.to_owned()
                } else {
                    format!("{name} · {query}")
                };
                let next = native::next_group_page(&page);
                let rows = native::group_rows(directory, page.items);
                self.show_directory(
                    Section::Groups {
                        directory,
                        query,
                        total: page.total,
                        next,
                    },
                    &format!("{label}  ·  {}", page.total),
                    rows,
                );
            }
            Loaded::Memberships(book, items) => self.show_memberships(book, items),
            Loaded::CollectionChanged(book) => {
                for pane in &mut self.stack {
                    pane.collection_changed = matches!(
                        pane.section,
                        Section::Collections
                            | Section::Books {
                                scope: Scope::Collection(_),
                                ..
                            }
                    );
                }
                if let Some(session) = self.session.clone() {
                    self.rail.refresh(session);
                }
                if let Some(book) = book {
                    self.book_collections(book);
                } else {
                    self.open_tab(Tab::Collections);
                }
            }
            Loaded::Collections(items) => {
                let rows = items
                    .into_iter()
                    .map(|c| {
                        Row::new(
                            format!("{}   ·   {}", c.name, c.book_count),
                            Command::Books(Scope::Collection(c), 0),
                        )
                    })
                    .collect();
                self.show_directory(Section::Collections, "Collections", rows);
            }
            Loaded::Libraries(items) => {
                let rows = items
                    .into_iter()
                    .map(|lib| {
                        let label = lib.book_count.map_or_else(
                            || lib.name.clone(),
                            |count| format!("{}   ·   {count}", lib.name),
                        );
                        Row::new(label, Command::Books(Scope::Library(lib), 0))
                    })
                    .collect();
                self.show_directory(Section::Libraries, "Libraries", rows);
            }
            Loaded::Books(scope, books) => {
                if scope == Scope::Reading {
                    self.dirty_shelves[1] = false;
                }
                let has_next = more_books(&books);
                let title = format!("{}  ·  {}", scope.name(), books.total);
                let rows = book_rows(books.items);
                if scope == Scope::All {
                    let depth = self.all_books_index().unwrap_or_else(|| self.root_depth());
                    self.stack.truncate(depth);
                } else if matches!(scope, Scope::Reading | Scope::Recent) {
                    self.stack.truncate(self.root_depth());
                }
                if self.current().collection_changed
                    && matches!(&self.current().section, Section::Books {scope: old, ..} if old == &scope)
                {
                    self.stack.pop();
                }
                self.stack.push(Pane::new(
                    Section::Books {
                        scope,
                        page: books.page,
                        has_next,
                    },
                    title,
                    rows,
                ));
            }
            Loaded::NativeFile(path, base, note, marks) => {
                self.bookmarks = marks;
                self.notice = note;
                return Some(Selection::Book(EditionPath::Local(path), base));
            }
            Loaded::File(path, base, note) => {
                self.notice = note;
                return Some(Selection::Book(EditionPath::Temporary(path), base));
            }
            Loaded::Status(id, status, reset, warning) => {
                self.dirty_shelves = [true, true];
                if reset {
                    for p in &mut self.stack {
                        if let Section::Files(b) = &mut p.section
                            && b.id == id
                        {
                            b.progress = None;
                        }
                        for r in &mut p.rows {
                            if let Command::Files(b) = &mut r.action
                                && b.id == id
                            {
                                b.progress = None;
                            }
                        }
                    }
                }
                self.notice = Some(warning.unwrap_or_else(|| {
                    if reset {
                        "Reading state reset. Files and bookmarks kept.".into()
                    } else {
                        format!("Reading status: {}", detail::status_label(&status.status))
                    }
                }));
                if self.card.id == id
                    && let Some(meta) = self.card.data.as_mut()
                {
                    meta.read_status = Some(status);
                }
            }
            Loaded::Kept(source, warning) => {
                let mut message = format!("Saved in {}", source.label());
                if let Some(warning) = warning {
                    message.push_str(". ");
                    message.push_str(&warning);
                }
                self.notice = Some(message);
            }
            Loaded::Moved { saved: false, .. } => {
                self.notice = Some(
                    "Another device updated this book. This device kept its local position.".into(),
                )
            }
            Loaded::Moved {
                saved: true,
                file,
                percent,
            } => {
                self.dirty_shelves = [true, true];
                if let Section::Files(book) = &self.current().section {
                    self.card = detail::Card::open(book.id, self.session.clone());
                }
                // Cached parent panes are restored on Back. Repaint the accepted
                // value everywhere the same edition is already on the shelf.
                let update = |book: &mut Book| {
                    if book.files.iter().any(|f| f.id == file) {
                        book.progress = Some(percent);
                    }
                };
                for p in &mut self.stack {
                    if let Section::Files(book) = &mut p.section {
                        update(book);
                    }
                    for row in &mut p.rows {
                        if let Command::Files(book) = &mut row.action {
                            update(book);
                        }
                    }
                }
            }
            Loaded::LoggedOut { quit, warning } => {
                if quit {
                    self.exit_warning = warning;
                    return Some(Selection::Leave(crate::LibraryExit::Quit));
                }
                self.notice = warning;
                self.login_screen();
            }
        }
        None
    }

    fn viewport(&self) -> usize {
        self.grid
            .as_ref()
            .map_or(self.list_area.height as usize, |g| g.len())
            .max(1)
    }
    fn prefetch(&mut self) {
        let pane = self.current();
        let end = pane
            .selection
            .selected()
            .unwrap_or(0)
            .max(pane.selection.offset())
            .saturating_add(self.viewport() + 4);
        if self.pending.is_some() || pane.tail_error || pane.tail.is_some() || end < pane.rows.len()
        {
            return;
        }
        let ticket = match &pane.section {
            Section::ReadingLog {
                book,
                next: Some(page),
                ..
            } => {
                let Some(session) = self.session.clone() else {
                    return;
                };
                let (book, page) = (*book, *page);
                self.worker.start(move |_| {
                    session
                        .with_token(|api, t| api.reading_log(t, book, page))
                        .map(Tail::ReadingLog)
                })
            }
            Section::Groups {
                directory,
                query,
                next: Some(next),
                ..
            } => {
                let session = self.session.clone().expect("native catalog");
                let (d, q, n) = (*directory, query.clone(), *next);
                self.worker.start(move |_| {
                    session
                        .with_token(|api, t| api.directory(t, d, &q, n, PAGE_SIZE))
                        .map(Tail::Groups)
                })
            }
            Section::Books {
                scope,
                page,
                has_next: true,
            } => {
                let Some(session) = self.session.clone() else {
                    return;
                };
                let next = page + 1;
                let scope = scope.clone();
                self.worker
                    .start(move |_| fetch_books(&session, &scope, next).map(Tail::Books))
            }
            Section::Feed {
                next: Some(url),
                visited,
            } if !visited.contains(url) => {
                let Some(cat) = self.catalog.clone() else {
                    return;
                };
                let url = url.clone();
                self.worker
                    .start(move |_| cat.feed(url.clone()).map(|f| Tail::Feed(url, Box::new(f))))
            }
            _ => return,
        };
        self.current_mut().tail = Some(ticket);
    }
    fn collect_tail(&mut self) {
        let Some(job) = &self.current().tail else {
            return;
        };
        let result = match job.receiver.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err("Catalog request interrupted".into()),
        };
        let pane = self.current_mut();
        pane.tail = None;
        match result {
            Ok(Tail::ReadingLog(log)) => {
                if let Section::ReadingLog { next, seen, .. } = &mut pane.section {
                    *next = log.next();
                    pane.rows.extend(reading_log::rows(log.items, seen));
                }
            }
            Ok(Tail::Groups(p)) => {
                if let Section::Groups {
                    directory, next, ..
                } = &mut pane.section
                {
                    if *next == Some(p.page) {
                        *next = native::next_group_page(&p);
                        pane.rows.extend(native::group_rows(*directory, p.items));
                    } else {
                        *next = None;
                    }
                }
            }
            Ok(Tail::Feed(url, feed)) => {
                let rows = self.feed_rows(feed.items);
                let pane = self.current_mut();
                if let Section::Feed { next, visited } = &mut pane.section {
                    visited.insert(url);
                    *next = feed.next;
                    pane.rows.extend(rows);
                }
            }
            Ok(Tail::Books(books)) => {
                if let Section::Books { page, has_next, .. } = &mut pane.section {
                    *has_next = more_books(&books) && books.page == *page + 1;
                    if books.page == *page + 1 {
                        *page = books.page;
                        pane.rows.extend(book_rows(books.items));
                    }
                }
            }
            Err(e) => {
                pane.tail_error = true;
                self.notice = Some(format!("{e} · R to retry"));
            }
        }
    }

    fn collect_results(&mut self) -> Option<Selection> {
        self.collect_tail();
        self.covers.collect();
        self.rail.collect();
        self.card.collect();
        if let Some(msg) = self.card.viewer.collect() {
            self.notice = Some(msg);
        }
        if let Some(message) = crate::offline::reconnect::notice() {
            self.notice = Some(message);
        }
        let result = match self.pending.as_ref()?.work.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Background request interrupted.".into()),
        };
        let pending = self.pending.take()?;
        if let Some(depth) = pending.return_depth
            && matches!(result, Ok(Loaded::Books(..)))
        {
            self.stack.truncate(depth);
        }
        let after_save = self.after_save.take();
        let selection = match result {
            Ok(loaded) => {
                let saved_edition = matches!(
                    loaded,
                    Loaded::Moved { saved: true, .. } | Loaded::Status(..)
                );
                let previous = pending
                    .restore_view
                    .then(|| self.stack.pop().expect("refreshing an existing shelf"));
                let selection = self.complete(loaded);
                if let Some(previous) = previous {
                    self.current_mut().restore_position(previous);
                }
                if pending.open_selection
                    && after_save.is_none()
                    && selection.is_none()
                    && let Some(action) = self.current().action()
                    && match action {
                        Command::Books(..) | Command::Files(_) => pending.tab.is_some(),
                        Command::File(_) => saved_edition,
                        _ => false,
                    }
                {
                    self.apply(action)
                } else {
                    selection
                }
            }
            Err(e) => {
                if botui_bookorbit::is_unauthorized(e.as_ref()) {
                    if self.login.is_some() {
                        self.notice =
                            Some("Sign-in declined (401). Check your credentials.".into());
                    } else {
                        self.notice = Some("Session expired (401). Sign in again.".into());
                        self.session = None;
                        crate::offline::reconnect::signed_out();
                        self.stack = vec![Pane::home(false)];
                        self.covers.reset();
                        self.rail = rail::Rail::saved();
                        self.card = Default::default();
                        self.dirty_shelves = [false; 2];
                        self.login_screen();
                        if let Some(form) = &mut self.login {
                            form.focus_password();
                        }
                    }
                } else if botui_bookorbit::is_forbidden(e.as_ref()) {
                    self.notice = Some("Access denied (403).".into());
                } else {
                    self.notice = Some(e.to_string());
                }
                None
            }
        };
        if selection.is_none() {
            match after_save {
                Some(AfterSave::Quit) => return self.end_session(true),
                Some(AfterSave::Back) if self.login.is_none() => return self.back(),
                Some(AfterSave::Home) if self.login.is_none() => return self.source_home(),
                _ => (),
            }
        }
        selection
    }

    fn catalog_navigation(
        &mut self,
        event: &Event,
        key: Option<KeyCode>,
        click: Option<Position>,
    ) -> bool {
        if let Some(action) = self.rail.handle(event) {
            match action {
                Ok(Some(cmd)) => {
                    let depth = matches!(cmd, Command::Books(..))
                        .then(|| self.all_books_index())
                        .flatten()
                        .map(|i| i + 1);
                    self.apply(cmd);
                    if let Some(job) = &mut self.pending {
                        job.return_depth = depth;
                    }
                }
                Err(error) => self.notice = Some(error.to_string()),
                Ok(None) => {}
            }
            return true;
        }
        if self.session.is_some() {
            let current = self
                .pending
                .as_ref()
                .and_then(|job| job.tab)
                .unwrap_or_else(|| self.active_tab());
            let tab = match key {
                Some(KeyCode::Char(n @ '0'..='7')) => {
                    Tab::ALL.get((n as u8 - b'0') as usize).copied()
                }
                Some(KeyCode::Tab) => Some(current.adjacent(true)),
                Some(KeyCode::BackTab) => Some(current.adjacent(false)),
                _ => click
                    .and_then(|pos| self.tab_buttons.iter().position(|r| r.contains(pos)))
                    .map(|i| Tab::ALL[i]),
            };
            if let Some(tab) = tab {
                self.open_tab(tab);
                return true;
            }
        }
        false
    }

    fn input(&mut self, event: Event) -> Option<Selection> {
        let click = match &event {
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                Some(Position::new(m.column, m.row))
            }
            _ => None,
        };
        let key = match &event {
            Event::Key(k) if k.kind != KeyEventKind::Release => Some(k.code),
            _ => None,
        };
        if let Event::Key(k) = &event
            && k.kind != KeyEventKind::Release
            && matches!(k.code, KeyCode::Char('c' | 'q'))
            && k.modifiers.contains(KeyModifiers::CONTROL)
        {
            return self.apply(Command::Quit);
        }
        if self.pending.as_ref().is_some_and(|p| p.closing) {
            return None;
        }
        if click.is_some_and(|p| self.quit_button.contains(p)) {
            return self.end_session(true);
        }
        if self.login.is_none()
            && (matches!(&event, Event::Key(k) if k.kind != KeyEventKind::Release && matches!(k.code, KeyCode::Char('m' | 'M')) && (k.modifiers - KeyModifiers::SHIFT).is_empty())
                || click.is_some_and(|p| self.home_button.contains(p)))
        {
            return self.library_exit(crate::LibraryExit::Home);
        }
        if self.login.is_none()
            && self.info.is_none()
            && self.view_available()
            && (matches!(key, Some(KeyCode::Char('v' | 'V')))
                || click.is_some_and(|pos| self.view_button.contains(pos)))
        {
            self.grid_view = !self.grid_view;
            if !self.is_opds
                && let Err(e) =
                    crate::connection::remember(&self.server, &self.username, !self.grid_view)
            {
                self.set_error(format!("Could not save shelf view: {e}"));
            }
            return None;
        }
        if self.pending.is_some() {
            if matches!(key, Some(KeyCode::Esc | KeyCode::Char('q' | 'Q')))
                || click.is_some_and(|p| self.back_button.contains(p))
            {
                return self.back();
            }
            if self.pending.as_ref().is_some_and(|p| p.saving) {
                if self.after_save.is_none() && matches!(self.current().section, Section::Files(_))
                {
                    let row = click.and_then(|pos| self.clicked_row(pos));
                    if let Some(index) = row {
                        self.current_mut().selection.select(Some(index));
                    }
                    if row.is_some()
                        || matches!(key, Some(KeyCode::Enter | KeyCode::Char('r' | 'R')))
                        || matches!(
                            click.and_then(|p| self.card.action_at(p)),
                            Some(detail::Act::Read)
                        )
                    {
                        self.pending.as_mut()?.open_selection = true;
                    }
                }
                return None;
            }
            if matches!(key, Some(KeyCode::Char('o' | 'O')))
                || click.is_some_and(|p| self.file_button.contains(p))
            {
                return self.apply(Command::Local);
            }
            if self.pending.as_ref().is_some_and(|job| job.tab.is_some())
                && !self.catalog_navigation(&event, key, click)
                && !matches!(self.current().section, Section::Home)
            {
                if key == Some(KeyCode::Enter) {
                    self.pending.as_mut()?.open_selection = true;
                } else if let Some(index) = click.and_then(|p| self.clicked_row(p))
                    && matches!(
                        self.current().rows[index].action,
                        Command::Files(_) | Command::File(_) | Command::Books(..)
                    )
                {
                    // The outgoing shelf is still on screen. Open the item the user actually clicked.
                    self.pending = None;
                    self.current_mut().selection.select(Some(index));
                    return self.apply(self.current().action()?);
                }
            }
            return None;
        }
        if let Some(form) = &mut self.login {
            match form.input(event) {
                Some(login::Command::Back) => return self.back(),
                Some(login::Command::Submit) => self.submit(),
                None => {}
            }
            return None;
        }
        if matches!(key, Some(KeyCode::Char('u' | 'U'))) {
            return self.apply(Command::Borders);
        }
        if matches!(key, Some(KeyCode::Char('f' | 'F'))) {
            return self.apply(Command::Background);
        }
        if (matches!(key, Some(KeyCode::Char('d' | 'D')))
            || click.is_some_and(|p| self.keep_button.contains(p)))
            && let Some(Command::File(file)) = self.current().action()
        {
            self.transfer(file, true);
            return None;
        }
        if self.info.is_some() {
            if matches!(
                key,
                Some(KeyCode::Esc | KeyCode::Enter | KeyCode::Backspace | KeyCode::Char('q' | 'Q'))
            ) || click.is_some_and(|p| self.back_button.contains(p))
            {
                return self.apply(Command::Info);
            }
            return None;
        }
        if click.is_some_and(|p| self.back_button.contains(p)) {
            return self.back();
        }
        if click.is_some_and(|p| self.file_button.contains(p)) {
            return self.apply(Command::Local);
        }
        if matches!(self.current().section, Section::Home) {
            if let Event::Mouse(m) = &event
                && m.kind == MouseEventKind::Moved
            {
                let p = Position::new(m.column, m.row);
                if let Some((_, i)) = self.home_hits.iter().find(|(r, _)| r.contains(p)) {
                    let index = *i;
                    self.current_mut().selection.select(Some(index));
                }
                return None;
            }
            if let Some(p) = click {
                if let Some((_, cmd)) = self.home_controls.iter().find(|(r, _)| r.contains(p)) {
                    return self.apply(cmd.clone());
                }
                if let Some((_, i)) = self.home_hits.iter().find(|(r, _)| r.contains(p)) {
                    let index = *i;
                    self.current_mut().selection.select(Some(index));
                    return self.apply(self.current().action()?);
                }
                return None;
            }
            if let Some(KeyCode::Char(key)) = key
                && let Some(index) = self.home_shortcut(key)
            {
                let cmd = self.current().rows[index].action.clone();
                return self.apply(cmd);
            }
        }
        if self.catalog_navigation(&event, key, click) {
            return None;
        }
        if let Some(i) = click.and_then(|p| self.clicked_row(p)) {
            self.current_mut().selection.select(Some(i));
            return self.apply(self.current().action()?);
        }
        if let Some(grid) = &self.grid {
            if self.grid_view
                && let Section::Dashboard(d) = &self.current().section
            {
                let down = match (&event, key) {
                    (_, Some(KeyCode::Down | KeyCode::Char('j'))) => Some(true),
                    (_, Some(KeyCode::Up | KeyCode::Char('k'))) => Some(false),
                    (Event::Mouse(m), _)
                        if self.list_area.contains(Position::new(m.column, m.row)) =>
                    {
                        match m.kind {
                            MouseEventKind::ScrollDown => Some(true),
                            MouseEventKind::ScrollUp => Some(false),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let (Some(down), Some(index)) = (down, self.current().selection.selected()) {
                    let next = d.vertical(index, down);
                    self.current_mut().selection.select(Some(next));
                    return None;
                }
            }
            if self.grid_view {
                let step = grid.cols as isize;
                let delta = match (&event, key) {
                    (_, Some(KeyCode::Left | KeyCode::Char('h'))) => -1,
                    (_, Some(KeyCode::Right | KeyCode::Char('l'))) => 1,
                    (_, Some(KeyCode::Up | KeyCode::Char('k'))) => -step,
                    (_, Some(KeyCode::Down | KeyCode::Char('j'))) => step,
                    (Event::Mouse(m), _)
                        if self.list_area.contains(Position::new(m.column, m.row)) =>
                    {
                        match m.kind {
                            MouseEventKind::ScrollUp => -step,
                            MouseEventKind::ScrollDown => step,
                            _ => 0,
                        }
                    }
                    _ => 0,
                };
                if delta != 0 {
                    self.current_mut().move_by(delta);
                    return None;
                }
            }
        }
        let list_area = self.list_area;
        let viewport = self.viewport() as isize;
        let action = match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Esc | KeyCode::Backspace | KeyCode::Left | KeyCode::Char('q' | 'Q') => {
                    Some(Command::Back)
                }
                KeyCode::Char('o' | 'O') => Some(Command::Local),
                KeyCode::Enter | KeyCode::Right => self.current().action(),
                KeyCode::Char('r' | 'R') if self.current().tail_error => {
                    self.current_mut().tail_error = false;
                    self.notice = None;
                    None
                }
                KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End => {
                    let delta = match k.code {
                        KeyCode::Home => isize::MIN,
                        KeyCode::End => isize::MAX,
                        KeyCode::PageUp => -viewport,
                        _ => viewport,
                    };
                    self.current_mut().move_by(delta);
                    None
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.current_mut().move_by(-1);
                    None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.current_mut().move_by(1);
                    None
                }
                _ => None,
            },
            Event::Mouse(m) if list_area.contains(Position::new(m.column, m.row)) => match m.kind {
                MouseEventKind::ScrollUp => {
                    self.current_mut().move_by(-1);
                    None
                }
                MouseEventKind::ScrollDown => {
                    self.current_mut().move_by(1);
                    None
                }
                _ => None,
            },
            _ => None,
        };
        action.and_then(|cmd| self.apply(cmd))
    }

    fn clicked_row(&self, pos: Position) -> Option<usize> {
        if !self.list_area.contains(pos) {
            return None;
        }
        match &self.grid {
            Some(grid) => grid.hit(pos),
            None => {
                let index =
                    self.current().selection.offset() + usize::from(pos.y - self.list_area.y);
                (index < self.current().rows.len()).then_some(index)
            }
        }
    }

    /// A conflict is durable across restarts. Resolve it before the connected
    /// reader can start at the older position and save another move over it.
    fn resolve_pending_position(
        &mut self,
        term: &mut AppTerminal,
        path: &std::path::Path,
        server: &Progress,
    ) -> io::Result<bool> {
        let Some(copy) = crate::offline::Copy::open(path)? else {
            return Ok(false);
        };
        let account = crate::offline::account(&self.server, &self.username);
        let Some(offline) = copy.pending_for(&account, server.file_id) else {
            return Ok(false);
        };
        let labels = [
            format!(
                "Use offline position ({:.2}%) and sync to BookOrbit",
                offline.percentage
            ),
            format!(
                "Use BookOrbit position ({:.2}%) on this device",
                server.percentage
            ),
        ];
        let Some(choice) = crate::prompt::choose(term, "Choose reading position", &labels, 0)?
        else {
            return Ok(true);
        };
        let session = self
            .session
            .clone()
            .ok_or_else(|| io::Error::other("Sign in to BookOrbit again."))?;
        let path = path.to_owned();
        let shown = server.clone();
        let marks = self.bookmarks.take();
        self.fetch("Updating reading position…", move |cancel| {
            let current = session.with_token(|api, token| api.progress(token, shown.file_id))?;
            if current != shown {
                return Err(
                    "BookOrbit progress changed again. Open the book to see its latest position."
                        .into(),
                );
            }
            copy.resolve(&path, &current, choice == 0)?;
            if choice == 0 {
                crate::offline::reconnect::wake();
                let batch = crate::offline::sync(&session, &account, cancel);
                if crate::offline::Copy::open(&path)?
                    .is_some_and(|copy| copy.pending_for(&account, shown.file_id).is_some())
                {
                    // An unrelated edition's failure must not undo a successful choice.
                    batch?;
                    return Err(
                        "Your offline position is still pending. Reopen the book to retry.".into(),
                    );
                }
            }
            let saved = session.with_token(|api, token| api.progress(token, shown.file_id))?;
            Ok(Loaded::NativeFile(path, Some(saved), None, marks))
        });
        if let Some(job) = &mut self.pending {
            job.saving = true;
        }
        Ok(true)
    }

    pub fn choose(&mut self, term: &mut AppTerminal) -> io::Result<Selection> {
        let mut leader = crate::leader::Leader::new();
        self.rail.splitter.preferred = crate::settings::Settings::load()?.sidebar_width;
        loop {
            if let Some(choice) = self.collect_results() {
                if let Selection::Book(EditionPath::Local(path), Some(server)) = &choice {
                    match self.resolve_pending_position(term, path, server) {
                        Ok(true) => continue,
                        Ok(false) => (),
                        Err(e) => {
                            self.notice = Some(e.to_string());
                            continue;
                        }
                    }
                }
                return Ok(choice);
            }
            if self.handle_search(term)? {
                continue;
            }
            term.draw(|frame| {
                self.draw(frame);
                crate::settings::paint_interface(frame);
                leader.draw(frame, crate::leader::Context::Shelf);
            })?;
            self.prefetch();
            let busy = self.pending.is_some()
                || gallery::binding::busy()
                || self.current().tail.is_some()
                || self.covers.busy()
                || self.rail.busy()
                || self.card.busy()
                || self.card.viewer.busy();
            let timeout = busy.then(|| Duration::from_millis(80));
            let timeout = timeout.into_iter().chain(leader.timeout()).min();
            let event = crate::settings::read_event_for(timeout)?;
            let Some(mut e) = event else {
                continue;
            };
            if self.login.is_none()
                && self.info.is_none()
                && let Some(command) = leader.scoped_input(
                    &e,
                    crate::leader::Context::Shelf,
                    crate::keymap::Scope::Library,
                )
            {
                if command == Some(crate::leader::Command::ReloadKeys) {
                    crate::keymap::reload(term)?;
                    continue;
                }
                let Some(event) = command.and_then(|c| c.event()) else {
                    continue;
                };
                e = event;
            } else if self.login.is_none() {
                let scope = if self.info.is_some() {
                    crate::keymap::Scope::Dialogs
                } else {
                    crate::keymap::Scope::Library
                };
                e = scope.event(e);
            }
            if let Some(result) = self.rail.splitter.input(&e) {
                if let Err(err) = result {
                    self.notice = Some(err.to_string());
                }
                continue;
            }
            if self.pending.is_none()
                && self.login.is_none()
                && self.info.is_none()
                && (matches!(&e, Event::Key(k) if k.kind != KeyEventKind::Release && k.code == KeyCode::Delete && !self.rail.focused)
                    || matches!(&e, Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) && self.delete_collection_button.contains(Position::new(m.column, m.row))))
                && self.deletable_collection().is_some()
            {
                self.delete_collection(term)?;
                continue;
            }
            if self.pending.is_none()
                && self.login.is_none()
                && self.info.is_none()
                && matches!(
                    self.current().section,
                    Section::Collections | Section::Memberships(_)
                )
                && (matches!(&e, Event::Key(k) if k.kind != KeyEventKind::Release && matches!(k.code, KeyCode::Char('n' | 'N')))
                    || matches!(&e, Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) && self.new_collection_button.contains(Position::new(m.column, m.row))))
            {
                self.new_collection(term)?;
                continue;
            }
            if self.pending.is_none()
                && self.login.is_none()
                && self.info.is_none()
                && let Some(open) = self.prefs_buttons.event(&e)
            {
                let old = crate::settings::Settings::load()?.bookorbit;
                crate::preferences::show(term, open, crate::preferences::Context::Library)?;
                let settings = crate::settings::Settings::load()?;
                self.rail.splitter.preferred = settings.sidebar_width;
                let new = settings.bookorbit;
                if !self.is_opds {
                    if self.session.is_none()
                        && (old.server != new.server || old.username != new.username)
                    {
                        self.server = new.server.clone();
                        self.username = new.username.clone();
                    }
                    self.grid_view = !new.list_view;
                    self.credentials = Some(new);
                }
                continue;
            }
            if self.pending.is_none()
                && self.info.is_none()
                && self.login.is_none()
                && matches!(self.current().section, Section::Files(_))
                && self.card_input(term, &e)?
            {
                continue;
            }
            if (self.session.is_some() || self.feed_search().is_some())
                && self.pending.is_none()
                && self.info.is_none()
                && self.login.is_none()
                && (matches!(&e, Event::Key(k) if k.kind!=KeyEventKind::Release && k.code==KeyCode::Char('/'))
                    || matches!(&e, Event::Mouse(m) if m.kind==MouseEventKind::Down(MouseButton::Left) && self.search_button.contains(Position::new(m.column,m.row))))
            {
                if let Some(session) = self.session.clone() {
                    self.start_search(session);
                } else if let Some(q) =
                    crate::prompt::edit(term, "Search OPDS catalog", "[ Search ↵ ]", "", |f| {
                        self.draw(f)
                    })?
                    && !q.is_empty()
                {
                    self.search_feed(q);
                }
                continue;
            }
            if let Some(choice) = self.input(e) {
                return Ok(choice);
            }
        }
    }
}

fn more_books(books: &BooksPage) -> bool {
    !books.items.is_empty()
        && (u64::from(books.page) + 1) * u64::from(books.size.max(1)) < books.total
}
// A list item has exactly one terminal row, including metadata supplied by a server.
pub(crate) fn single_line(mut text: String) -> String {
    if text.chars().any(char::is_control) {
        text = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
    }
    text
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KiB", bytes.div_ceil(1024))
    } else {
        format!("{:.1} MiB", bytes as f64 / 1048576.0)
    }
}

fn file_label(file: &BookFile) -> String {
    let format = file
        .format
        .as_deref()
        .unwrap_or("unknown format")
        .to_uppercase();
    let size = file.size_bytes.map(format_size);
    let role = match file.role.as_str() {
        "primary" => "primary",
        "supplement" => "supplement",
        "cover" => "cover",
        _ => "",
    };
    [
        Some(format),
        size,
        (!role.is_empty()).then(|| role.to_string()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("   ·   ")
}

#[cfg(test)]
mod navigation_tests;
