//! An update, from the checkout as it is to the new exe in the old one's place. It runs on a
//! thread of its own and tells how far it is; nothing it starts opens a window.
//!
//! The rules are `tools/update-from-source.ps1`'s, which does the same by hand and holds the same
//! lock: uncommitted work, other branches and commits that GitHub doesn't have are left alone, and
//! nothing is replaced until the build has finished.

use std::{
    env,
    ffi::{OsStr, OsString},
    fmt::Display,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use futures::channel::mpsc::UnboundedSender;

use super::{
    group::{self, Group},
    words::{self, Lines, Reader, Said},
};

/// Finished versions are there.
const BRANCH: &str = "main";
/// Where they were before there was a main: a checkout still on it goes over.
const FORMER: &str = "claude/project-thread-i0iqq9";
const LOCK: &str = "stremio-zen-update.lock";
/// What it makes.
#[cfg(windows)]
pub(super) const NAME: &str = "stremio-zen.exe";
#[cfg(not(windows))]
pub(super) const NAME: &str = "stremio-zen";
/// A download that says nothing for this long won't go on.
const SILENCE: Duration = Duration::from_secs(150);
/// Rust's installer says little while it gets a new version.
const INSTALLING: Duration = Duration::from_secs(20 * 60);
/// What a command that has ended may still have on its way.
const LAST_WORDS: Duration = Duration::from_millis(500);

/// Held by what has to be finished once it's begun: moving the checkout, and the swap. Closing
/// the app waits for it.
static WHOLE: Mutex<()> = Mutex::new(());
/// The update that runs.
static NOW: Mutex<Option<Stop>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Checking,
    Getting,
    Downloading,
    Building,
    Placing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Share {
    Of(u32, u32),
    Percent(f32),
}

impl Share {
    /// From 0 to 1.
    pub fn done(self) -> f32 {
        match self {
            Self::Of(_, 0) => 0.0,
            Self::Of(done, all) => done as f32 / all as f32,
            Self::Percent(number) => number / 100.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub step: Step,
    /// When it isn't known, that's what is shown.
    pub share: Option<Share>,
    pub since: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Updated,
    /// The checkout has nothing that this copy doesn't.
    Nothing,
    Stopped,
    Failed(String),
}

pub enum Told {
    Progress(Progress),
    End(Outcome),
}

/// Ends an update from outside.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<Stopping>>);

#[derive(Default)]
struct Stopping {
    asked: bool,
    running: Option<Arc<Group>>,
}

impl Stop {
    fn lock(&self) -> MutexGuard<'_, Stopping> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stop(&self) {
        let mut stopping = self.lock();
        stopping.asked = true;
        if let Some(group) = stopping.running.take() {
            group.end();
        }
    }

    fn asked(&self) -> bool {
        self.lock().asked
    }
}

/// The app is closing: what runs is ended, what must be finished is waited for, and nothing begins
/// any more.
pub fn close() {
    let now = NOW.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some(stop) = now else { return };
    stop.stop();
    std::mem::forget(whole());
}

fn whole() -> MutexGuard<'static, ()> {
    WHOLE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What an update needs to know.
pub struct Plan {
    /// The checkout.
    pub folder: PathBuf,
    /// The copy to replace, which may run.
    pub exe: PathBuf,
    /// The commit that it was built from; empty when it doesn't know.
    pub built: String,
    /// Everything git and cargo said.
    pub log: PathBuf,
}

/// Starts it, and tells of it through `tell`.
pub fn start(plan: Plan, tell: UnboundedSender<Told>) -> Stop {
    let stop = Stop::default();
    *NOW.lock().unwrap_or_else(PoisonError::into_inner) = Some(stop.clone());
    let given = stop.clone();
    let begun = thread::Builder::new().name("update".into()).spawn(move || {
        let outcome = run(plan, Tools::find(), given, tell.clone());
        let _ = tell.unbounded_send(Told::End(outcome));
    });
    if let Err(error) = begun {
        tracing::error!("the update's thread didn't start: {error}");
    }
    stop
}

fn run(plan: Plan, tools: Tools, stop: Stop, tell: UnboundedSender<Told>) -> Outcome {
    let log = File::create(&plan.log).ok();
    let mut work = Work {
        plan,
        tools,
        stop,
        tell,
        log,
        step: Step::Checking,
    };
    let when = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let from = work.plan.folder.display().to_string();
    work.note(format_args!(
        "Updating Stremio Zen {} from {from}, {when}",
        env!("CARGO_PKG_VERSION")
    ));
    let ended = work.update();
    let outcome = match ended {
        // Whatever else went wrong, it went wrong because it was stopped.
        Err(_) if work.stop.asked() => Outcome::Stopped,
        Ok(true) => Outcome::Updated,
        Ok(false) => Outcome::Nothing,
        Err(why) => Outcome::Failed(why),
    };
    work.note(format_args!("{outcome:?}"));
    // Its own words are in its log, and may name what's on this PC.
    match &outcome {
        Outcome::Failed(_) => tracing::warn!("the update failed at {:?}", work.step),
        outcome => tracing::info!("the update ended: {outcome:?}"),
    }
    outcome
}

/// Where git and cargo are.
pub(super) struct Tools {
    git: Option<PathBuf>,
    cargo: Option<PathBuf>,
    rustc: Option<PathBuf>,
    /// With their folders in it: cargo starts rustc and git by name.
    path: OsString,
}

impl Tools {
    pub(super) fn find() -> Self {
        let mut folders: Vec<PathBuf> = env::var_os("PATH")
            .map(|path| env::split_paths(&path).collect())
            .unwrap_or_default();
        // Where their own installers put them. An app that was open meanwhile has the PATH from
        // before.
        let under = |name: &str, rest: &str| Some(PathBuf::from(env::var_os(name)?).join(rest));
        let cargo = under("CARGO_HOME", "bin")
            .or_else(|| dirs::home_dir().map(|home| home.join(".cargo/bin")));
        folders.extend(cargo);
        if cfg!(windows) {
            folders.extend(under("ProgramFiles", r"Git\cmd"));
            folders.extend(under("LOCALAPPDATA", r"Programs\Git\cmd"));
        }
        Self::in_folders(folders)
    }

    fn in_folders(folders: Vec<PathBuf>) -> Self {
        let find = |name: &str| {
            let name = format!("{name}{}", env::consts::EXE_SUFFIX);
            let mut found = folders.iter().map(|folder| folder.join(&name));
            found.find(|file| file.is_file())
        };
        Self {
            git: find("git"),
            cargo: find("cargo"),
            rustc: find("rustc"),
            path: env::join_paths(&folders)
                .unwrap_or_else(|_| env::var_os("PATH").unwrap_or_default()),
        }
    }
}

struct News {
    /// The branch the checkout is on.
    on: String,
    target: String,
    count: usize,
}

struct Work {
    plan: Plan,
    tools: Tools,
    stop: Stop,
    tell: UnboundedSender<Told>,
    log: Option<File>,
    step: Step,
}

type Tried<T> = Result<T, String>;

impl Work {
    fn note(&mut self, line: impl Display) {
        if let Some(log) = &mut self.log {
            let _ = writeln!(log, "{line}");
        }
    }

    fn at(&mut self, step: Step) {
        self.step = step;
        self.say(None, Instant::now());
    }

    fn say(&self, share: Option<Share>, since: Instant) {
        let _ = self.tell.unbounded_send(Told::Progress(Progress {
            step: self.step,
            share,
            since,
        }));
    }

    /// Whether there was something new, which is then in place.
    fn update(&mut self) -> Tried<bool> {
        self.at(Step::Checking);
        if self.tools.git.is_none() {
            return Err("Git isn't on this PC. It comes from https://git-scm.com.".into());
        }
        let (Some(cargo), Some(rustc)) = (self.tools.cargo.clone(), self.tools.rustc.clone())
        else {
            return Err(
                "Rust isn't on this PC. It comes from https://rustup.rs, with the C++ build tools \
                 it asks for."
                    .into(),
            );
        };
        let made = self.plan.folder.join("target/update").join(NAME);
        let is_made = |exe: &Path| {
            let whole = |path: &Path| path.canonicalize().ok();
            whole(exe).is_some_and(|exe| whole(&made) == Some(exe))
        };
        if is_made(&self.plan.exe) {
            return Err(
                "This copy runs from target\\update, which building writes to. Run the installed \
                 one, or a copy of it elsewhere."
                    .into(),
            );
        }
        let _lock = self.lock()?;
        let news = self.find_news()?;
        if news.count == 0 {
            return Ok(false);
        }
        self.move_to(&news)?;

        self.at(Step::Downloading);
        // Rust's own installer gets the version that the checkout asks for on the first call.
        let mut asks = self.command(&rustc);
        asks.arg("-vV");
        let told = self.go(asks, Some(INSTALLING))?;
        let host = told.iter().find_map(|line| line.strip_prefix("host: "));
        let mut fetch = self.command(&cargo);
        fetch.args(["fetch", "--locked"]);
        if let Some(host) = host {
            fetch.args(["--target", host.trim()]);
        }
        self.go(fetch, Some(SILENCE))?;

        self.at(Step::Building);
        // There again once all of it is built, which is what `clean.rs` goes by.
        let _ = fs::remove_file(&made);
        let mut build = self.command(&cargo);
        build.args(["build", "--locked", "--profile", "update"]);
        build.args(["-p", "stremio-zen", "--target-dir", "target"]);
        self.go(build, None)?;

        self.at(Step::Placing);
        let _whole = whole();
        if self.stop.asked() {
            return Err(String::new());
        }
        swap_in(&made, &self.plan.exe)?;
        self.note(format_args!("{} is in place", news.target));
        Ok(true)
    }

    /// Held while an update runs, so that a second one is told. It goes with this app, however that
    /// ends.
    fn lock(&mut self) -> Tried<File> {
        let git = self.git_says(&["rev-parse", "--absolute-git-dir"])?;
        lock(Path::new(&git))
            .ok_or_else(|| "Another update of Stremio Zen is running in the source folder.".into())
    }

    /// What main has on top of this copy, or why this checkout can't go there.
    fn find_news(&mut self) -> Tried<News> {
        let folder = self.plan.folder.display().to_string();
        let on = self
            .git_says(&["symbolic-ref", "--short", "-q", "HEAD"])
            .unwrap_or_else(|_| "no branch".into());
        if on != BRANCH && on != FORMER {
            return Err(format!(
                "{folder} is on {on}, not {BRANCH}. Run \"git switch {BRANCH}\" in it, then \
                 update again."
            ));
        }
        if !self
            .git_says(&["status", "--porcelain", "--untracked-files=no"])?
            .is_empty()
        {
            return Err(format!(
                "{folder} has changes that aren't committed. Commit or stash them, then update \
                 again."
            ));
        }
        self.at(Step::Getting);
        self.fetch(BRANCH)?;
        let target = self.git_says(&["rev-parse", "FETCH_HEAD"])?;
        let head = self.git_says(&["rev-parse", "HEAD"])?;
        // All of it has to be on GitHub: in main, or for the branch from before main, in that one.
        let mut safe = self.is_in(&head, &target);
        if !safe && on == FORMER && self.fetch(FORMER).is_ok() {
            safe = self.is_in(&head, "FETCH_HEAD");
        }
        if !safe {
            return Err(format!(
                "{on} in {folder} has commits that GitHub doesn't. Push them, then update again."
            ));
        }
        // Going over from the old branch, the main that's here may have commits of its own too.
        if on != BRANCH && self.has_main() && !self.is_in(&format!("refs/heads/{BRANCH}"), &target)
        {
            return Err(format!(
                "{BRANCH} in {folder} has commits that GitHub's doesn't. Push them, then update \
                 again."
            ));
        }
        let from = match self.plan.built.as_str() {
            "" => head,
            built => built.to_owned(),
        };
        let count = if from == target {
            0
        } else {
            // The copy's commit may not be in this checkout: then there's something new, however
            // much.
            self.git_says(&["rev-list", "--count", &format!("{from}..{target}")])
                .ok()
                .and_then(|count| count.parse().ok())
                .unwrap_or(1)
        };
        Ok(News { on, target, count })
    }

    /// Puts the checkout on main at `news.target`. Git keeps what isn't committed, or refuses and
    /// says why; the old branch stays as it is.
    fn move_to(&mut self, news: &News) -> Tried<()> {
        // Cut off in the middle, it would leave a lock that stops every git after it.
        let _whole = whole();
        if self.stop.asked() {
            return Err(String::new());
        }
        if news.on != BRANCH {
            if self.has_main() {
                self.git_says(&["switch", "--quiet", BRANCH])?;
            } else {
                let new = ["switch", "--quiet", "--no-track", "-c", BRANCH];
                self.git_says(&[&new[..], &[&news.target]].concat())?;
            }
            // What a plain `git pull` follows from now on.
            self.git_says(&["config", "branch.main.remote", "origin"])?;
            self.git_says(&["config", "branch.main.merge", "refs/heads/main"])?;
        }
        self.git_says(&["merge", "--ff-only", "--quiet", &news.target])?;
        Ok(())
    }

    fn has_main(&mut self) -> bool {
        let main = format!("refs/heads/{BRANCH}");
        self.git_says(&["rev-parse", "--verify", "--quiet", &main])
            .is_ok()
    }

    fn is_in(&mut self, commit: &str, other: &str) -> bool {
        self.git_says(&["merge-base", "--is-ancestor", commit, other])
            .is_ok()
    }

    fn fetch(&mut self, branch: &str) -> Tried<()> {
        let mut fetch = self.git();
        // Its housekeeping would go on after it, and be cut off.
        fetch.args(["-c", "gc.auto=0", "-c", "maintenance.auto=false"]);
        fetch.args(["fetch", "--progress", "origin", branch]);
        self.go(fetch, Some(SILENCE)).map(|_| ())
    }

    /// A command in the checkout that can't ask anything: a question would wait for ever, unseen.
    fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(&self.plan.folder)
            .env("PATH", &self.tools.path)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ASKPASS", "")
            .env("GCM_INTERACTIVE", "never")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .env("CARGO_TERM_COLOR", "never")
            .env("CARGO_TERM_PROGRESS_WHEN", "always")
            .env("CARGO_TERM_PROGRESS_WIDTH", "100")
            // The checkout says which Rust it wants.
            .env_remove("RUSTUP_TOOLCHAIN")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if env::var_os("RUSTC_WRAPPER").is_none()
            && let Some(sccache) = &self.sccache()
        {
            command.env("RUSTC_WRAPPER", sccache);
        }
        command
    }

    fn sccache(&self) -> Option<PathBuf> {
        let name = format!("sccache{}", env::consts::EXE_SUFFIX);
        env::split_paths(&self.tools.path)
            .map(|folder| folder.join(&name))
            .find(|file| file.is_file())
    }

    fn git(&mut self) -> Command {
        let mut git = self.command(self.tools.git.as_deref().unwrap_or(Path::new("git")));
        // Words that are read here are read in English.
        git.env("LC_ALL", "C");
        // One of the user's own is left as it is.
        if env::var_os("GIT_SSH_COMMAND").is_none() && env::var_os("GIT_SSH").is_none() {
            let own = self.git_says(&["config", "--get", "core.sshCommand"]);
            if !own.is_ok_and(|own| !own.is_empty()) {
                git.env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes");
            }
        }
        git
    }

    /// Git's answer to something it knows by itself, or its own words when it fails.
    fn git_says(&mut self, args: &[&str]) -> Tried<String> {
        let out = ask_git(&self.tools, &self.plan.folder, args)
            .map_err(|error| format!("Git didn't start: {error}."))?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        let (said, wrong) = (text(&out.stdout), text(&out.stderr));
        self.note(format_args!("> git {}", args.join(" ")));
        for line in said.lines().chain(wrong.lines()) {
            self.note(words::without_secrets(line));
        }
        if out.status.success() {
            return Ok(said);
        }
        let lines: Vec<String> = wrong.lines().map(words::without_secrets).collect();
        Err(words::why(self.step, &lines, &self.plan.folder))
    }

    /// Runs `command` to its end, tells how far it is, and answers with what it wrote as its answer.
    /// `silence` is how long it may say nothing.
    fn go(&mut self, mut command: Command, silence: Option<Duration>) -> Tried<Vec<String>> {
        let name = Path::new(command.get_program())
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let args: Vec<_> = command.get_args().map(OsStr::to_string_lossy).collect();
        let shown = format!("> {name} {}", args.join(" "));
        self.note(&shown);
        let since = Instant::now();
        self.say(None, since);

        // Started and known to whoever stops it in one go.
        let mut stopping = self.stop.0.lock().unwrap_or_else(PoisonError::into_inner);
        if stopping.asked {
            return Err(String::new());
        }
        let (mut child, group) =
            group::start(&mut command).map_err(|error| format!("{name} didn't start: {error}."))?;
        let group = Arc::new(group);
        stopping.running = Some(group.clone());
        drop(stopping);

        let (send, heard) = mpsc::channel();
        listen(child.stdout.take(), true, send.clone());
        listen(child.stderr.take(), false, send);
        let mut lines = [Lines::default(), Lines::default()];
        let (mut all, mut out) = (Vec::new(), Vec::new());
        let (mut reader, mut told) = (Reader::default(), None);
        let (mut last, mut gone) = (Instant::now(), None);
        let mut stuck = false;
        loop {
            let (is_out, said) = match heard.recv_timeout(Duration::from_millis(100)) {
                Ok((is_out, bytes)) => {
                    last = Instant::now();
                    let lines = &mut lines[usize::from(is_out)];
                    // Nothing at all is its end.
                    let said = if bytes.is_empty() {
                        lines.rest().into_iter().collect()
                    } else {
                        lines.feed(&bytes)
                    };
                    (is_out, said)
                }
                Err(RecvTimeoutError::Timeout) => (false, Vec::new()),
                Err(RecvTimeoutError::Disconnected) => break,
            };
            for said in said {
                if let Some(share) = reader.read(self.step, &said)
                    && told != Some(share)
                {
                    told = Some(share);
                    self.say(told, since);
                }
                if let Said::Line(text) = said {
                    let text = words::without_secrets(&text);
                    self.note(&text);
                    if is_out {
                        out.push(text.clone());
                    }
                    all.push(text);
                }
            }
            if gone.is_none() && matches!(child.try_wait(), Ok(Some(_))) {
                gone = Some(Instant::now());
            }
            // Something that it left running can hold its output open.
            if gone.is_some_and(|gone| gone.elapsed() > LAST_WORDS && last.elapsed() > LAST_WORDS) {
                break;
            }
            if !stuck && silence.is_some_and(|most| last.elapsed() > most) {
                stuck = true;
                group.end();
            }
        }
        // Whatever it left behind goes with it.
        let status = child.wait();
        group.end();
        self.stop.lock().running = None;
        if self.stop.asked() {
            return Err(String::new());
        }
        if stuck {
            self.note("Stopped: it said nothing for too long.");
            return Err(
                "The download stood still for minutes, so it was stopped. Check the connection, \
                 then update again."
                    .into(),
            );
        }
        let status = status.map_err(|error| format!("{name} was lost: {error}."))?;
        if !status.success() {
            self.note(status);
            return Err(words::why(self.step, &all, &self.plan.folder));
        }
        Ok(out)
    }
}

/// Held for as long as something happens in the checkout with the git folder `git`.
pub(super) fn lock(git: &Path) -> Option<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let file = options.open(git.join(LOCK)).ok();
    // Windows doesn't open it twice; elsewhere it opens, and says so here.
    file.filter(|file| cfg!(windows) || file.try_lock().is_ok())
}

/// Asks git something it knows by itself.
pub(super) fn ask_git(tools: &Tools, folder: &Path, args: &[&str]) -> io::Result<Output> {
    let mut git = Command::new(tools.git.as_deref().unwrap_or(Path::new("git")));
    git.env("PATH", &tools.path)
        .env("LC_ALL", "C")
        .current_dir(folder)
        .stdin(Stdio::null())
        .args(args);
    group::hide(&mut git);
    git.output()
}

/// Sends on what `from` says, as it says it, and an empty one at its end.
fn listen(
    from: Option<impl Read + Send + 'static>,
    is_out: bool,
    send: mpsc::Sender<(bool, Vec<u8>)>,
) {
    let Some(mut from) = from else { return };
    thread::spawn(move || {
        let mut bytes = [0; 8192];
        loop {
            let read = match from.read(&mut bytes) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                read => read.unwrap_or(0),
            };
            if send.send((is_out, bytes[..read].to_vec())).is_err() || read == 0 {
                return;
            }
        }
    });
}

/// Tries a few times: a virus scanner can hold a new file for a moment.
pub(super) fn patiently<T>(mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..10 {
        if let Ok(done) = act() {
            return Ok(done);
        }
        thread::sleep(Duration::from_millis(200));
    }
    act()
}

pub(super) fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// Puts `made` where `exe` is. It can run: Windows lets a running exe be renamed. The old one stays
/// beside it as `.old` until the new one has shown that it opens (`trial.rs`), and comes back if
/// this fails.
fn swap_in(made: &Path, exe: &Path) -> Tried<()> {
    let new = beside(exe, ".new");
    let copied = fs::copy(made, &new).and_then(|_| {
        // Looked at, not taken from the copy's own answer: that isn't the same everywhere.
        match fs::metadata(made)?.len() == fs::metadata(&new)?.len() {
            // On the disk before it gets its name, or a power cut leaves an empty file with it.
            true => fs::OpenOptions::new().write(true).open(&new)?.sync_all(),
            false => Err(io::Error::other("only a part of it was written")),
        }
    });
    if let Err(error) = copied {
        let _ = fs::remove_file(&new);
        return Err(format!(
            "The new version couldn't be written beside the one you have: {error}."
        ));
    }
    let mut old = beside(exe, ".old");
    // Then `exe` hasn't shown yet that it opens, and that one has: it's the one to go back to.
    if old.exists() {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let now = now.unwrap_or_default().as_millis();
        old = beside(exe, &format!(".old-{now}"));
    }
    let had = exe.exists();
    let moved = if had {
        patiently(|| fs::rename(exe, &old))
    } else {
        Ok(())
    };
    let placed = moved.and_then(|()| {
        patiently(|| fs::rename(&new, exe)).inspect_err(|_| {
            if had {
                let _ = patiently(|| fs::rename(&old, exe));
            }
        })
    });
    placed.map_err(|error| {
        let _ = fs::remove_file(&new);
        format!(
            "The new version couldn't be put in place: {error}. The one you have is still there."
        )
    })
}

/// With real checkouts and git, and a stand-in for cargo.
#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use futures::channel::mpsc::{UnboundedReceiver, unbounded};

    use super::*;

    const CARGO: &str = r#"#!/bin/sh
echo "$@" >> "$PWD/../asked"
case "$1" in
fetch) echo ' Downloading 2 crates' >&2; echo '  Downloaded a v1' >&2; exit 0 ;;
esac
printf '   Compiling a v1\n    Building [=> ] 630/632: a\r    Building [=>] 631/632: b\r' >&2
. "$PWD/../does"
mkdir -p target/update
echo "new $(git rev-parse HEAD)" > target/update/stremio-zen
"#;
    const RUSTC: &str = "#!/bin/sh\necho 'rustc 1'\necho 'host: made-up'\n";

    struct Place {
        folder: tempfile::TempDir,
        /// What the copy was built from.
        built: String,
    }

    fn git(folder: &Path, args: &[&str]) -> String {
        let own = ["-c", "user.name=T", "-c", "user.email=t@example.com"];
        let out = Command::new("git")
            .args(own)
            .args(args)
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    impl Place {
        /// GitHub's, a checkout of its first commit with a copy built from that, and a second one
        /// on GitHub's main since. `does` is what the build does.
        fn new(does: &str) -> Self {
            let mut place = Self {
                folder: tempfile::tempdir().unwrap(),
                built: String::new(),
            };
            let (hub, other) = (place.at("hub"), place.at("other"));
            fs::create_dir(&hub).unwrap();
            git(&hub, &["init", "-q", "--bare", "-b", "main"]);
            let root = place.folder.path();
            git(root, &["clone", "-q", "hub", "other"]);
            git(&other, &["switch", "-q", "-c", "main"]);
            fs::write(other.join("a"), "1").unwrap();
            git(&other, &["add", "a"]);
            git(&other, &["commit", "-qm", "One"]);
            git(&other, &["push", "-q", "origin", "main"]);
            git(root, &["clone", "-q", "hub", "source"]);
            place.built = git(&place.at("source"), &["rev-parse", "HEAD"]);
            place.push("2");
            fs::write(place.at("stremio-zen"), "old").unwrap();
            fs::write(place.at("does"), does).unwrap();
            fs::create_dir(place.at("bin")).unwrap();
            for (name, text) in [("cargo", CARGO), ("rustc", RUSTC)] {
                let file = place.at("bin").join(name);
                fs::write(&file, text).unwrap();
                fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
            }
            place
        }

        fn at(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn push(&self, text: &str) {
            let other = self.at("other");
            fs::write(other.join("a"), text).unwrap();
            git(&other, &["commit", "-qam", text]);
            git(&other, &["push", "-q", "origin", "main"]);
        }

        fn update(&self, stop: Stop) -> (Outcome, Vec<Progress>) {
            let (tell, told) = unbounded();
            let plan = Plan {
                folder: self.at("source"),
                exe: self.at("stremio-zen"),
                built: self.built.clone(),
                log: self.at("update.log"),
            };
            let path = env::var_os("PATH").unwrap();
            let bin = std::iter::once(self.at("bin"));
            let tools = Tools::in_folders(bin.chain(env::split_paths(&path)).collect());
            (run(plan, tools, stop, tell), said(told))
        }

        fn exe(&self) -> String {
            fs::read_to_string(self.at("stremio-zen")).unwrap()
        }

        fn is_as_it_was(&self) {
            assert_eq!(self.exe(), "old");
            assert!(!self.at("stremio-zen.old").exists() && !self.at("stremio-zen.new").exists());
        }
    }

    fn said(mut told: UnboundedReceiver<Told>) -> Vec<Progress> {
        std::iter::from_fn(|| told.try_recv().ok())
            .filter_map(|told| match told {
                Told::Progress(progress) => Some(progress),
                Told::End(_) => None,
            })
            .collect()
    }

    fn why(outcome: Outcome) -> String {
        match outcome {
            Outcome::Failed(why) => why,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_last_version_that_opened_stays_the_one_to_go_back_to() {
        let place = tempfile::tempdir().unwrap();
        let at = |name: &str| place.path().join(name);
        fs::write(at("zen"), "1").unwrap();
        for made in ["2", "3"] {
            fs::write(at("made"), made).unwrap();
            swap_in(&at("made"), &at("zen")).unwrap();
            assert_eq!(fs::read_to_string(at("zen")).unwrap(), made);
        }
        assert_eq!(fs::read_to_string(at("zen.old")).unwrap(), "1");
    }

    #[test]
    fn puts_the_new_version_in_the_old_ones_place() {
        let mut place = Place::new("");
        let (outcome, told) = place.update(Stop::default());
        assert_eq!(outcome, Outcome::Updated);
        let head = git(&place.at("other"), &["rev-parse", "HEAD"]);
        assert_eq!(place.exe().trim(), format!("new {head}"));
        assert_eq!(
            fs::read_to_string(place.at("stremio-zen.old")).unwrap(),
            "old"
        );
        let mut steps: Vec<Step> = told.iter().map(|progress| progress.step).collect();
        steps.dedup();
        use Step::{Building, Checking, Downloading, Getting, Placing};
        assert_eq!(steps, [Checking, Getting, Downloading, Building, Placing]);
        assert!(told.iter().any(|one| one.share == Some(Share::Of(1, 2))));
        assert_eq!(
            fs::read_to_string(place.at("asked")).unwrap(),
            "fetch --locked --target made-up\n\
             build --locked --profile update -p stremio-zen --target-dir target\n"
        );
        // For that one there's nothing.
        place.built = head;
        assert_eq!(place.update(Stop::default()).0, Outcome::Nothing);
    }

    #[test]
    fn a_failed_build_changes_nothing_and_says_why() {
        let place = Place::new("echo 'error: linker `link.exe` not found' >&2; exit 101");
        let said = why(place.update(Stop::default()).0);
        assert!(said.contains("C++"), "{said}");
        place.is_as_it_was();
        let log = fs::read_to_string(place.at("update.log")).unwrap();
        assert!(log.contains("link.exe") && log.contains("> cargo build"));
        assert!(!log.contains("630/632"), "{log}");
    }

    #[test]
    fn cancelling_ends_all_that_it_started() {
        let place = Place::new("sleep 60 & echo $! > ../child; echo $$ > ../own; sleep 60");
        let stop = Stop::default();
        let stops = stop.clone();
        let child = place.at("child");
        let own = place.at("own");
        thread::spawn(move || {
            while !own.exists() {
                thread::sleep(Duration::from_millis(20));
            }
            stops.stop();
        });
        let began = Instant::now();
        assert_eq!(place.update(stop).0, Outcome::Stopped);
        assert!(began.elapsed() < Duration::from_secs(20));
        let child = fs::read_to_string(child).unwrap();
        // Gone, or waiting for the system to clear it away. On a busy machine that takes a moment.
        let gone = || match fs::read_to_string(format!("/proc/{}/stat", child.trim())) {
            Ok(state) => state.contains(") Z "),
            Err(_) => true,
        };
        let asked = Instant::now();
        while !gone() {
            assert!(asked.elapsed() < Duration::from_secs(5), "it still runs");
            thread::sleep(Duration::from_millis(20));
        }
        place.is_as_it_was();
        // And it can be begun again.
        fs::write(place.at("does"), "").unwrap();
        assert_eq!(place.update(Stop::default()).0, Outcome::Updated);
    }

    #[test]
    fn work_in_the_checkout_is_left_alone() {
        let place = Place::new("");
        let source = place.at("source");
        fs::write(source.join("a"), "mine").unwrap();
        assert!(why(place.update(Stop::default()).0).contains("aren't committed"));
        git(&source, &["commit", "-qam", "Mine"]);
        assert!(why(place.update(Stop::default()).0).contains("GitHub doesn't"));
        git(&source, &["switch", "-q", "-c", "idea", "HEAD~1"]);
        assert!(why(place.update(Stop::default()).0).contains("is on idea"));
        assert!(!place.at("asked").exists());
        place.is_as_it_was();
    }

    #[test]
    fn a_checkout_from_before_main_goes_over_to_it() {
        let place = Place::new("");
        let source = place.at("source");
        git(&source, &["switch", "-q", "-c", FORMER]);
        git(&source, &["branch", "-qD", "main"]);
        assert_eq!(place.update(Stop::default()).0, Outcome::Updated);
        assert_eq!(git(&source, &["symbolic-ref", "--short", "HEAD"]), "main");
        assert_eq!(git(&source, &["config", "branch.main.remote"]), "origin");
    }

    #[test]
    fn one_at_a_time_and_only_with_the_tools() {
        let place = Place::new("");
        let held = File::create(place.at("source/.git").join(LOCK)).unwrap();
        held.lock().unwrap();
        assert!(why(place.update(Stop::default()).0).contains("Another update"));
        drop(held);
        fs::remove_dir_all(place.at("hub")).unwrap();
        let said = why(place.update(Stop::default()).0);
        assert!(said.starts_with("Git stopped"), "{said}");
        place.is_as_it_was();
    }
}
