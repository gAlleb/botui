use crate::centered;
use botui_core::{Anchor, ContentsEntry, Document, SearchMode, Target};
use crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListState, Paragraph, Wrap},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Contents,
    Search,
    Notes,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Edit {
    Back,
    Move(isize),
    Choose(usize),
    Fold(usize, bool),
    Type(char),
    Erase,
    Clear,
    ToggleMode,
}
pub(super) struct Navigation {
    pub(super) index: Option<std::rc::Rc<botui_core::SearchIndex>>,
    pub(super) hits: Vec<botui_core::SearchMatch>,
    kind: Kind,
    pub(super) query: String,
    pub(super) mode: SearchMode,
    mode_button: Rect,
    items: Vec<ContentsEntry>,
    depths: Vec<usize>,
    folded: std::collections::HashSet<usize>,
    visible: Vec<usize>,
    current: Option<usize>,
    state: ListState,
    rows: Rect,
    back: Rect,
}
impl Navigation {
    pub fn editing(&self) -> bool {
        self.kind == Kind::Search
    }

    pub fn new(kind: Kind, doc: &Document, place: Anchor) -> Self {
        let items: Vec<_> = match kind {
            Kind::Contents if !doc.contents.is_empty() => doc.contents.clone(),
            Kind::Contents => doc
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| b.heading)
                .map(|(i, b)| ContentsEntry::passage(Anchor { block: i, byte: 0 }, b.text.clone()))
                .collect(),
            Kind::Notes | Kind::Search => vec![],
        };
        let mut depths = Vec::with_capacity(items.len());
        for entry in &items {
            depths.push(entry.parent.map_or(0, |p| depths[p] + 1));
        }
        let current = current(&items, place);
        let state =
            ListState::default().with_selected((!items.is_empty()).then_some(current.unwrap_or(0)));
        Self {
            kind,
            index: None,
            hits: vec![],
            folded: Default::default(),
            visible: (0..items.len()).collect(),
            current,
            depths,
            items,
            state,
            rows: Rect::default(),
            back: Rect::default(),
            query: String::new(),
            mode: SearchMode::Phrase,
            mode_button: Rect::default(),
        }
    }
    pub fn draw(&mut self, f: &mut Frame, style: Style) {
        let area = centered(f.area(), 72, 22);
        crate::overlay::modal(f, area, |f| self.draw_at(f, style, area, None));
    }
    pub fn draw_sidebar(
        &mut self,
        f: &mut Frame,
        style: Style,
        area: Rect,
        place: Anchor,
        focused: bool,
    ) {
        self.follow(place, focused);
        self.draw_at(f, style, area, Some(focused));
    }
    fn follow(&mut self, place: Anchor, focused: bool) {
        self.current = current(&self.items, place);
        if !focused && !self.items.is_empty() {
            self.state.select(Some(self.current_row().unwrap_or(0)));
        }
    }
    fn current_row(&self) -> Option<usize> {
        let mut index = self.current?;
        loop {
            if let Ok(row) = self.visible.binary_search(&index) {
                return Some(row);
            }
            index = self.items[index].parent?;
        }
    }
    fn group(&self, index: usize) -> bool {
        self.items
            .get(index + 1)
            .is_some_and(|next| next.parent == Some(index))
    }
    fn indent(&self, index: usize) -> usize {
        (self.depths[index] * 2).min(usize::from(self.rows.width.saturating_sub(5)))
    }
    fn item_index(&self, row: usize) -> Option<usize> {
        if self.kind == Kind::Contents {
            self.visible.get(row).copied()
        } else {
            (row < self.items.len()).then_some(row)
        }
    }
    pub fn supplement(&self, edit: Edit) -> Option<&ContentsEntry> {
        let Edit::Choose(row) = edit else {
            return None;
        };
        let entry = self.items.get(self.item_index(row)?)?;
        matches!(entry.target, Target::Supplement { .. }).then_some(entry)
    }
    fn fold(&mut self, row: usize, close: bool) {
        let Some(&index) = self.visible.get(row) else {
            return;
        };
        if close && (!self.group(index) || self.folded.contains(&index)) {
            if let Some(parent) = self.items[index].parent
                && let Ok(row) = self.visible.binary_search(&parent)
            {
                self.state.select(Some(row));
            }
            return;
        }
        if !self.group(index) {
            return;
        }
        if close {
            self.folded.insert(index);
        } else if !self.folded.remove(&index) {
            self.state.select(Some(row + 1));
            return;
        }
        self.visible.clear();
        let mut hidden_below = None;
        for (i, &depth) in self.depths.iter().enumerate() {
            if hidden_below.is_some_and(|d| depth > d) {
                continue;
            }
            self.visible.push(i);
            hidden_below = self.folded.contains(&i).then_some(depth);
        }
        self.state.select(Some(row));
    }
    fn draw_at(&mut self, f: &mut Frame, style: Style, area: Rect, sidebar_focus: Option<bool>) {
        let popup = sidebar_focus.is_none();
        let title = match self.kind {
            Kind::Contents => " Contents ",
            Kind::Notes => " Reading notes ",
            Kind::Search => " Find in book ",
        };
        let panel =
            crate::appearance::outline_block(title, sidebar_focus == Some(true)).style(style);
        let inner = panel.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(panel, area);
        let heading = if self.kind == Kind::Search {
            format!(
                " Find: {}▏   {}{}",
                self.query,
                self.items.len(),
                if self.items.len() == 5000 {
                    " · refine for more"
                } else {
                    " matches"
                }
            )
        } else {
            format!(
                " {}: {}",
                if self.kind == Kind::Contents {
                    "Sections"
                } else {
                    "Notes"
                },
                self.items.len()
            )
        };
        f.render_widget(
            Paragraph::new(heading).style(style.bold()),
            Rect::new(inner.x, inner.y, inner.width, 1.min(inner.height)),
        );
        let mode_label = match self.mode {
            SearchMode::Phrase => "[Tab: Exact phrase]",
            SearchMode::AnyWord => "[Tab: Any word]",
        };
        let labels = ["[ Back ]", mode_label];
        let footer = if !popup {
            &labels[..0]
        } else if self.kind == Kind::Search {
            &labels[..]
        } else {
            &labels[..1]
        };
        let (buttons, footer_height) = super::controls::layout(inner, footer);
        self.back = buttons.first().copied().unwrap_or_default();
        self.mode_button = buttons.get(1).copied().unwrap_or_default();
        self.rows = Rect::new(
            inner.x,
            inner.y.saturating_add(1),
            inner.width,
            inner.height.saturating_sub(1 + footer_height),
        );
        if self.kind == Kind::Search
            && self.rows.height >= 6
            && let Some(hit) = self.state.selected().and_then(|i| self.hits.get(i))
            && let Some(index) = &self.index
        {
            let height = (self.rows.height / 3).clamp(3, 6);
            self.rows.height -= height;
            let preview = Rect::new(inner.x, self.rows.bottom(), inner.width, height);
            let [before, matched, after] = index.context(hit, usize::from(preview.width));
            let line = Line::from(vec![
                Span::raw(before),
                Span::styled(matched, style.bold().underlined()),
                Span::raw(after),
            ]);
            f.render_widget(
                Paragraph::new(line)
                    .block(Block::default().borders(Borders::TOP).title(" Context "))
                    .style(style)
                    .wrap(Wrap { trim: true }),
                preview,
            );
        }
        if self.items.is_empty() {
            let help = match self.kind {
                Kind::Contents => "No chapter headings in this text.",
                Kind::Notes => "Press N on a passage to write a note.",
                Kind::Search if self.query.is_empty() => "Type a word or phrase.",
                Kind::Search => "No matches.",
            };
            f.render_widget(Paragraph::new(help).style(style), self.rows);
        } else {
            if self.kind == Kind::Contents {
                let last_start = self
                    .visible
                    .len()
                    .saturating_sub(usize::from(self.rows.height));
                *self.state.offset_mut() = self.state.offset().min(last_start);
            }
            let entries: Vec<_> = if self.kind == Kind::Contents {
                let active = self.current_row();
                self.visible
                    .iter()
                    .enumerate()
                    .map(|(row, &i)| {
                        let indent = self.indent(i);
                        let marker = if !self.group(i) {
                            " "
                        } else if self.folded.contains(&i) {
                            "▸"
                        } else {
                            "▾"
                        };
                        let place = if Some(row) == active { '•' } else { ' ' };
                        let label =
                            format!("{place}{:indent$}{marker} {}", "", self.items[i].title);
                        let style = crate::appearance::outline_style(style, self.depths[i]);
                        ratatui::widgets::ListItem::new(label).style(if self.group(i) {
                            style.bold()
                        } else {
                            style
                        })
                    })
                    .collect()
            } else {
                self.items
                    .iter()
                    .enumerate()
                    .map(|(i, entry)| {
                        ratatui::widgets::ListItem::new(format!(" {:>2}  {}", i + 1, entry.title))
                    })
                    .collect()
            };
            f.render_stateful_widget(
                List::new(entries)
                    .style(style)
                    .highlight_style(if sidebar_focus == Some(false) {
                        Style::default()
                    } else {
                        style.reversed()
                    }),
                self.rows,
                &mut self.state,
            );
        }
        if popup {
            f.render_widget(Paragraph::new(labels[0]).style(style), self.back);
            f.render_widget(Paragraph::new(mode_label).style(style), self.mode_button);
            let hint = match self.kind {
                Kind::Search => Some("F3 next · F4 previous"),
                Kind::Contents if self.depths.iter().any(|&d| d > 0) => Some("← Fold · → Expand"),
                _ => None,
            };
            let hint_x = self.back.right().max(self.mode_button.right());
            if let Some(hint) = hint
                && inner.right().saturating_sub(hint_x) >= hint.len() as u16
                && inner.height >= 2
            {
                f.render_widget(
                    Paragraph::new(hint).right_aligned().style(style),
                    Rect::new(hint_x, self.back.y, inner.right() - hint_x, 1),
                );
            }
        }
    }
    pub fn input(&self, e: Event) -> Option<Edit> {
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Esc => Some(Edit::Back),
                KeyCode::Tab if self.kind == Kind::Search => Some(Edit::ToggleMode),
                KeyCode::Enter => self.state.selected().map(Edit::Choose),
                KeyCode::Left | KeyCode::Right if self.kind == Kind::Contents => self
                    .state
                    .selected()
                    .map(|row| Edit::Fold(row, k.code == KeyCode::Left)),
                KeyCode::Up => Some(Edit::Move(-1)),
                KeyCode::Down => Some(Edit::Move(1)),
                KeyCode::PageUp => Some(Edit::Move(-(self.rows.height as isize))),
                KeyCode::PageDown => Some(Edit::Move(self.rows.height as isize)),
                KeyCode::Home => Some(Edit::Move(isize::MIN)),
                KeyCode::End => Some(Edit::Move(isize::MAX)),
                KeyCode::Char('u')
                    if self.kind == Kind::Search
                        && k.modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL) =>
                {
                    Some(Edit::Clear)
                }
                KeyCode::Backspace if self.kind == Kind::Search => Some(Edit::Erase),
                KeyCode::Char(c) if self.kind == Kind::Search && !c.is_control() => {
                    Some(Edit::Type(c))
                }
                _ => None,
            },
            Event::Mouse(m) => {
                let p = Position::new(m.column, m.row);
                match m.kind {
                    MouseEventKind::Down(MouseButton::Left) if self.rows.contains(p) => {
                        let row = self.state.offset() + (m.row - self.rows.y) as usize;
                        if self.kind == Kind::Contents
                            && let Some(&i) = self.visible.get(row)
                            && self.group(i)
                            && usize::from(m.column - self.rows.x) == 1 + self.indent(i)
                        {
                            Some(Edit::Fold(row, !self.folded.contains(&i)))
                        } else {
                            Some(Edit::Choose(row))
                        }
                    }
                    MouseEventKind::Down(MouseButton::Left) if self.mode_button.contains(p) => {
                        Some(Edit::ToggleMode)
                    }
                    MouseEventKind::Down(MouseButton::Left) if self.back.contains(p) => {
                        Some(Edit::Back)
                    }
                    MouseEventKind::ScrollDown => Some(Edit::Move(1)),
                    MouseEventKind::ScrollUp => Some(Edit::Move(-1)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    pub fn edit(&mut self, e: Edit) -> Option<Anchor> {
        match e {
            Edit::Choose(row) => return self.items[self.item_index(row)?].anchor(),
            Edit::Fold(row, close) => {
                self.fold(row, close);
                return None;
            }
            Edit::Move(d) => {
                if let Some(i) = self.state.selected() {
                    self.state.select(Some(i.saturating_add_signed(d).min(
                        if self.kind == Kind::Contents {
                            self.visible.len() - 1
                        } else {
                            self.items.len() - 1
                        },
                    )));
                }
                return None;
            }
            Edit::Type(c) if self.query.chars().count() < 256 => self.query.push(c),
            Edit::Clear => self.query.clear(),
            Edit::ToggleMode => {
                self.mode = match self.mode {
                    SearchMode::Phrase => SearchMode::AnyWord,
                    SearchMode::AnyWord => SearchMode::Phrase,
                };
            }
            Edit::Erase => {
                self.query.pop();
            }
            _ => return None,
        }
        self.refresh_results();
        None
    }
    pub fn paste(&mut self, value: &str) {
        if self.kind == Kind::Search {
            let room = 256usize.saturating_sub(self.query.chars().count());
            self.query
                .extend(value.chars().filter(|c| !c.is_control()).take(room));
            self.refresh_results();
        }
    }
    fn refresh_results(&mut self) {
        if let Some(index) = &self.index {
            self.hits = index.matches_in(&self.query, self.mode);
        }
        self.show_results(0);
    }
    pub(super) fn show_results(&mut self, selected: usize) {
        if let Some(index) = &self.index {
            self.items = self
                .hits
                .iter()
                .map(|hit| {
                    // Mouse hit testing counts one row per item. Keep the
                    // surrounding Markdown paragraphs in the preview only.
                    let mut label = index.excerpt(hit);
                    if let Some(end) = label.find(['\n', '\r']) {
                        label.truncate(end);
                    }
                    ContentsEntry::passage(hit.anchor, label)
                })
                .collect();
        }
        self.state =
            ListState::default().with_selected((!self.items.is_empty()).then_some(selected));
    }
}

fn current(items: &[ContentsEntry], place: Anchor) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(i, e)| Some((i, e.anchor()?)))
        .filter(|(_, a)| *a <= place)
        .max_by_key(|(_, a)| *a)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn markdown_search_click_opens_the_numbered_row() {
        use botui_core::{LayoutMode, Pager};
        use crossterm::event::MouseEvent;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("list.md");
        let raw = "Light alpha\n\nLight bravo\n\nLight charlie\n\nLight delta";
        std::fs::write(&path, raw).unwrap();
        let doc = botui_formats::open_document(&path).unwrap();
        let pager = Pager::new(&doc, 72, 22, LayoutMode::Single);
        let mut nav = Navigation::new(Kind::Search, &doc, Anchor::default());
        nav.index = Some(std::rc::Rc::new(pager.search_index(&doc)));
        nav.paste("Light");
        let mut term = Terminal::new(TestBackend::new(80, 25)).unwrap();
        term.draw(|f| nav.draw(f, Style::default())).unwrap();
        for (i, label) in ["alpha", "bravo", "charlie", "delta"].iter().enumerate() {
            let row = nav.rows.y + i as u16;
            let text = (nav.rows.x..nav.rows.right())
                .map(|x| term.backend().buffer()[(x, row)].symbol())
                .collect::<String>();
            assert_eq!(text.trim(), format!("{}  Light {label}", i + 1));
            let edit = nav
                .input(Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: nav.rows.x + 5,
                    row,
                    modifiers: crossterm::event::KeyModifiers::NONE,
                }))
                .unwrap();
            assert_eq!(
                nav.edit(edit).unwrap().byte,
                raw.find(&format!("Light {label}")).unwrap()
            );
        }
    }

    #[test]
    fn moving_the_outline_cursor_keeps_the_reading_marker_in_both_palettes() {
        use ratatui::style::Modifier;
        let place = Anchor::default();
        let doc = Document {
            contents: vec![
                ContentsEntry::passage(place, "One".into()),
                ContentsEntry::passage(Anchor { block: 2, byte: 0 }, "Two".into()),
            ],
            ..Document::default()
        };
        let mut term = Terminal::new(TestBackend::new(32, 10)).unwrap();
        for palette in ["sepia-light", "sepia-dark"] {
            let theme = crate::theme::Theme::from_id(palette);
            let _context = crate::settings::reader_dialogs(theme);
            let mut nav = Navigation::new(Kind::Contents, &doc, place);
            for focused in [true, false] {
                nav.edit(Edit::Move(1));
                term.draw(|f| {
                    nav.draw_sidebar(f, theme.style(), f.area(), place, focused);
                    crate::settings::paint_book(f, theme);
                })
                .unwrap();
                let b = term.backend().buffer();
                let (x, y) = (nav.rows.x, nav.rows.y);
                assert_eq!(b[(x, y)].symbol(), "•");
                assert_eq!(b[(x, y + 1)].symbol(), " ");
                assert!(!b[(x, y)].modifier.contains(Modifier::REVERSED));
                assert_eq!(b[(x, y + 1)].modifier.contains(Modifier::REVERSED), focused);
                let frame = theme.frame_style(focused);
                let corner = &b[(0, 0)];
                assert_eq!(corner.modifier, frame.add_modifier);
                assert_eq!(Some(corner.fg), frame.fg.or(theme.style().fg));
            }
        }
    }

    #[test]
    fn expanded_contents_reveals_earlier_chapters_without_changing_selection() {
        let anchor = |block| Anchor { block, byte: 0 };
        let doc = Document {
            contents: (0..12)
                .map(|i| ContentsEntry::passage(anchor(i), format!("Heading {i}")))
                .collect(),
            ..Document::default()
        };
        let mut nav = Navigation::new(Kind::Contents, &doc, anchor(9));
        let mut term = Terminal::new(TestBackend::new(40, 24)).unwrap();
        let mut draw = |nav: &mut Navigation, height| {
            term.draw(|f| {
                nav.draw_at(f, Style::default(), Rect::new(0, 0, 40, height), Some(true))
            })
            .unwrap();
        };
        draw(&mut nav, 8);
        assert!(nav.state.offset() > 0);
        nav.edit(Edit::Move(1));
        draw(&mut nav, 15);
        assert_eq!(nav.rows.height, 12);
        assert_eq!((nav.state.offset(), nav.state.selected()), (0, Some(10)));
        nav.follow(anchor(9), false);
        draw(&mut nav, 15);
        assert_eq!((nav.state.offset(), nav.state.selected()), (0, Some(9)));
    }
}
