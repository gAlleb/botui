use crate::{
    AppTerminal, prompt,
    shelf::background::{Ticket, Worker},
};
use botui_fixed::{PageMatch, TextLayer, text::PageText};
use botui_formats::FileKind;
use std::{
    io,
    path::Path,
    sync::{Arc, mpsc::TryRecvError},
};

type Reply = io::Result<(Arc<TextLayer>, String, Vec<PageMatch>)>;

#[derive(Clone, Copy)]
enum Pick {
    Initial {
        at: (u32, usize),
        forward: bool,
    },
    Step {
        current: u32,
        origin: Option<(u32, usize)>,
        forward: bool,
    },
    Result {
        page: u32,
        ordinal: usize,
    },
}

struct Loading {
    page: u32,
    pick: Pick,
    ticket: Ticket<Option<Arc<PageText>>>,
}

#[derive(Default)]
pub(super) struct Search {
    worker: Option<Worker>,
    loading: Option<Loading>,
    prepared: Option<(u32, Option<Arc<PageText>>)>,
    queued: std::collections::VecDeque<bool>,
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
        self.loading = None;
        self.queued.clear();
        self.prepared = None;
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
        self.job.is_some() || self.loading.is_some() || !self.queued.is_empty()
    }
    pub fn poll(
        &mut self,
        current: u32,
        origin: Option<(u32, usize)>,
        forward: bool,
    ) -> Option<io::Result<Option<u32>>> {
        let pick = if let Some(loading) = &self.loading {
            let shown = match loading.ticket.receiver.try_recv() {
                Ok(page) => page,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.loading = None;
                    return Some(Err(io::Error::other("Search interrupted")));
                }
            };
            let pick = loading.pick;
            self.prepared = Some((loading.page, shown));
            self.loading = None;
            pick
        } else if let Some(job) = &self.job {
            let response = match job.receiver.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => Err(io::Error::other("Search interrupted")),
            };
            self.job = None;
            let (layer, query, hits) = match response {
                Ok(result) => result,
                Err(e) => return Some(Err(e)),
            };
            self.layer = Some(layer);
            self.searched = query;
            self.hits = hits;
            self.selected = None;
            let at = origin.unwrap_or((current, if forward { 0 } else { usize::MAX }));
            Pick::Initial { at, forward }
        } else {
            Pick::Step {
                current,
                origin,
                forward: self.queued.pop_front()?,
            }
        };
        let page = self.pick(pick);
        self.loading.is_none().then_some(Ok(page))
    }
    pub fn step(
        &mut self,
        current: u32,
        origin: Option<(u32, usize)>,
        forward: bool,
    ) -> Option<u32> {
        if self.busy() {
            self.queued.push_back(forward);
            return None;
        }
        self.pick(Pick::Step {
            current,
            origin,
            forward,
        })
    }
    fn index(&self, pick: Pick) -> Option<usize> {
        let count = self.hits.len();
        if count == 0 {
            return None;
        }
        Some(match pick {
            Pick::Initial { at, forward } => {
                if forward {
                    self.hits.partition_point(|h| (h.page, h.bytes.start) < at) % count
                } else {
                    (self.hits.partition_point(|h| (h.page, h.bytes.start) <= at) + count - 1)
                        % count
                }
            }
            Pick::Step {
                current,
                origin,
                forward,
            } => {
                if let Some(at) = origin {
                    if forward {
                        self.hits.partition_point(|h| (h.page, h.bytes.start) <= at) % count
                    } else {
                        (self.hits.partition_point(|h| (h.page, h.bytes.start) < at) + count - 1)
                            % count
                    }
                } else if let Some(i) = self.selected.filter(|i| self.hits[*i].page == current) {
                    (i + if forward { 1 } else { count - 1 }) % count
                } else if forward {
                    self.hits.partition_point(|h| h.page < current) % count
                } else {
                    (self.hits.partition_point(|h| h.page <= current) + count - 1) % count
                }
            }
            Pick::Result { page, ordinal } => {
                let first = self.hits.partition_point(|h| h.page < page);
                let end = self.hits.partition_point(|h| h.page <= page);
                if first < end {
                    first + ordinal.min(end - first - 1)
                } else {
                    first % count
                }
            }
        })
    }
    // A pick may first need the origin's exact byte offsets, then the
    // destination's. Resume the same decision when each page becomes ready.
    fn pick(&mut self, pick: Pick) -> Option<u32> {
        if let Pick::Initial { at: (page, _), .. }
        | Pick::Step {
            origin: Some((page, _)),
            ..
        } = pick
        {
            let first = self.hits.partition_point(|h| h.page < page);
            if self
                .hits
                .get(first)
                .is_some_and(|h| h.page == page && !h.exact)
            {
                self.prepare(page, pick)?;
                self.refine(page);
            }
        }
        loop {
            let i = self.index(pick)?;
            let page = self.hits[i].page;
            self.prepare(page, pick)?;
            if self.hits[i].exact {
                self.selected = Some(i);
                return Some(page);
            }
            self.refine(page);
        }
    }
    fn prepare(&mut self, page: u32, pick: Pick) -> Option<()> {
        if self.prepared.as_ref().is_some_and(|(n, _)| *n == page) {
            return Some(());
        }
        let Some(layer) = &self.layer else {
            return Some(());
        };
        if let Some(shown) = layer.cached_page(page) {
            self.prepared = Some((page, shown));
            return Some(());
        }
        let layer = layer.clone();
        let worker = self.worker.get_or_insert_with(Worker::new);
        self.loading = Some(Loading {
            page,
            pick,
            ticket: worker.start(move |cancel| layer.load_page(page, cancel)),
        });
        None
    }
    fn refine(&mut self, page: u32) {
        let Some(layer) = &self.layer else { return };
        let first = self.hits.partition_point(|h| h.page < page);
        let end = self.hits.partition_point(|h| h.page <= page);
        let shown = self.prepared.as_ref().and_then(|(_, p)| p.as_deref());
        let exact = layer.refine_loaded(page, &self.searched, shown);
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
        let (page, shown) = self.prepared.as_ref()?;
        debug_assert_eq!(*page, hit.page);
        text.show_search(hit, shown.as_deref()?)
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
        self.loading = None;
        self.queued.clear();
        Ok(self.pick(Pick::Result { page, ordinal }))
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
    fn a_repeated_next_key_waits_for_the_pending_destination() {
        let worker = Worker::new();
        let mut search = Search {
            hits: [1, 2, 3]
                .map(|page| PageMatch {
                    page,
                    bytes: 0..4,
                    excerpt: "fire".into(),
                    exact: true,
                })
                .into(),
            selected: Some(0),
            loading: Some(Loading {
                page: 2,
                pick: Pick::Step {
                    current: 1,
                    origin: None,
                    forward: true,
                },
                ticket: worker.start(|_| None),
            }),
            ..Default::default()
        };
        assert_eq!(search.step(1, None, true), None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while search.poll(1, None, true).is_none() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(search.selected, Some(1));
        assert_eq!(search.poll(2, None, true).unwrap().unwrap(), Some(3));
        assert!(!search.busy());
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
