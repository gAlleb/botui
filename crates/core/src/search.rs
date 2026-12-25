//! Search the same logical paragraphs the reader displays, even across print-line breaks.
use super::{Anchor, Document, PageLine, Pager, printed};
use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
};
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
}

fn merge_ranges(text: &str, ranges: &mut Vec<Range<usize>>) {
    ranges.sort_unstable_by_key(|r| r.start);
    ranges.dedup_by(|next, prev| {
        if next.start <= prev.end || text[prev.end..next.start].trim().is_empty() {
            prev.end = prev.end.max(next.end);
            true
        } else {
            false
        }
    });
}

impl Pager {
    /// Only partially and fully hidden blocks need a projection. Use the
    /// active layout since a media query can change visibility on resize.
    pub(crate) fn visible_ranges(
        &self,
        doc: &Document,
        blocks: Range<usize>,
    ) -> BTreeMap<usize, Vec<Range<usize>>> {
        let mut visible = BTreeMap::<usize, Vec<Range<usize>>>::new();
        if doc.markdown.is_some() {
            return visible;
        }
        let chapters = || {
            doc.styled
                .range(..blocks.end)
                .rev()
                .take_while(|(_, c)| c.end > blocks.start)
        };
        for (&start, chapter) in chapters() {
            if chapter.preserve_structure || !self.book.printed[start..chapter.end].contains(&true)
            {
                for block in start.max(blocks.start)..chapter.end.min(blocks.end) {
                    visible.insert(block, Vec::new());
                }
            }
        }
        if visible.is_empty() {
            return visible;
        }
        let first = self
            .source_lines
            .partition_point(|(at, _)| at.block < blocks.start);
        let last = self
            .source_lines
            .partition_point(|(at, _)| at.block < blocks.end);
        let mut previous = None;
        for &(_, row) in &self.source_lines[first..last] {
            if previous == Some(row) {
                continue;
            }
            previous = Some(row);
            for span in &self.lines[row].spans {
                if let Some(at) = span.source
                    && let Some(ranges) = visible.get_mut(&at.block)
                {
                    ranges.push(at.byte..span.source_end);
                }
            }
        }
        visible.retain(|&block, ranges| {
            let text = &doc.blocks[block].text;
            merge_ranges(text, ranges);
            ranges.len() != 1 || ranges[0] != (0..text.len())
        });
        // A line break can suppress a space adjacent to a hidden span.
        // Restore only the source node that contributed visible ink, never
        // arbitrary text between two adjacent runs. This also keeps source
        // syntax belonging to visible TeX expressions intact on copy.
        if visible.values().any(|ranges| !ranges.is_empty()) {
            for (_, chapter) in chapters() {
                for node in chapter.text_sources() {
                    let block = node.start.block;
                    let Some(ranges) = visible.get_mut(&block) else {
                        continue;
                    };
                    let i = ranges.partition_point(|r| r.end <= node.start.byte);
                    if let Some(r) = ranges.get_mut(i).filter(|r| r.start < node.end) {
                        r.start = r.start.min(node.start.byte);
                        r.end = r.end.max(node.end.min(doc.blocks[block].text.len()));
                    }
                }
            }
            for (&block, ranges) in &mut visible {
                merge_ranges(&doc.blocks[block].text, ranges);
            }
        }
        visible
    }

    pub fn search_index(&self, doc: &Document) -> SearchIndex {
        if let Some(md) = &doc.markdown
            && !md.show_source
        {
            return SearchIndex {
                paragraphs: vec![Paragraph {
                    start: 0,
                    offsets: vec![0],
                    folded: md.text.to_lowercase(),
                    text: md.text.clone(),
                    source_bytes: Some(md.mapping.clone()),
                }],
            };
        }
        let visible = self.visible_ranges(doc, 0..doc.blocks.len());
        let mut rows = vec![];
        let mut start = 0;
        while start < doc.blocks.len() {
            let end = self.book.paragraph_end(doc, start);
            let (text, offsets, source_bytes) = if let Some(ranges) = visible.get(&start) {
                let mut text = String::new();
                let mut mapping = Vec::new();
                for range in ranges {
                    let offset = text.len();
                    text.push_str(&doc.blocks[start].text[range.clone()]);
                    mapping.push((offset..text.len(), range.clone()));
                }
                (text, vec![0], Some(mapping))
            } else {
                let (text, offsets) = printed::join(&doc.blocks[start..=end]);
                (text, offsets, None)
            };
            rows.push(Paragraph {
                start,
                offsets,
                folded: text.to_lowercase(),
                text,
                source_bytes,
            });
            start = end + 1;
        }
        SearchIndex { paragraphs: rows }
    }
}
/// Source offsets in a logical paragraph are stable when the reader changes its width.
#[derive(Clone, Debug)]
pub struct SearchMatch {
    pub anchor: Anchor,
    paragraph: usize,
    bytes: Range<usize>,
    source_end: Anchor,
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
                let source = printed::source_range(p.start, &p.offsets, start..last.end);
                let mut anchor = source.start;
                let mut source_end = source.end;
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
                    source_end.byte = raw_b.end
                        - if display_b.len() == raw_b.len() {
                            display_b.end.saturating_sub(last.end)
                        } else {
                            0
                        };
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
        let mut left = text[..hit.bytes.start].chars().rev();
        let mut right = text[hit.bytes.end..].chars();
        let mut prefix: Vec<_> = left.by_ref().take(width / 2).collect();
        let mut suffix: String = right.by_ref().take(width * 2).collect();
        let before = width / 2;
        if prefix.len() < before
            && let Some(prev) = hit
                .paragraph
                .checked_sub(1)
                .and_then(|i| self.paragraphs.get(i))
                .map(|p| p.text.as_str())
            && !prev.is_empty()
        {
            prefix.push(' ');
            prefix.extend(prev.chars().rev().take(before - prefix.len()));
        } else if left.next().is_some() {
            prefix.push('…');
        }
        let used = suffix.chars().count();
        if used < width * 2
            && let Some(next) = self
                .paragraphs
                .get(hit.paragraph + 1)
                .map(|p| p.text.as_str())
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
            return (hit.anchor.block..=hit.source_end.block)
                .flat_map(|block| {
                    let start = if block == hit.anchor.block {
                        hit.anchor.byte
                    } else {
                        0
                    };
                    let end = if block == hit.source_end.block {
                        hit.source_end.byte
                    } else {
                        usize::MAX
                    };
                    line.source_ranges(block, start..end)
                })
                .reduce(|first, last| first.start.min(last.start)..first.end.max(last.end));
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
        index.paragraphs[0].text.clear();
        index.paragraphs[2].text.clear();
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
        let mut doc = doc;
        doc.fixed_breaks.insert(1);
        let pager = Pager::with_reflow(&doc, 100, 30, LayoutMode::Single, true);
        let first = &pager.search_index(&doc).matches("похожа")[0];
        assert_eq!(first.anchor.block, 2);
    }
}
