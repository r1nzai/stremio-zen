//! Core's storage: a JSON file for each key.

use std::{
    fs,
    io::{self, Write},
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
            Some(value) => replace(&path, value, Care::Lasting),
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
        self.folder.join(safe(key)).with_extension("json")
    }
}

/// For a file's name.
pub fn safe(name: &str) -> String {
    let safe = |c| match c {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-' => c,
        _ => '_',
    };
    name.chars().map(safe).collect()
}

/// What a file is worth.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Care {
    /// It's asked for again if it's lost.
    Kept,
    /// On the disk before it takes the old one's place: else a power cut can leave it empty.
    Lasting,
}

/// Writes beside the file, then moves over it: a crash leaves the old one or the new one, whole.
pub fn replace(path: &Path, bytes: &[u8], care: Care) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = fs::File::create(&new)?;
    file.write_all(bytes)?;
    if care == Care::Lasting {
        file.sync_all()?;
    }
    // Windows doesn't move one that's open.
    drop(file);
    fs::rename(&new, path)
}
