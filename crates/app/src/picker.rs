mod collections;
mod gallery;
mod index;
mod info;
mod navigation;
#[cfg(test)]
mod navigation_tests;
mod search;
use botui_formats::FileKind;
use info::show_info;

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Stylize},
    widgets::{Clear, List, ListItem, ListState, Paragraph},
};

use crate::{AppTerminal, LibraryExit};

pub(super) enum Choice {
    Open(PathBuf),
    Leave(LibraryExit),
}

#[derive(Clone, PartialEq, Eq)]
enum LocalView {
    Collection(String),
    Directory,
    Reading,
    Recent,
}
struct Entry {
    meta: Option<std::sync::Arc<botui_formats::BookMetadata>>,
    percent: Option<u8>,
    path: PathBuf,
    name: String,
    kind: Option<FileKind>,
}

struct DirectoryPosition {
    selected: PathBuf,
    list: ListState,
}

pub struct Picker {
    search: Option<search::Search>,
    source: Option<crate::cache::Source>,
    allowed: Option<std::sync::Arc<std::collections::HashSet<PathBuf>>>,
    index: index::Index,
    navigation: navigation::Navigation,
    dir: PathBuf,
    root: PathBuf,
    back_to_filesystem_root: bool,
    grid_view: bool,
    grid: Option<crate::shelf::gallery::Grid>,
    covers: crate::shelf::covers::Covers,
    view_button: Rect,
    view: LocalView,
    shelves: [Rect; 3],
    search_button: Rect,
    info_button: Rect,
    remove_button: Rect,
    collections_button: Rect,
    membership_button: Rect,
    root_button: Rect,
    path_button: Rect,
    prefs_buttons: crate::preferences::Buttons,
    up_button: Rect,
    entries: Vec<Entry>,
    list: ListState,
    directory_positions: HashMap<PathBuf, DirectoryPosition>,
    rows: Rect,
    exit: Rect,
    home_button: Rect,
    quit_button: Rect,
    pub error: Option<String>,
}

impl Picker {
    pub fn new(dir: PathBuf) -> io::Result<Self> {
        Self::open(dir, None)
    }

    pub fn at_file(file: &Path) -> io::Result<Self> {
        let absolute = std::path::absolute(file)?;
        let dir = absolute
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?
            .canonicalize()?;
        let selected = dir.join(absolute.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        Self::open_with_settings(
            dir,
            None,
            crate::settings::Settings::load()?,
            Some(&selected),
        )
    }

    pub fn downloads(dir: PathBuf, source: crate::cache::Source) -> io::Result<Self> {
        Self::open(dir.canonicalize()?, Some(source))
    }

    fn open(dir: PathBuf, source: Option<crate::cache::Source>) -> io::Result<Self> {
        let settings = crate::settings::Settings::load()?;
        Self::open_with_settings(dir, source, settings, None)
    }

    fn open_with_settings(
        dir: PathBuf,
        source: Option<crate::cache::Source>,
        settings: crate::settings::Settings,
        selection: Option<&Path>,
    ) -> io::Result<Self> {
        let mut picker = Self {
            search: None,
            source,
            allowed: source
                .map(|s| s.files(&dir).map(std::sync::Arc::new))
                .transpose()?,
            index: index::Index::new(),
            navigation: navigation::Navigation::new(settings.sidebar_width),
            dir: dir.clone(),
            grid_view: settings.local_grid,
            grid: None,
            covers: crate::shelf::covers::Covers::new(),
            view_button: Rect::default(),
            root: dir.clone(),
            back_to_filesystem_root: selection.is_some(),
            view: LocalView::Directory,
            shelves: [Rect::default(); 3],
            search_button: Rect::default(),
            info_button: Rect::default(),
            remove_button: Rect::default(),
            collections_button: Rect::default(),
            membership_button: Rect::default(),
            root_button: Rect::default(),
            path_button: Rect::default(),
            prefs_buttons: Default::default(),
            up_button: Rect::default(),
            entries: Vec::new(),
            list: ListState::default(),
            directory_positions: HashMap::new(),
            rows: Rect::default(),
            exit: Rect::default(),
            home_button: Rect::default(),
            quit_button: Rect::default(),
            error: None,
        };
        picker.load_selected(&dir, selection)?;
        Ok(picker)
    }

    fn set_root(&mut self, root: PathBuf) {
        self.root = root;
        self.navigation.visit(&self.root, &self.dir, &self.entries);
    }

    fn load(&mut self, dir: &Path) -> io::Result<()> {
        self.load_selected(dir, None)
    }

    fn load_selected(&mut self, dir: &Path, selected: Option<&Path>) -> io::Result<()> {
        let mut entries = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if self
                .allowed
                .as_ref()
                .is_some_and(|files| !files.contains(&path))
            {
                continue;
            }
            let is_dir = path.is_dir();
            let kind = (!is_dir).then(|| FileKind::from_path(&path)).flatten();
            if (!name.starts_with('.') || selected == Some(&path))
                && (is_dir || (path.is_file() && kind.is_some()))
            {
                entries.push(Entry {
                    path,
                    name,
                    kind,
                    percent: None,
                    meta: None,
                });
            }
        }
        entries.sort_by_cached_key(|e| (e.kind.is_some(), e.name.to_lowercase()));
        self.remember_directory();
        self.list = ListState::default().with_selected((!entries.is_empty()).then_some(0));
        if let Some(position) = self.directory_positions.get(dir)
            && let Some(index) = entries.iter().position(|e| e.path == position.selected)
        {
            self.list = position.list;
            self.list.select(Some(index));
        }
        if let Some(index) = selected.and_then(|p| entries.iter().position(|e| e.path == p)) {
            self.list.select(Some(index));
        }
        self.view = LocalView::Directory;
        self.entries = entries;
        self.dir = dir.to_owned();
        self.navigation.visit(&self.root, &self.dir, &self.entries);
        self.warm_directory();
        self.error = None;
        Ok(())
    }

    fn remember_directory(&mut self) {
        if self.view == LocalView::Directory
            && let Some(entry) = self.list.selected().and_then(|i| self.entries.get(i))
        {
            self.directory_positions.insert(
                self.dir.clone(),
                DirectoryPosition {
                    selected: entry.path.clone(),
                    list: self.list,
                },
            );
        }
    }

    fn up(&mut self) -> io::Result<()> {
        let previous = self.dir.clone();
        if let Some(parent) = previous.parent() {
            self.load_selected(parent, Some(&previous))?;
        }
        Ok(())
    }

    /// Return true only when leaving the library for the source chooser.
    fn back(&mut self) -> io::Result<bool> {
        if self.view != LocalView::Directory {
            self.load(&self.dir.clone())?;
            return Ok(false);
        }
        if self.dir.parent().is_none()
            || (!self.back_to_filesystem_root
                && (self.source.is_some()
                    || self.dir == self.root
                    || !self.dir.starts_with(&self.root)))
        {
            return Ok(true);
        }
        self.up()?;
        Ok(false)
    }

    fn draw(&mut self, frame: &mut Frame) {
        crate::shelf::gallery::binding::collect();
        self.draw_directory(frame);
        self.covers.finish_frame();
        crate::shelf::gallery::binding::finish_frame();
    }

    fn draw_directory(&mut self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Clear, area);
        let panel = if self.source.is_some() {
            area
        } else {
            self.navigation.layout(frame, area)
        };
        let compact = panel == area;
        let block = crate::appearance::block().title(format!(
            " {} ",
            self.source.map_or("Local library", |s| s.label())
        ));
        let inner = block.inner(panel);
        frame.render_widget(block, panel);
        self.exit = Rect::default();
        self.rows = Rect::default();
        if inner.height == 0 {
            return;
        }
        let title_width = inner.width.saturating_sub(9);
        frame.render_widget(
            Paragraph::new(match &self.view {
                LocalView::Reading => "Currently reading".into(),
                LocalView::Collection(name) => format!("Collection · {name}"),
                LocalView::Recent => "Recently added".into(),
                LocalView::Directory => {
                    use unicode_truncate::UnicodeTruncateStr;
                    let path = self.dir.to_string_lossy();
                    if path.unicode_truncate(usize::from(title_width)).0.len() == path.len() {
                        path.into_owned()
                    } else {
                        let (tail, _) =
                            path.unicode_truncate_start(usize::from(title_width.saturating_sub(1)));
                        format!("…{tail}")
                    }
                }
            })
            .bold(),
            Rect {
                height: 1,
                width: title_width,
                ..inner
            },
        );
        let label = if self.grid_view {
            "[V List]"
        } else {
            "[V Grid]"
        };
        self.view_button = Rect::new(
            inner.right().saturating_sub(8).max(inner.x),
            inner.y,
            inner.width.min(8),
            1,
        );
        frame.render_widget(Paragraph::new(label).cyan(), self.view_button);
        self.shelves = [Rect::default(); 3];
        if compact {
            let mut x = inner.x;
            let tabs = if self.source.is_some() {
                ["1 All books", "2 Reading", "3 Recent"]
            } else if inner.width < 51 {
                ["1 Folders", "2 Reading", "3 Recent"]
            } else {
                ["1 Folders", "2 Currently reading", "3 Recently added"]
            };
            for (i, label) in tabs.iter().enumerate() {
                let rect = Rect::new(
                    x,
                    inner.y + 1,
                    (label.len() as u16 + 2).min(inner.right().saturating_sub(x)),
                    inner.height.saturating_sub(1).min(1),
                );
                self.shelves[i] = rect;
                x = rect.right();
                let selected = matches!(
                    (&self.view, i),
                    (LocalView::Directory, 0) | (LocalView::Reading, 1) | (LocalView::Recent, 2)
                );
                frame.render_widget(
                    Paragraph::new(format!(" {label} ")).style(if selected {
                        crate::appearance::CURRENT_SECTION
                    } else {
                        crate::appearance::ACTION
                    }),
                    rect,
                );
            }
        }
        let header = if compact { 2 } else { 1 };
        let bottom = self.draw_footer(frame, inner, inner.height.saturating_sub(header + 1));
        self.rows = Rect::new(
            inner.x,
            inner.y + header,
            inner.width,
            inner.height.saturating_sub(header + bottom),
        );
        self.grid = None;
        if self.grid_view
            && self.rows.height >= 5
            && self.rows.width >= 18
            && !self.entries.is_empty()
        {
            self.gallery(frame);
        } else {
            let items = self.entries.iter().map(|e| {
                ListItem::new(match e.kind {
                    Some(kind) if let Some(m) = e.meta.as_ref().filter(|m| !m.title.is_empty()) => {
                        let fields = [m.title.clone(), m.authors.join(", "), e.name.clone()];
                        format!(
                            " [{}] {}",
                            kind.label(),
                            fields
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join("  ·  ")
                        )
                    }
                    Some(kind) => format!(" [{}] {}", kind.label(), e.name),
                    None => format!(" {}/", e.name),
                })
            });
            frame.render_stateful_widget(
                List::new(items).highlight_style(crate::appearance::SELECTION),
                self.rows,
                &mut self.list,
            );
        }
        if self.entries.is_empty() {
            let text = if self.index.busy() {
                "Searching library…"
            } else {
                match self.view {
                    LocalView::Reading => "No books currently being read.",
                    LocalView::Collection(_) => "This collection is empty.",
                    _ if self.source.is_some() => "No saved books yet.",
                    _ => "No books or folders here.",
                }
            };
            frame.render_widget(Paragraph::new(text), self.rows);
        }
        if let Some(error) = &self.error {
            frame.render_widget(
                Paragraph::new(error.as_str()).fg(Color::Yellow),
                Rect::new(inner.x, inner.y, inner.width, 1),
            );
        }
    }

    /// Keep each mouse target intact when a sidebar, split or narrow terminal
    /// leaves less space for actions. Reserve these rows before drawing the books.
    fn draw_footer(&mut self, frame: &mut Frame, inner: Rect, max_rows: u16) -> u16 {
        let directory = self.source.is_none() && self.view == LocalView::Directory;
        let preferences = crate::preferences::Buttons::LABELS.join(" ");
        let actions = [
            Some("[ Q Back ]"),
            Some("[M Main menu]"),
            Some("[Ctrl+Q Quit]"),
            Some(preferences.as_str()),
            self.selected_scan().map(|_| "[I File info]"),
            (directory && self.dir.parent().is_some()).then_some("[↑ Up]"),
            self.source.is_none().then_some("[P Folder…]"),
            Some("[/ Search]"),
            directory.then_some("[R Set library here]"),
            match (&self.view, self.source) {
                (LocalView::Collection(_), None) => Some("[Del Delete collection]"),
                (_, Some(_)) if self.list.selected().is_some() => Some("[Del Remove download]"),
                _ => None,
            },
            (self.source.is_none() && !self.navigation.visible_panel())
                .then_some("[4 Collections]"),
            (self.source.is_none()
                && self
                    .list
                    .selected()
                    .and_then(|i| self.entries.get(i))
                    .and_then(|e| e.kind)
                    .is_some())
            .then_some("[A Collections]"),
        ];
        let mut rects = [Rect::default(); 12];
        let (mut x, mut line) = (0, 0);
        for (rect, label) in rects.iter_mut().zip(actions) {
            let Some(label) = label else { continue };
            let width = label.chars().count() as u16;
            if width > inner.width {
                continue;
            }
            if x + width > inner.width {
                x = 0;
                line += 1;
            }
            if line >= max_rows {
                break;
            }
            *rect = Rect::new(inner.x + x, line, width, 1);
            x += width + 1;
        }
        let height = (line + 1).min(max_rows);
        for rect in rects.iter_mut().filter(|r| !r.is_empty()) {
            rect.y += inner.bottom() - height;
        }
        let [
            back,
            home,
            quit,
            prefs,
            info,
            up,
            folder,
            search,
            root,
            remove,
            collections,
            membership,
        ] = rects;
        self.collections_button = collections;
        self.membership_button = membership;
        self.remove_button = remove;
        self.exit = back;
        self.home_button = home;
        self.quit_button = quit;
        self.info_button = info;
        self.up_button = up;
        self.path_button = folder;
        self.search_button = search;
        self.root_button = root;
        self.prefs_buttons.draw(frame, prefs);
        for (rect, label) in rects.into_iter().zip(actions) {
            if rect == prefs || rect.is_empty() {
                continue;
            }
            if let Some(label) = label {
                frame.render_widget(Paragraph::new(label).style(crate::appearance::ACTION), rect);
            }
        }
        height
    }

    fn browse(&mut self, view: LocalView) -> io::Result<()> {
        if let LocalView::Collection(name) = view {
            return self.show_collection(name);
        }
        if matches!(&view, LocalView::Directory) {
            return self.load(&self.dir.clone());
        }
        self.remember_directory();
        if view == LocalView::Reading {
            self.index.clear();
            let history = botui_store::HistoryEntry::for_root(&self.root)?;
            let positions = match (self.source, &self.allowed) {
                (Some(crate::cache::Source::BookOrbit), Some(files)) => {
                    crate::offline::unfinished_downloads(files, history)?
                }
                _ => history
                    .into_iter()
                    .filter(|e| {
                        self.allowed
                            .as_ref()
                            .is_none_or(|files| files.contains(&e.path))
                    })
                    .map(|e| (e.path, e.percent))
                    .collect(),
            };
            self.entries = positions
                .into_iter()
                .filter_map(|(path, percent)| {
                    let kind = FileKind::from_path(&path)?;
                    let name = format!("{percent:>3}%   {}", path.file_name()?.to_string_lossy());
                    Some(Entry {
                        percent: Some(percent),
                        meta: None,
                        path,
                        name,
                        kind: Some(kind),
                    })
                })
                .collect();
            self.list = ListState::default().with_selected((!self.entries.is_empty()).then_some(0));
            self.navigation.show_shelf(&view);
            self.view = view;
            self.warm_directory();
            self.error = None;
            return Ok(());
        }
        self.index
            .start(self.root.clone(), self.allowed.clone(), false);
        self.navigation.show_shelf(&view);
        self.view = view;
        self.entries.clear();
        self.list = ListState::default();
        self.error = None;
        Ok(())
    }
    fn warm_directory(&mut self) {
        if self.grid_view {
            self.index.warm(
                self.entries
                    .iter()
                    .filter_map(|e| Some((e.path.clone(), e.kind?)))
                    .collect(),
            );
        } else {
            self.index.clear();
        }
    }
    fn collect(&mut self) {
        let listing = self.index.listing();
        let done = self.index.collect(&mut self.entries);
        if let Some(Err(e)) = done {
            self.error = Some(e.to_string());
        } else if done.is_some()
            && listing
            && matches!(self.view, LocalView::Recent)
            && self.grid_view
        {
            self.warm_directory();
        }
        if self.list.selected().is_none() && !self.entries.is_empty() {
            self.list.select(Some(0));
        }
    }
    fn selected_scan(&self) -> Option<(&Path, FileKind)> {
        let entry = self.entries.get(self.list.selected()?)?;
        let kind = entry.kind?;
        (!kind.readable()).then_some((&entry.path, kind))
    }

    fn move_selection(&mut self, delta: isize) {
        let Some(i) = self.list.selected() else {
            return;
        };
        self.list.select(Some(
            i.saturating_add_signed(delta).min(self.entries.len() - 1),
        ));
    }

    pub fn choose(&mut self, term: &mut AppTerminal) -> io::Result<Choice> {
        let mut leader = crate::leader::Leader::new();
        if self.view == LocalView::Reading {
            let previous = self
                .list
                .selected()
                .and_then(|i| self.entries.get(i))
                .map(|e| e.path.clone());
            self.browse(LocalView::Reading)?;
            if let Some(i) =
                previous.and_then(|path| self.entries.iter().position(|e| e.path == path))
            {
                self.list.select(Some(i));
            }
        }
        loop {
            if let Some(mut search) = self.search.take()
                && let Some(path) = search.choose(term, |frame| self.draw(frame))?
            {
                self.search = Some(search);
                return Ok(Choice::Open(path));
            }
            self.collect();
            term.draw(|frame| {
                self.draw(frame);
                crate::settings::paint_interface(frame);
                leader.draw(frame, crate::leader::Context::Shelf);
            })?;
            let busy =
                self.covers.busy() || self.index.busy() || crate::shelf::gallery::binding::busy();
            let timeout = busy.then(|| std::time::Duration::from_millis(60));
            let timeout = timeout.into_iter().chain(leader.timeout()).min();
            let event = crate::settings::read_event_for(timeout)?;
            self.covers.collect();
            let Some(mut e) = event else {
                continue;
            };
            if let Some(command) = leader.scoped_input(
                &e,
                crate::leader::Context::Shelf,
                crate::keymap::Scope::Library,
            ) {
                if command == Some(crate::leader::Command::ReloadKeys) {
                    crate::keymap::reload(term)?;
                    continue;
                }
                let Some(event) = command.and_then(|c| c.event()) else {
                    continue;
                };
                e = event;
            } else {
                e = crate::keymap::Scope::Library.event(e);
            }
            let exit = match &e {
                Event::Key(k) if k.kind != KeyEventKind::Release => match (k.code, k.modifiers) {
                    (KeyCode::Char('q'), KeyModifiers::CONTROL) => Some(LibraryExit::Quit),
                    (KeyCode::Char('m' | 'M'), mods) if (mods - KeyModifiers::SHIFT).is_empty() => {
                        Some(LibraryExit::Home)
                    }
                    _ => None,
                },
                Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                    let at = Position::new(m.column, m.row);
                    if self.quit_button.contains(at) {
                        Some(LibraryExit::Quit)
                    } else if self.home_button.contains(at) {
                        Some(LibraryExit::Home)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(exit) = exit {
                return Ok(Choice::Leave(exit));
            }
            if let Some(result) = self.navigation.splitter.input(&e) {
                if let Err(error) = result {
                    self.error = Some(error.to_string());
                }
                continue;
            }
            if self.source.is_none()
                && let Some(result) = self.navigation.input(&e)
            {
                let result = result.and_then(|action| match action {
                    Some(navigation::Node::Folder(path)) => self.load(&path),
                    Some(navigation::Node::Folders) => self.browse(LocalView::Directory),
                    Some(navigation::Node::Collections) => self.collections_menu(term, None),
                    Some(navigation::Node::Reading) => self.browse(LocalView::Reading),
                    Some(navigation::Node::Recent) => self.browse(LocalView::Recent),
                    _ => Ok(()),
                });
                if let Err(error) = result {
                    self.error = Some(error.to_string());
                }
                continue;
            }
            if let Some(open) = self.prefs_buttons.event(&e) {
                let old = crate::settings::Settings::load()?.library_root;
                crate::preferences::show(term, open, crate::preferences::Context::Library)?;
                let cfg = crate::settings::Settings::load()?;
                self.grid_view = cfg.local_grid;
                self.navigation.splitter.preferred = cfg.sidebar_width;
                if self.source.is_none()
                    && cfg.library_root != old
                    && let Some(root) = cfg
                        .library_root
                        .or_else(|| {
                            std::env::var_os("HOME")
                                .map(|h| PathBuf::from(h).join("Books"))
                                .filter(|p| p.is_dir())
                        })
                        .or_else(|| std::env::current_dir().ok())
                {
                    self.load(&root)?;
                    self.set_root(root);
                }
                continue;
            }
            let click = match &e {
                Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                    Some(Position::new(m.column, m.row))
                }
                _ => None,
            };
            let key = match &e {
                Event::Key(k) if k.kind != KeyEventKind::Release => Some(k.code),
                _ => None,
            };
            if matches!(self.view, LocalView::Collection(_))
                && (key == Some(KeyCode::Delete)
                    || click.is_some_and(|p| self.remove_button.contains(p)))
            {
                if let Err(e) = self.delete_collection(term) {
                    self.error = Some(e.to_string());
                }
                continue;
            }
            if self.source.is_none() {
                let browse = key == Some(KeyCode::Char('4'))
                    || click.is_some_and(|p| self.collections_button.contains(p));
                let edit = matches!(key, Some(KeyCode::Char('a' | 'A')))
                    || click.is_some_and(|p| self.membership_button.contains(p));
                if browse || edit {
                    let book = self
                        .list
                        .selected()
                        .and_then(|i| self.entries.get(i))
                        .filter(|e| e.kind.is_some())
                        .map(|e| e.path.canonicalize().unwrap_or_else(|_| e.path.clone()));
                    if (browse || book.is_some())
                        && let Err(e) =
                            self.collections_menu(term, if browse { None } else { book })
                    {
                        self.error = Some(e.to_string());
                    }
                    continue;
                }
            }
            if let Some(source) = self.source
                && (key == Some(KeyCode::Delete)
                    || click.is_some_and(|p| self.remove_button.contains(p)))
                && let Some(entry) = self.list.selected().and_then(|i| self.entries.get(i))
            {
                let path = entry.path.clone();
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if crate::prompt::choose(
                    term,
                    "Remove from this device?",
                    &["Cancel".into(), format!("Remove {name}")],
                    0,
                )? == Some(1)
                {
                    let result = crate::offline::remove_download(&path, source);
                    self.allowed = Some(std::sync::Arc::new(source.files(&self.root)?));
                    self.browse(self.view.clone())?;
                    if let Err(e) = result {
                        self.error = Some(e.to_string());
                    }
                }
                continue;
            }
            if (matches!(key, Some(KeyCode::Char('i' | 'I')))
                || click.is_some_and(|p| self.info_button.contains(p)))
                && let Some((path, kind)) = self.selected_scan()
            {
                match show_info(term, path, kind) {
                    Ok(true) => return Ok(Choice::Open(path.to_owned())),
                    Ok(false) => (),
                    Err(e) => self.error = Some(e.to_string()),
                }
                continue;
            }
            if self.source.is_none() && matches!(key, Some(KeyCode::Char('p' | 'P')))
                || click.is_some_and(|p| self.path_button.contains(p))
            {
                if let Some(value) = crate::prompt::edit(
                    term,
                    "Open library folder · paste or type a path",
                    "[ Open ↵ ]",
                    "",
                    |f| self.draw(f),
                )? && !value.is_empty()
                {
                    let path = Path::new(&value);
                    let path = if let Ok(tail) = path.strip_prefix("~") {
                        std::env::var_os("HOME")
                            .map(PathBuf::from)
                            .unwrap_or_default()
                            .join(tail)
                    } else {
                        self.dir.join(path)
                    };
                    let result = (|| -> io::Result<()> {
                        let path = path.canonicalize()?;
                        self.load(&path)?;
                        crate::settings::Settings::update(|s| s.library_root = Some(path.clone()))?;
                        self.set_root(path);
                        Ok(())
                    })();
                    if let Err(e) = result {
                        self.error = Some(format!("{} · {e}", path.display()));
                    }
                }
                continue;
            }
            if matches!(key, Some(KeyCode::Char('u' | 'U'))) {
                if let Err(e) = crate::appearance::cycle() {
                    self.error = Some(e.to_string());
                }
                continue;
            }
            if matches!(key, Some(KeyCode::Char('f' | 'F'))) {
                if let Err(e) = crate::settings::Settings::update(|s| {
                    s.opaque_background = !s.opaque_background
                }) {
                    self.error = Some(e.to_string());
                }
                continue;
            }
            if matches!(key, Some(KeyCode::Char('v' | 'V')))
                || click.is_some_and(|p| self.view_button.contains(p))
            {
                self.grid_view = !self.grid_view;
                if !self.index.listing() {
                    self.warm_directory();
                }
                if let Err(e) = crate::settings::Settings::update(|s| s.local_grid = self.grid_view)
                {
                    self.error = Some(e.to_string());
                }
                continue;
            }
            let step = self.grid.as_ref().map_or(1, |g| g.cols as isize);
            let page = self
                .grid
                .as_ref()
                .map_or(self.rows.height as isize, |g| g.len() as isize);
            let tab = match key {
                Some(KeyCode::Char('1')) => Some(0),
                Some(KeyCode::Char('2')) => Some(1),
                Some(KeyCode::Char('3')) => Some(2),
                _ => click.and_then(|p| self.shelves.iter().position(|r| r.contains(p))),
            };
            if let Some(i) = tab {
                if let Err(e) = self.browse(
                    [LocalView::Directory, LocalView::Reading, LocalView::Recent][i].clone(),
                ) {
                    self.error = Some(e.to_string());
                }
                continue;
            }
            if key == Some(KeyCode::Char('/'))
                || click.is_some_and(|p| self.search_button.contains(p))
            {
                let title = match self.source {
                    Some(crate::cache::Source::BookOrbit) => "Search BookOrbit offline downloads",
                    Some(crate::cache::Source::Opds) => "Search OPDS downloads",
                    None => "Search local library",
                };
                let mut index = self.index.sibling();
                index.start(self.root.clone(), self.allowed.clone(), true);
                self.search = Some(search::Search::new(index, title));
                continue;
            }
            if self.source.is_none() && matches!(key, Some(KeyCode::Char('r' | 'R')))
                || click.is_some_and(|p| self.root_button.contains(p))
            {
                if self.view == LocalView::Directory {
                    match crate::settings::Settings::update(|s| {
                        s.library_root = Some(self.dir.clone())
                    }) {
                        Ok(_) => {
                            self.set_root(self.dir.clone());
                            self.error = Some(format!("Library saved · {}", self.root.display()));
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                continue;
            }
            if matches!(key, Some(KeyCode::Esc | KeyCode::Char('q' | 'Q')))
                || click.is_some_and(|p| self.exit.contains(p))
            {
                match self.back() {
                    Ok(true) => return Ok(Choice::Leave(LibraryExit::Back)),
                    Ok(false) => (),
                    Err(e) => self.error = Some(e.to_string()),
                }
                continue;
            }
            if (key == Some(KeyCode::Backspace)
                || (key == Some(KeyCode::Left) && self.grid.is_none()))
                && self.view != LocalView::Directory
            {
                self.load(&self.dir.clone())?;
                continue;
            }
            if self.source.is_none()
                && self.view == LocalView::Directory
                && (click.is_some_and(|p| self.up_button.contains(p))
                    || key == Some(KeyCode::Backspace)
                    || (key == Some(KeyCode::Left) && self.grid.is_none()))
            {
                if let Err(e) = self.up() {
                    self.error = Some(e.to_string());
                }
                continue;
            }
            let open = match e {
                Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        return Ok(Choice::Leave(LibraryExit::Back));
                    }
                    KeyCode::Right | KeyCode::Char('l') if self.grid.is_some() => {
                        self.move_selection(1);
                        None
                    }
                    KeyCode::Left | KeyCode::Char('h') if self.grid.is_some() => {
                        self.move_selection(-1);
                        None
                    }
                    KeyCode::Enter | KeyCode::Right => self.list.selected(),
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.move_selection(-step);
                        None
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        self.move_selection(step);
                        None
                    }
                    KeyCode::Home | KeyCode::End => {
                        if !self.entries.is_empty() {
                            self.list.select(Some(if key.code == KeyCode::Home {
                                0
                            } else {
                                self.entries.len() - 1
                            }));
                        }
                        None
                    }
                    KeyCode::PageUp => {
                        self.move_selection(-page);
                        None
                    }
                    KeyCode::PageDown => {
                        self.move_selection(page);
                        None
                    }
                    _ => None,
                },
                Event::Mouse(mouse)
                    if self.rows.contains(Position::new(mouse.column, mouse.row)) =>
                {
                    match mouse.kind {
                        MouseEventKind::Down(MouseButton::Left) => {
                            let i = if let Some(g) = &self.grid {
                                let Some(i) = g.hit(Position::new(mouse.column, mouse.row)) else {
                                    continue;
                                };
                                i
                            } else {
                                self.list.offset() + usize::from(mouse.row - self.rows.y)
                            };
                            if i < self.entries.len() {
                                self.list.select(Some(i));
                                Some(i)
                            } else {
                                None
                            }
                        }
                        MouseEventKind::ScrollDown => {
                            self.move_selection(step);
                            None
                        }
                        MouseEventKind::ScrollUp => {
                            self.move_selection(-step);
                            None
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(entry) = open.and_then(|i| self.entries.get(i)) {
                let path = entry.path.clone();
                if entry.kind.is_some() {
                    self.error = None;
                    return Ok(Choice::Open(path));
                }
                let previous = self.dir.clone();
                if let Err(e) = self.load(&path) {
                    self.error = Some(format!("{} — {e}", path.display()));
                } else if let Some(i) = self.entries.iter().position(|e| e.path == previous) {
                    self.list.select(Some(i));
                }
            }
        }
    }
}
