//! Profile-wide shortcuts. The per-book Vim marks and the server bookmark
//! collection are independent of this index.
use crate::{AppTerminal, ReadingStart, prompt};
use botui_core::Anchor;
use botui_store::LocalState;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
struct Mark {
    path: PathBuf,
    edition: String,
    block: usize,
    byte: usize,
    offset: u16,
}

type Index = BTreeMap<String, Mark>;

fn file() -> io::Result<PathBuf> {
    Ok(botui_store::state_dir()?.join("botui/named-marks.json"))
}

fn load(file: &Path) -> io::Result<Index> {
    match fs::File::open(file) {
        Ok(f) => Ok(serde_json::from_reader(f)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Index::new()),
        Err(e) => Err(e),
    }
}

// Confirmations happen outside the lock. Refuse to replace an entry changed
// by another reader in the meantime, while preserving unrelated changes.
fn change(file: &Path, name: &str, old: Option<&Mark>, new: Option<Mark>) -> io::Result<()> {
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(file.with_extension("lock"))?;
    lock.lock()?;
    let mut index = load(file)?;
    if index.get(name) != old {
        return Err(io::Error::other(
            "This bookmark changed in another window. Try again.",
        ));
    }
    if let Some(mark) = new {
        index.insert(name.to_owned(), mark);
    } else {
        index.remove(name);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, &index)?;
    tmp.persist(file)?;
    Ok(())
}

pub fn save(
    term: &mut AppTerminal,
    path: &Path,
    state: Option<&LocalState>,
    at: Anchor,
    offset: u16,
) -> io::Result<()> {
    let result = (|| -> io::Result<bool> {
        let path = path.canonicalize()?;
        let edition = state
            .ok_or_else(|| io::Error::other("Local storage is unavailable"))?
            .note_edition_id();
        if crate::annotation_sync::store_for(&path, None)?.note_edition_id() != edition {
            return Err(io::Error::other(
                "Open the original local edition to save this bookmark.",
            ));
        }
        let Some(name) = prompt::edit(term, "Name this bookmark", "[ Save ]", "", |_| {})? else {
            return Ok(false);
        };
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) || name.chars().count() > 100 {
            return Err(io::Error::other(
                "Use a name of 1–100 printable characters.",
            ));
        }
        let file = file()?;
        let index = load(&file)?;
        let old = index.get(name);
        if old.is_some()
            && prompt::choose(
                term,
                "Replace named bookmark?",
                &["Cancel".into(), format!("Replace {name}")],
                0,
            )? != Some(1)
        {
            return Ok(false);
        }
        change(
            &file,
            name,
            old,
            Some(Mark {
                path,
                edition,
                block: at.block,
                byte: at.byte,
                offset,
            }),
        )?;
        Ok(true)
    })();
    match result {
        Ok(false) => Ok(()),
        Ok(true) => prompt::message(
            term,
            "Named bookmark saved",
            "Open it with botui --marks or botui --mark NAME.",
        ),
        Err(e) => prompt::message(term, "Could not save bookmark", &e.to_string()),
    }
}

impl Mark {
    fn launch(&self) -> io::Result<ReadingStart<'static>> {
        if !self.path.is_file() {
            return Err(io::Error::other(
                "Restore the local book to open this bookmark.",
            ));
        }
        let store = crate::annotation_sync::store_for(&self.path, None)?;
        if store.note_edition_id() != self.edition {
            return Err(io::Error::other(
                "The book file has changed. Open the original edition.",
            ));
        }
        Ok(ReadingStart {
            jump: Some(Anchor {
                block: self.block,
                byte: self.byte,
            }),
            scan_offset: self.offset,
            ..Default::default()
        })
    }
}

pub fn open(name: Option<&str>) -> crate::Result<()> {
    let path = file()?;
    if let Some(name) = name {
        let index = load(&path)?;
        let mark = index
            .get(name.trim())
            .ok_or("Unknown named bookmark. Use botui --marks.")?;
        return crate::passage::read(&mark.path, mark.launch()?);
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Open botui --marks in a terminal to choose a bookmark.".into());
    }
    crate::settings::Settings::initialize()?;
    let (_screen, mut term) = crate::Screen::local()?;
    let mut selected = 0;
    loop {
        let index = load(&path)?;
        if index.is_empty() {
            prompt::message(
                &mut term,
                "Named bookmarks",
                "Use Space b m in a book to save your first named bookmark.",
            )?;
            break;
        }
        let labels = index
            .iter()
            .map(|(name, m)| {
                let book = m.path.file_name().unwrap_or_default().to_string_lossy();
                format!("{name} · {book}").replace(char::is_control, " ")
            })
            .collect::<Vec<_>>();
        let Some((i, delete)) =
            prompt::choose_removable(&mut term, "Named bookmarks", &labels, selected)?
        else {
            break;
        };
        selected = i;
        let (name, mark) = index.iter().nth(i).unwrap();
        let mut notices = Vec::new();
        let result = if delete {
            change(&path, name, Some(mark), None).map_err(Into::into)
        } else {
            mark.launch().map_err(Into::into).and_then(|at| {
                crate::open_local_doc(&mut term, &mark.path, None, &mut notices, at).map(|_| ())
            })
        };
        if let Err(e) = result {
            notices.push(e.to_string());
        }
        for message in notices {
            prompt::message(&mut term, "Named bookmarks", &message)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrent_rename_or_delete_cannot_clobber_a_newer_bookmark() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("marks.json");
        let a = Mark {
            path: "one.pdf".into(),
            edition: "a".into(),
            block: 1,
            byte: 0,
            offset: 444,
        };
        let b = Mark {
            path: "two.md".into(),
            edition: "b".into(),
            ..a.clone()
        };
        change(&path, "first", None, Some(a.clone())).unwrap();
        change(&path, "second", None, Some(b.clone())).unwrap();
        change(&path, "first", Some(&a), Some(b.clone())).unwrap();
        assert!(change(&path, "first", Some(&a), None).is_err());
        assert!(change(&path, "first", None, Some(a)).is_err());
        change(&path, "first", Some(&b), None).unwrap();
        assert!(load(&path).unwrap().get("second") == Some(&b));
        fs::write(&path, "broken").unwrap();
        assert!(change(&path, "first", None, Some(b)).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "broken");
    }
}
