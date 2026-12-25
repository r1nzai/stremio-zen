//! What git and cargo say, read: how far they are, and why they stopped, in words.

use std::path::Path;

use super::build::{Share, Step};

/// Cuts what a command writes into lines. One that ends in a return alone is a line that's drawn
/// over: how far it is.
#[derive(Default)]
pub struct Lines {
    now: Vec<u8>,
    drawn: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Said {
    Drawn(String),
    Line(String),
}

impl Lines {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Said> {
        let mut said = Vec::new();
        for &byte in bytes {
            match byte {
                b'\r' => {
                    let text = self.take();
                    self.drawn = Some(text.clone());
                    said.push(Said::Drawn(text));
                }
                b'\n' => {
                    let text = self.take();
                    // Windows ends a line with both.
                    let drawn = self.drawn.take().filter(|_| text.is_empty());
                    said.push(Said::Line(drawn.unwrap_or(text)));
                }
                _ => {
                    self.drawn = None;
                    self.now.push(byte);
                }
            }
        }
        said
    }

    /// What was left without an end.
    pub fn rest(&mut self) -> Option<Said> {
        (!self.now.is_empty()).then(|| Said::Line(self.take()))
    }

    fn take(&mut self) -> String {
        let text = String::from_utf8_lossy(&self.now).trim_end().to_owned();
        self.now.clear();
        text
    }
}

/// How far a step is, out of what it says as it goes.
#[derive(Default)]
pub struct Reader {
    /// What was built already when this began.
    before: Option<u32>,
    came: u32,
    awaited: u32,
}

impl Reader {
    /// The new share, if `said` has one.
    pub fn read(&mut self, step: Step, said: &Said) -> Option<Share> {
        let (Said::Drawn(line) | Said::Line(line)) = said;
        let is_line = matches!(said, Said::Line(_));
        let said = line.trim_start();
        match step {
            // "Receiving objects:  45% (9/20), 1.20 MiB | 3.00 MiB/s"
            Step::Getting => {
                let rest = said.strip_prefix("Receiving objects:")?;
                percent(rest).map(Share::Percent)
            }
            Step::Downloading => {
                if said.starts_with("Downloaded ") {
                    // The last one sums them up.
                    self.came += u32::from(is_line && !said.contains(" in "));
                } else if let Some(rest) = said.strip_prefix("Downloading ") {
                    let left: u32 = rest.split(' ').next()?.parse().ok()?;
                    self.awaited = self.awaited.max(self.came + left);
                } else if said.starts_with("Fetch [") {
                    // "Fetch [====>     ]  45.21%, 3.10MiB/s": one of the git ones.
                    return percent(said.split_once(']')?.1).map(Share::Percent);
                }
                (self.awaited > 0).then_some(Share::Of(self.came.min(self.awaited), self.awaited))
            }
            // "Building [====>     ] 212/640: gpui, zen(build)..."
            Step::Building => {
                let (_, rest) = said.strip_prefix("Building [")?.split_once("] ")?;
                let (done, rest) = rest.split_once('/')?;
                let all: u32 = rest.split(':').next()?.trim().parse().ok()?;
                let done: u32 = done.trim().parse().ok()?;
                // What was built before counts as done from the start; it isn't this build's work.
                let before = *self.before.get_or_insert(done);
                let all = all.checked_sub(before).filter(|all| *all > 1)?;
                Some(Share::Of(done.saturating_sub(before).min(all), all))
            }
            Step::Checking | Step::Placing => None,
        }
    }
}

fn percent(text: &str) -> Option<f32> {
    let number: f32 = text.split_once('%')?.0.trim().parse().ok()?;
    (0.0..=100.0).contains(&number).then_some(number)
}

/// `text` without the names and passwords that web addresses can carry.
pub fn without_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        out.push_str(before);
        let host = after
            .find(|c: char| c == '/' || c == '\'' || c == '"' || c == '`' || c.is_whitespace())
            .unwrap_or(after.len());
        rest = match after[..host].rfind('@') {
            Some(at) => &after[at + 1..],
            None => after,
        };
    }
    out + rest
}

/// Why a step stopped, from the lines it wrote, for someone who may never have seen a compiler.
pub fn why(step: Step, lines: &[String], folder: &Path) -> String {
    let folder = folder.display();
    let has = |any: &[&str]| {
        let mut lines = lines.iter();
        lines.any(|line| {
            let line = line.to_lowercase();
            any.iter().any(|part| line.contains(part))
        })
    };
    if has(&[
        "no space left on device",
        "not enough space on the disk",
        "os error 112",
        "insufficient disk space",
        "disk is full",
        "lnk1180",
    ]) {
        return format!(
            "The disk with {folder} is full. Make some room, then update again: what's built so \
             far is kept."
        );
    }
    if has(&["host key verification failed"]) {
        return format!(
            "SSH doesn't know GitHub's key on this PC yet. Run \"git fetch\" in {folder} once and \
             accept it, then update again."
        );
    }
    if has(&["permission denied (publickey"]) {
        return format!(
            "GitHub didn't accept this PC's SSH key, or the key wants its password. Run \"git \
             fetch\" in {folder} to see which, then update again."
        );
    }
    if has(&[
        "terminal prompts disabled",
        "authentication failed",
        "could not read username",
        "could not read password",
        "returned error: 401",
        "returned error: 403",
        "failed to authenticate",
        "repository not found",
        "no authentication",
    ]) {
        return format!(
            "GitHub asked for a sign-in, which updating never does. Run \"git fetch\" in {folder} \
             and sign in there, then update again."
        );
    }
    if has(&["dubious ownership"]) {
        return format!(
            "Git won't use {folder}, because another Windows account owns it. Run \"git status\" \
             in it: git says there how to allow it."
        );
    }
    // Only where something is fetched: a compiler's own words can hold any of these.
    if step != Step::Building
        && has(&[
            "could not resolve host",
            "couldn't resolve host",
            "unable to access",
            "failed to connect",
            "could not connect",
            "couldn't connect",
            "connection timed out",
            "connection was reset",
            "connection reset",
            "network is unreachable",
            "network failure",
            "network error",
            "ssl connect error",
            "failed to download",
            "could not download",
            "the remote end hung up",
            "early eof",
            "timed out",
            "timeout was reached",
        ])
    {
        return "The network broke off or GitHub can't be reached. Check the connection, then \
                update again."
            .into();
    }
    if has(&[
        "linker `link.exe` not found",
        "lnk1181",
        "lnk1104: cannot open file 'kernel32",
        "failed to find tool \"cl.exe\"",
        "failed to find tool. is `cl.exe`",
        "windows sdk",
        "fxc.exe",
        "rc.exe",
        "windows' resource compiler",
    ]) {
        return "Visual Studio's C++ tools aren't all there. Open the Visual Studio Installer, add \
                \"Desktop development with C++\", then update again."
            .into();
    }
    if has(&[
        "status_no_memory",
        "memory allocation of",
        "os error 1455",
        "lnk1102",
        "out of memory",
    ]) {
        return "This PC ran out of memory while building. Close something large, then update \
                again: what's built so far is kept."
            .into();
    }
    if has(&["toolchain", "requires rustc"]) && step != Step::Building {
        return "Rust couldn't get the version that this needs. Run \"rustup update\", then update \
                again."
            .into();
    }
    let first = lines.iter().find_map(|line| {
        let line = line.trim();
        let word = ["error", "fatal"]
            .into_iter()
            .find(|word| line.starts_with(word))?;
        // "error: ", "error[E0425]: "
        let says = line[word.len()..].split_once(": ")?.1.trim();
        (!says.is_empty()).then(|| says.trim_end_matches('.').to_owned())
    });
    let what = match step {
        Step::Checking | Step::Getting => "Git stopped",
        Step::Downloading => "Downloading stopped",
        Step::Building | Step::Placing => "The new version didn't build",
    };
    match first {
        Some(says) => format!("{what}: {says}."),
        None => format!("{what} without saying why. The log has all it said."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_what_is_drawn_over_are_told_apart() {
        let mut lines = Lines::default();
        assert_eq!(
            lines.feed(b"   Compiling a v1\r\n    Building [> ] 1/2: a \r"),
            [
                Said::Drawn("   Compiling a v1".into()),
                Said::Line("   Compiling a v1".into()),
                Said::Drawn("    Building [> ] 1/2: a".into()),
            ]
        );
        assert_eq!(
            lines.feed(b"error: no\n\nend"),
            [Said::Line("error: no".into()), Said::Line(String::new())]
        );
        assert_eq!(lines.rest(), Some(Said::Line("end".into())));
        assert_eq!(lines.rest(), None);
    }

    #[test]
    fn what_was_built_before_is_not_counted() {
        let mut reader = Reader::default();
        let mut read = |said: &str| reader.read(Step::Building, &Said::Drawn(said.into()));
        assert_eq!(read("   Compiling app v0.1.0"), None);
        assert_eq!(
            read("    Building [====> ] 632/640: app"),
            Some(Share::Of(0, 8))
        );
        assert_eq!(
            read("    Building [====> ] 638/640: app(bin)"),
            Some(Share::Of(6, 8))
        );
        // One part alone has no share to show.
        let mut reader = Reader::default();
        assert_eq!(
            reader.read(
                Step::Building,
                &Said::Drawn(" Building [==> ] 14/15: a".into())
            ),
            None
        );
    }

    #[test]
    fn downloads_and_git_say_how_far_they_are() {
        let mut reader = Reader::default();
        let mut read = |said: &str| reader.read(Step::Downloading, &Said::Line(said.into()));
        assert_eq!(read("    Updating crates.io index"), None);
        assert_eq!(read(" Downloading 2 crates   "), Some(Share::Of(0, 2)));
        assert_eq!(read("  Downloaded quote v1.0.47"), Some(Share::Of(1, 2)));
        assert_eq!(
            read(" Downloading 1 crate, remaining bytes: 1KiB"),
            Some(Share::Of(1, 2))
        );
        assert_eq!(read("  Downloaded syn v3"), Some(Share::Of(2, 2)));
        assert_eq!(
            read("  Downloaded 2 crates (989.3KiB) in 0.36s"),
            Some(Share::Of(2, 2))
        );
        assert_eq!(
            read("       Fetch [===>    ]  45.50%, 3.10MiB/s"),
            Some(Share::Percent(45.5))
        );
        let mut read = |said: &str| reader.read(Step::Getting, &Said::Drawn(said.into()));
        assert_eq!(
            read("Receiving objects:   7% (1/14)"),
            Some(Share::Percent(7.0))
        );
        assert_eq!(read("remote: Counting objects:  50% (1/2)"), None);
    }

    #[test]
    fn addresses_lose_their_passwords() {
        assert_eq!(
            without_secrets("unable to access 'https://me:tok@en@host/a@b': no, see http://b.c/d"),
            "unable to access 'https://host/a@b': no, see http://b.c/d"
        );
        assert_eq!(without_secrets("https://a@b"), "https://b");
        assert_eq!(without_secrets("nothing @ all"), "nothing @ all");
    }

    #[test]
    fn a_failure_is_told_in_words() {
        let says = |step, line: &str| why(step, &[line.to_owned()], Path::new("src"));
        let cases = [
            (
                Step::Getting,
                "fatal: unable to access 'https://github.com/a/': Could not resolve host: github.com",
                "network",
            ),
            (
                Step::Getting,
                "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
                "sign-in",
            ),
            (
                Step::Getting,
                "fatal: unable to access 'https://github.com/': The requested URL returned error: 403",
                "sign-in",
            ),
            (Step::Getting, "Host key verification failed.", "accept it"),
            (
                Step::Getting,
                "git@github.com: Permission denied (publickey).",
                "SSH key",
            ),
            (
                Step::Downloading,
                "error: failed to download from `https://index.crates.io/`",
                "network",
            ),
            (
                Step::Building,
                "error: linker `link.exe` not found",
                "Desktop development with C++",
            ),
            (
                Step::Building,
                "LINK : fatal error LNK1181: cannot open input file 'kernel32.lib'",
                "Desktop development with C++",
            ),
            (
                Step::Building,
                "error: failed to write: There is not enough space on the disk. (os error 112)",
                "full",
            ),
            (
                Step::Building,
                "error: No space left on device (os error 28)",
                "full",
            ),
            (
                Step::Building,
                "error[E0425]: cannot find value `x` in this scope",
                "didn't build: cannot find value `x` in this scope.",
            ),
            (Step::Building, "gone", "log"),
        ];
        for (step, line, word) in cases {
            let said = says(step, line);
            assert!(said.contains(word), "{line}: {said}");
        }
        // A compiler's words about a timeout aren't the network's.
        assert!(says(Step::Building, "error: the call timed out").contains("didn't build"));
    }
}
