//! Per-edition reading preferences live beside the resume record. Each edit merges
//! under the edition lock, so two open readers can change independent fields.
use super::LocalState;
use serde::{Serialize, de::DeserializeOwned};
use std::{fs, io};
use tempfile::NamedTempFile;

impl LocalState {
    pub fn book_preferences<T: DeserializeOwned + Default>(&self) -> io::Result<T> {
        self.book_preferences_with_notice(|| {})
    }

    pub fn book_preferences_with_notice<T: DeserializeOwned + Default>(
        &self,
        invalid: impl FnOnce(),
    ) -> io::Result<T> {
        match fs::File::open(self.path.with_extension("preferences")) {
            Ok(file) => match serde_json::from_reader(file) {
                Ok(prefs) => Ok(prefs),
                Err(error) if error.is_io() => Err(error.into()),
                Err(_) => {
                    invalid();
                    Ok(T::default())
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            Err(e) => Err(e),
        }
    }

    pub fn update_book_preferences<T>(&self, change: impl FnOnce(&mut T)) -> io::Result<()>
    where
        T: DeserializeOwned + Default + Serialize + PartialEq,
    {
        let _lock = self.lock()?;
        let mut invalid = false;
        let mut current = self.book_preferences_with_notice(|| invalid = true)?;
        change(&mut current);
        let path = self.path.with_extension("preferences");
        let dir = path.parent().expect("reading state directory");
        if invalid {
            // Opening and navigating the book are read-only. On an explicit
            // edit, preserve the exact previous file before publishing the new
            // settings. A fresh name also preserves any earlier recovery copy.
            let prefix = format!("{}.preferences.backup-", self.edition_id());
            let mut backup = tempfile::Builder::new().prefix(&prefix).tempfile_in(dir)?;
            io::copy(&mut fs::File::open(&path)?, backup.as_file_mut())?;
            backup.as_file().sync_all()?;
            backup.keep()?;
        }
        if current == T::default() {
            return match fs::remove_file(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        let mut tmp = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(tmp.as_file_mut(), &current)?;
        tmp.persist(path)?;
        Ok(())
    }
}
