//! Core's storage: a JSON file for each key.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        Ok(Self { folder })
    }

    pub fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.path(key)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn write(&self, key: &str, value: Option<&[u8]>) -> io::Result<()> {
        let path = self.path(key);
        match value {
            Some(value) => replace(&path, value),
            None => match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        }
    }

    /// Puts a file nobody can read out of the way: it's kept, but doesn't stop the app.
    pub fn set_aside(&self, key: &str) {
        let path = self.path(key);
        let _ = fs::rename(&path, path.with_extension("unreadable"));
    }

    fn path(&self, key: &str) -> PathBuf {
        let name: String = key
            .chars()
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-' => c,
                _ => '_',
            })
            .collect();
        self.folder.join(name).with_extension("json")
    }
}

/// Writes beside the file, then moves over it: a crash leaves the old one or the new one, whole.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    fs::write(&new, bytes)?;
    fs::rename(&new, path)
}
