//! Annotations sync independently from reading progress and never block its input loop.
mod engine;
mod mapping;
#[cfg(test)]
mod tests;
use botui_bookorbit::{
    Session,
    annotations::{Annotation, New},
};
use botui_store::{LocalState, Note};
use engine::Remote;
use mapping::Mapper;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Context {
    pub session: Arc<Session>,
    pub account: String,
    pub book: u64,
    pub file: u64,
}
impl Context {
    fn scope(&self) -> String {
        format!("{}-{}-{}", self.account, self.book, self.file)
    }
}
/// Use the same notebook in the connected reader, offline downloads and library search.
/// An unrelated local copy retains its private, content-addressed notes.
pub fn store_for(path: &Path, context: Option<&Context>) -> std::io::Result<LocalState> {
    let store = LocalState::for_file(path)?;
    if let Some(context) = context {
        return Ok(store.with_note_owner(&context.account, context.file));
    }
    if let Some(copy) = crate::offline::Copy::open(path)? {
        let (account, file) = copy.note_owner();
        return Ok(store.with_note_owner(account, file));
    }
    Ok(store)
}
impl Remote for Context {
    fn list(&self) -> botui_bookorbit::Result<Vec<Annotation>> {
        self.session
            .with_token(|a, t| a.annotations(t, self.book, self.file))
    }
    fn create(&self, new: &New) -> botui_bookorbit::Result<Annotation> {
        self.session
            .with_token(|a, t| a.add_annotation(t, self.book, new))
    }
    fn edit(&self, id: u64, note: &str, color: &str) -> botui_bookorbit::Result<Annotation> {
        self.session
            .with_token(|a, t| a.edit_annotation(t, self.book, id, note, color))
    }
    fn delete(&self, id: u64) -> botui_bookorbit::Result<()> {
        self.session
            .with_token(|a, t| a.remove_annotation(t, self.book, id))
    }
}
type Job = JoinHandle<(Mapper, Result<engine::Report, String>)>;
pub struct Live {
    context: Context,
    path: PathBuf,
    mapper: Option<Mapper>,
    job: Option<Job>,
    next: Instant,
    remote_at: Instant,
    observed: Vec<Note>,
    status: Vec<String>,
    reasons: std::collections::BTreeMap<String, mapping::LocalOnly>,
}
impl Live {
    pub fn text(context: Context, path: &Path, doc: Arc<botui_core::Document>) -> Self {
        Self::new(context, path, Mapper::Text(doc, None))
    }
    pub fn pdf(context: Context, path: &Path) -> Self {
        Self::new(
            context,
            path,
            Mapper::Pdf {
                path: path.into(),
                pages: Default::default(),
            },
        )
    }
    fn new(context: Context, path: &Path, mapper: Mapper) -> Self {
        Self {
            context,
            path: path.into(),
            mapper: Some(mapper),
            job: None,
            next: Instant::now(),
            remote_at: Instant::now(),
            observed: vec![],
            status: vec!["BookOrbit annotations: connecting…".into()],
            reasons: Default::default(),
        }
    }
    pub fn timeout(&self) -> Duration {
        if self.job.is_some() {
            Duration::from_millis(150)
        } else {
            self.next.saturating_duration_since(Instant::now())
        }
    }
    fn collect(&mut self) -> bool {
        let Some(job) = self.job.take() else {
            return false;
        };
        match job.join() {
            Ok((mapper, result)) => {
                self.mapper = Some(mapper);
                self.status = match result {
                    Ok(mut report) => {
                        self.reasons = std::mem::take(&mut report.reasons);
                        report.lines()
                    }
                    Err(e) => vec![format!("Annotations pending locally: {e}")],
                };
            }
            Err(_) => {
                self.status =
                    vec!["Annotation worker interrupted; reopen this book to retry".into()]
            }
        }
        self.next = Instant::now() + Duration::from_secs(2);
        self.remote_at = Instant::now() + Duration::from_secs(15);
        true
    }
    pub fn tick_text(&mut self, pager: &botui_core::Pager) -> bool {
        if let Some(Mapper::Text(_, layout)) = self.mapper.as_mut() {
            *layout = Some(pager.quote_layout());
        }
        self.tick()
    }
    pub fn tick(&mut self) -> bool {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            return self.collect();
        }
        if self.job.is_some() || Instant::now() < self.next {
            return false;
        }
        self.next = Instant::now() + Duration::from_secs(2);
        let notes = store_for(&self.path, Some(&self.context)).and_then(|s| s.notes());
        match notes {
            Ok(notes) if notes != self.observed || Instant::now() >= self.remote_at => {
                self.observed = notes;
                self.start(false);
            }
            Err(e) => self.status = vec![format!("Cannot read annotations: {e}")],
            _ => (),
        }
        false
    }
    fn start(&mut self, retry: bool) {
        let Some(mut mapper) = self.mapper.take() else {
            return;
        };
        let context = self.context.clone();
        let path = self.path.clone();
        self.job = Some(thread::spawn(move || {
            let result = (|| -> botui_bookorbit::Result<engine::Report> {
                let store = store_for(&path, Some(&context))?;
                engine::sync(
                    &store,
                    &context.scope(),
                    context.file,
                    &mut mapper,
                    &context,
                    retry,
                )
            })()
            .map_err(|e| e.to_string());
            (mapper, result)
        }));
    }
    pub fn review(&mut self, term: &mut crate::AppTerminal) -> std::io::Result<Option<Note>> {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            self.collect();
        }
        let store = store_for(&self.path, Some(&self.context))?;
        let (synced, outstanding) = engine::review(&store, &self.context.scope(), &self.reasons)
            .map_err(std::io::Error::other)?;
        let mut labels = self.status.clone();
        if labels.is_empty() && outstanding.is_empty() && self.job.is_none() {
            labels.push("BookOrbit annotations synchronized".into());
        }
        let total = synced + outstanding.len();
        labels.insert(
            0,
            format!("In sync: {synced} of {total} · On this device: {total}"),
        );
        if self.job.is_some() {
            labels.push("Checking BookOrbit…".into());
        }
        let first = labels.len();
        for (kind, note) in &outstanding {
            let text = if note.body.is_empty() {
                &note.quote
            } else {
                &note.body
            };
            let text: String = text
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .take(100)
                .collect();
            labels.push(format!("Go · {kind} · {text}"));
        }
        let retry = labels.len();
        labels.push("Sync now / retry unconfirmed uploads".into());
        labels.push("Close".into());
        let choice = crate::prompt::choose(term, "BookOrbit annotations", &labels, retry + 1)?;
        if let Some(i) = choice.filter(|i| (first..retry).contains(i)) {
            let id = &outstanding[i - first].1.id;
            return Ok(store.notes()?.into_iter().find(|note| &note.id == id));
        }
        if choice == Some(retry) {
            // An explicit retry can resend a missing POST; always reconcile its journal first.
            if self.job.is_some() {
                self.collect();
            }
            self.start(true);
        }
        Ok(None)
    }
    pub fn finish(&mut self, notices: &mut Vec<String>) {
        if self.job.is_some() {
            self.collect();
        }
        if store_for(&self.path, Some(&self.context))
            .and_then(|s| s.notes())
            .is_ok_and(|n| n != self.observed)
        {
            self.start(false);
            self.collect();
        }
        if !self.status.is_empty() {
            notices.push(self.status.join(" · "));
        }
    }
}
