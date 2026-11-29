//! Selection, cursor and annotation paint; independent of pagination and persistence.
use botui_core::{Anchor, Document, PageLine, Pager, TextRange};
use botui_store::{HighlightColor, Note};
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Modifier, Style},
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    ContextMenu(Position),
    Copy,
    Highlight,
    Comment,
    List,
    Peek,
    Lookup,
    Translate,
    Export,
    Normal,
    Clear,
    Mark(char),
    Jump(char),
}
#[derive(Clone)]
struct Cell {
    graphic: bool,
    rect: Rect,
    source: TextRange,
}
#[derive(Default)]
pub(super) struct Study {
    pub cursor: Option<Anchor>,
    pub selection: Option<TextRange>,
    pub notes: Vec<Note>,
    pub message: Option<String>,
    pub normal: bool,
    pub show_notes: bool,
    visual: Option<TextRange>,
    drag: Option<TextRange>,
    pointer: Option<Position>,
    preferred_column: Option<usize>,
    dragged: bool,
    link: Option<super::Action>,
    clicks: Option<(Instant, Position, u8, TextRange)>,
    keys: crate::vim::Keys,
    previous_selection: Option<TextRange>,
    search_backward: bool,
    map: Vec<Cell>,
    buttons: Vec<(Rect, Command)>,
    pub toolbar: super::controls::ActionRow,
}
impl Study {
    pub fn expects_literal(&self) -> bool {
        self.keys.expects_literal()
    }

    pub fn clear(&mut self) -> bool {
        if self.selection.take().is_some() {
            self.visual = None;
            return true;
        }
        let changed = self.cursor.take().is_some() | self.message.take().is_some();
        self.normal = false;
        self.keys.reset();
        changed
    }
    pub fn escape(&mut self) {
        if self.keys.pending() {
            self.keys.reset();
        } else if self.selection.is_some() || self.visual.is_some() {
            self.copied();
        } else {
            self.clear();
        }
    }
    pub fn toggle_normal(&mut self, start: Anchor) {
        self.normal = !self.normal;
        self.cursor = self.normal.then_some(start);
        self.selection = None;
        self.visual = None;
        self.preferred_column = None;
        self.keys.reset();
        self.message = None;
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub fn drag_direction(&self, area: Rect) -> i8 {
        self.pointer.filter(|_| self.drag.is_some()).map_or(0, |p| {
            if p.y < area.y {
                -1
            } else if p.y >= area.bottom() {
                1
            } else {
                0
            }
        })
    }
    pub fn extend_drag(&mut self) {
        if let Some(hit) = self.pointer.and_then(|p| self.hit(p, true)) {
            self.selection = self.drag.map(|start| start.union(hit));
            self.cursor = Some(hit.start);
            self.dragged = true;
        }
    }
    pub fn mapping(&self) -> bool {
        self.cursor.is_some() || !self.notes.is_empty()
    }
    pub fn begin_frame(&mut self) {
        self.map.clear();
        self.buttons.clear();
    }
    pub fn map_line(&mut self, doc: &Document, line: &PageLine, rect: Rect) {
        for cell in line.text_cells(doc) {
            let x = rect.x.saturating_add(cell.columns.start as u16);
            let r = Rect::new(x, rect.y, cell.columns.len() as u16, 1).intersection(rect);
            if !r.is_empty() {
                self.map.push(Cell {
                    graphic: false,
                    rect: r,
                    source: cell.source,
                });
            }
        }
    }
    pub fn replace_formula_cells(&mut self, area: Rect, hits: &[(Rect, TextRange)]) {
        self.map.retain(|cell| !cell.rect.intersects(area));
        self.map.extend(hits.iter().map(|&(rect, source)| Cell {
            graphic: true,
            rect,
            source,
        }));
    }
    fn hit(&self, p: Position, nearest: bool) -> Option<TextRange> {
        self.map
            .iter()
            .find(|c| c.rect.contains(p))
            .or_else(|| {
                nearest
                    .then(|| {
                        self.map.iter().min_by_key(|c| {
                            u32::from(c.rect.y.abs_diff(p.y)) * 1000
                                + u32::from(c.rect.x.abs_diff(p.x))
                        })
                    })
                    .flatten()
            })
            .map(|c| c.source)
    }
    pub fn visible(&self, at: Anchor) -> bool {
        self.map.iter().any(|c| c.source.contains(at))
    }
    pub fn active_note(&self) -> Option<&Note> {
        if let Some(range) = self.selection
            && let Some(note) = self.notes.iter().find(|n| n.range() == Some(range))
        {
            return Some(note);
        }
        self.notes.iter().find(|n| {
            if let Some(range) = self.selection {
                n.range()
                    .is_some_and(|r| r.start <= range.start && range.end <= r.end)
            } else {
                self.cursor
                    .is_some_and(|c| n.range().is_some_and(|r| r.contains(c)) || n.anchor() == c)
            }
        })
    }
    pub fn range(&self, doc: &Document, fallback: Anchor) -> Option<TextRange> {
        self.selection
            .or_else(|| self.active_note().and_then(Note::range))
            .or_else(|| doc.paragraph_at(self.cursor.unwrap_or(fallback)))
    }
    pub fn input(
        &mut self,
        event: &Event,
        doc: &Document,
        pager: &mut Pager,
        link: Option<super::Action>,
    ) -> Option<super::Action> {
        use super::Action;
        let action = |cmd| Some(Action::Study(cmd));
        match event {
            Event::Mouse(m) => {
                let p = Position::new(m.column, m.row);
                match m.kind {
                    MouseEventKind::Down(MouseButton::Right) => {
                        let hit = self.hit(p, false)?;
                        if !self.selection.is_some_and(|r| r.contains(hit.start)) {
                            self.selection = doc.word_at(hit.start);
                            self.cursor = Some(hit.start);
                            self.visual = None;
                        }
                        self.keys.reset();
                        action(Command::ContextMenu(p))
                    }
                    MouseEventKind::Down(MouseButton::Left) => {
                        if self.controls_visible() && self.toolbar.advance(p) {
                            return Some(Action::Resize);
                        }
                        // A footer can reflow the book after the first click. The
                        // rest of that click series still belongs to its source.
                        let continued = self.clicks.filter(|(at, pos, count, _)| {
                            *pos == p && *count < 3 && at.elapsed() < Duration::from_millis(450)
                        });
                        let (clicks, hit) = if let Some((_, _, count, source)) = continued {
                            (count + 1, source)
                        } else {
                            if let Some((_, command)) =
                                self.buttons.iter().find(|(r, _)| r.contains(p))
                            {
                                return action(*command);
                            }
                            (1, self.hit(p, false)?)
                        };
                        self.normal = false;
                        self.preferred_column = None;
                        self.pointer = None;
                        self.visual = None;
                        self.message = None;
                        self.clicks = Some((Instant::now(), p, clicks, hit));
                        self.cursor = Some(hit.start);
                        let range = match clicks {
                            2 => doc.word_at(hit.start),
                            3 => doc.paragraph_at(hit.start),
                            _ => None,
                        };
                        self.selection = range;
                        self.drag = Some(range.unwrap_or(hit));
                        self.dragged = clicks > 1;
                        self.link = link;
                        Some(Action::Resize)
                    }
                    MouseEventKind::Drag(MouseButton::Left) if self.drag.is_some() => {
                        self.pointer = Some(p);
                        self.extend_drag();
                        Some(Action::Resize)
                    }
                    MouseEventKind::Up(MouseButton::Left) if self.drag.is_some() => {
                        // A terminal can coalesce the last motion into the release.
                        let previous = self.pointer.or(self.clicks.map(|(_, pos, _, _)| pos));
                        if previous != Some(p) {
                            self.pointer = Some(p);
                            self.extend_drag();
                        }
                        self.drag = None;
                        self.pointer = None;
                        if !self.dragged && self.active_note().is_some() {
                            self.link = None;
                            return action(Command::Peek);
                        }
                        if !self.dragged
                            && let Some(link) = self.link.take()
                        {
                            self.cursor = None;
                            return Some(link);
                        }
                        self.link = None;
                        Some(Action::Resize)
                    }
                    _ => None,
                }
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                if self.normal {
                    if k.code == KeyCode::Esc {
                        self.escape();
                        return Some(Action::Resize);
                    }
                    if k.code == KeyCode::Tab {
                        return Some(Action::JumpForward);
                    }
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        return match k.code {
                            KeyCode::Char('o') => Some(Action::JumpBack),
                            KeyCode::Char('i') | KeyCode::Tab => Some(Action::JumpForward),
                            KeyCode::Char('c') => action(Command::Copy),
                            _ => None,
                        };
                    }
                    if k.code == KeyCode::Char('y')
                        && self.selection.is_some()
                        && !self.keys.expects_literal()
                    {
                        return action(Command::Copy);
                    }
                    if let Some(edit) = self.keys.input(k.code, self.visual.is_some()) {
                        return self.vim(edit, doc, pager);
                    }
                    // Unbound letters must not execute conflicting legacy reader commands.
                    return match k.code {
                        KeyCode::F(1..=5) | KeyCode::F(9) | KeyCode::PageUp | KeyCode::PageDown => {
                            None
                        }
                        KeyCode::Char('K') => action(Command::Lookup),
                        _ => Some(Action::Resize),
                    };
                }
                match k.code {
                    KeyCode::Esc => self.clear().then_some(Action::Resize),
                    KeyCode::Char('y' | 'Y') if self.selection.is_some() => action(Command::Copy),
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                        action(Command::Copy)
                    }
                    KeyCode::Char('H') => action(Command::Highlight),
                    KeyCode::Char('K') => action(Command::Lookup),
                    KeyCode::Enter if self.active_note().is_some() => action(Command::Peek),
                    KeyCode::F(8) => {
                        self.show_notes = !self.show_notes;
                        Some(Action::Resize)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
    pub fn copied(&mut self) {
        if self.normal {
            self.previous_selection = self.selection.take().or(self.previous_selection);
            self.visual = None;
        }
        self.keys.reset();
    }
    pub fn finish_annotation(&mut self) {
        self.previous_selection = self.selection.take().or(self.previous_selection);
        self.visual = None;
        self.keys.reset();
    }
    fn vim(
        &mut self,
        edit: crate::vim::Edit,
        doc: &Document,
        pager: &mut Pager,
    ) -> Option<super::Action> {
        use super::{Action, navigation::Kind};
        use crate::vim::{Edit as V, Motion as M};
        let at = self.cursor.unwrap_or(pager.anchor());
        match edit {
            V::Wait => (),
            V::Cancel => {
                self.previous_selection = self.selection.take().or(self.previous_selection);
                self.visual = None;
            }
            V::Mark(c) => return Some(Action::Study(Command::Mark(c))),
            V::Jump(c) => return Some(Action::Study(Command::Jump(c))),
            V::Visual => {
                if self.visual.take().is_some() {
                    self.selection = None;
                } else {
                    self.visual = doc.character_at(at);
                    self.selection = self.visual;
                }
            }
            V::VisualLine => {
                self.visual = doc.paragraph_at(at);
                self.selection = self.visual;
            }
            V::Reselect => {
                self.selection = self.previous_selection;
                self.visual = self.selection.and_then(|r| doc.character_at(r.start));
                if let Some(r) = self.selection {
                    self.cursor = Some(doc.move_text(r.end, false, false));
                }
            }
            V::Search(forward) => {
                self.search_backward = !forward;
                return Some(Action::Navigate(Kind::Search));
            }
            V::Next(forward) => {
                return Some(Action::FindAgain(if forward {
                    !self.search_backward
                } else {
                    self.search_backward
                }));
            }
            V::Move(m, count) | V::Yank(m, count) => {
                let yank = matches!(edit, V::Yank(..));
                if !matches!(m, M::Down | M::Up | M::ScreenDown | M::ScreenUp) {
                    self.preferred_column = None;
                }
                let mut to = at;
                let mut object = None;
                let iterations = if matches!(m, M::Find { .. } | M::Delimited { .. }) {
                    1
                } else {
                    count
                };
                for _ in 0..iterations {
                    to = match m {
                        M::Left => doc.move_text(to, false, false),
                        M::Right => doc.move_text(to, true, false),
                        M::Word => {
                            let next = doc.move_text(to, true, true);
                            if yank && next == to {
                                doc.paragraph_at(to).map_or(to, |r| r.end)
                            } else {
                                next
                            }
                        }
                        M::BackWord => doc.move_text(to, false, true),
                        M::EndWord => doc.word_end(to),
                        M::BigWord | M::BackBigWord | M::EndBigWord => {
                            crate::vim::document::big_word(
                                doc,
                                to,
                                m != M::BackBigWord,
                                m == M::EndBigWord,
                            )
                            .unwrap_or_else(|| {
                                if yank && m == M::BigWord {
                                    doc.paragraph_at(to).map_or(to, |r| r.end)
                                } else {
                                    to
                                }
                            })
                        }
                        M::Find {
                            ch,
                            forward,
                            till,
                            repeat,
                        } => {
                            let next = pager.text_line_range(doc, to).and_then(|line| {
                                crate::vim::document::find_char(
                                    doc, line, to, ch, forward, till, repeat, count,
                                )
                            });
                            let Some(next) = next else {
                                return Some(Action::Resize);
                            };
                            next
                        }
                        M::Start if doc.markdown.is_some() => {
                            doc.paragraph_at(to).map_or(to, |r| r.start)
                        }
                        M::First if doc.markdown.is_some() => {
                            doc.paragraph_at(to).map_or(to, |r| r.start)
                        }
                        M::Start => botui_core::Anchor { byte: 0, ..to },
                        M::First => botui_core::Anchor {
                            byte: doc.blocks[to.block].text.len()
                                - doc.blocks[to.block].text.trim_start().len(),
                            ..to
                        },
                        M::End => doc
                            .paragraph_at(to)
                            .map_or(to, |r| doc.move_text(r.end, false, false)),
                        M::NextParagraph | M::PreviousParagraph => {
                            doc.move_paragraph(to, m == M::NextParagraph)
                        }
                        M::Down | M::Up | M::ScreenDown | M::ScreenUp => {
                            let (next, col) = pager.move_text_line(
                                doc,
                                to,
                                matches!(m, M::Down | M::ScreenDown),
                                self.preferred_column,
                            );
                            self.preferred_column = Some(col);
                            next
                        }
                        M::ScreenStart | M::ScreenEnd => {
                            pager.text_line_range(doc, to).map_or(to, |r| {
                                if m == M::ScreenStart {
                                    r.start
                                } else {
                                    doc.move_text(r.end, false, false)
                                }
                            })
                        }
                        M::Top if doc.markdown.is_some() => {
                            doc.character_at(Anchor::default()).map_or(at, |r| r.start)
                        }
                        M::Bottom if doc.markdown.is_some() => doc
                            .markdown
                            .as_ref()
                            .and_then(|m| m.paragraphs.last())
                            .and_then(|r| {
                                doc.paragraph_at(Anchor {
                                    block: 0,
                                    byte: r.start,
                                })
                            })
                            .map_or(at, |r| r.start),
                        M::Top => doc
                            .blocks
                            .iter()
                            .position(|b| !b.text.is_empty())
                            .map_or(at, |block| botui_core::Anchor { block, byte: 0 }),
                        M::Bottom => doc
                            .blocks
                            .iter()
                            .rposition(|b| !b.text.is_empty())
                            .map_or(at, |block| botui_core::Anchor { block, byte: 0 }),
                        M::InnerWord | M::AroundWord | M::InnerBigWord | M::AroundBigWord => {
                            let big = matches!(m, M::InnerBigWord | M::AroundBigWord);
                            let range = if big {
                                crate::vim::document::big_word_at(doc, to, m == M::AroundBigWord)
                            } else {
                                doc.word_at(to)
                            };
                            if let Some(mut r) = range {
                                if m == M::AroundWord {
                                    let text = &doc.blocks[to.block].text;
                                    let tail = &text[r.end.byte..];
                                    let spaces = tail.len() - tail.trim_start().len();
                                    if spaces > 0 {
                                        r.end.byte += spaces;
                                    } else {
                                        let head = &text[..r.start.byte];
                                        r.start.byte = head.trim_end().len();
                                    }
                                }
                                object = Some(object.map_or(r, |o: TextRange| o.union(r)));
                                to = doc.move_text(r.end, false, false);
                                if big {
                                    crate::vim::document::big_word(doc, to, true, false)
                                        .unwrap_or(to)
                                } else {
                                    doc.move_text(to, true, true)
                                }
                            } else {
                                to
                            }
                        }
                        M::Delimited {
                            open,
                            close,
                            around,
                        } => {
                            let Some(range) = crate::vim::document::delimited(
                                doc, to, open, close, around, count,
                            ) else {
                                return Some(Action::Resize);
                            };
                            object = Some(range);
                            range.start
                        }
                        M::Paragraph | M::Line => {
                            if let Some(r) = doc.paragraph_at(to) {
                                object = Some(object.map_or(r, |o: TextRange| o.union(r)));
                            }
                            doc.move_paragraph(to, true)
                        }
                    };
                }
                if yank {
                    let range = object.unwrap_or_else(|| {
                        if matches!(m, M::Find { .. }) {
                            return TextRange::new(
                                at.min(to),
                                doc.character_at(at.max(to)).map_or(at.max(to), |r| r.end),
                            );
                        }
                        let inclusive =
                            matches!(m, M::EndWord | M::EndBigWord | M::End | M::ScreenEnd);
                        let end = if inclusive {
                            doc.character_at(to).map_or(to, |r| r.end)
                        } else {
                            to
                        };
                        TextRange::new(at, end)
                    });
                    self.selection = Some(range);
                    return Some(Action::Study(Command::Copy));
                }
                if let Some(r) = object {
                    self.selection = Some(r);
                    self.visual = Some(r);
                    self.cursor = Some(r.start);
                } else {
                    self.cursor = Some(to);
                    if let Some(seed) = self.visual {
                        self.selection = doc.character_at(to).map(|r| seed.union(r));
                    }
                }
            }
        }
        Some(Action::Resize)
    }
    pub fn paint(&self, f: &mut Frame) {
        // Restrict the per-cell work to annotations on these visible pages.
        let extent = self.map.iter().map(|c| c.source).reduce(TextRange::union);
        let notes: Vec<_> = self
            .notes
            .iter()
            .filter(|n| extent.is_some_and(|v| n.range().is_some_and(|r| r.intersects(v))))
            .collect();
        for cell in self.map.iter().filter(|c| !c.graphic) {
            let note = notes
                .iter()
                .rev()
                .find(|n| n.range().is_some_and(|r| r.intersects(cell.source)));
            let selected = self.selection.is_some_and(|r| r.intersects(cell.source));
            let cursor = self.cursor.is_some_and(|a| cell.source.contains(a));
            let mut style = Style::default();
            if let Some(note) = note {
                if let Some(color) = note.color {
                    style = highlight(color);
                }
                if !note.body.is_empty() {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
            }
            if selected {
                style = crate::appearance::TEXT_SELECTION;
            }
            if cursor {
                style = style.add_modifier(Modifier::REVERSED | Modifier::UNDERLINED);
            }
            if note.is_some() || selected || cursor {
                for x in cell.rect.x..cell.rect.right() {
                    f.buffer_mut()[(x, cell.rect.y)].set_style(style);
                }
            }
        }
    }
    fn control_actions(&self, compact: bool) -> [(&'static str, Option<Command>); 7] {
        let label = if self.keys.pending() {
            "NORMAL · command…"
        } else if self.visual.is_some() {
            "VISUAL"
        } else if self.selection.is_some() {
            "SELECT"
        } else if self.normal {
            "NORMAL"
        } else {
            "TEXT"
        };
        [
            (label, None),
            ("[Space a y Copy]", Some(Command::Copy)),
            ("[Space a h Highlight]", Some(Command::Highlight)),
            ("[Space a n Note]", Some(Command::Comment)),
            (
                if compact {
                    "[Notes]"
                } else {
                    "[Space a a Notes]"
                },
                Some(Command::List),
            ),
            (
                if compact {
                    "[Dictionary]"
                } else {
                    "[Space d d Dictionary]"
                },
                Some(Command::Lookup),
            ),
            (
                if self.selection.is_some() || self.keys.pending() {
                    "[Esc Clear]"
                } else {
                    "[Esc Read]"
                },
                Some(Command::Clear),
            ),
        ]
    }
    fn control_body(&self) -> Option<&str> {
        self.message
            .as_deref()
            .or_else(|| {
                self.show_notes
                    .then(|| self.active_note())
                    .flatten()
                    .map(|n| n.body.as_str())
            })
            .filter(|body| !body.is_empty())
    }
    pub fn controls_visible(&self) -> bool {
        self.cursor.is_some() || self.message.is_some() || self.toolbar.feedback().is_some()
    }
    pub fn controls(&mut self, f: &mut Frame, area: Rect, style: Style) {
        if !self.controls_visible() {
            return;
        }
        let full = self.control_actions(false);
        let compact = full
            .iter()
            .map(|(label, _)| ratatui::text::Line::raw(*label).width() + 1)
            .sum::<usize>()
            > usize::from(area.width) + 1;
        let actions = if compact {
            self.control_actions(true)
        } else {
            full
        };
        let body = self.control_body().map(str::to_owned);
        self.toolbar
            .draw(f, area, style, body.as_deref(), &actions, &mut self.buttons);
    }
}
fn highlight(color: HighlightColor) -> Style {
    crate::annotation_editor::color_style(color).remove_modifier(Modifier::REVERSED | Modifier::DIM)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vim_document(paragraphs: &[&str]) -> Document {
        Document {
            blocks: paragraphs
                .iter()
                .map(|text| botui_core::Block {
                    text: (*text).into(),
                    heading: false,
                })
                .collect(),
            ..Default::default()
        }
    }
    fn vim_run(doc: &Document, at: Anchor, command: &str, width: u16) -> Study {
        let mut study = Study::default();
        let mut pager = Pager::new(doc, width, 12, botui_core::LayoutMode::Single);
        study.toggle_normal(at);
        for c in command.chars() {
            study.input(
                &Event::Key(crossterm::event::KeyEvent::new(
                    KeyCode::Char(c),
                    KeyModifiers::NONE,
                )),
                doc,
                &mut pager,
                None,
            );
        }
        study
    }
    #[test]
    fn vim_character_find_repeats_counts_and_yanks_on_current_row() {
        let doc = vim_document(&["alpha,beta,gamma"]);
        let start = Anchor::default();
        assert_eq!(vim_run(&doc, start, "f,;", 60).cursor.unwrap().byte, 10);
        assert_eq!(vim_run(&doc, start, "f,;,", 60).cursor.unwrap().byte, 5);
        assert_eq!(vim_run(&doc, start, "f,2;", 60).cursor.unwrap().byte, 5);
        assert_eq!(
            doc.text_range(vim_run(&doc, start, "yf,", 60).selection.unwrap()),
            "alpha,"
        );
        assert_eq!(
            doc.text_range(
                vim_run(&doc, Anchor { block: 0, byte: 15 }, "yF,", 60)
                    .selection
                    .unwrap()
            ),
            ",gamma"
        );
        let wrapped = vim_document(&["one two three four five six seven eight Z"]);
        assert_eq!(vim_run(&wrapped, start, "fZ", 16).cursor, Some(start));
    }
    #[test]
    fn vim_literal_y_in_visual_mode_moves_instead_of_copying() {
        let doc = vim_document(&["abycy"]);
        let study = vim_run(&doc, Anchor::default(), "vfy", 60);
        assert_eq!(study.cursor.unwrap().byte, 2);
        assert_eq!(doc.text_range(study.selection.unwrap()), "aby");
    }
    #[test]
    fn vim_big_words_and_objects_cross_paragraphs_without_losing_source_offsets() {
        let doc = vim_document(&["one-two Привет,мир!", "(outer", "inner [value] tail)"]);
        let study = vim_run(&doc, Anchor::default(), "W", 60);
        assert_eq!(study.cursor.unwrap(), Anchor { block: 0, byte: 8 });
        assert_eq!(
            doc.text_range(
                vim_run(&doc, Anchor::default(), "yE", 60)
                    .selection
                    .unwrap()
            ),
            "one-two"
        );
        assert_eq!(
            doc.text_range(
                vim_run(&doc, Anchor { block: 0, byte: 8 }, "yiW", 60)
                    .selection
                    .unwrap()
            ),
            "Привет,мир!"
        );
        let at = Anchor { block: 2, byte: 8 };
        assert_eq!(
            doc.text_range(vim_run(&doc, at, "yi[", 60).selection.unwrap()),
            "value"
        );
        assert_eq!(
            doc.text_range(vim_run(&doc, at, "ya(", 60).selection.unwrap()),
            "(outer\n\ninner [value] tail)"
        );
        let mut chapter = doc.clone();
        chapter.chapter_starts.insert(2);
        assert!(vim_run(&chapter, at, "yi(", 60).selection.is_none());
    }
    #[test]
    fn vim_objects_keep_markdown_formatting_out_of_the_copied_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vim.md");
        std::fs::write(&path, "one **two-three** (four *five* six)\n").unwrap();
        let doc = botui_formats::open_document(&path).unwrap();
        let at = Anchor {
            block: 0,
            byte: doc.blocks[0].text.find("five").unwrap(),
        };
        let study = vim_run(&doc, at, "yi(", 60);
        assert_eq!(doc.text_range(study.selection.unwrap()), "four five six");
        let at = Anchor {
            block: 0,
            byte: doc.blocks[0].text.find("two-three").unwrap(),
        };
        assert_eq!(
            doc.text_range(vim_run(&doc, at, "yiW", 60).selection.unwrap()),
            "two-three"
        );
    }
    #[test]
    fn mouse_release_includes_the_last_cell_with_or_without_a_drag_event() {
        let doc = vim_document(&["293"]);
        let mut pager = Pager::new(&doc, 10, 4, botui_core::LayoutMode::Single);
        for intermediate in [None, Some(1)] {
            let mut study = Study::default();
            study.map_line(
                &doc,
                &pager.viewport_rows().lines(0)[0],
                Rect::new(0, 0, 3, 1),
            );
            let mut mouse = |kind, column| {
                let event = Event::Mouse(crossterm::event::MouseEvent {
                    kind,
                    column,
                    row: 0,
                    modifiers: KeyModifiers::NONE,
                });
                study.input(&event, &doc, &mut pager, None);
            };
            mouse(MouseEventKind::Down(MouseButton::Left), 0);
            if let Some(cell) = intermediate {
                mouse(MouseEventKind::Drag(MouseButton::Left), cell);
            }
            mouse(MouseEventKind::Up(MouseButton::Left), 2);
            assert_eq!(doc.text_range(study.selection.unwrap()), "293");
        }
    }

    #[test]
    fn mouse_click_series_keeps_its_source_across_footer_reflow() {
        use crossterm::event::MouseEvent;
        let doc = Document {
            blocks: vec![
                botui_core::Block {
                    text: "Alpha bravo charlie.".into(),
                    heading: false,
                },
                botui_core::Block {
                    text: "Another paragraph.".into(),
                    heading: false,
                },
            ],
            ..Default::default()
        };
        let mut pager = Pager::new(&doc, 30, 10, botui_core::LayoutMode::Single);
        let mut study = Study::default();
        let at = Anchor { block: 0, byte: 6 };
        let other = Anchor { block: 1, byte: 0 };
        let rect = Rect::new(4, 2, 1, 1);
        study.map.push(Cell {
            graphic: false,
            rect,
            source: doc.character_at(at).unwrap(),
        });
        let down = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        });
        let up = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: rect.x,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        });
        let click = |study: &mut Study, pager: &mut Pager| {
            assert_eq!(
                study.input(&down, &doc, pager, None),
                Some(super::super::Action::Resize)
            );
            study.input(&up, &doc, pager, None);
        };
        click(&mut study, &mut pager);
        assert_eq!(study.cursor, Some(at));
        assert!(study.selection.is_none());

        // The next frame can put blank space or a toolbar under the pointer.
        study.map.clear();
        study.buttons.push((rect, Command::Copy));
        click(&mut study, &mut pager);
        assert_eq!(doc.text_range(study.selection.unwrap()), "bravo");

        // A changed page split may instead put a different paragraph there.
        study.map.push(Cell {
            graphic: false,
            rect,
            source: doc.character_at(other).unwrap(),
        });
        click(&mut study, &mut pager);
        assert_eq!(
            doc.text_range(study.selection.unwrap()),
            "Alpha bravo charlie."
        );

        // Outside a text-click series, visible toolbar buttons retain priority.
        study.clicks = None;
        assert_eq!(
            study.input(&down, &doc, &mut pager, None),
            Some(super::super::Action::Study(Command::Copy)),
        );
        study.buttons.clear();
        click(&mut study, &mut pager);
        assert_eq!(study.cursor, Some(other));
        assert!(study.selection.is_none());
    }
    #[test]
    fn wrapped_controls_and_feedback_leave_the_last_book_row_visible_in_clean_zen() {
        use botui_core::LayoutMode;
        use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};
        for width in [40, 80, 160] {
            for height in [8, 24] {
                let screen = Rect::new(0, 0, width, height);
                assert!(!Study::default().controls_visible());
                for feedback in [false, true] {
                    let mut study = Study {
                        cursor: Some(Anchor { block: 0, byte: 0 }),
                        normal: true,
                        message: feedback.then(|| "Saved".into()),
                        ..Default::default()
                    };
                    let controls = super::super::controls::last_row(screen);
                    let mut splitter =
                        crate::splitter::Splitter::new(crate::splitter::Pane::Contents, None);
                    let (_, page) = super::super::layout::panes(screen, &mut splitter, true);
                    let frame = crate::appearance::ReadingFrame::new(page, true, false);
                    let (text, _, _) =
                        super::super::layout::geometry(&frame, LayoutMode::Single, 78, 4, true);
                    let text = super::super::controls::above_status(text, screen);
                    assert!(text.height > 0);
                    assert!(text.bottom() <= controls.y);
                    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
                    term.draw(|frame| {
                        frame.render_widget(
                            Paragraph::new("book row\n".repeat(usize::from(text.height))),
                            text,
                        );
                        study.controls(frame, controls, Style::default());
                    })
                    .unwrap();
                    let buffer = term.backend().buffer();
                    assert_eq!(buffer[(text.x, text.bottom() - 1)].symbol(), "b");
                    if feedback {
                        assert_eq!(buffer[(controls.x, controls.y)].symbol(), "S");
                    }
                    for (rect, _) in &study.buttons {
                        assert_eq!(rect.intersection(controls), *rect);
                        assert!(rect.intersection(text).is_empty());
                    }
                }
            }
        }
    }
    #[test]
    fn word_inside_highlight_edits_it_but_crossing_selection_does_not() {
        let mut study = Study::default();
        study.notes.push(serde_json::from_value(serde_json::json!({
            "id": "saved", "block": 0, "byte": 6, "end": [0, 19], "body": "comment", "updated": 0
        })).unwrap());
        let at = |byte| Anchor { block: 0, byte };
        study.selection = Some(TextRange::new(at(6), at(11)));
        assert_eq!(study.active_note().unwrap().id, "saved");
        study.selection = Some(TextRange::new(at(0), at(11)));
        assert!(study.active_note().is_none());
        study.selection = None;
        study.cursor = Some(at(18));
        assert!(study.active_note().is_some());
        study.cursor = Some(at(19));
        assert!(study.active_note().is_none());
    }
    #[test]
    fn saving_annotation_leaves_normal_and_gv_restores_exact_range() {
        use crate::vim::{Edit, Motion};
        let doc = Document {
            blocks: vec![botui_core::Block {
                text: "Alpha bravo charlie".into(),
                heading: false,
            }],
            ..Default::default()
        };
        let mut pager = Pager::new(&doc, 30, 10, botui_core::LayoutMode::Single);
        let mut study = Study::default();
        study.toggle_normal(Anchor { block: 0, byte: 0 });
        study.vim(Edit::Visual, &doc, &mut pager);
        study.vim(Edit::Move(Motion::EndWord, 1), &doc, &mut pager);
        let selection = study.selection;
        assert_eq!(doc.text_range(selection.unwrap()), "Alpha");
        study.finish_annotation();
        assert!(study.normal);
        study.vim(Edit::Move(Motion::Right, 1), &doc, &mut pager);
        assert!(
            study.selection.is_none(),
            "saved selection must not reappear on movement"
        );
        study.vim(Edit::Reselect, &doc, &mut pager);
        assert_eq!(study.selection, selection);
        assert_eq!(
            study.cursor.unwrap().byte,
            4,
            "gv must land inside the selection"
        );
        study.vim(Edit::Move(Motion::Left, 1), &doc, &mut pager);
        assert_eq!(doc.text_range(study.selection.unwrap()), "Alph");
    }
    fn quote(command: &str, at: Anchor) -> String {
        let doc = Document {
            blocks: vec![
                botui_core::Block {
                    text: "Alpha bravo charlie".into(),
                    heading: false,
                },
                botui_core::Block {
                    text: "Привет мир".into(),
                    heading: false,
                },
            ],
            ..Default::default()
        };
        let mut pager = Pager::new(&doc, 30, 10, botui_core::LayoutMode::Single);
        let mut study = Study::default();
        study.toggle_normal(at);
        for c in command.chars() {
            let edit = study.keys.input(KeyCode::Char(c), false).unwrap();
            study.vim(edit, &doc, &mut pager);
        }
        doc.text_range(study.selection.unwrap())
    }
    #[test]
    fn jk_follow_wrapped_rows_and_braces_follow_paragraphs() {
        use crate::vim::{Edit, Motion};
        let doc = Document {
            blocks: vec![
                botui_core::Block {
                    text:
                        "Alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima."
                            .into(),
                    heading: false,
                },
                botui_core::Block {
                    text: "Second paragraph".into(),
                    heading: false,
                },
            ],
            ..Default::default()
        };
        let mut pager = Pager::new(&doc, 24, 12, botui_core::LayoutMode::Single);
        let start = Anchor { block: 0, byte: 0 };
        let mut study = Study::default();
        study.toggle_normal(start);
        study.vim(Edit::Move(Motion::Down, 1), &doc, &mut pager);
        let second = study.cursor.unwrap();
        assert_eq!(second.block, 0);
        assert!(second.byte > 0);
        study.vim(Edit::Move(Motion::Up, 1), &doc, &mut pager);
        assert_eq!(study.cursor, Some(start));
        study.vim(Edit::Move(Motion::NextParagraph, 1), &doc, &mut pager);
        assert_eq!(study.cursor, Some(Anchor { block: 1, byte: 0 }));
        study.vim(Edit::Move(Motion::PreviousParagraph, 1), &doc, &mut pager);
        assert_eq!(study.cursor, Some(start));
    }
    #[test]
    fn yank_objects_counts_and_last_word() {
        assert_eq!(quote("yiw", Anchor { block: 0, byte: 6 }), "bravo");
        assert_eq!(quote("2yw", Anchor { block: 0, byte: 0 }), "Alpha bravo ");
        assert_eq!(
            quote("yy", Anchor { block: 0, byte: 6 }),
            "Alpha bravo charlie"
        );
        assert_eq!(quote("y$", Anchor { block: 0, byte: 6 }), "bravo charlie");
        assert_eq!(
            quote(
                "yw",
                Anchor {
                    block: 1,
                    byte: "Привет ".len()
                }
            ),
            "мир"
        );
        assert_eq!(
            quote("y2ip", Anchor { block: 0, byte: 0 }),
            "Alpha bravo charlie\n\nПривет мир"
        );
    }
}
