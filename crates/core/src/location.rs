//! Bidirectional correspondence between normalized UTF-8 and a Foliate text node's UTF-16 offsets.
use super::{Anchor, Document, TextRange};
use std::{collections::BTreeMap, sync::Arc};
#[derive(Clone, Debug)]
pub struct Run {
    pub byte: usize,
    pub end: usize,
    pub utf16: usize,
    pub path: Arc<str>,
}
#[derive(Default, Clone, Debug)]
pub struct Locations(pub BTreeMap<usize, Vec<Run>>);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeCfiError {
    NoExactLocation,
    MultipleDocuments,
}
impl Document {
    /// A CFI range shares its DOM prefix; offsets are UTF-16, not UTF-8.
    pub fn range_cfi(&self, range: TextRange) -> Option<String> {
        self.try_range_cfi(range).ok()
    }

    pub fn try_range_cfi(&self, range: TextRange) -> Result<String, RangeCfiError> {
        use RangeCfiError::*;
        if range.start >= range.end {
            return Err(NoExactLocation);
        }
        let a = self.cfi(range.start).ok_or(NoExactLocation)?;
        let b = self.cfi_at(range.end, true).ok_or(NoExactLocation)?;
        fn inner(cfi: &str) -> Option<&str> {
            cfi.strip_prefix("epubcfi(")?.strip_suffix(')')
        }
        let a = inner(&a).ok_or(NoExactLocation)?;
        let b = inner(&b).ok_or(NoExactLocation)?;
        if a.split_once('!').ok_or(NoExactLocation)?.0
            != b.split_once('!').ok_or(NoExactLocation)?.0
        {
            return Err(MultipleDocuments);
        }
        let common = a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
        let split = a.as_bytes()[..common]
            .iter()
            .rposition(|&byte| byte == b'/')
            .ok_or(NoExactLocation)?;
        Ok(format!(
            "epubcfi({},{},{})",
            &a[..split],
            &a[split..],
            &b[split..]
        ))
    }
    pub fn resolve_range_cfi(&self, cfi: &str) -> Option<TextRange> {
        let value = cfi.strip_prefix("epubcfi(")?.strip_suffix(')')?;
        if value.len() > 8192 {
            return None;
        }
        let mut parts = vec![String::new()];
        let (mut bracket, mut escaped) = (false, false);
        for c in value.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '^' if bracket => escaped = true,
                '[' if !bracket => bracket = true,
                ']' if bracket => bracket = false,
                _ if bracket => (),
                ',' => parts.push(String::new()),
                _ => parts.last_mut()?.push(c),
            }
        }
        if bracket || escaped || parts.len() != 3 {
            return None;
        }
        let start = self.resolve_cfi(&format!("epubcfi({}{})", parts[0], parts[1]))?;
        let end = self.resolve_cfi(&format!("epubcfi({}{})", parts[0], parts[2]))?;
        (start < end).then_some(TextRange { start, end })
    }
    /// A fraction of the logical text, independent of the terminal dimensions.
    pub fn text_percentage(&self, a: Anchor) -> f64 {
        let total: usize = self.blocks.iter().map(|b| b.text.len()).sum();
        let before: usize = self.blocks.iter().take(a.block).map(|b| b.text.len()).sum();
        let inside = self
            .blocks
            .get(a.block)
            .map_or(0, |b| a.byte.min(b.text.len()));
        100.0 * (before + inside) as f64 / total.max(1) as f64
    }
    pub fn cfi(&self, a: Anchor) -> Option<String> {
        self.cfi_at(a, false)
    }

    fn cfi_at(&self, a: Anchor, exclusive_end: bool) -> Option<String> {
        let runs = self.locations.0.get(&a.block)?;
        let text = &self.blocks.get(a.block)?.text;
        // A collapsed space between inline nodes has no run. An exclusive
        // endpoint just before that space belongs to the preceding node.
        let i = runs.partition_point(|r| r.end < a.byte || (!exclusive_end && r.end == a.byte));
        let r = runs.get(i).or_else(|| runs.last())?;
        let pos = a.byte;
        if pos < r.byte || pos > r.end {
            return None;
        }
        let offset = r.utf16 + text.get(r.byte..pos)?.encode_utf16().count();
        Some(format!("epubcfi({}:{offset})", r.path))
    }
    pub fn resolve_cfi(&self, cfi: &str) -> Option<Anchor> {
        let value = cfi.strip_prefix("epubcfi(")?.strip_suffix(')')?;
        if value.len() > 8192 {
            return None;
        }
        let mut s = String::new();
        let mut assertion = false;
        let mut escaped = false;
        for c in value.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '^' if assertion => escaped = true,
                '[' if !assertion => assertion = true,
                ']' if assertion => assertion = false,
                _ if assertion => (),
                ',' | '~' | '@' => return None,
                _ => s.push(c),
            }
        }
        if assertion || escaped {
            return None;
        }
        let (path, offset) = s
            .split_once(';')
            .map_or(s.as_str(), |(p, _)| p)
            .rsplit_once(':')?;
        let offset: usize = offset.parse().ok()?;
        for (&block, runs) in &self.locations.0 {
            for r in runs.iter().filter(|r| &*r.path == path) {
                if offset < r.utf16 {
                    // Whitespace collapsed by the text reader, in this same DOM text node.
                    return Some(Anchor {
                        block,
                        byte: r.byte,
                    });
                }
                let mut units = offset - r.utf16;
                let text = &self.blocks[block].text[r.byte..r.end];
                for (i, c) in text.char_indices() {
                    if units == 0 {
                        return Some(Anchor {
                            block,
                            byte: r.byte + i,
                        });
                    }
                    if units < c.len_utf16() {
                        return None;
                    }
                    units -= c.len_utf16();
                }
                if units == 0 {
                    return Some(Anchor { block, byte: r.end });
                }
            }
        }
        None
    }
}

impl Document {
    /// A browser may place its caret in whitespace at a visual line break.
    /// Resume on the following printed character, including across a paragraph break.
    pub fn reading_anchor(&self, cfi: &str) -> Option<Anchor> {
        let at = self.bookmark_anchor(cfi)?;
        let tail = self.blocks.get(at.block)?.text.get(at.byte..)?;
        if let Some(i) = tail.find(|c: char| !c.is_whitespace()) {
            return Some(Anchor {
                block: at.block,
                byte: at.byte + i,
            });
        }
        Some(
            self.blocks
                .iter()
                .enumerate()
                .skip(at.block + 1)
                .find_map(|(block, b)| {
                    b.text
                        .find(|c: char| !c.is_whitespace())
                        .map(|byte| Anchor { block, byte })
                })
                .unwrap_or(at),
        )
    }

    /// Foliate also emits range CFIs for dog-ears. Navigate to the start of
    /// the range. Escaped commas inside an assertion do not delimit a range.
    pub fn bookmark_anchor(&self, cfi: &str) -> Option<Anchor> {
        if let Some(place) = self.resolve_cfi(cfi) {
            return Some(place);
        }
        let value = cfi.strip_prefix("epubcfi(")?.strip_suffix(')')?;
        if value.len() > 8192 {
            return None;
        }
        let mut clean = String::new();
        let mut escaped = false;
        let mut bracket = false;
        for c in value.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '^' if bracket => escaped = true,
                '[' if !bracket => bracket = true,
                ']' if bracket => bracket = false,
                _ if bracket => (),
                _ => clean.push(c),
            }
        }
        if bracket || escaped {
            return None;
        }
        let parts: Vec<_> = clean.split(',').collect();
        let path = match parts.as_slice() {
            [point] => point.to_string(),
            [common, first, _] => format!("{common}{first}"),
            _ => return None,
        };
        if path.contains(':') {
            return self.resolve_cfi(&format!("epubcfi({path})"));
        }
        // An element dog-ear targets the first mapped text inside that exact element.
        let last = path.rsplit('/').next()?.parse::<u32>().ok()?;
        if !last.is_multiple_of(2) {
            return self.resolve_cfi(&format!("epubcfi({path}:0)"));
        }
        let prefix = format!("{path}/");
        self.locations.0.iter().find_map(|(&block, runs)| {
            runs.iter()
                .find(|r| r.path.starts_with(&prefix))
                .map(|r| Anchor {
                    block,
                    byte: r.byte,
                })
        })
    }
}

#[cfg(test)]
mod range_tests {
    use super::*;
    #[test]
    fn cfi_ranges_round_trip_utf16_nested_nodes_and_escaped_assertions() {
        let mut doc = Document {
            blocks: vec![
                super::super::Block {
                    text: "a😀bc".into(),
                    heading: false,
                },
                super::super::Block {
                    text: "def".into(),
                    heading: false,
                },
            ],
            ..Default::default()
        };
        doc.locations.0.insert(
            0,
            vec![Run {
                byte: 0,
                end: 7,
                utf16: 0,
                path: "/6/2!/4/2/1".into(),
            }],
        );
        doc.locations.0.insert(
            1,
            vec![Run {
                byte: 0,
                end: 3,
                utf16: 0,
                path: "/6/2!/4/4/1".into(),
            }],
        );
        let range = TextRange::new(Anchor { block: 0, byte: 1 }, Anchor { block: 1, byte: 2 });
        let cfi = doc.range_cfi(range).unwrap();
        assert_eq!(doc.resolve_range_cfi(&cfi), Some(range));
        assert_eq!(
            doc.resolve_range_cfi("epubcfi(/6/2[escaped^,title]!/4,/2/1:1,/4/1:2)"),
            Some(range)
        );
        assert!(
            doc.resolve_range_cfi("epubcfi(/6/2!/4,/2/1:2,/4/1:2)")
                .is_none()
        ); // half a surrogate
        doc.locations.0.get_mut(&1).unwrap()[0].path = "/6/4!/4/4/1".into();
        assert!(doc.range_cfi(range).is_none());
    }
}
