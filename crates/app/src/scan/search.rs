use crate::{
    AppTerminal, prompt,
    shelf::background::{Ticket, Worker},
};
use botui_fixed::{PageMatch, TextLayer};
use botui_formats::FileKind;
use std::{
    io,
    path::Path,
    sync::{Arc, mpsc::TryRecvError},
};

type Reply = io::Result<(Arc<TextLayer>, String, Vec<PageMatch>)>;

#[derive(Default)]
pub(super) struct Search {
    layer: Option<Arc<TextLayer>>,
    job: Option<Ticket<Reply>>,
    hits: Vec<PageMatch>,
    pub query: String,
    /// The query of `hits`, which a new search may not have replaced yet.
    searched: String,
    selected: Option<usize>,
}

impl Search {
    pub fn start(&mut self, worker: &Worker, path: &Path, kind: FileKind, query: String) {
        self.query = query.clone();
        self.hits.clear();
        self.selected = None;
        let layer = self.layer.clone();
        let path = path.to_owned();
        self.job = Some(worker.start(move |cancel| {
            let layer = match layer {
                Some(layer) => layer,
                None => Arc::new(botui_fixed::text_layer(&path, kind, cancel)?),
            };
            let hits = layer.find(&query, cancel);
            Ok((layer, query, hits))
        }));
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn poll(
        &mut self,
        current: u32,
        origin: Option<(u32, usize)>,
        forward: bool,
    ) -> Option<io::Result<Option<u32>>> {
        let response = match self.job.as_ref()?.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("Search interrupted")),
        };
        self.job = None;
        Some(response.map(|(layer, query, hits)| {
            self.layer = Some(layer);
            self.searched = query;
            self.hits = hits;
            self.selected = None;
            let at = origin.unwrap_or((current, if forward { 0 } else { usize::MAX }));
            self.refine(at.0);
            self.pick(|s| {
                let count = s.hits.len();
                (count > 0).then(|| {
                    if forward {
                        s.hits.partition_point(|h| (h.page, h.bytes.start) < at) % count
                    } else {
                        (s.hits.partition_point(|h| (h.page, h.bytes.start) <= at) + count - 1)
                            % count
                    }
                })
            })
        }))
    }
    pub fn step(
        &mut self,
        current: u32,
        origin: Option<(u32, usize)>,
        forward: bool,
    ) -> Option<u32> {
        if let Some((page, _)) = origin {
            self.refine(page);
        }
        self.pick(|s| {
            let count = s.hits.len();
            if count == 0 {
                return None;
            }
            Some(if let Some(at) = origin {
                if forward {
                    s.hits.partition_point(|h| (h.page, h.bytes.start) <= at) % count
                } else {
                    (s.hits.partition_point(|h| (h.page, h.bytes.start) < at) + count - 1) % count
                }
            } else if let Some(i) = s.selected.filter(|i| s.hits[*i].page == current) {
                (i + if forward { 1 } else { count - 1 }) % count
            } else if forward {
                s.hits.partition_point(|h| h.page < current) % count
            } else {
                (s.hits.partition_point(|h| h.page <= current) + count - 1) % count
            })
        })
    }
    /// Select a match whose bytes address the page text shown on screen. A
    /// plain-text match is replaced by its page's exact matches, then chosen again.
    fn pick(&mut self, choose: impl Fn(&Self) -> Option<usize>) -> Option<u32> {
        loop {
            let i = choose(self)?;
            if self.hits[i].exact {
                self.selected = Some(i);
                return Some(self.hits[i].page);
            }
            self.refine(self.hits[i].page);
        }
    }
    fn refine(&mut self, page: u32) {
        let Some(layer) = &self.layer else {
            return;
        };
        let first = self.hits.partition_point(|h| h.page < page);
        let end = self.hits.partition_point(|h| h.page <= page);
        if self.hits[first..end].iter().all(|h| h.exact) {
            return;
        }
        let exact = layer.refine(page, &self.searched);
        let count = exact.len();
        self.hits.splice(first..end, exact);
        self.selected = match self.selected {
            Some(i) if i >= end => Some(i - (end - first) + count),
            Some(i) if i >= first => (count > 0).then(|| first + (i - first).min(count - 1)),
            selected => selected,
        };
    }
    pub fn reveal(&self, text: &mut super::text::Text) -> Option<botui_store::PdfRegion> {
        let hit = self.hits.get(self.selected?)?;
        let page = self.layer.as_ref()?.page(hit.page)?;
        text.show_search(hit, &page)
    }
    pub fn status(&self) -> String {
        if self.hits.is_empty() {
            "No matches in the embedded text".into()
        } else {
            format!(
                "Match {} / {} · n/F3 next · N/F4 previous · F5 results",
                self.selected.map_or(0, |i| i + 1),
                self.hits.len()
            )
        }
    }
    pub fn choose(&mut self, term: &mut AppTerminal, current: u32) -> io::Result<Option<u32>> {
        let labels: Vec<_> = self
            .hits
            .iter()
            .map(|h| format!(" Page {}  {}", h.page, h.excerpt))
            .collect();
        let selected = self
            .selected
            .unwrap_or_else(|| self.hits.partition_point(|hit| hit.page < current));
        let Some(picked) = prompt::choose(term, "Search results", &labels, selected)? else {
            return Ok(None);
        };
        // Keep the chosen occurrence of its page once that page is refined.
        let page = self.hits[picked].page;
        let ordinal = picked - self.hits.partition_point(|h| h.page < page);
        Ok(self.pick(|s| {
            let first = s.hits.partition_point(|h| h.page < page);
            let end = s.hits.partition_point(|h| h.page <= page);
            if first < end {
                Some(first + ordinal.min(end - first - 1))
            } else {
                (!s.hits.is_empty()).then(|| first % s.hits.len())
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_visits_each_occurrence_wraps_and_follows_a_moved_cursor() {
        let mut search = Search {
            hits: [(1, 4), (1, 24), (1, 48), (3, 12)]
                .into_iter()
                .map(|(page, byte)| PageMatch {
                    page,
                    bytes: byte..byte + 4,
                    excerpt: String::new(),
                    exact: true,
                })
                .collect(),
            selected: Some(0),
            ..Default::default()
        };
        for (page, index) in [(1, 1), (1, 2), (3, 3), (1, 0)] {
            let current = search.hits[search.selected.unwrap()].page;
            assert_eq!(search.step(current, None, true), Some(page));
            assert_eq!(search.selected, Some(index));
        }
        assert_eq!(search.step(1, None, false), Some(3));
        assert_eq!(search.selected, Some(3));
        assert_eq!(search.step(1, Some((1, 30)), true), Some(1));
        assert_eq!(search.selected, Some(2));
        assert_eq!(search.step(1, Some((1, 30)), false), Some(1));
        assert_eq!(search.selected, Some(1));
        assert!(!search.status().contains("N next"));
    }

    #[test]
    fn plain_matches_are_refined_before_the_page_is_shown() {
        use botui_fixed::text::PageText;
        let shown = |text: &str| PageText {
            text: text.into(),
            ..Default::default()
        };
        // Plain text of page 2 reports three matches; its shown text has one.
        let layer = TextLayer::from_pages(
            vec!["fire".into(), "fire fire fire".into(), "fire".into()],
            [(2, shown("x fire")), (3, shown("fire"))],
        );
        let provisional = |page, byte| PageMatch {
            page,
            bytes: byte..byte + 4,
            excerpt: String::new(),
            exact: false,
        };
        let mut search = Search {
            layer: Some(Arc::new(layer)),
            searched: "fire".into(),
            hits: vec![
                provisional(1, 0),
                provisional(2, 0),
                provisional(2, 5),
                provisional(2, 10),
                provisional(3, 0),
            ],
            ..Default::default()
        };
        assert_eq!(search.step(1, Some((1, 0)), true), Some(2));
        assert_eq!(search.hits.len(), 3);
        let selected = &search.hits[search.selected.unwrap()];
        assert_eq!((selected.page, selected.bytes.clone()), (2, 2..6));
        assert!(selected.exact);
        assert_eq!(search.step(2, None, true), Some(3));
        assert_eq!(search.selected, Some(2));
        // Wrapping refines the first page from its plain-text fallback.
        assert_eq!(search.step(3, None, true), Some(1));
        assert!(search.hits.iter().all(|h| h.exact));
        assert_eq!(
            search.status(),
            "Match 1 / 3 · n/F3 next · N/F4 previous · F5 results"
        );
    }
}
