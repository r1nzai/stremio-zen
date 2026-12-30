//! What building an update leaves in the checkout, gigabytes of it, and taking that away again.
//!
//! The checkout is the user's own, and so may be what else is in its `target`. Only the folder of
//! the `update` profile is touched, which nothing but an update writes to, and not even that where
//! anything speaks against it.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use super::build::{self, Tools};

/// Where an update builds, in the checkout.
const OURS: &str = "target/update";
/// What it's called while it goes, so that a half of it never passes for something to build on.
const GOING: &str = "target/update-going";

/// How much of the disk they take, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space {
    pub ours: u64,
    /// In the same `target`, but not an update's.
    pub others: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// All of it.
    Everything,
    /// Only what has done its work: `exe` was made from it, or is newer. What an update that failed
    /// or was cancelled left is there to go on with.
    Finished,
}

/// What there is. Reads the whole folder, so not where something waits for it.
pub fn space(checkout: &Path) -> Space {
    let target = checkout.join("target");
    let ours = size(&checkout.join(OURS)) + size(&checkout.join(GOING));
    Space {
        ours,
        others: size(&target).saturating_sub(ours),
    }
}

/// What's in `folder`, without following a link out of it. A file with two names counts twice.
fn size(folder: &Path) -> u64 {
    let mut whole = 0;
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        if is_link(&folder) {
            continue;
        }
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(about) if about.is_dir() => folders.push(entry.path()),
                Ok(about) if about.is_file() => whole += about.len(),
                _ => {}
            }
        }
    }
    whole
}

/// On Windows a junction is one too.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|about| about.file_type().is_symlink())
}

/// Takes it away, and says whether there was anything to. `exe` is the copy that runs.
pub fn clear(checkout: &Path, exe: &Path, what: What) -> Result<bool, String> {
    clear_with(checkout, exe, what, &Tools::find(), &shared_targets())
}

/// Where Cargo builds everything of this user's, if that was set.
fn shared_targets() -> Vec<PathBuf> {
    let names = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"];
    names
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .collect()
}

fn clear_with(
    checkout: &Path,
    exe: &Path,
    what: What,
    tools: &Tools,
    shared: &[PathBuf],
) -> Result<bool, String> {
    let (target, ours) = (checkout.join("target"), checkout.join(OURS));
    let going = checkout.join(GOING);
    for folder in [&target, &ours, &going] {
        if is_link(folder) {
            return Err(format!(
                "{} is a link to another folder, so nothing in it is cleared.",
                folder.display()
            ));
        }
    }
    // One that the app was closed in the middle of.
    let rest = going.is_dir();
    let has = ours.is_dir() && (what == What::Everything || is_finished(&ours, exe));
    if !rest && !has {
        return Ok(false);
    }

    let whole = |path: &Path| path.canonicalize().ok();
    let target = whole(&target);
    // One that isn't whole is another in each project.
    let mut shared = shared.iter().filter(|folder| folder.is_absolute());
    if shared.any(|folder| whole(folder) == target) {
        return Err(
            "This PC builds everything with Cargo into that folder, so what's in it may belong \
             to something else."
                .into(),
        );
    }
    if whole(exe).is_some_and(|exe| whole(&ours).is_some_and(|ours| exe.starts_with(ours))) {
        return Err("This copy of Stremio Zen runs from that folder.".into());
    }
    let git = |args: &[&str]| {
        let out = build::ask_git(tools, checkout, args).ok()?;
        let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        out.status.success().then_some(said)
    };
    let unsure = "Git couldn't say whether these files are part of the source, so they stay.";
    let known = git(&["ls-files", "--", OURS, GOING]).ok_or(unsure)?;
    if !known.is_empty() {
        return Err("Some of these files are part of the source, so they stay.".into());
    }
    let own = git(&["rev-parse", "--absolute-git-dir"]).ok_or(unsure)?;
    let _lock = build::lock(Path::new(&own)).ok_or("An update is running in the source folder.")?;

    if has {
        if !is_free(&ours)? {
            return Err("Something is being built there right now.".into());
        }
        if rest {
            take_away(&going)?;
        }
        // Windows doesn't let go of a folder with a file in it that's in use.
        build::patiently(|| fs::rename(&ours, &going)).map_err(in_use)?;
    }
    take_away(&going)?;
    Ok(true)
}

/// A build that was begun has no exe until it's done (`build.rs`), and one that `exe` isn't older
/// than was put in its place.
fn is_finished(ours: &Path, exe: &Path) -> bool {
    let when = |file: &Path| fs::metadata(file).and_then(|about| about.modified()).ok();
    let made = ours.join(build::NAME);
    match (when(&made), when(exe)) {
        (Some(made), Some(exe)) => made <= exe,
        _ => false,
    }
}

/// Whether no Cargo builds there. It holds files of its own in there while it does, and one without
/// any isn't Cargo's.
fn is_free(ours: &Path) -> Result<bool, String> {
    let cant = |error: io::Error| {
        tracing::warn!("{} can't be read: {error}", ours.display());
        "That folder can't be read.".to_owned()
    };
    let mut free = None;
    for entry in fs::read_dir(ours).map_err(cant)? {
        let entry = entry.map_err(cant)?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".cargo-") && name.ends_with("lock") {
            let lock = fs::OpenOptions::new().write(true).open(entry.path());
            let lock = lock.map_err(cant)?;
            free = Some(free.unwrap_or(true) && lock.try_lock().is_ok());
        }
    }
    free.ok_or_else(|| "That folder isn't one that Cargo builds in, so it stays.".into())
}

fn take_away(folder: &Path) -> Result<(), String> {
    build::patiently(|| fs::remove_dir_all(folder)).map_err(in_use)
}

fn in_use(error: io::Error) -> String {
    tracing::warn!("what updates were built from couldn't be deleted: {error}");
    "Some of these files couldn't be deleted. Another program may be using them.".into()
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        process::Command,
        time::{Duration, SystemTime},
    };

    use super::*;

    struct Place {
        folder: tempfile::TempDir,
        shared: Vec<PathBuf>,
    }

    impl Place {
        /// A checkout with an update's build in it, a build of the user's own beside that, and the
        /// copy that came of the update.
        fn new() -> Self {
            let place = Self {
                folder: tempfile::tempdir().unwrap(),
                shared: Vec::new(),
            };
            let out = Command::new("git")
                .args(["init", "-q"])
                .arg(place.at("source"))
                .output();
            assert!(out.unwrap().status.success());
            place.write("source/target/update/deps/a.rlib", "1234");
            place.write("source/target/update/.cargo-lock", "");
            place.write("source/target/update/.cargo-build-lock", "");
            place.write("source/target/release/own", "123");
            place.write("source/target/update/stremio-zen", "new");
            place.write("apps/stremio-zen", "new");
            place.age("apps/stremio-zen", 0);
            place.age("source/target/update/stremio-zen", 10);
            place
        }

        fn at(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn write(&self, name: &str, text: &str) {
            fs::create_dir_all(self.at(name).parent().unwrap()).unwrap();
            fs::write(self.at(name), text).unwrap();
        }

        fn age(&self, name: &str, seconds: u64) {
            let file = fs::File::options().write(true).open(self.at(name)).unwrap();
            let when = SystemTime::now() - Duration::from_secs(seconds);
            file.set_modified(when).unwrap();
        }

        fn clear(&self, what: What) -> Result<bool, String> {
            let exe = self.at("apps/stremio-zen");
            let source = self.at("source");
            clear_with(&source, &exe, what, &Tools::find(), &self.shared)
        }

        /// It says why, and everything is still there.
        fn stays(&self, why: &str) {
            for what in [What::Everything, What::Finished] {
                let said = self.clear(what).unwrap_err();
                assert!(said.contains(why), "{said}");
            }
            assert!(self.at("source/target/update/deps/a.rlib").exists());
        }

        fn is_clear(&self) {
            let left: Vec<_> = fs::read_dir(self.at("source/target"))
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert_eq!(left, ["release"]);
            assert!(self.at("source/target/release/own").exists());
        }
    }

    #[test]
    fn clears_what_an_update_built_and_nothing_else() {
        let place = Place::new();
        let source = place.at("source");
        assert_eq!(space(&source), Space { ours: 7, others: 3 });
        assert_eq!(place.clear(What::Finished), Ok(true));
        place.is_clear();
        assert_eq!(space(&source), Space { ours: 0, others: 3 });
        assert_eq!(place.clear(What::Finished), Ok(false));
        assert_eq!(place.clear(What::Everything), Ok(false));
    }

    #[test]
    fn keeps_what_the_next_try_goes_on_from() {
        // Built, but it couldn't be put in place.
        let place = Place::new();
        place.age("apps/stremio-zen", 20);
        assert_eq!(place.clear(What::Finished), Ok(false));
        // Not built to its end.
        fs::remove_file(place.at("source/target/update/stremio-zen")).unwrap();
        assert_eq!(place.clear(What::Finished), Ok(false));
        assert!(place.at("source/target/update/deps/a.rlib").exists());
        // By hand all the same.
        assert_eq!(place.clear(What::Everything), Ok(true));
        place.is_clear();
    }

    #[test]
    fn goes_on_where_it_was_cut_off() {
        let place = Place::new();
        place.write("source/target/update-going/half", "12");
        assert_eq!(space(&place.at("source")).ours, 9);
        assert_eq!(place.clear(What::Finished), Ok(true));
        place.is_clear();
        // With another build under way meanwhile.
        place.write("source/target/update-going/half", "12");
        place.write("source/target/update/deps/b", "12");
        assert_eq!(place.clear(What::Finished), Ok(true));
        assert!(!place.at("source/target/update-going").exists());
        assert!(place.at("source/target/update/deps/b").exists());
    }

    #[test]
    fn follows_no_link() {
        let link = |from: PathBuf, to: PathBuf| std::os::unix::fs::symlink(from, to).unwrap();
        let place = Place::new();
        let target = place.at("source/target");
        fs::rename(&target, place.at("elsewhere")).unwrap();
        link(place.at("elsewhere"), target.clone());
        assert_eq!(space(&place.at("source")).others, 0);
        place.stays("is a link");
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();
        link(place.at("elsewhere/update"), target.join("update"));
        place.stays("is a link");
        // One inside goes, and what it leads to stays.
        let place = Place::new();
        place.write("mine/film", "");
        link(place.at("mine"), place.at("source/target/update/link"));
        assert_eq!(place.clear(What::Everything), Ok(true));
        assert!(place.at("mine/film").exists());
    }

    #[test]
    fn leaves_what_may_be_someone_elses() {
        let mut place = Place::new();
        place.shared = vec![place.at("source/crates/../target")];
        fs::create_dir(place.at("source/crates")).unwrap();
        place.stays("may belong to something else");
        place.shared = vec![place.at("another"), "target".into()];
        let git = ["add", "-f", "target/update/deps/a.rlib"];
        let git = Command::new("git")
            .current_dir(place.at("source"))
            .args(git)
            .status();
        assert!(git.unwrap().success());
        place.stays("part of the source");

        let place = Place::new();
        for name in [".cargo-lock", ".cargo-build-lock"] {
            fs::remove_file(place.at("source/target/update").join(name)).unwrap();
        }
        place.stays("isn't one that Cargo");
        fs::remove_dir_all(place.at("source/.git")).unwrap();
        place.stays("Git couldn't say");
    }

    #[test]
    fn leaves_what_is_in_use() {
        let place = Place::new();
        let lock = place.at("source/target/update/.cargo-build-lock");
        let held = fs::File::create(lock).unwrap();
        held.lock().unwrap();
        place.stays("being built");
        drop(held);
        let held = build::lock(&place.at("source/.git")).unwrap();
        place.stays("An update is running");
        drop(held);
        let runs = place.at("source/target/update/stremio-zen");
        let source = place.at("source");
        for what in [What::Everything, What::Finished] {
            let said = clear_with(&source, &runs, what, &Tools::find(), &[]);
            assert!(said.unwrap_err().contains("runs from that folder"));
        }
        assert!(runs.exists());
    }
}
