//! Search the same logical paragraphs the reader displays, even across print-line breaks.
use super::{Anchor, Document, PageLine, Pager, printed};
use std::{collections::HashSet, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

struct Paragraph {
    start: usize,
    offsets: Vec<usize>,
    text: String,
    folded: String,
    source_bytes: Option<Vec<(Range<usize>, Range<usize>)>>,
}
pub struct SearchIndex {
    paragraphs: Vec<Paragraph>,
    /// CSS can hide an entire paragraph or just a span inside one.
    visible: std::collections::BTreeMap<usize, Vec<Range<usize>>>,
}
impl Pager {
    pub fn search_index(&self, doc: &Document) -> SearchIndex {
        let mut rows = vec![];
        let mut start = 0;
        while start < doc.blocks.len() {
            let end = printed::end(&doc.blocks, &self.book.printed, start);
            let (text, offsets) = printed::join(&doc.blocks[start..=end]);
            let folded = text.to_lowercase();
            rows.push(Paragraph {
                start,
                offsets,
                text,
                folded,
                source_bytes: None,
            });
            start = end + 1;
        }
        if let Some(md) = &doc.markdown
            && !md.show_source
        {
            let text = md.text.clone();
            rows = vec![Paragraph {
                start: 0,
                offsets: vec![0],
                folded: text.to_lowercase(),
                text,
                source_bytes: Some(md.mapping.clone()),
            }];
        }
        let mut visible = std::collections::BTreeMap::<usize, Vec<Range<usize>>>::new();
        for (&start, chapter) in &doc.styled {
            if chapter.preserve_structure || !self.book.printed[start..chapter.end].contains(&true)
            {
                for block in start..chapter.end {
                    visible.insert(block, Vec::new());
                }
            }
        }
        for span in self.lines.iter().flat_map(|line| &line.spans) {
            if let Some(at) = span.source
                && let Some(ranges) = visible.get_mut(&at.block)
            {
                ranges.push(at.byte..span.source_end);
            }
        }
        for (block, ranges) in &mut visible {
            let text = &doc.blocks[*block].text;
            ranges.sort_by_key(|r| r.start);
            let mut merged = Vec::<Range<usize>>::new();
            for range in ranges.drain(..) {
                if let Some(last) = merged.last_mut()
                    && (range.start <= last.end || text[last.end..range.start].trim().is_empty())
                {
                    last.end = last.end.max(range.end);
                } else {
                    merged.push(range)
                }
            }
            *ranges = merged;
        }
        SearchIndex {
            paragraphs: rows,
            visible,
        }
    }
}
/// Source offsets in a logical paragraph are stable when the reader changes its width.
#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub anchor: Anchor,
    paragraph: usize,
    bytes: Range<usize>,
    source_end: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SearchMode {
    #[default]
    Phrase,
    AnyWord,
}

impl SearchIndex {
    pub fn matches(&self, query: &str) -> Vec<SearchMatch> {
        self.matches_in(query, SearchMode::Phrase)
    }

    pub fn matches_in(&self, query: &str, mode: SearchMode) -> Vec<SearchMatch> {
        let mut hits = Vec::new();
        if query.is_empty() {
            return hits;
        }
        let q = query.to_lowercase();
        let words: HashSet<_> = if mode == SearchMode::AnyWord {
            q.unicode_words().collect()
        } else {
            HashSet::new()
        };
        if mode == SearchMode::AnyWord && words.is_empty() {
            return hits;
        }
        for (paragraph, p) in self.paragraphs.iter().enumerate() {
            // Case conversion can expand one source character into multiple code points.
            // Walk source and folded bytes together, once per paragraph.
            let mut source = p
                .text
                .char_indices()
                .scan(0, |end, (i, ch)| {
                    *end += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
                    Some((*end, i..i + ch.len_utf8()))
                })
                .peekable();
            let mut source_char = |offset| {
                while source.peek().is_some_and(|(end, _)| *end <= offset) {
                    source.next();
                }
                source.peek().map(|(_, bytes)| bytes.clone())
            };
            let mut phrases = p.folded.match_indices(&q);
            let mut tokens = p.folded.unicode_word_indices();
            let occurrences = std::iter::from_fn(|| match mode {
                SearchMode::Phrase => phrases.next(),
                SearchMode::AnyWord => tokens.find(|(_, word)| words.contains(word)),
            });
            for (pos, matched) in occurrences {
                let Some(first) = source_char(pos) else { break };
                let Some(last) = source_char(pos + matched.len() - 1) else {
                    break;
                };
                let start = first.start;
                let part = p.offsets.partition_point(|n| *n <= start).saturating_sub(1);
                let mut anchor = Anchor {
                    block: p.start + part,
                    byte: start - p.offsets[part],
                };
                let mut source_end = anchor.byte + last.end - start;
                if let Some(mapping) = &p.source_bytes {
                    let first = mapping.partition_point(|(r, _)| r.end <= start);
                    let end = mapping.partition_point(|(r, _)| r.start < last.end);
                    if first >= end {
                        continue;
                    }
                    let (display_a, raw_a) = &mapping[first];
                    let (display_b, raw_b) = &mapping[end - 1];
                    anchor.byte = raw_a.start
                        + if display_a.len() == raw_a.len() {
                            start.saturating_sub(display_a.start)
                        } else {
                            0
                        };
                    source_end = raw_b.end
                        - if display_b.len() == raw_b.len() {
                            display_b.end.saturating_sub(last.end)
                        } else {
                            0
                        };
                }
                if p.source_bytes.is_none()
                    && let Some(ranges) = self.visible.get(&anchor.block)
                {
                    let i = ranges.partition_point(|r| r.end <= anchor.byte);
                    if !ranges.get(i).is_some_and(|r| {
                        r.start <= anchor.byte && last.end - p.offsets[part] <= r.end
                    }) {
                        continue;
                    }
                }
                hits.push(SearchMatch {
                    anchor,
                    paragraph,
                    bytes: start..last.end,
                    source_end,
                });
                if hits.len() == 5000 {
                    return hits;
                }
            }
        }
        hits
    }

    pub fn excerpt(&self, hit: &SearchMatch) -> String {
        self.paragraphs[hit.paragraph].text[hit.bytes.start..]
            .chars()
            .take(120)
            .collect()
    }

    /// Surround the selected occurrence with visible text from its paragraph and,
    /// for short paragraphs, the adjoining ones. Keep the match's original case.
    pub fn context(&self, hit: &SearchMatch, width: usize) -> [String; 3] {
        let paragraph = &self.paragraphs[hit.paragraph];
        let text = &paragraph.text;
        let visible = self
            .visible
            .get(&hit.anchor.block)
            .filter(|_| paragraph.source_bytes.is_none());
        let block_offset = paragraph.offsets[hit.anchor.block - paragraph.start];
        let bounds = visible
            .and_then(|ranges| ranges.iter().find(|r| r.contains(&hit.anchor.byte)))
            .and_then(|r| {
                let bounds = block_offset + r.start..block_offset + r.end;
                text.get(bounds.clone()).map(|_| bounds)
            })
            .unwrap_or(0..text.len());
        let neighbour = |index: usize, before: bool| {
            let p = self.paragraphs.get(index)?;
            let Some(ranges) = self.visible.get(&p.start) else {
                return Some(p.text.as_str());
            };
            let range = if before {
                ranges.last()?
            } else {
                ranges.first()?
            };
            p.text.get(range.clone())
        };
        let mut left = text[bounds.start..hit.bytes.start].chars().rev();
        let mut right = text[hit.bytes.end..bounds.end].chars();
        let mut prefix: Vec<_> = left.by_ref().take(width / 2).collect();
        let mut suffix: String = right.by_ref().take(width * 2).collect();
        let before = width / 2;
        if prefix.len() < before
            && bounds.start == 0
            && let Some(prev) = hit
                .paragraph
                .checked_sub(1)
                .and_then(|i| neighbour(i, true))
            && !prev.is_empty()
        {
            prefix.push(' ');
            prefix.extend(prev.chars().rev().take(before - prefix.len()));
        } else if left.next().is_some() {
            prefix.push('…');
        }
        let used = suffix.chars().count();
        if used < width * 2
            && bounds.end == text.len()
            && let Some(next) = neighbour(hit.paragraph + 1, false)
            && !next.is_empty()
        {
            suffix.push(' ');
            suffix.extend(next.chars().take(width * 2 - used - 1));
        } else if right.next().is_some() {
            suffix.push('…');
        }
        [
            prefix.into_iter().rev().collect(),
            text[hit.bytes.clone()].to_string(),
            suffix,
        ]
        .map(|s| s.replace(['\n', '\r', '\t'], " "))
    }

    pub fn find(&self, query: &str) -> Vec<(Anchor, String)> {
        self.matches(query)
            .iter()
            .map(|hit| (hit.anchor, self.excerpt(hit)))
            .collect()
    }

    /// Map the part of this occurrence visible on a rendered line back to its UTF-8 bytes.
    pub fn visible_range(&self, hit: &SearchMatch, line: &PageLine) -> Option<Range<usize>> {
        let p = self.paragraphs.get(hit.paragraph)?;
        if !line.spans.is_empty() {
            // A phrase can cross visual spaces without source bytes, e.g.
            // a Markdown soft break, table padding or justified prose.
            return line
                .source_ranges(hit.anchor.block, hit.anchor.byte..hit.source_end)
                .reduce(|first, last| first.start..last.end);
        }
        let part = line.start.block.checked_sub(p.start)?;
        let from = p.offsets.get(part)?.checked_add(line.start.byte)?;
        let to = from.checked_add(line.text.len())?;
        let start = hit.bytes.start.max(from);
        let end = hit.bytes.end.min(to);
        if start < end && p.text.get(from..to) == Some(&line.text) {
            Some(start - from..end - from)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, LayoutMode};
    #[test]
    fn each_occurrence_keeps_its_utf8_offset_after_case_folding() {
        let text = "İ · Amber and AMBER";
        let d = Document {
            blocks: vec![Block {
                text: text.into(),
                heading: false,
            }],
            ..Default::default()
        };
        let hits = Pager::new(&d, 40, 10, LayoutMode::Single)
            .search_index(&d)
            .find("amber");
        assert_eq!(
            hits.iter().map(|(a, _)| a.byte).collect::<Vec<_>>(),
            vec![text.find("Amber").unwrap(), text.find("AMBER").unwrap()]
        );
    }
    #[test]
    fn any_word_matches_whole_words_in_source_order_and_deduplicates_query_terms() {
        let text = "İ берегу. Маяк у моря, берег и маяк.";
        let doc = Document {
            blocks: vec![Block {
                text: text.into(),
                heading: false,
            }],
            ..Default::default()
        };
        let index = Pager::new(&doc, 30, 10, LayoutMode::Single).search_index(&doc);
        assert!(index.matches("берег маяк").is_empty());
        let hits = index.matches_in("берег маяк МАЯК", SearchMode::AnyWord);
        assert_eq!(
            hits.iter()
                .map(|h| &text[h.bytes.clone()])
                .collect::<Vec<_>>(),
            ["Маяк", "берег", "маяк"]
        );
        assert!(index.matches_in("!?  ", SearchMode::AnyWord).is_empty());
    }
    #[test]
    fn context_shows_both_sides_including_short_neighbouring_paragraphs() {
        let doc = Document {
            blocks: ["Previous.", "İ маяк", "Following."]
                .map(|s| Block {
                    text: s.into(),
                    heading: false,
                })
                .into(),
            ..Default::default()
        };
        let mut index = Pager::new(&doc, 40, 10, LayoutMode::Single).search_index(&doc);
        let hit = index.matches("МАЯК").remove(0);
        assert_eq!(
            index.context(&hit, 40),
            ["Previous. İ ", "маяк", " Following."]
        );
        index.visible.insert(0, vec![]);
        index.visible.insert(2, vec![]);
        assert_eq!(index.context(&hit, 40), ["İ ", "маяк", ""]);
    }
    #[test]
    fn selected_phrase_highlights_both_wrapped_lines_after_case_expansion() {
        let doc = Document {
            blocks: vec![Block {
                text: "İ foo BÉTA amber end".into(),
                heading: false,
            }],
            ..Default::default()
        };
        let mut pager = Pager::new(&doc, 10, 10, LayoutMode::Single);
        let index = pager.search_index(&doc);
        let hit = &index.matches("béta AMBER")[0];
        for width in [10, 7, 26] {
            pager.relayout(&doc, width, 10, LayoutMode::Single);
            let pieces: Vec<_> = pager
                .lines(0)
                .iter()
                .filter_map(|line| {
                    index
                        .visible_range(hit, line)
                        .map(|range| &line.text[range])
                })
                .collect();
            assert_eq!(pieces.join(" "), "BÉTA amber");
        }
    }

    #[test]
    fn word_split_by_printed_line_finds_its_original_bookmark_address() {
        let doc = Document {
            blocks: (0..12)
                .flat_map(|_| {
                    [
                        "Женщина рассказала, что версия очень по-",
                        "хожа на другую известную версию.",
                    ]
                })
                .map(|s| Block {
                    text: s.into(),
                    heading: false,
                })
                .collect(),
            ..Default::default()
        };
        let index = |repair| {
            Pager::with_reflow(&doc, 100, 30, LayoutMode::Spread, repair).search_index(&doc)
        };
        let hits = index(true).find("ПОХОЖА на");
        assert_eq!(
            hits[0].0,
            Anchor {
                block: 0,
                byte: doc.blocks[0].text.find("по-").unwrap()
            }
        );
        assert!(hits[0].1.starts_with("похожа на"));
        assert_eq!(
            index(true).find("другую")[0].0,
            Anchor {
                block: 1,
                byte: doc.blocks[1].text.find("другую").unwrap()
            }
        );
        assert!(index(false).find("похожа").is_empty());
    }
}
