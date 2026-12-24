//! What's left of a crash: its message and where it happened in the log, and a file that the next
//! start finds, so that it isn't only the window that has gone.

use std::{
    backtrace::Backtrace,
    fs,
    panic::{self, PanicHookInfo},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use gpui::{Context, Window};
use zen::{Toast, Tone};

use crate::root::Root;

/// Written as the app goes down, and gone once it has been told.
const NEWS: &str = "crashed";
/// The last crash, for whoever is asked for it.
const LAST: &str = "last-crash.txt";
/// There's one already, of this run.
static WRITTEN: AtomicBool = AtomicBool::new(false);

/// From now on a crash is written down. The log must be there already.
pub fn write_down(folder: &Path) {
    let folder = folder.to_owned();
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let what = describe(info, &Backtrace::force_capture());
        // Another thread's takes down only what it was doing. On Windows a second one follows,
        // since it can't go back through Windows' own calls, and that says nothing: the first
        // is kept. The files come before the log, which may be what broke.
        if thread::current().name() == Some("main") && !WRITTEN.swap(true, Ordering::Relaxed) {
            let _ = fs::write(folder.join(LAST), &what);
            let _ = fs::write(folder.join(NEWS), "");
        }
        tracing::error!("{what}");
        before(info);
    }));
}

fn describe(info: &PanicHookInfo<'_>, trace: &Backtrace) -> String {
    let said = info.payload_as_str().unwrap_or("nothing was said");
    let at = info
        .location()
        .map_or(String::new(), |at| format!(" at {at}"));
    let version = env!("CARGO_PKG_VERSION");
    let commit = crate::update::COMMIT.get(..8).unwrap_or("no commit");
    format!("Stremio Zen {version} ({commit}) crashed: {said}{at}\n{trace}")
}

/// The file about the crash the app went down with last time, once.
fn take(folder: &Path) -> Option<PathBuf> {
    fs::remove_file(folder.join(NEWS)).ok()?;
    let about = folder.join(LAST);
    about.exists().then_some(about)
}

impl Root {
    /// Says so if the app crashed last time.
    pub fn tell_of_crash(folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(about) = take(folder) else { return };
        tracing::warn!("it crashed last time: {}", about.display());
        Toast::new("Stremio Zen crashed last time")
            .description(format!("What happened is in {LAST}."))
            .tone(Tone::Negative)
            .timeout(30_000)
            .action("Show the file", move |_, cx| cx.reveal_path(&about))
            .show(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_is_told_once() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(take(folder.path()), None);
        write_down(folder.path());
        // This test's thread isn't the main one, so it's only logged.
        let _ = panic::catch_unwind(|| panic!("on purpose"));
        assert_eq!(take(folder.path()), None);
        let _ = thread::Builder::new()
            .name("main".into())
            .spawn(|| panic!("on purpose"))
            .unwrap()
            .join();
        // The first is what matters.
        let _ = thread::Builder::new()
            .name("main".into())
            .spawn(|| panic!("after it"))
            .unwrap()
            .join();
        let about = take(folder.path()).unwrap();
        let text = fs::read_to_string(about).unwrap();
        assert!(text.contains("crashed: on purpose at"), "{text}");
        assert!(text.contains("crashes.rs"), "{text}");
        assert_eq!(take(folder.path()), None);
    }
}
