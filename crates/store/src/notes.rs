use super::LocalState;
use botui_core::{Anchor, TextRange};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};
use tempfile::NamedTempFile;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Note {
    block: usize,
    byte: usize,
    pub body: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    end: Option<(usize, usize)>,
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    pub color: Option<HighlightColor>,
    #[serde(default)]
    pub updated: u64,
    /// PDF word rectangles in unrotated, normalized page coordinates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pdf_regions: Vec<PdfRegion>,
}
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct PdfRegion {
    /// Physical page, starting at one.
    pub page: u32,
    pub bounds: [f32; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightColor {
    Yellow,
    Green,
    Blue,
    Pink,
    Purple,
    Orange,
    Red,
    Olive,
    Cyan,
    Gray,
    Rgb([u8; 3]),
}
impl HighlightColor {
    pub const ALL: [Self; 10] = [
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Pink,
        Self::Purple,
        Self::Orange,
        Self::Red,
        Self::Olive,
        Self::Cyan,
        Self::Gray,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Pink => "Pink",
            Self::Purple => "Purple",
            Self::Orange => "Orange",
            Self::Red => "Red",
            Self::Olive => "Olive",
            Self::Cyan => "Cyan",
            Self::Gray => "Gray",
            Self::Rgb(_) => "Custom",
        }
    }
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Yellow => [0xFA, 0xCC, 0x15],
            Self::Green => [0x4A, 0xDE, 0x80],
            Self::Blue => [0x38, 0xBD, 0xF8],
            Self::Pink => [0xF4, 0x72, 0xB6],
            Self::Purple => [0xC0, 0x84, 0xFC],
            Self::Orange => [0xFB, 0x92, 0x3C],
            Self::Red => [0xF8, 0x71, 0x71],
            Self::Olive => [0x84, 0xCC, 0x16],
            Self::Cyan => [0x22, 0xD3, 0xEE],
            Self::Gray => [0x9C, 0xA3, 0xAF],
            Self::Rgb(rgb) => rgb,
        }
    }
    pub fn hex(self) -> String {
        let [r, g, b] = self.rgb();
        format!("#{r:02X}{g:02X}{b:02X}")
    }
    pub fn from_hex(value: &str) -> Option<Self> {
        let hex = value.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        let rgb = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        Some(
            Self::ALL
                .into_iter()
                .find(|c| c.rgb() == rgb)
                .unwrap_or(Self::Rgb(rgb)),
        )
    }
}

impl Note {
    pub fn imported(
        id: String,
        range: Option<TextRange>,
        at: Anchor,
        quote: String,
        body: String,
        color: Option<HighlightColor>,
        pdf_regions: Vec<PdfRegion>,
    ) -> Self {
        let at = range.map_or(at, |r| r.start);
        Self {
            block: at.block,
            byte: at.byte,
            end: range.map(|r| (r.end.block, r.end.byte)),
            id,
            quote,
            body,
            color,
            pdf_regions,
            updated: now(),
        }
    }
    /// Passage rectangle, or the top of the physical page for a whole-page note.
    pub fn page_region(&self) -> PdfRegion {
        self.pdf_regions
            .first()
            .cloned()
            .unwrap_or_else(|| PdfRegion {
                page: u32::try_from(self.anchor().block)
                    .unwrap_or(u32::MAX)
                    .saturating_add(1),
                bounds: [0., 0., 1., 0.01],
            })
    }

    pub fn range(&self) -> Option<TextRange> {
        let (block, byte) = self.end?;
        Some(TextRange::new(self.anchor(), Anchor { block, byte }))
    }
    pub fn anchor(&self) -> Anchor {
        Anchor {
            block: self.block,
            byte: self.byte,
        }
    }
}
// Sync baselines and visible notes share one atomic replacement. Legacy arrays remain readable.
#[derive(Default, Serialize, Deserialize)]
struct NoteFile {
    #[serde(flatten)]
    local: Notebook,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    profiles: std::collections::BTreeMap<String, Notebook>,
}
#[derive(Default, Serialize, Deserialize)]
struct Notebook {
    notes: Vec<Note>,
    #[serde(default)]
    sync: std::collections::BTreeMap<String, serde_json::Value>,
}
// A file id is unique within one BookOrbit account, just like the downloads index.
// The journal key also contains the parent book id for requests to the annotations API.
fn legacy_owner(scope: &str) -> Option<String> {
    let (parent, file) = scope.rsplit_once('-')?;
    let (account, book) = parent.rsplit_once('-')?;
    book.parse::<u64>().ok()?;
    Some(format!("{account}-{}", file.parse::<u64>().ok()?))
}
impl NoteFile {
    fn notebook(&mut self, owner: Option<&str>) -> &mut Notebook {
        match owner {
            Some(key) => self.profiles.entry(key.into()).or_default(),
            None => &mut self.local,
        }
    }

    // Before partitioning, different accounts could link the same note id. A missing
    // entry in that shared list is not proof of an intentional per-account deletion.
    // Only migrate a note and its journal together when ownership is unambiguous.
    fn partition_legacy(&mut self) {
        use std::collections::BTreeMap;
        let mut owners: BTreeMap<String, Option<String>> = BTreeMap::new();
        for (scope, journal) in &self.local.sync {
            let Some(owner) = legacy_owner(scope) else {
                continue;
            };
            for key in ["links", "pending"] {
                if let Some(items) = journal[key].as_object() {
                    for id in items.keys() {
                        owners
                            .entry(id.clone())
                            .and_modify(|v| *v = None)
                            .or_insert_with(|| Some(owner.clone()));
                    }
                }
            }
        }
        let mut moved = std::collections::BTreeSet::new();
        self.local.notes.retain(|note| {
            let Some(Some(owner)) = owners.get(&note.id) else {
                return true;
            };
            moved.insert(note.id.clone());
            self.profiles
                .entry(owner.clone())
                .or_default()
                .notes
                .push(note.clone());
            false
        });
        for (scope, mut journal) in std::mem::take(&mut self.local.sync) {
            let Some(owner) = legacy_owner(&scope) else {
                self.local.sync.insert(scope, journal);
                continue;
            };
            for key in ["links", "pending"] {
                if let Some(items) = journal
                    .get_mut(key)
                    .and_then(serde_json::Value::as_object_mut)
                {
                    items.retain(|id, _| moved.contains(id));
                }
            }
            self.profiles
                .entry(owner)
                .or_default()
                .sync
                .insert(scope, journal);
        }
    }
}

/// Locally saved annotations, including editions whose book is no longer on disk.
#[derive(Default)]
pub struct LibraryNotes {
    pub editions: std::collections::BTreeMap<String, Vec<Note>>,
    pub unreadable: usize,
}

impl LibraryNotes {
    pub fn on_device() -> io::Result<Self> {
        Self::in_directory(&super::state_dir()?.join("botui/positions"))
    }

    fn in_directory(dir: &std::path::Path) -> io::Result<Self> {
        let mut library = Self::default();
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(library),
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_none_or(|v| v != "notes") || !entry.file_type()?.is_file() {
                continue;
            }
            let state = LocalState {
                path: path.with_extension("json"),
                note_owner: None,
                baseline: Default::default(),
            };
            let Some(id) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                continue;
            }
            match state.note_file() {
                Ok(file) => {
                    if !file.local.notes.is_empty() {
                        library.editions.insert(id.to_owned(), file.local.notes);
                    }
                    for (owner, book) in file.profiles {
                        if !book.notes.is_empty() {
                            library.editions.insert(format!("{id}.{owner}"), book.notes);
                        }
                    }
                }
                Err(_) => library.unreadable += 1,
            }
        }
        Ok(library)
    }
}
impl LocalState {
    pub fn named_marks(&self) -> io::Result<std::collections::BTreeMap<char, Anchor>> {
        match fs::File::open(self.path.with_extension("named-marks")) {
            Ok(f) => {
                let marks: std::collections::BTreeMap<char, (usize, usize)> =
                    serde_json::from_reader(f)?;
                Ok(marks
                    .into_iter()
                    .map(|(c, (block, byte))| (c, Anchor { block, byte }))
                    .collect())
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(e),
        }
    }
    pub fn set_named_mark(&self, name: char, at: Anchor) -> io::Result<()> {
        let path = self.path.with_extension("named-marks");
        let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("named-marks.lock"))?;
        lock.lock()?;
        let mut marks = self.named_marks()?;
        marks.insert(name, at);
        let data: std::collections::BTreeMap<_, _> = marks
            .into_iter()
            .map(|(c, a)| (c, (a.block, a.byte)))
            .collect();
        let mut tmp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(tmp.as_file_mut(), &data)?;
        tmp.persist(path)?;
        Ok(())
    }
    pub fn with_note_owner(mut self, account: &str, file: u64) -> Self {
        self.note_owner = Some(format!("{account}-{file}"));
        self
    }
    pub fn note_edition_id(&self) -> String {
        match &self.note_owner {
            Some(owner) => format!("{}.{owner}", self.edition_id()),
            None => self.edition_id().to_owned(),
        }
    }
    fn note_path(&self) -> PathBuf {
        self.path.with_extension("notes")
    }
    fn note_file(&self) -> io::Result<NoteFile> {
        let mut file = match fs::File::open(self.note_path()) {
            Ok(f) => {
                #[derive(Deserialize)]
                #[serde(untagged)]
                enum Stored {
                    Legacy(Vec<Note>),
                    Current(NoteFile),
                }
                match serde_json::from_reader(f)? {
                    Stored::Legacy(notes) => NoteFile {
                        local: Notebook {
                            notes,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    Stored::Current(file) => file,
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => NoteFile::default(),
            Err(e) => return Err(e),
        };
        for note in &mut file.local.notes {
            if note.id.is_empty() {
                note.id = format!("legacy-{}-{}", note.block, note.byte);
            }
        }
        if !file.local.sync.is_empty() {
            file.partition_legacy();
        }
        Ok(file)
    }
    fn selected_notebook(&self) -> io::Result<Notebook> {
        let mut file = self.note_file()?;
        Ok(std::mem::take(file.notebook(self.note_owner.as_deref())))
    }
    pub fn notes(&self) -> io::Result<Vec<Note>> {
        Ok(self.selected_notebook()?.notes)
    }
    pub fn annotation_state(&self, scope: &str) -> io::Result<(Vec<Note>, serde_json::Value)> {
        let mut file = self.selected_notebook()?;
        Ok((file.notes, file.sync.remove(scope).unwrap_or_default()))
    }
    /// Serializes sync workers across processes without holding the editor's notes lock.
    pub fn annotation_sync_lock(&self) -> io::Result<fs::File> {
        let path = self.path.with_extension("annotations.lock");
        fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        file.lock()?;
        Ok(file)
    }
    pub fn update_annotations<T>(
        &self,
        scope: &str,
        edit: impl FnOnce(&mut Vec<Note>, &mut serde_json::Value) -> io::Result<T>,
    ) -> io::Result<T> {
        self.update_file(|file| edit(&mut file.notes, file.sync.entry(scope.into()).or_default()))
    }
    pub fn edit_note(&self, at: Anchor, body: String) -> io::Result<Vec<Note>> {
        self.update_notes(|notes| {
            notes.retain(|n| n.anchor() != at || n.end.is_some());
            if !body.trim().is_empty() {
                notes.push(Note {
                    block: at.block,
                    byte: at.byte,
                    body,
                    id: format!("legacy-{}-{}", at.block, at.byte),
                    end: None,
                    quote: String::new(),
                    color: None,
                    updated: now(),
                    pdf_regions: vec![],
                });
            }
        })
    }
    /// Edit by identity, so overlapping highlights and point notes stay independent.
    pub fn annotate(
        &self,
        id: Option<&str>,
        range: TextRange,
        quote: String,
        color: Option<HighlightColor>,
        body: String,
    ) -> io::Result<Vec<Note>> {
        self.annotate_regions(id, range, quote, color, body, vec![])
    }
    pub fn annotate_regions(
        &self,
        id: Option<&str>,
        range: TextRange,
        quote: String,
        color: Option<HighlightColor>,
        body: String,
        pdf_regions: Vec<PdfRegion>,
    ) -> io::Result<Vec<Note>> {
        if pdf_regions.iter().any(|r| {
            r.page == 0
                || r.bounds
                    .iter()
                    .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
                || r.bounds[0] >= r.bounds[2]
                || r.bounds[1] >= r.bounds[3]
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid PDF annotation coordinates",
            ));
        }
        if range.start >= range.end || quote.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Select some text first",
            ));
        }
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = id.map(str::to_owned).unwrap_or_else(|| {
            format!(
                "{}-{}-{}",
                now(),
                std::process::id(),
                SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            )
        });
        self.update_notes(|notes| {
            notes.retain(|n| n.id != id);
            notes.push(Note {
                block: range.start.block,
                byte: range.start.byte,
                end: Some((range.end.block, range.end.byte)),
                id,
                quote,
                color,
                body,
                updated: now(),
                pdf_regions,
            });
        })
    }
    pub fn delete_note(&self, id: &str) -> io::Result<Vec<Note>> {
        self.update_notes(|notes| notes.retain(|n| n.id != id))
    }
    fn update_notes(&self, update: impl FnOnce(&mut Vec<Note>)) -> io::Result<Vec<Note>> {
        self.update_file(|file| {
            update(&mut file.notes);
            file.notes.sort_by_key(Note::anchor);
            Ok(file.notes.clone())
        })
    }
    fn update_file<T>(&self, update: impl FnOnce(&mut Notebook) -> io::Result<T>) -> io::Result<T> {
        let path = self.note_path();
        let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("notes.lock"))?;
        lock.lock()?;
        let mut file = self.note_file()?;
        let notebook = file.notebook(self.note_owner.as_deref());
        let result = update(notebook)?;
        notebook.notes.sort_by_key(Note::anchor);
        let mut tmp = NamedTempFile::new_in(dir)?;
        // Keep the original on-disk shape until this book actually uses synchronization.
        if file.local.sync.is_empty() && file.profiles.is_empty() {
            serde_json::to_writer(tmp.as_file_mut(), &file.local.notes)?;
        } else {
            serde_json::to_writer(tmp.as_file_mut(), &file)?;
        }
        tmp.persist(path)?;
        Ok(result)
    }
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_keeps_proven_links_and_quarantines_ambiguous_deletions() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let book = dir.path().join("edition.epub");
        fs::write(&book, "book")?;
        let open = || LocalState::in_directory(&book, dir.path(), None);
        let local = open()?;
        let legacy = serde_json::json!({
            "notes": [
                {"block":0,"byte":0,"id":"linked","body":"mine"},
                {"block":0,"byte":1,"id":"draft","body":"unconfirmed"},
                {"block":0,"byte":2,"id":"shared","body":"two owners"},
                {"block":0,"byte":3,"id":"plain","body":"local"}
            ],
            "sync": {
                "alpha-1-9":{"links":{"linked":{},"shared":{},"missing":{}},"pending":{"draft":{}}},
                "beta-1-9":{"links":{"shared":{}}}
            }
        });
        fs::write(local.note_path(), legacy.to_string())?;
        let alpha = open()?.with_note_owner("alpha", 9);
        let beta = open()?.with_note_owner("beta", 9);
        let (notes, json) = alpha.annotation_state("alpha-1-9")?;
        assert_eq!(notes.len(), 2);
        assert_eq!(json["links"], serde_json::json!({"linked":{}}));
        assert_eq!(json["pending"], serde_json::json!({"draft":{}}));
        assert_eq!(local.notes()?.len(), 2);
        assert!(beta.notes()?.is_empty());
        assert_eq!(
            beta.annotation_state("beta-1-9")?.1["links"],
            serde_json::json!({})
        );
        assert!(open()?.with_note_owner("alpha", 10).notes()?.is_empty());
        beta.edit_note(Anchor::default(), "independent".into())?;
        alpha.delete_note("linked")?;
        // After migration a missing local note really is a deletion in A's own notebook.
        let (notes2, json2) = open()?
            .with_note_owner("alpha", 9)
            .annotation_state("alpha-1-9")?;
        assert_eq!(notes2[0].id, "draft");
        assert_eq!(json, json2);
        assert_eq!(beta.notes()?[0].body, "independent");
        let library = LibraryNotes::in_directory(dir.path())?;
        assert_eq!(library.editions[&alpha.note_edition_id()].len(), 1);
        assert_eq!(library.editions[&beta.note_edition_id()].len(), 1);
        assert_eq!(library.editions[local.edition_id()].len(), 2);
        Ok(())
    }
    #[test]
    fn library_reports_corrupt_editions_and_keeps_readable_legacy_notes() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path();
        let edition = "a".repeat(64);
        fs::write(
            dir.join(format!("{edition}.notes")),
            r#"[{"block":4,"byte":7,"body":"Previous format"}]"#,
        )?;
        fs::write(dir.join(format!("{}.notes", "b".repeat(64))), b"truncated")?;
        fs::write(dir.join(format!("{}.notes", "c".repeat(64))), b"[]")?;
        fs::write(dir.join("unrelated.notes"), b"ignored")?;
        let library = LibraryNotes::in_directory(dir)?;
        assert_eq!(library.unreadable, 1);
        assert_eq!(library.editions.len(), 1);
        let note = &library.editions[&edition][0];
        assert_eq!(note.id, "legacy-4-7");
        assert_eq!(note.anchor(), Anchor { block: 4, byte: 7 });
        Ok(())
    }

    #[test]
    fn pdf_ranges_survive_reopen_and_reject_invalid_coordinates() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalState {
            path: dir.path().join("reading.json"),
            note_owner: None,
            baseline: Default::default(),
        };
        let range = TextRange::new(Anchor { block: 2, byte: 7 }, Anchor { block: 3, byte: 10 });
        let regions = vec![
            PdfRegion {
                page: 3,
                bounds: [0.1, 0.2, 0.4, 0.3],
            },
            PdfRegion {
                page: 4,
                bounds: [0.2, 0.1, 0.8, 0.2],
            },
        ];
        let notes = store
            .annotate_regions(
                None,
                range,
                "quoted\n\nwords".into(),
                Some(HighlightColor::Blue),
                "comment".into(),
                regions.clone(),
            )
            .unwrap();
        let reopened = store.notes().unwrap();
        assert_eq!(reopened[0].range(), Some(range));
        assert_eq!(reopened[0].pdf_regions, regions);
        store
            .edit_note(Anchor { block: 2, byte: 0 }, "whole page".into())
            .unwrap();
        assert_eq!(store.notes().unwrap().len(), 2);
        assert!(
            store
                .annotate_regions(
                    Some(&notes[0].id),
                    range,
                    "bad".into(),
                    None,
                    String::new(),
                    vec![PdfRegion {
                        page: 3,
                        bounds: [0., 0., f32::NAN, 1.]
                    }]
                )
                .is_err()
        );
        assert_eq!(store.notes().unwrap()[1].quote, "quoted\n\nwords");
        store.delete_note(&notes[0].id).unwrap();
        assert_eq!(store.notes().unwrap()[0].body, "whole page");
    }
    #[test]
    fn legacy_and_overlapping_annotations_are_preserved() {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalState {
            path: dir.path().join("reading.json"),
            note_owner: None,
            baseline: Default::default(),
        };
        fs::write(
            store.note_path(),
            r#"[{"block":0,"byte":0,"body":"old note"}]"#,
        )
        .unwrap();
        let range = TextRange::new(Anchor::default(), Anchor { block: 0, byte: 6 });
        let notes = store
            .annotate(
                None,
                range,
                "Привет".into(),
                Some(HighlightColor::Yellow),
                "new".into(),
            )
            .unwrap();
        assert_eq!(notes.len(), 2);
        let id = notes
            .iter()
            .find(|n| n.range().is_some())
            .unwrap()
            .id
            .clone();
        store
            .edit_note(Anchor::default(), "edited old note".into())
            .unwrap();
        let notes = store
            .annotate(
                Some(&id),
                range,
                "Привет".into(),
                Some(HighlightColor::Blue),
                "edited range".into(),
            )
            .unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(
            notes.iter().find(|n| n.id == id).unwrap().color,
            Some(HighlightColor::Blue)
        );
        assert_eq!(store.delete_note(&id).unwrap()[0].body, "edited old note");
    }
}

#[cfg(test)]
mod color_tests {
    use super::*;
    #[test]
    fn existing_names_and_exact_rgb_colors_survive_storage() {
        assert_eq!(
            serde_json::from_str::<HighlightColor>("\"yellow\"").unwrap(),
            HighlightColor::Yellow
        );
        for c in HighlightColor::ALL
            .into_iter()
            .chain([HighlightColor::Rgb([1, 2, 3])])
        {
            assert_eq!(HighlightColor::from_hex(&c.hex().to_lowercase()), Some(c));
            let json = serde_json::to_string(&c).unwrap();
            assert_eq!(serde_json::from_str::<HighlightColor>(&json).unwrap(), c);
        }
        for invalid in ["#1", "#1234567", "#zzzzzz", "#😀12", "123456"] {
            assert_eq!(HighlightColor::from_hex(invalid), None);
        }
    }
}
