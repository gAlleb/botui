use super::{Scope, Section, Shelf, Tab};
use crate::centered;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    widgets::{Clear, List, ListItem, Paragraph, Wrap},
};

const LOCAL_LIBRARY: &str = "[O Local library]";

fn heading() -> Style {
    crate::appearance::ACTION.bold()
}

impl Shelf {
    pub(super) fn draw_view_controls(&mut self, frame: &mut Frame, left: Rect) {
        if left.width >= 19 {
            let label = if self.grid_view {
                "[V List]"
            } else {
                "[V Grid]"
            };
            let w = label.chars().count() as u16;
            if (self.session.is_some() || self.feed_search().is_some()) && left.width >= 30 {
                self.search_button = Rect::new(left.right() - w - 12, left.y, 11, 1);
                frame.render_widget(
                    Paragraph::new("[/ Search]").style(crate::appearance::ACTION),
                    self.search_button,
                );
            }
            self.view_button = Rect::new(left.right() - w, left.y, w, 1);
            frame.render_widget(
                Paragraph::new(label).style(crate::appearance::ACTION),
                self.view_button,
            );
        }
    }

    pub(super) fn draw(&mut self, frame: &mut Frame) {
        super::gallery::binding::collect();
        self.clear_controls();
        if !self.is_opds
            && matches!(self.current().section, Section::Home)
            && self.pending.as_ref().is_some_and(|job| !job.closing)
        {
            self.rail.splitter.layout(frame.area(), false);
            let panel = centered(frame.area(), 44, 5);
            let border = crate::appearance::block().title(" BookOrbit ");
            let inner = border.inner(panel);
            frame.render_widget(border, panel);
            frame.render_widget(
                Paragraph::new("Loading…").style(heading()).centered(),
                inner,
            );
            self.draw_buttons(frame, inner, "[ Cancel ]", true);
        } else {
            self.draw_pane(frame);
            if self
                .pending
                .as_ref()
                .is_some_and(|job| job.started.elapsed() >= std::time::Duration::from_millis(160))
            {
                self.draw_pending_status(frame);
            }
        }
        self.covers.finish_frame();
        super::gallery::binding::finish_frame();
    }

    fn draw_pending_status(&mut self, frame: &mut Frame) {
        let Some(job) = &self.pending else { return };
        let screen = frame.area();
        if screen.is_empty() {
            return;
        }
        let (x, y) = if self.back_button.is_empty() {
            (screen.x, screen.bottom() - 1)
        } else {
            (self.back_button.x, self.back_button.y)
        };
        let footer = Rect::new(x, y, screen.right().saturating_sub(x.saturating_add(1)), 1);
        frame.render_widget(Clear, footer);
        let mut text = job.title.to_owned();
        if let Some((progress, finishing)) = &job.transfer {
            let (received, total, complete) = progress.snapshot();
            if complete {
                text = finishing.to_string();
            } else if received > 0 && !self.is_opds {
                text = "Downloading book…".into();
            }
            if received > 0 || self.is_opds {
                let amount = super::format_size(received);
                match total {
                    Some(total) => text.push_str(&format!(
                        "  {amount} / {}  ·  {}%",
                        super::format_size(total),
                        (received.saturating_mul(100) / total.max(1)).min(100)
                    )),
                    None => text.push_str(&format!("  {amount} received")),
                }
            }
        }
        self.back_button = Rect::default();
        self.file_button = Rect::default();
        let mut left = footer.x;
        if !job.closing && !job.saving {
            for (label, hit) in [
                ("[ Cancel ]", &mut self.back_button),
                (LOCAL_LIBRARY, &mut self.file_button),
            ] {
                let width = label.len() as u16;
                if footer.right().saturating_sub(left) < width + 2 {
                    break;
                }
                *hit = Rect::new(left, y, width, 1);
                frame.render_widget(Paragraph::new(label), *hit);
                left += width + 2;
            }
        }
        frame.render_widget(
            Paragraph::new(text).style(heading()),
            Rect::new(left, y, footer.right().saturating_sub(left), 1),
        );
    }

    fn clear_controls(&mut self) {
        self.prefs_buttons = Default::default();
        self.home_hits.clear();
        self.home_controls.clear();
        self.keep_button = Rect::default();
        self.new_collection_button = Rect::default();
        self.delete_collection_button = Rect::default();
        self.search_button = Rect::default();
        self.rail.clear_hits();
        self.grid = None;
        self.view_button = Rect::default();
        self.back_button = Rect::default();
        self.home_button = Rect::default();
        self.quit_button = Rect::default();
        self.file_button = Rect::default();
        self.list_area = Rect::default();
        self.tab_buttons = [Rect::default(); Tab::ALL.len()];
    }

    fn draw_pane(&mut self, frame: &mut Frame) {
        let panel = if self.session.is_some() || self.is_opds {
            frame.area()
        } else {
            centered(frame.area(), 84, 18)
        };
        let wide = self.login.is_none()
            && self.session.is_some()
            && self.info.is_none()
            && panel.width >= 123
            && panel.height >= 20
            && self.view_available();
        let (side, panel) = self.rail.splitter.layout(panel, wide);
        if let Some(form) = &mut self.login {
            form.draw(frame, self.notice.as_deref());
            return;
        }
        if matches!(self.current().section, Section::Home) && self.info.is_none() {
            self.draw_home(frame);
            return;
        }
        if wide {
            let tab = self.active_tab();
            let scope = super::rail::current_scope(&self.current().section).cloned();
            self.rail.draw(frame, side, tab, scope.as_ref());
        }
        let border = crate::appearance::block().title(if self.is_opds {
            " OPDS "
        } else {
            " BookOrbit "
        });
        let inner = border.inner(panel);
        frame.render_widget(border, panel);
        if inner.is_empty() {
            return;
        }
        let detail = match &self.current().section {
            Section::Files(b) => Some(b.clone()),
            _ => None,
        };
        if let Some(book) = &detail
            && book.has_cover != Some(false)
            && inner.width >= 58
        {
            self.request_covers(&[book.id]);
        }
        if let Some(info) = &self.info {
            let width = if let Some(book) = &detail
                && inner.width >= 58
            {
                self.artwork(
                    frame,
                    Rect::new(
                        inner.right() - 20,
                        inner.y + 1,
                        19,
                        inner.height.saturating_sub(3),
                    ),
                    book,
                );
                inner.width - 22
            } else {
                inner.width
            };
            frame.render_widget(
                Paragraph::new(info.as_str()).wrap(Wrap { trim: true }),
                Rect::new(
                    inner.x + 1,
                    inner.y + 1,
                    width.saturating_sub(2),
                    inner.height.saturating_sub(3),
                ),
            );
            self.draw_buttons(frame, inner, "[Q Back]", false);
            return;
        }
        let inner = if !wide && self.session.is_some() && inner.height >= 4 {
            let height = self.draw_tabs(frame, inner);
            Rect::new(
                inner.x,
                inner.y + height,
                inner.width,
                inner.height - height,
            )
        } else {
            inner
        };
        if let Some(book) = detail.as_ref() {
            self.draw_card(frame, inner, book);
            return;
        }
        if matches!(self.current().section, Section::Dashboard(_)) {
            self.draw_dashboard(frame, inner);
            self.draw_buttons(frame, inner, "[Q Back]", true);
            return;
        }
        let top = inner.height.min(1);
        let mut left = inner;
        if let Some(book) = &detail
            && inner.width >= 58
            && inner.height >= 8
        {
            let width = (inner.width / 4).clamp(16, 22);
            left.width -= width + 2;
            self.artwork(
                frame,
                Rect::new(
                    inner.right() - width - 1,
                    inner.y + 2,
                    width,
                    inner.height.saturating_sub(5),
                ),
                book,
            );
        }
        frame.render_widget(
            Paragraph::new(self.current().title.as_str()).style(heading()),
            Rect::new(left.x + 1, left.y, left.width.saturating_sub(2), top),
        );
        if detail.is_some() && left.width >= 30 {
            self.keep_button = Rect::new(left.right() - 16, left.y, 16, 1);
            frame.render_widget(
                Paragraph::new("[D Save offline]").style(heading()),
                self.keep_button,
            );
        }
        if self.view_available() {
            self.draw_view_controls(frame, left);
        }
        if matches!(
            self.current().section,
            Section::Collections | Section::Memberships(_)
        ) {
            let label = "[N New collection]";
            let right = if self.search_button.width > 0 {
                self.search_button.x.saturating_sub(1)
            } else if self.view_button.width > 0 {
                self.view_button.x
            } else {
                left.right()
            };
            if right.saturating_sub(left.x) >= label.len() as u16 {
                self.new_collection_button =
                    Rect::new(right - label.len() as u16, left.y, label.len() as u16, 1);
                frame.render_widget(
                    Paragraph::new(label).style(heading()),
                    self.new_collection_button,
                );
            }
        }
        let bottom = u16::from(inner.height >= 3);
        let notice_rows = if self.notice.is_some() {
            inner.height.saturating_sub(top + bottom).min(2)
        } else {
            0
        };
        let gap = u16::from(inner.height >= 8);
        self.list_area = Rect::new(
            left.x,
            left.y + top + gap,
            left.width,
            inner
                .height
                .saturating_sub(top + gap + bottom + notice_rows),
        );
        let list_area = self.list_area;
        if !self.grid_view && gap > 0 && matches!(self.current().section, Section::Books { .. }) {
            frame.render_widget(
                Paragraph::new(book_line(None, list_area.width)).style(Style::new().dim()),
                Rect::new(left.x, list_area.y - 1, left.width, 1),
            );
        }
        if !self.grid_view
            && gap > 0
            && let Section::Groups { directory, .. } = &self.current().section
        {
            let name = match directory {
                super::Directory::Authors => "Author",
                super::Directory::Series => "Series",
            };
            frame.render_widget(
                Paragraph::new(directory_line(name, "Books", list_area.width))
                    .style(Style::new().dim()),
                Rect::new(left.x, list_area.y - 1, left.width, 1),
            );
        }
        if self.grid_view
            && self.view_available()
            && !self.current().rows.is_empty()
            && list_area.height >= 5
            && list_area.width >= 18
        {
            self.draw_grid(frame, list_area);
        } else if self.current().rows.is_empty() {
            let pane = self.current();
            let empty = match pane.section {
                Section::Dashboard(_) => "",
                Section::Groups {
                    directory: super::Directory::Authors,
                    ..
                } => "No matching authors.",
                Section::Groups { .. } => "No matching series.",
                Section::Collections | Section::Memberships(_) => {
                    "No personal collections yet. Press N to create one."
                }
                Section::Libraries => "No libraries available to this account.",
                Section::Files(_) => "No files available for this book.",
                Section::Books {
                    scope: Scope::All, ..
                } => "No books available yet.",
                Section::Books {
                    scope: Scope::Library(_),
                    ..
                } => "This library is empty.",
                Section::Books {
                    scope: Scope::Collection(_),
                    ..
                } => "This collection is empty.",
                Section::Books { .. } => "No books on this shelf.",
                Section::Home => "",
                Section::ReadingLog { .. } => "No reading sessions recorded for this book.",
                Section::Feed { .. } => "No books or catalog entries here.",
            };
            frame.render_widget(Paragraph::new(empty).wrap(Wrap { trim: true }), list_area);
        } else {
            let pane = self.current_mut();
            let rows = pane.rows.iter().map(|row| match &row.action {
                super::Command::Files(b) => ListItem::new(book_line(Some(b), list_area.width)),
                super::Command::Books(Scope::Group(_, group), _) => ListItem::new(directory_line(
                    &row.label,
                    &group.book_count.map(|n| n.to_string()).unwrap_or_default(),
                    list_area.width,
                )),
                _ => ListItem::new(format!(" {}", row.label)),
            });
            frame.render_stateful_widget(
                List::new(rows).highlight_style(crate::appearance::SELECTION),
                list_area,
                &mut pane.selection,
            );
        }
        if let Some(message) = &self.notice {
            frame.render_widget(
                Clear,
                Rect::new(
                    inner.x,
                    inner.bottom() - bottom - notice_rows,
                    inner.width,
                    notice_rows,
                ),
            );
            frame.render_widget(
                Paragraph::new(message.as_str())
                    .style(Style::new().fg(Color::Yellow))
                    .wrap(Wrap { trim: true }),
                Rect::new(
                    inner.x,
                    inner.bottom() - bottom - notice_rows,
                    inner.width,
                    notice_rows,
                ),
            );
        }
        let (back, local) = if matches!(self.current().section, Section::Home) {
            ("[ Q Quit ]", false)
        } else {
            ("[Q Back]", true)
        };
        self.draw_buttons(frame, inner, back, local);
    }

    fn draw_tabs(&mut self, frame: &mut Frame, area: Rect) -> u16 {
        let labels = |variant: usize| {
            Tab::ALL
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let count = self
                        .rail
                        .count(*t)
                        .map(|n| format!(" {n}"))
                        .unwrap_or_default();
                    format!("{i} {}{count}", t.titles()[variant])
                })
                .collect::<Vec<_>>()
        };
        let rows = if area.width < 108 { 2 } else { 1 };
        let per_row = Tab::ALL.len() / rows;
        let fits = |labels: &[String]| {
            labels
                .chunks(per_row)
                .all(|r| r.iter().map(|s| s.len() + 2).sum::<usize>() <= area.width as usize)
        };
        let labels = (0..3)
            .map(labels)
            .find(|l| fits(l))
            .unwrap_or_else(|| labels(2));
        let active = self.active_tab();
        for (row, chunk) in labels.chunks(per_row).enumerate() {
            let mut x = area.x;
            for (col, label) in chunk.iter().enumerate() {
                let i = row * per_row + col;
                let cap = if fits(&labels) {
                    area.right() - x
                } else {
                    area.width / per_row as u16
                };
                let width = (label.len() as u16 + 2).min(cap);
                let rect = Rect::new(x, area.y + row as u16, width, 1);
                self.tab_buttons[i] = rect;
                let style = if active == Tab::ALL[i] {
                    crate::appearance::CURRENT_SECTION
                } else {
                    crate::appearance::ACTION
                };
                frame.render_widget(Paragraph::new(format!(" {label} ")).style(style), rect);
                x = rect.right();
            }
        }
        rows as u16
    }

    pub(super) fn draw_buttons(&mut self, frame: &mut Frame, inner: Rect, back: &str, local: bool) {
        if inner.height < 2 {
            return;
        }
        let y = inner.bottom() - 1;
        let back_width = (back.chars().count() as u16).min(inner.width);
        self.back_button = Rect::new(inner.x, y, back_width, 1);
        frame.render_widget(
            Paragraph::new(back).style(crate::appearance::ACTION),
            self.back_button,
        );
        if local {
            let label = LOCAL_LIBRARY;
            let x = self.back_button.right().saturating_add(2);
            self.file_button = Rect::new(
                x,
                y,
                (label.chars().count() as u16).min(inner.right().saturating_sub(x)),
                1,
            );
            frame.render_widget(
                Paragraph::new(label).style(crate::appearance::ACTION),
                self.file_button,
            );
        }
        if self.info.is_none() && self.pending.is_none() {
            let mut x = if local {
                self.file_button.right() + 1
            } else {
                self.back_button.right() + 1
            };
            let delete = "[Del Delete collection]";
            if self.deletable_collection().is_some()
                && inner.right().saturating_sub(x) >= delete.len() as u16
            {
                self.delete_collection_button = Rect::new(x, y, delete.len() as u16, 1);
                frame.render_widget(
                    Paragraph::new(delete).style(heading()),
                    self.delete_collection_button,
                );
                x = self.delete_collection_button.right().saturating_add(1);
            }
            let label = "[M Main menu]";
            if !matches!(self.current().section, Section::Home)
                && inner.right().saturating_sub(x) >= label.len() as u16
            {
                self.home_button = Rect::new(x, y, label.len() as u16, 1);
                frame.render_widget(Paragraph::new(label).style(heading()), self.home_button);
                x = self.home_button.right().saturating_add(1);
            }
            let quit = "[Ctrl+Q Quit]";
            if !matches!(self.current().section, Section::Home)
                && inner.right().saturating_sub(x) >= quit.len() as u16
            {
                self.quit_button = Rect::new(x, y, quit.len() as u16, 1);
                frame.render_widget(Paragraph::new(quit).style(heading()), self.quit_button);
                x = self.quit_button.right().saturating_add(1);
            }
            self.prefs_buttons
                .draw(frame, Rect::new(x, y, inner.right().saturating_sub(x), 1));
        }
    }
}

pub(super) fn directory_line(name: &str, books: &str, width: u16) -> String {
    use unicode_truncate::UnicodeTruncateStr;
    let width = usize::from(width).saturating_sub(2).min(58);
    let count_width = books.len().max(5);
    if width <= count_width + 2 {
        return name.unicode_truncate(width).0.to_owned();
    }
    let name_width = width - count_width - 2;
    let name = super::gallery::caption(name, name_width as u16, 1);
    let used = ratatui::text::Line::from(name.as_str()).width();
    format!(
        " {name}{}  {books:>count_width$}",
        " ".repeat(name_width.saturating_sub(used))
    )
}

pub(super) fn book_line(b: Option<&super::Book>, width: u16) -> ratatui::text::Line<'static> {
    use super::gallery::{caption, formats};
    use ratatui::text::{Line, Span};
    let available = width.saturating_sub(2);
    let format = if available >= 40 { 10 } else { 0 };
    let progress = if available >= 26 { 5 } else { 0 };
    let author = if available >= 50 {
        (available - format - progress) / 3
    } else {
        0
    };
    let title = available - format - author - progress;
    let cell = |text: &str, w: u16| {
        if w == 0 {
            return String::new();
        }
        let text = caption(text, w - 1, 1);
        let used = Line::from(text.as_str()).width();
        format!("{}{}", text, " ".repeat((w as usize).saturating_sub(used)))
    };
    let (ext, name, by, pct) = match b {
        Some(b) => (
            formats(b),
            super::single_line(b.title.clone().unwrap_or_else(|| "Untitled".into())),
            super::single_line(b.authors.join(", ")),
            b.progress.map(|n| format!("{n:>3}%")).unwrap_or_default(),
        ),
        None => ("Format".into(), "Title".into(), "Author".into(), "%".into()),
    };
    Line::from(vec![
        Span::raw(" "),
        Span::styled(cell(&ext, format), crate::appearance::SECONDARY),
        Span::raw(cell(&name, title)),
        Span::raw(cell(&by, author)),
        Span::styled(
            if progress > 0 { pct } else { String::new() },
            crate::appearance::SECONDARY,
        ),
    ])
}
