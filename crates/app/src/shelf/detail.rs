//! A file can be opened while metadata is loading. Only explicit actions change server state.
use super::{
    Book, Command, Section, Session, Shelf,
    background::{Ticket, Worker},
};
use botui_bookorbit::detail::Detail;
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Stylize,
    widgets::{List, ListItem, Paragraph, Wrap},
};
use std::{
    io,
    sync::{Arc, mpsc::TryRecvError},
};

const RESUME_LABEL: &str = "[H Resume reading]";

#[derive(Default)]
pub(super) struct Card {
    pub id: u64,
    pub data: Option<Detail>,
    job: Option<Ticket<botui_bookorbit::Result<Detail>>>,
    error: Option<String>,
    hits: Vec<(Rect, Act)>,
    pub viewer: crate::cover_viewer::Viewer,
}
#[derive(Clone, Copy)]
pub(super) enum Act {
    Read,
    Cover,
    Save,
    Hold,
    Reset,
    More,
    Log,
    Related,
    Collections,
}
pub(super) fn status_label(s: &str) -> &str {
    match s {
        "unread" => "Unread",
        "reading" => "Reading",
        "rereading" => "Rereading",
        "read" => "Read",
        "on_hold" => "On hold",
        "want_to_read" => "Want to read",
        "abandoned" => "Abandoned",
        "skimmed" => "Skimmed",
        _ => s,
    }
}
impl Card {
    pub(super) fn action_at(&self, pos: Position) -> Option<Act> {
        self.hits
            .iter()
            .find(|(area, _)| area.contains(pos))
            .map(|(_, action)| *action)
    }
    pub fn open(id: u64, session: Option<Arc<Session>>) -> Self {
        Self {
            id,
            job: session
                .map(|s| Worker::new().start(move |_| s.with_token(|a, t| a.detail(t, id)))),
            ..Default::default()
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn collect(&mut self) {
        if let Some(t) = &self.job {
            match t.receiver.try_recv() {
                Ok(Ok(d)) => self.data = Some(d),
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.error =
                        Some("BookOrbit details unavailable · editions can still be opened.".into())
                }
                Err(TryRecvError::Empty) => return,
            }
            self.job = None;
        }
    }
}
impl Shelf {
    pub(super) fn draw_card(&mut self, f: &mut Frame, inner: Rect, book: &Book) {
        self.card.hits.clear();
        if inner.is_empty() {
            return;
        }
        let area = Rect::new(
            inner.x + u16::from(inner.width > 20),
            inner.y,
            inner
                .width
                .saturating_sub(if inner.width > 20 { 2 } else { 0 }),
            inner.height,
        );
        let wide = area.width >= 65 && area.height >= 14;
        let mut body = area;
        if wide {
            let w = (area.width / 5).clamp(15, 24);
            let cover = Rect::new(area.x, area.y + 1, w, area.height.saturating_sub(4).min(18));
            self.artwork(f, cover, book);
            self.card.hits.push((cover, Act::Cover));
            body.x += w + 3;
            body.width -= w + 3;
        }
        let d = self.card.data.as_ref();
        let line = |row: u16| Rect::new(body.x, row, body.width, 1);
        let footer = area.bottom().saturating_sub(1);
        let mut y = body.y;
        let title = d
            .and_then(|v| v.title.as_deref())
            .or(book.title.as_deref())
            .unwrap_or("Untitled");
        let title = Paragraph::new(super::single_line(title.into()))
            .bold()
            .wrap(Wrap { trim: true });
        let h = (title.line_count(body.width) as u16)
            .clamp(1, 2)
            .min(body.height);
        f.render_widget(title, Rect::new(body.x, y, body.width, h));
        y += h;
        let by = d.filter(|v| !v.authors.is_empty()).map_or_else(
            || book.authors.join(", "),
            |v| {
                v.authors
                    .iter()
                    .map(|a| a.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        );
        let mut by = vec![by];
        if let Some(v) = d
            && let Some(series) = &v.series_name
        {
            let idx = v.series_index.as_ref().and_then(|x| {
                if let Some(s) = x.as_str() {
                    Some(s.to_owned())
                } else if x.is_number() {
                    Some(x.to_string())
                } else {
                    None
                }
            });
            by.push(format!(
                "{}{}",
                series,
                idx.map_or(String::new(), |i| format!(" #{i}"))
            ));
        }
        if y < footer {
            f.render_widget(
                Paragraph::new(super::single_line(
                    by.into_iter()
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join("  ·  "),
                ))
                .cyan(),
                line(y),
            );
            y += 1;
        }
        let status = d
            .and_then(|v| v.read_status.as_ref())
            .map(|s| status_label(&s.status));
        if y < footer && (d.is_some() || book.progress.is_some()) {
            let s = [
                status.or(d.map(|_| "Unread")).map(str::to_owned),
                book.progress.map(|p| format!("{p}% read")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("  ·  ");
            f.render_widget(Paragraph::new(s), line(y));
            y += 1;
        }
        // Anchor editions before the network reply: a click on a file must never move to a different control.
        let files_y = (body.y + 18)
            .min(footer.saturating_sub((book.files.len() as u16).clamp(1, 5) + 1))
            .max(body.y);
        // The actions available before the details arrive must keep their mouse targets.
        let mut controls = Vec::new();
        if !book.files.is_empty() {
            controls.extend([
                ("[R Read]", Act::Read, true),
                ("[D Save offline]", Act::Save, true),
            ]);
        }
        controls.push(("[C View cover]", Act::Cover, true));
        if self.session.is_some() {
            let related = d.is_some_and(|v| {
                v.authors.iter().any(|a| a.id.is_some())
                    || v.series_id.is_some()
                    || !v.series_memberships.is_empty()
            });
            controls.extend([
                ("[L Reading log]", Act::Log, true),
                ("[A Collections]", Act::Collections, true),
                ("[X Reset reading state]", Act::Reset, d.is_some()),
                (
                    "[I Synopsis]",
                    Act::More,
                    d.is_some_and(|v| v.description.is_some()),
                ),
                ("[B Related books]", Act::Related, related),
                (
                    if status == Some("On hold") {
                        RESUME_LABEL
                    } else {
                        "[H Put on hold]"
                    },
                    Act::Hold,
                    matches!(status, Some("Reading" | "Rereading" | "On hold")),
                ),
            ]);
        }
        let slot_width = |label: &str, action: Act| {
            if matches!(action, Act::Hold) {
                RESUME_LABEL
            } else {
                label
            }
            .len() as u16
        };
        let mut lines = 1;
        let mut used = 0;
        for &(label, action, _) in &controls {
            let width = slot_width(label, action);
            if used > 0 && used + width > body.width {
                used = 0;
                lines += 1;
            }
            used += width + 1;
        }
        let actions_y = files_y.saturating_sub(lines + 1).max(body.y);
        let reserve = footer.saturating_sub(actions_y);
        if let Some(v) = d
            && footer.saturating_sub(y) > reserve
        {
            let mut facts = vec![];
            if let Some(t) = &v.publisher {
                facts.push(t.clone());
            }
            if let Some(t) = &v.published_date {
                facts.push(t.clone());
            } else if let Some(t) = v.published_year {
                facts.push(t.to_string());
            }
            if let Some(t) = &v.language {
                facts.push(t.to_uppercase());
            }
            if let Some(n) = v.page_count {
                facts.push(format!("{n} pages"));
            }
            if let Some(t) = v.isbn13.as_ref().or(v.isbn10.as_ref()) {
                facts.push(format!("ISBN {t}"));
            }
            for label in [
                facts.join("  ·  "),
                [
                    v.library_name.as_deref().map(|t| format!("Library: {t}")),
                    v.added_at
                        .as_deref()
                        .map(|t| format!("Added: {}", t.split('T').next().unwrap_or(t))),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("  ·  "),
                v.genres
                    .iter()
                    .chain(&v.tags)
                    .take(10)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
            ] {
                if !label.is_empty() && footer.saturating_sub(y) > reserve {
                    f.render_widget(Paragraph::new(super::single_line(label)).dim(), line(y));
                    y += 1;
                }
            }
            if let Some(s) = &v.description
                && footer.saturating_sub(y) > reserve + 2
            {
                y += 1;
                f.render_widget(Paragraph::new("Synopsis").bold(), line(y));
                y += 1;
                let p = Paragraph::new(botui_formats::synopsis(s)).wrap(Wrap { trim: true });
                let h = (p.line_count(body.width) as u16)
                    .min(6)
                    .min(footer.saturating_sub(y + reserve));
                f.render_widget(p, Rect::new(body.x, y, body.width, h));
            }
        } else if footer.saturating_sub(y) > reserve
            && let Some(msg) = self
                .card
                .error
                .as_deref()
                .or_else(|| self.card.busy().then_some("Loading book details…"))
        {
            f.render_widget(Paragraph::new(msg).dim(), line(y));
        }
        y = actions_y;
        let mut x = body.x;
        for (label, act, available) in controls {
            if !available {
                continue;
            }
            let w = label.len() as u16;
            let slot = slot_width(label, act);
            if x + slot > body.right() {
                x = body.x;
                y += 1;
            }
            if y >= files_y.saturating_sub(1) || w > body.width {
                break;
            }
            let r = Rect::new(x, y, w, 1);
            f.render_widget(Paragraph::new(label).cyan(), r);
            self.card.hits.push((r, act));
            x += slot + 1;
        }
        y = files_y;
        if y > body.y {
            f.render_widget(Paragraph::new("Editions").bold(), line(y - 1));
        }
        self.list_area = Rect::new(
            body.x,
            y.min(footer),
            body.width,
            footer
                .saturating_sub(y)
                .saturating_sub(u16::from(self.notice.is_some())),
        );
        let list = self.list_area;
        let pane = self.current_mut();
        let items = pane
            .rows
            .iter()
            .map(|r| ListItem::new(format!(" {}", r.label)));
        f.render_stateful_widget(
            List::new(items).highlight_style(crate::appearance::SELECTION),
            list,
            &mut pane.selection,
        );
        if pane.rows.is_empty() {
            f.render_widget(Paragraph::new("No editions available"), list);
        }
        if let Some(msg) = &self.notice
            && footer > body.y
        {
            f.render_widget(Paragraph::new(msg.as_str()).yellow(), line(footer - 1));
        }
        self.draw_buttons(f, inner, "[Q Back]", true);
    }

    pub(super) fn card_input(
        &mut self,
        term: &mut crate::AppTerminal,
        e: &Event,
    ) -> io::Result<bool> {
        let action = match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Char('c' | 'C')
                    if !k.modifiers.intersects(
                        crossterm::event::KeyModifiers::CONTROL
                            | crossterm::event::KeyModifiers::ALT,
                    ) =>
                {
                    Some(Act::Cover)
                }
                KeyCode::Char('b' | 'B') => Some(Act::Related),
                KeyCode::Char('a' | 'A') if self.session.is_some() => Some(Act::Collections),
                KeyCode::Char('l' | 'L') if self.session.is_some() => Some(Act::Log),
                KeyCode::Char('r' | 'R') => Some(Act::Read),
                KeyCode::Char('h' | 'H') => Some(Act::Hold),
                KeyCode::Char('x' | 'X') => Some(Act::Reset),
                KeyCode::Char('i' | 'I') => Some(Act::More),
                _ => None,
            },
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                self.card.action_at(Position::new(m.column, m.row))
            }
            _ => None,
        };
        let Some(act) = action else { return Ok(false) };
        if matches!(act, Act::Read | Act::Save) {
            if let Some(Command::File(file)) = self.current().action() {
                if matches!(act, Act::Save) {
                    self.transfer(file, true);
                } else {
                    self.open_file(file);
                }
            }
            return Ok(true);
        }
        if matches!(act, Act::Cover) {
            let Section::Files(book) = &self.current().section else {
                return Ok(true);
            };
            let book = book.clone();
            let session = self.session.clone();
            let catalog = self.catalog.clone();
            let href = self.links.originals.get(&book.id).cloned();
            self.card.viewer.start(move |_| {
                if let Some(s) = session {
                    if book.has_cover != Some(false)
                        && let Some(bytes) =
                            s.with_token(|api, token| match api.cover(token, book.id)? {
                                Some(bytes) => Ok(Some(bytes)),
                                None => api.thumbnail(token, book.id),
                            })?
                    {
                        return Ok(bytes);
                    }
                } else if let (Some(cat), Some(url)) = (catalog, href) {
                    return cat
                        .full_cover(url)
                        .map_err(|_| "Could not retrieve the OPDS cover.".into());
                }
                super::gallery::binding::Binding::from(&book).png()
            });
            return Ok(true);
        }
        if matches!(act, Act::Collections) {
            self.book_collections(self.card.id);
            return Ok(true);
        }
        if matches!(act, Act::Log) {
            self.reading_log(self.card.id);
            return Ok(true);
        }
        let Some(d) = self.card.data.as_ref() else {
            return Ok(true);
        };
        if matches!(act, Act::Related) {
            let scopes = related_books(d);
            if !scopes.is_empty() {
                let labels = scopes
                    .iter()
                    .map(|scope| match scope {
                        super::Scope::Group(super::Directory::Authors, g) => {
                            format!("By author · {}", g.name)
                        }
                        _ => format!("In series · {}", scope.name()),
                    })
                    .map(super::single_line)
                    .collect::<Vec<_>>();
                if let Some(i) = crate::prompt::choose(term, "Related books", &labels, 0)? {
                    self.books(scopes[i].clone(), 0);
                }
            }
            return Ok(true);
        }
        if matches!(act, Act::More) {
            if let Some(s) = &d.description {
                crate::prompt::message(term, "Synopsis", &botui_formats::synopsis(s))?;
            }
            return Ok(true);
        }
        let Some(session) = self.session.clone() else {
            return Ok(true);
        };
        let Section::Files(book) = &self.current().section else {
            return Ok(true);
        };
        let id = book.id;
        let files = book.files.iter().map(|f| f.id).collect::<Vec<_>>();
        let account = crate::offline::account(&self.server, &self.username);
        let reset = matches!(act, Act::Reset);
        let status = d.read_status.as_ref().map(|v| v.status.as_str());
        let resume = status == Some("on_hold");
        if !reset && !matches!(status, Some("reading" | "rereading" | "on_hold")) {
            return Ok(true);
        }
        if reset
            && !crate::prompt::confirm_reset(term, book.title.as_deref().unwrap_or("this book"))?
        {
            return Ok(true);
        }
        self.fetch("Updating reading state…", move |_| {
            let updated = session.with_token(|a, t| {
                if reset {
                    a.reset_reading(t, id)
                } else {
                    a.hold(t, id, resume)
                }
            })?;
            let warning = if reset {
                crate::offline::reset_positions(&account, &files)
                    .err()
                    .map(|e| format!("Server reset; offline copy: {e}"))
            } else {
                None
            };
            Ok(super::Loaded::Status(id, updated, reset, warning))
        });
        if let Some(p) = &mut self.pending {
            p.saving = true;
        }
        Ok(true)
    }
}

fn related_books(detail: &Detail) -> Vec<super::Scope> {
    use super::{Directory, Group, Scope};
    let mut scopes = Vec::new();
    let mut add = |kind: Directory, id: u64, name: &str| {
        if !scopes
            .iter()
            .any(|s| matches!(s, Scope::Group(d, g) if *d == kind && g.id == id))
        {
            scopes.push(Scope::Group(
                kind,
                Group {
                    id,
                    name: name.to_owned(),
                    book_count: None,
                },
            ));
        }
    };
    for author in &detail.authors {
        if let Some(id) = author.id {
            add(Directory::Authors, id, &author.name);
        }
    }
    for series in &detail.series_memberships {
        add(Directory::Series, series.series_id, &series.series_name);
    }
    if let (Some(id), Some(name)) = (detail.series_id, &detail.series_name) {
        add(Directory::Series, id, name);
    }
    scopes
}
