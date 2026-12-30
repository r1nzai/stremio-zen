//! A new version has to show that it opens before the one it replaced is deleted. If it closes
//! by itself twice before its window has been there for a minute, the next start puts the last one
//! back.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use super::build::{beside, patiently};

/// In the data folder: the version that is on trial, and how often it was started.
const TRIAL: &str = "update-trial";
/// In the data folder: the version that was taken out again, until that has been told.
const TAKEN_OUT: &str = "update-taken-out";
/// So many starts may fail.
const TRIES: u32 = 2;
/// What a swap that was cut off left is this old. Before, one may still be at it.
const LEFT: Duration = Duration::from_secs(60 * 60);

/// Whether this run has had its window.
static OPENED: AtomicBool = AtomicBool::new(false);

/// Counts a start of `version`, which runs from `exe`. True if it was taken out instead: the
/// version before it is at `exe` now.
pub fn start(folder: &Path, exe: &Path, version: &str) -> bool {
    let trial = folder.join(TRIAL);
    let old = beside(exe, ".old");
    if !old.is_file() {
        let _ = fs::remove_file(trial);
        return false;
    }
    let tried = tried(&trial, version);
    if tried >= TRIES {
        match put_back(exe, &old) {
            Ok(()) => {
                tracing::error!("{version} didn't open {tried} times: the version before is back");
                let _ = fs::remove_file(trial);
                let _ = fs::write(folder.join(TAKEN_OUT), version);
                return true;
            }
            Err(error) => tracing::error!("the version before couldn't be put back: {error}"),
        }
    }
    let _ = fs::write(trial, format!("{} {version}", tried + 1));
    false
}

fn tried(trial: &Path, version: &str) -> u32 {
    let text = fs::read_to_string(trial).unwrap_or_default();
    match text.split_once(' ') {
        Some((count, of)) if of == version => count.parse().unwrap_or(0),
        _ => 0,
    }
}

/// The one that runs now ends as `.old-failed`, which goes with the rest.
fn put_back(exe: &Path, old: &Path) -> io::Result<()> {
    let failed = beside(exe, ".old-failed");
    let _ = fs::remove_file(&failed);
    patiently(|| fs::rename(exe, &failed))?;
    patiently(|| fs::rename(old, exe)).inspect_err(|_| {
        let _ = patiently(|| fs::rename(&failed, exe));
    })
}

/// The window is there.
pub fn opened() {
    OPENED.store(true, Ordering::Relaxed);
}

/// The app closes as it should. Had it a window, this start doesn't count.
pub fn closed(folder: &Path) {
    if OPENED.load(Ordering::Relaxed) {
        let _ = fs::remove_file(folder.join(TRIAL));
    }
}

/// The window has been there for a while: what the update replaced can go.
pub fn passed(folder: &Path, exe: &Path) {
    let _ = fs::remove_file(folder.join(TRIAL));
    remove_old(exe);
}

/// Deletes `.old` and its like beside `exe`. A `.new` is there only for a moment, or for good when
/// the swap was cut off.
fn remove_old(exe: &Path) {
    let (Some(folder), Some(name)) = (exe.parent(), exe.file_name()) else {
        return;
    };
    let name = name.to_string_lossy();
    let (old, new) = (format!("{name}.old"), format!("{name}.new"));
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(about) = file.metadata() else { continue };
        let is_left = || {
            let age = about.modified().ok().and_then(|at| at.elapsed().ok());
            age.is_some_and(|age| age > LEFT)
        };
        let called = file.file_name();
        let called = called.to_string_lossy();
        if about.is_file() && (called.starts_with(&old) || called == new && is_left()) {
            // One that still runs can't be deleted; the next start sees to it.
            if let Err(error) = fs::remove_file(file.path()) {
                tracing::warn!("{called} stays for now: {error}");
            }
        }
    }
}

/// The version that was taken out, once.
pub fn taken_out(folder: &Path) -> Option<String> {
    let note: PathBuf = folder.join(TAKEN_OUT);
    let version = fs::read_to_string(&note).ok()?;
    fs::remove_file(note).ok()?;
    Some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place(tempfile::TempDir);

    impl Place {
        fn new(files: &[&str]) -> Self {
            let place = tempfile::tempdir().unwrap();
            for name in files {
                fs::write(place.path().join(name), name).unwrap();
            }
            Self(place)
        }

        fn exe(&self) -> PathBuf {
            self.0.path().join("zen.exe")
        }

        fn starts(&self, version: &str) -> bool {
            start(self.0.path(), &self.exe(), version)
        }

        fn files(&self) -> Vec<String> {
            let files = fs::read_dir(self.0.path()).unwrap();
            let mut names: Vec<_> = files
                .map(|file| file.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn one_that_never_opens_is_taken_out_at_the_third_start() {
        let place = Place::new(&["zen.exe", "zen.exe.old"]);
        assert!(!place.starts("2"));
        assert!(!place.starts("2"));
        assert_eq!(fs::read_to_string(place.exe()).unwrap(), "zen.exe");
        assert!(place.starts("2"));
        assert_eq!(fs::read_to_string(place.exe()).unwrap(), "zen.exe.old");
        assert_eq!(taken_out(place.0.path()).as_deref(), Some("2"));
        assert_eq!(taken_out(place.0.path()), None);

        // There's nothing before the one that's back, so it starts however often it fails.
        for _ in 0..5 {
            assert!(!place.starts("1"));
        }
        passed(place.0.path(), &place.exe());
        assert_eq!(place.files(), ["zen.exe"]);
    }

    #[test]
    fn another_version_begins_anew() {
        let place = Place::new(&["zen.exe", "zen.exe.old"]);
        place.starts("2");
        place.starts("2");
        assert!(!place.starts("3"));
        assert!(!place.starts("3"));
        assert!(place.starts("3"));
    }

    #[test]
    fn a_start_that_ended_well_doesnt_count() {
        let place = Place::new(&["zen.exe", "zen.exe.old"]);
        opened();
        for _ in 0..5 {
            closed(place.0.path());
            assert!(!place.starts("2"));
        }
        assert!(place.files().contains(&"zen.exe.old".into()));
    }

    #[test]
    fn only_what_an_update_left_is_deleted() {
        let place = Place::new(&[
            "libmpv-2.dll",
            "zen.exe",
            "zen.exe.new",
            "zen.exe.old",
            "zen.exe.old-123",
        ]);
        passed(place.0.path(), &place.exe());
        // The last may be on its way into place.
        assert_eq!(place.files(), ["libmpv-2.dll", "zen.exe", "zen.exe.new"]);
        let new = fs::File::create(place.0.path().join("zen.exe.new")).unwrap();
        new.set_modified(std::time::SystemTime::now() - 2 * LEFT)
            .unwrap();
        passed(place.0.path(), &place.exe());
        assert_eq!(place.files(), ["libmpv-2.dll", "zen.exe"]);
    }
}
