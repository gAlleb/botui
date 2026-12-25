//! Project visible Markdown text onto immutable source byte ranges.
use crate::{Anchor, Markdown, TextRange};
use std::ops::Range;
impl Markdown {
    pub fn index(&mut self, raw: &str, separators: &std::collections::HashMap<usize, char>) {
        self.text.clear();
        self.mapping.clear();
        let mut previous = None;
        for (i, p) in self.passages.iter().enumerate() {
            if let Some(end) = previous {
                if let Some(&sep) = separators.get(&i) {
                    self.text.push(sep);
                } else if raw[end..p.start.byte].contains('\n') {
                    self.text.push('\n');
                }
            }
            let start = self.text.len();
            self.text
                .push_str(p.display.as_deref().unwrap_or(&raw[p.start.byte..p.end]));
            self.mapping
                .push((start..self.text.len(), p.start.byte..p.end));
            previous = Some(p.end);
        }
        self.index_paragraphs();
    }

    pub(crate) fn index_paragraphs(&mut self) {
        self.paragraph_starts.clear();
        // The parser emits paragraphs in opening order. Nested list items
        // can share their first visible token with a child paragraph.
        let mut token = 0;
        for p in &self.paragraphs {
            let byte = if self.show_source {
                p.start
            } else {
                while self
                    .mapping
                    .get(token)
                    .is_some_and(|(_, r)| r.end <= p.start)
                {
                    token += 1;
                }
                let Some((_, r)) = self.mapping.get(token).filter(|(_, r)| r.start < p.end) else {
                    continue;
                };
                r.start
            };
            if self.paragraph_starts.last() != Some(&byte) {
                self.paragraph_starts.push(byte);
            }
        }
    }
    pub fn source_range(&self, bytes: Range<usize>) -> Option<TextRange> {
        let first = self.mapping.partition_point(|(r, _)| r.end <= bytes.start);
        let last = self
            .mapping
            .partition_point(|(r, _)| r.start < bytes.end)
            .checked_sub(1)?;
        if first > last {
            return None;
        }
        let (a, source_a) = self.mapping.get(first)?;
        let (b, source_b) = self.mapping.get(last)?;
        let start = source_a.start
            + if a.len() == source_a.len() {
                bytes.start.saturating_sub(a.start)
            } else {
                0
            };
        let end = source_b.end
            - if b.len() == source_b.len() {
                b.end.saturating_sub(bytes.end)
            } else {
                0
            };
        Some(TextRange::new(
            Anchor {
                block: 0,
                byte: start,
            },
            Anchor {
                block: 0,
                byte: end,
            },
        ))
    }
    pub fn display_position(&self, byte: usize) -> usize {
        let i = self.mapping.partition_point(|(_, r)| r.end <= byte);
        self.mapping.get(i).map_or(self.text.len(), |(r, source)| {
            r.start
                + if r.len() == source.len() {
                    byte.saturating_sub(source.start)
                } else {
                    0
                }
        })
    }
}
