//! Selection addresses source text, never wrapped rows or terminal columns.
use crate::{Anchor, Document, PageLine, Pager, printed};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub start: Anchor,
    /// Exclusive UTF-8 boundary.
    pub end: Anchor,
}
impl TextRange {
    pub fn new(a: Anchor, b: Anchor) -> Self {
        Self {
            start: a.min(b),
            end: a.max(b),
        }
    }
    pub fn union(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
    pub fn intersects(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }
    pub fn contains(self, at: Anchor) -> bool {
        self.start <= at && at < self.end
    }
}

#[derive(Clone, Debug)]
pub struct TextCell {
    pub columns: Range<usize>,
    pub source: TextRange,
}

/// Geometry and shared reflow resources for checking an exact EPUB passage on
/// a background worker. This holds no rendered pages or live cursor state.
pub struct QuoteLayout {
    book: std::sync::Arc<super::BookLayout>,
    layout: super::Layout,
}

impl QuoteLayout {
    /// Only reflow the chapter containing the supplied range. Never look for
    /// similar text elsewhere in the book when a quote fails verification.
    pub fn text_range(&self, doc: &Document, range: TextRange) -> Option<String> {
        let (&start, chapter) = doc.styled.range(..=range.start.block).next_back()?;
        if range.end.block >= chapter.end || chapter.end > self.book.printed.len() {
            return None;
        }
        let lines = self.book.lines(doc, self.layout, start..chapter.end);
        let pager = Pager::from_lines(
            doc,
            self.layout,
            self.book.clone(),
            super::PaginationMode::Chapter,
            lines,
        );
        Some(pager.text_range(doc, range))
    }
}

impl Pager {
    pub fn quote_layout(&self) -> QuoteLayout {
        QuoteLayout {
            book: self.book.clone(),
            layout: self.layout,
        }
    }

    /// Quote the visible passage without changing its underlying CFI range.
    pub fn text_range(&self, doc: &Document, range: TextRange) -> String {
        self.selected_text(doc, range, false)
    }

    pub fn clipboard_text(&self, doc: &Document, range: TextRange) -> String {
        self.selected_text(doc, range, true)
    }

    fn selected_text(&self, doc: &Document, range: TextRange, clipboard: bool) -> String {
        let blocks = range.start.block..range.end.block.saturating_add(1).min(doc.blocks.len());
        let visible = self.visible_ranges(doc, blocks.clone());
        if visible.is_empty() && !blocks.clone().skip(1).any(|i| self.book.joins_left(doc, i)) {
            return doc.selected_text(range, clipboard);
        }
        let mut output = String::new();
        for block in blocks {
            let mut part = String::new();
            let full = 0..doc.blocks[block].text.len();
            let ranges = visible
                .get(&block)
                .map_or(std::slice::from_ref(&full), Vec::as_slice);
            for r in ranges {
                let start = range.start.max(Anchor {
                    block,
                    byte: r.start,
                });
                let end = range.end.min(Anchor { block, byte: r.end });
                if start < end {
                    part.push_str(&doc.selected_text(TextRange::new(start, end), clipboard));
                }
            }
            if part.is_empty() {
                continue;
            }
            if !output.is_empty() {
                if self.book.joins_left(doc, block) {
                    if printed::split_word(&doc.blocks[block - 1].text, &doc.blocks[block].text) {
                        output.pop();
                    } else {
                        output.push(' ');
                    }
                } else {
                    output.push_str("\n\n");
                }
            }
            output.push_str(&part);
        }
        output
    }

    /// Word boundaries follow repaired print lines while the returned
    /// anchors still address the two original source blocks.
    pub fn word_at(&self, doc: &Document, at: Anchor) -> Option<TextRange> {
        let split = |i| {
            self.book.joins_left(doc, i)
                && printed::split_word(&doc.blocks[i - 1].text, &doc.blocks[i].text)
        };
        let mut start = at.block;
        let mut end = at.block;
        while split(start) {
            start -= 1;
        }
        while end < doc.blocks.len() && split(end + 1) {
            end += 1;
        }
        if start == end {
            return doc.word_at(at);
        }
        let (text, offsets) = printed::join(&doc.blocks[start..=end]);
        let position = offsets[at.block - start] + at.byte;
        let (byte, word) = text
            .split_word_bound_indices()
            .find(|(i, w)| *i + w.len() > position)?;
        Some(printed::source_range(
            start,
            &offsets,
            byte..byte + word.len(),
        ))
    }

    /// Follow an off-screen text cursor without making every cursor row a new page.
    pub fn reveal_cursor(&mut self, at: Anchor) {
        self.finish_resize();
        if self.lines.is_empty() || self.layout.height == 0 {
            return;
        }
        if self.layout.scrolling {
            self.seek(at);
            return;
        }
        let mut row = Self::line_at(at, &self.lines, &self.source_lines);
        if row < self.first {
            self.previous();
            row = Self::line_at(at, &self.lines, &self.source_lines);
        } else if row >= self.complete_view().end() {
            self.next();
        }
        // A counted motion or a jump can cross more than one spread.
        if !(self.first..self.complete_view().end()).contains(&row) {
            self.seek_chapter(at);
            self.move_to(self.first);
        }
    }

    pub fn text_line_range(&mut self, doc: &Document, at: Anchor) -> Option<TextRange> {
        self.finish_resize();
        let row = Self::line_at(at, &self.lines, &self.source_lines);
        self.lines
            .get(row)?
            .text_cells(doc)
            .into_iter()
            .map(|c| c.source)
            .reduce(TextRange::union)
    }
    /// Cursor motion follows laid-out text rows, across column and page breaks.
    /// A preferred column survives short lines; images and paragraph gaps are skipped.
    pub fn move_text_line(
        &mut self,
        doc: &Document,
        at: Anchor,
        down: bool,
        preferred: Option<usize>,
    ) -> (Anchor, usize) {
        self.finish_resize();
        let row = Self::line_at(at, &self.lines, &self.source_lines);
        let column = preferred.unwrap_or_else(|| {
            self.lines
                .get(row)
                .and_then(|line| {
                    line.text_cells(doc)
                        .into_iter()
                        .find(|c| c.source.contains(at))
                })
                .map_or(0, |c| c.columns.start)
        });
        let rows: Box<dyn Iterator<Item = usize>> = if down {
            Box::new(row.saturating_add(1)..self.lines.len())
        } else {
            Box::new((0..row).rev())
        };
        for row in rows {
            if let Some(cell) = self.lines[row]
                .text_cells(doc)
                .into_iter()
                .min_by_key(|c| c.columns.start.abs_diff(column))
            {
                return (cell.source.start, column);
            }
        }
        (at, column)
    }
}

impl Document {
    pub fn text_range(&self, range: TextRange) -> String {
        self.selected_text(range, false)
    }

    pub fn clipboard_text(&self, range: TextRange) -> String {
        self.selected_text(range, true)
    }

    fn selected_text(&self, range: TextRange, clipboard: bool) -> String {
        if let Some(md) = &self.markdown
            && !md.show_source
        {
            let raw = &self.blocks[0].text;
            let mut result = String::new();
            let mut previous = None;
            for (passage, (display, _)) in md.passages.iter().zip(&md.mapping) {
                let start = passage.start.byte.max(range.start.byte);
                let end = passage.end.min(range.end.byte);
                if start >= end {
                    continue;
                }
                if let Some(last) = previous {
                    result.push_str(&md.text[last..display.start]);
                }
                if clipboard
                    && md
                        .formula_operands
                        .get(&passage.start.byte)
                        .is_some_and(|operands| start <= operands.start && end >= operands.end)
                {
                    result.push_str(raw[passage.start.byte..passage.end].trim());
                } else if let Some(text) = &passage.display {
                    result.push_str(text);
                } else if let Some(text) = raw.get(start..end) {
                    result.push_str(text);
                }
                previous = Some(display.end);
            }
            return result;
        }
        let mut parts = Vec::new();
        for block in range.start.block..=range.end.block.min(self.blocks.len().saturating_sub(1)) {
            let Some(text) = self.blocks.get(block).map(|b| b.text.as_str()) else {
                break;
            };
            let start = if block == range.start.block {
                range.start.byte
            } else {
                0
            };
            let end = if block == range.end.block {
                range.end.byte
            } else {
                text.len()
            };
            if let Some(s) = text.get(start..end)
                && !s.is_empty()
            {
                let replacements = clipboard
                    .then(|| {
                        self.styled
                            .range(..=block)
                            .next_back()
                            .and_then(|(_, chapter)| chapter.clipboard_replacements.get(&block))
                    })
                    .flatten();
                if let Some(replacements) = replacements {
                    let mut part = String::new();
                    let mut cursor = start;
                    for (span, replacement) in replacements {
                        // A synthetic fraction bar belongs between its operands.
                        if span.is_empty()
                            && replacement == "/"
                            && !(range.start
                                < (Anchor {
                                    block,
                                    byte: span.start,
                                })
                                && (Anchor {
                                    block,
                                    byte: span.start,
                                }) < range.end)
                        {
                            continue;
                        }
                        if span.start >= cursor && span.end <= end {
                            part.push_str(&text[cursor..span.start]);
                            part.push_str(replacement);
                            cursor = span.end;
                        }
                    }
                    part.push_str(&text[cursor..end]);
                    parts.push(std::borrow::Cow::Owned(part));
                } else {
                    parts.push(std::borrow::Cow::Borrowed(s));
                }
            }
        }
        parts.join("\n\n")
    }
    pub fn character_at(&self, at: Anchor) -> Option<TextRange> {
        if let Some(md) = self.markdown.as_ref().filter(|m| !m.show_source) {
            let pos = md.display_position(at.byte);
            let (i, g) = md
                .text
                .grapheme_indices(true)
                .find(|(i, g)| i + g.len() > pos)?;
            return md.source_range(i..i + g.len());
        }
        let text = &self.blocks.get(at.block)?.text;
        let (byte, g) = text
            .grapheme_indices(true)
            .find(|(i, g)| *i + g.len() > at.byte)?;
        Some(TextRange::new(
            Anchor { byte, ..at },
            Anchor {
                byte: byte + g.len(),
                ..at
            },
        ))
    }
    pub fn word_at(&self, at: Anchor) -> Option<TextRange> {
        if let Some(md) = self.markdown.as_ref().filter(|m| !m.show_source) {
            let pos = md.display_position(at.byte);
            let (i, w) = md
                .text
                .split_word_bound_indices()
                .find(|(i, w)| i + w.len() > pos)?;
            return md.source_range(i..i + w.len());
        }
        let text = &self.blocks.get(at.block)?.text;
        let (byte, word) = text
            .split_word_bound_indices()
            .find(|(i, w)| *i + w.len() > at.byte)?;
        Some(TextRange::new(
            Anchor { byte, ..at },
            Anchor {
                byte: byte + word.len(),
                ..at
            },
        ))
    }
    pub fn paragraph_at(&self, at: Anchor) -> Option<TextRange> {
        if let Some(md) = &self.markdown {
            let p = md
                .paragraphs
                .iter()
                .filter(|p| p.contains(&at.byte))
                .min_by_key(|p| p.len())
                .or_else(|| md.paragraphs.iter().find(|p| p.end > at.byte))?;
            if md.show_source {
                return Some(TextRange::new(
                    Anchor {
                        byte: p.start,
                        ..at
                    },
                    Anchor { byte: p.end, ..at },
                ));
            }
            let a = md.mapping.partition_point(|(_, r)| r.end <= p.start);
            let b = md
                .mapping
                .partition_point(|(_, r)| r.start < p.end)
                .checked_sub(1)?;
            return Some(TextRange::new(
                Anchor {
                    byte: md.mapping.get(a)?.1.start,
                    ..at
                },
                Anchor {
                    byte: md.mapping.get(b)?.1.end,
                    ..at
                },
            ));
        }
        let text = &self.blocks.get(at.block)?.text;
        Some(TextRange::new(
            Anchor { byte: 0, ..at },
            Anchor {
                byte: text.len(),
                ..at
            },
        ))
    }
    pub fn move_paragraph(&self, at: Anchor, forward: bool) -> Anchor {
        if let Some(md) = &self.markdown {
            let starts = &md.paragraph_starts;
            let next = starts.partition_point(|&b| b <= at.byte);
            let stop = if forward {
                starts.get(next)
            } else {
                next.checked_sub(2).and_then(|i| starts.get(i))
            };
            return stop.map_or(at, |&byte| Anchor { block: 0, byte });
        }
        let block = if forward {
            ((at.block + 1)..self.blocks.len()).find(|&i| !self.blocks[i].text.is_empty())
        } else {
            (0..at.block)
                .rev()
                .find(|&i| !self.blocks[i].text.is_empty())
        };
        block.map_or(at, |block| Anchor { block, byte: 0 })
    }
    pub fn word_end(&self, at: Anchor) -> Anchor {
        if let Some(md) = self.markdown.as_ref().filter(|m| !m.show_source) {
            let pos = md.display_position(at.byte);
            return md
                .text
                .unicode_word_indices()
                .filter_map(|(i, w)| {
                    let end = i + w.grapheme_indices(true).next_back()?.0;
                    (end > pos)
                        .then(|| md.source_range(end..i + w.len()).map(|r| r.start))
                        .flatten()
                })
                .next()
                .unwrap_or(at);
        }
        for block in at.block..self.blocks.len() {
            for (offset, word) in self.blocks[block].text.unicode_word_indices() {
                let byte = offset + word.grapheme_indices(true).next_back().unwrap().0;
                let end = Anchor { block, byte };
                if end > at {
                    return end;
                }
            }
        }
        at
    }
    /// Move between graphemes or word starts, crossing paragraph boundaries.
    pub fn move_text(&self, at: Anchor, forward: bool, word: bool) -> Anchor {
        if let Some(md) = self.markdown.as_ref().filter(|m| !m.show_source) {
            let pos = md.display_position(at.byte);
            let positions: Box<dyn Iterator<Item = (usize, &str)> + '_> = if word {
                Box::new(md.text.unicode_word_indices())
            } else {
                Box::new(md.text.grapheme_indices(true))
            };
            let mut anchors = positions
                .filter(|(i, _)| if forward { *i > pos } else { *i < pos })
                .filter_map(|(i, s)| md.source_range(i..i + s.len()).map(|r| r.start));
            return if forward {
                anchors.next()
            } else {
                anchors.last()
            }
            .unwrap_or(at);
        }
        let Some(block) = self.blocks.get(at.block) else {
            return at;
        };
        let mut positions: Box<dyn Iterator<Item = usize> + '_> = if word {
            Box::new(block.text.unicode_word_indices().map(|(i, _)| i))
        } else {
            Box::new(block.text.grapheme_indices(true).map(|(i, _)| i))
        };
        let next = if forward {
            positions.find(|i| *i > at.byte)
        } else {
            positions.filter(|i| *i < at.byte).last()
        };
        if let Some(byte) = next {
            return Anchor { byte, ..at };
        }
        if forward {
            for block in at.block + 1..self.blocks.len() {
                let text = &self.blocks[block].text;
                let byte = if word {
                    text.unicode_word_indices().next().map(|(i, _)| i)
                } else {
                    (!text.is_empty()).then_some(0)
                };
                if let Some(byte) = byte {
                    return Anchor { block, byte };
                }
            }
        } else {
            for block in (0..at.block).rev() {
                let text = &self.blocks[block].text;
                let byte = if word {
                    text.unicode_word_indices().next_back().map(|(i, _)| i)
                } else {
                    text.grapheme_indices(true).next_back().map(|(i, _)| i)
                };
                if let Some(byte) = byte {
                    return Anchor { block, byte };
                }
            }
        }
        at
    }
}

impl PageLine {
    /// Only built while interacting with text or painting annotations. Ordinary
    /// reading does not need a per-cell map and keeps the existing fast path.
    pub fn text_cells(&self, doc: &Document) -> Vec<TextCell> {
        let mut cells = Vec::new();
        let mut column = 0;
        let mut plain = self.anchor();
        for (byte, g) in self.text.grapheme_indices(true) {
            let width = g.width();
            let columns = column..column + width;
            column += width;
            let source = if self.spans.is_empty() {
                // Plain wrapping collapses whitespace and can join printed lines.
                // Walk the source once; do not assume displayed byte offsets match.
                next_plain(doc, &mut plain, g)
            } else {
                self.spans
                    .iter()
                    .find(|s| s.bytes.contains(&byte))
                    .and_then(|span| {
                        let at = span.source?;
                        let end = span.source_end;
                        let source = doc.blocks.get(at.block)?.text.get(at.byte..end)?;
                        let rendered = self.text.get(span.bytes.clone())?;
                        let offset = byte - span.bytes.start;
                        let range = if rendered == source {
                            at.byte + offset..at.byte + offset + g.len()
                        } else if doc.markdown.is_some() {
                            at.byte..end
                        } else {
                            // CSS transformations can change UTF-8 length. Match grapheme
                            // ordinals, leaving synthetic layout padding unselectable.
                            let index = rendered.get(..offset)?.graphemes(true).count();
                            let (i, glyph) = source.grapheme_indices(true).nth(index)?;
                            at.byte + i..at.byte + i + glyph.len()
                        };
                        Some(TextRange::new(
                            Anchor {
                                byte: range.start,
                                ..at
                            },
                            Anchor {
                                byte: range.end,
                                ..at
                            },
                        ))
                    })
            };
            if let Some(source) = source
                && width > 0
            {
                cells.push(TextCell { columns, source });
            }
        }
        cells
    }
}

fn next_plain(doc: &Document, at: &mut Anchor, rendered: &str) -> Option<TextRange> {
    loop {
        let text = &doc.blocks.get(at.block)?.text;
        if at.byte >= text.len() {
            if rendered.trim().is_empty() {
                return None;
            }
            at.block += 1;
            at.byte = 0;
            continue;
        }
        let tail = text.get(at.byte..)?;
        let g = tail.graphemes(true).next()?;
        let start = *at;
        if g.trim().is_empty() {
            at.byte += tail.len() - tail.trim_start().len();
            if rendered.trim().is_empty() {
                return Some(TextRange::new(start, *at));
            }
            continue;
        }
        // A mismatch means generated material, not permission to select unrelated text.
        if g != rendered {
            return None;
        }
        at.byte += g.len();
        return Some(TextRange::new(start, *at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, LayoutMode, Pager};
    fn doc() -> Document {
        Document {
            blocks: vec![
                Block {
                    text: "Привет  мир e\u{301} 中文 🦉!".into(),
                    heading: false,
                },
                Block {
                    text: "Второй абзац".into(),
                    heading: false,
                },
            ],
            ..Default::default()
        }
    }
    #[test]
    fn ranges_copy_source_across_paragraphs() {
        let d = doc();
        let range = TextRange::new(
            Anchor {
                block: 0,
                byte: "Привет  ".len(),
            },
            Anchor {
                block: 1,
                byte: "Второй".len(),
            },
        );
        assert_eq!(d.text_range(range), "мир e\u{301} 中文 🦉!\n\nВторой");
        let at = Anchor {
            block: 0,
            byte: "Привет  мир ".len() + 1,
        };
        assert_eq!(d.text_range(d.character_at(at).unwrap()), "e\u{301}");
        let last = d.move_text(Anchor { block: 1, byte: 0 }, false, true);
        assert!(d.text_range(d.word_at(last).unwrap()).contains('文'));
        assert_eq!(
            d.word_end(Anchor {
                block: 0,
                byte: "Привет".len()
            }),
            Anchor {
                block: 0,
                byte: "Привет  ми".len()
            }
        );
    }
    #[test]
    fn mapped_cells_survive_reflow_without_copying_added_spaces() {
        let d = doc();
        for width in [32, 46, 80] {
            let p = Pager::new(&d, width, 20, LayoutMode::Single);
            for row in p.viewport_rows().lines(0) {
                for cell in row.text_cells(&d) {
                    let text = d.text_range(cell.source);
                    assert!(!text.is_empty());
                    if text == "中" {
                        assert_eq!(cell.columns.len(), 2);
                    }
                }
            }
        }
        let at = Anchor { block: 0, byte: 0 };
        assert_eq!(d.move_text(at, true, true).byte, "Привет  ".len());
        assert_eq!(
            d.word_at(d.move_text(at, true, true))
                .map(|r| d.text_range(r)),
            Some("мир".into())
        );
    }

    #[test]
    fn following_the_cursor_uses_the_same_spreads_as_page_turns() {
        let d = Document {
            blocks: (0..60)
                .map(|n| Block {
                    text: format!("Passage {n}"),
                    heading: n == 16,
                })
                .collect(),
            chapter_starts: [16].into(),
            ..Default::default()
        };
        let at = |block| Anchor { block, byte: 0 };
        for mode in [LayoutMode::Single, LayoutMode::Spread] {
            let mut p = Pager::new(&d, 80, 8, mode);
            p.seek(at(16));
            p.previous();
            let previous = p.anchor();
            assert!(previous.block < 14);
            p.next();
            let next = p.anchor();
            assert_eq!(next, at(16));

            p.reveal_cursor(at(15));
            assert_eq!(p.anchor(), previous);
            p.reveal_cursor(at(14));
            assert_eq!(p.anchor(), previous);
            p.reveal_cursor(at(16));
            assert_eq!(p.anchor(), next);

            let far = at(53);
            p.reveal_cursor(far);
            let spread = p.anchor();
            assert!(spread <= far);
            assert!((0..p.columns()).any(|col| p.lines(col).iter().any(|row| row.anchor() == far)));
            p.previous();
            p.next();
            assert_eq!(p.anchor(), spread);
        }
        let mut p = Pager::new(&d, 80, 6, LayoutMode::Scroll);
        p.seek(at(16));
        p.reveal_cursor(at(15));
        assert_eq!(p.anchor(), at(15));
    }

    #[test]
    fn vertical_cursor_crosses_pages_and_keeps_column_after_short_lines() {
        let d = Document {
            blocks: vec![
                Block {
                    text: "0123456789 beginning of a longer paragraph to wrap".into(),
                    heading: false,
                },
                Block {
                    text: "短".into(),
                    heading: false,
                },
                Block {
                    text: "0123456789 another longer paragraph to continue".into(),
                    heading: false,
                },
            ],
            ..Default::default()
        };
        for mode in [LayoutMode::Single, LayoutMode::Spread, LayoutMode::Scroll] {
            let mut p = Pager::new(&d, 90, 2, mode);
            let start = Anchor { block: 0, byte: 8 };
            let mut at = start;
            let mut preferred = None;
            let mut visited = vec![at];
            loop {
                let (next, column) = p.move_text_line(&d, at, true, preferred);
                preferred = Some(column);
                if next == at {
                    break;
                }
                at = next;
                visited.push(at);
            }
            assert!(visited.iter().any(|at| at.block == 1 && at.byte == 0));
            assert!(visited.iter().any(|at| at.block == 2 && at.byte == 8));
            for expected in visited[..visited.len() - 1].iter().rev() {
                (at, _) = p.move_text_line(&d, at, false, preferred);
                assert_eq!(at, *expected);
            }
        }
    }
}
