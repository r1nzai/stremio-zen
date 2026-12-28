//! Updating from source: the app looks at whether its repository's main has commits it
//! wasn't built from, and on a press builds them on this machine (`update/build.rs`).
//!
//! Nothing is downloaded to run and nothing builds by itself: looking asks GitHub one public
//! question, and the rest waits for the button.

mod build;
mod group;
mod words;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, unbounded},
    future::Either,
};
use gpui::{
    Context, EventEmitter, IntoElement, PathPromptOptions, ScrollHandle, SharedString, Task,
    Window, div, prelude::*, px,
};
use serde::{Deserialize, Serialize};
use zen::{
    ActiveTheme, Alert, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Meter, MeterTone,
    ProgressRing, Spinner, TextSize, Toast, Toggle, Tone, ZenTextExt,
};

pub use build::{Outcome, Told, close};
use build::{Plan, Progress, Share, Step, Stop};

use crate::{
    buttons::hint,
    desktop::{installed_version, let_go},
    place::{Block, HasSheet, Sheet, columns, part, titled},
    remembered::looks,
    shared::{Page, Shared, Wants},
    tastes::Setting,
    tray,
};

/// The commit this was built from (`build.rs`); empty outside a git checkout.
pub const COMMIT: &str = env!("STREMIO_ZEN_COMMIT");
const REPOSITORY: &str = "https://api.github.com/repos/r1nzai/stremio-zen";
/// An installed copy may be on a PC that never built one.
const NO_SOURCE: &str = "Updating builds the new version on this PC. That takes Git, Rust and a \
    copy of Stremio Zen's source. If you have the source, choose its folder below. If not, this \
    gets it: git clone https://github.com/r1nzai/stremio-zen \"%USERPROFILE%\\stremio-zen\"";
/// How often the page's clock moves while nothing else does.
const TICK: Duration = Duration::from_secs(10);
/// The first look waits until the app has settled, and then there's one an hour.
const FIRST: Duration = Duration::from_secs(15);
const EACH: Duration = Duration::from_secs(60 * 60);
/// So many commits are named; the rest are counted.
const NAMED: usize = 12;

static EXE: OnceLock<PathBuf> = OnceLock::new();
static AGAIN: AtomicBool = AtomicBool::new(false);

/// Remembers the file this runs from, and deletes what an update left beside it.
pub fn started_from(exe: Option<PathBuf>) {
    let Some(exe) = exe else { return };
    installed_version(&exe);
    if let (Some(folder), Some(name)) = (exe.parent(), exe.file_name()) {
        let (folder, name) = (folder.to_owned(), name.to_string_lossy().into_owned());
        // The one that started this may still be on its way out, and its file in use till then.
        std::thread::spawn(move || {
            for _ in 0..20 {
                if remove_old(&folder, &name) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }
    let _ = EXE.set(exe);
}

/// Deletes `name.old` and its like, and says whether they're gone. One that still runs can't be.
fn remove_old(folder: &Path, name: &str) -> bool {
    let Ok(files) = fs::read_dir(folder) else {
        return true;
    };
    let old = format!("{name}.old");
    let mut gone = true;
    for file in files.flatten() {
        let is_file = file.file_type().is_ok_and(|kind| kind.is_file());
        if is_file && file.file_name().to_string_lossy().starts_with(&old) {
            gone &= fs::remove_file(file.path()).is_ok();
        }
    }
    gone
}

/// The file this runs from.
pub fn exe() -> Option<&'static Path> {
    EXE.get().map(PathBuf::as_path)
}

/// Whether the updated app was asked to start once this one has closed.
pub fn starts_again() -> bool {
    AGAIN.load(Ordering::SeqCst)
}

/// Starts the file this runs from, as it is by now, once this copy has written everything down.
pub fn start(with: Option<&str>) {
    let Some(exe) = EXE.get() else { return };
    let_go();
    if let Err(error) = std::process::Command::new(exe).args(with).spawn() {
        tracing::error!("the next copy didn't start: {error}");
    }
}

/// There while an update passes from one copy to the next, as the window closes or opens.
const PASSED_ON: &str = "updating";

/// The next copy goes on with the update that this one ends.
pub fn hand_over(folder: &Path) {
    let _ = fs::write(folder.join(PASSED_ON), "");
}

/// Whether the copy before this one left an update to go on with.
pub fn take_over(folder: &Path) -> bool {
    fs::remove_file(folder.join(PASSED_ON)).is_ok()
}

/// Goes on with it where there's no window. What was built so far is still there.
pub fn go_on(folder: &Path) -> Option<UnboundedReceiver<Told>> {
    let mut updates = Updates::new(folder);
    updates.find_source();
    let (tell, told) = unbounded();
    let plan = updates.plan(EXE.get()?.clone(), updates.source.clone()?);
    build::start(plan, tell);
    Some(told)
}

/// What's kept in `updates.json`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
struct Kept {
    /// Whether to look by itself.
    look: bool,
    /// The checkout, once it was asked for.
    source: Option<PathBuf>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            look: true,
            source: None,
        }
    }
}

/// What GitHub said the last time it said something.
#[derive(Clone, Debug, PartialEq)]
enum News {
    NotLooked,
    None,
    /// How many commits, and what the newest of them say.
    Some(usize, Vec<String>),
}

/// How asking it goes now. It never takes back what's known.
#[derive(Clone, Debug, PartialEq)]
enum Look {
    None,
    Looking,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Work {
    None,
    /// What it's at.
    Running(Progress),
    /// It was cancelled, and is ending.
    Stopping,
    /// The new version is in place, and starts next.
    Done,
    Failed(String),
}

pub struct Updates {
    file: PathBuf,
    kept: Kept,
    /// The checkout it would be built in now, as it was when the page was opened.
    source: Option<PathBuf>,
    news: News,
    /// When that was.
    looked: Option<Instant>,
    now: Look,
    work: Work,
    /// Ends the one that runs.
    stop: Option<Stop>,
    /// It ended while something played, which isn't talked over.
    unsaid: bool,
    /// Everything git and cargo said in the last one.
    log: PathBuf,
    /// The commits that were last told of in a toast.
    told: usize,
    look: Option<Task<()>>,
    round: Option<Task<()>>,
    scroll: ScrollHandle,
}

impl Updates {
    pub fn new(folder: &Path) -> Self {
        let file = folder.join("updates.json");
        let kept = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file,
            log: folder.join("update.log"),
            stop: None,
            unsaid: false,
            source: None,
            kept,
            news: News::NotLooked,
            looked: None,
            now: Look::None,
            work: Work::None,
            told: 0,
            look: None,
            round: None,
            scroll: ScrollHandle::new(),
        }
    }

    /// Whether there's something to press.
    pub fn waiting(&self) -> bool {
        matches!(self.news, News::Some(..)) && !self.runs() || self.work == Work::Done
    }

    fn runs(&self) -> bool {
        matches!(self.work, Work::Running(_) | Work::Stopping)
    }

    /// Whether it's to go on when this copy closes.
    pub fn goes_on(&self) -> bool {
        matches!(self.work, Work::Running(_))
    }

    fn plan(&self, exe: PathBuf, folder: PathBuf) -> Plan {
        Plan {
            folder,
            exe,
            built: COMMIT.into(),
            log: self.log.clone(),
        }
    }

    pub fn find_source(&mut self) {
        let exe = EXE.get().cloned().unwrap_or_default();
        let home = dirs::home_dir();
        self.source = source(self.kept.source.as_deref(), &exe, home.as_deref());
    }

    fn answered(&mut self, answer: Result<News, String>) {
        self.now = match answer {
            Ok(news) => {
                self.news = news;
                self.looked = Some(Instant::now());
                Look::None
            }
            Err(why) => Look::Failed(why),
        };
    }

    /// What's known of new versions, and what's to be said of it.
    fn says(&self) -> (String, String) {
        let known = ago(self.looked);
        let (title, about) = match (&self.news, &self.now) {
            (News::Some(count, _), _) => (
                on_github(*count),
                "Built on this PC from your source folder. Nothing runs until you press Update."
                    .into(),
            ),
            (_, Look::Failed(_)) => ("Couldn't check for a new version".into(), String::new()),
            (News::None, _) => (
                "Stremio Zen is up to date".into(),
                format!("Checked {known}."),
            ),
            (News::NotLooked, Look::Looking) => {
                ("Checking for a new version".into(), String::new())
            }
            (News::NotLooked, _) if COMMIT.is_empty() => (
                "This build doesn't know its commit".into(),
                "Build it in a git checkout to see what's new.".into(),
            ),
            (News::NotLooked, _) => ("Not checked yet".into(), String::new()),
        };
        let Look::Failed(why) = &self.now else {
            return (title, about);
        };
        let still = match self.news {
            News::Some(..) => {
                format!("Couldn't check for more: {why} The last check that worked was {known}.")
            }
            News::None => format!("{why} It was up to date {known}."),
            News::NotLooked => why.clone(),
        };
        (title, format!("{about} {still}").trim().to_owned())
    }

    fn keep(&self) {
        let text = serde_json::to_vec_pretty(&self.kept).unwrap_or_default();
        if let Err(error) = fs::write(&self.file, text) {
            tracing::warn!("updates.json wasn't written: {error}");
        }
    }
}

#[derive(Deserialize)]
struct Comparison {
    ahead_by: usize,
    commits: Vec<Commit>,
}

#[derive(Deserialize)]
struct Commit {
    commit: Message,
}

#[derive(Deserialize)]
struct Message {
    message: String,
}

/// The first lines of the newest commits, newest first.
fn news(told: Comparison) -> News {
    if told.ahead_by == 0 {
        return News::None;
    }
    let first = |commit: &Commit| commit.commit.message.lines().next().map(str::to_owned);
    let mut names: Vec<String> = told.commits.iter().rev().filter_map(first).collect();
    names.truncate(NAMED);
    News::Some(told.ahead_by, names)
}

/// Compares `commit` with the newest one on GitHub's main.
async fn compare(commit: String) -> Result<News, String> {
    let http = reqwest::Client::builder()
        .user_agent(concat!("stremio-zen/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| "This PC's network couldn't be used.")?;
    let answer = http
        .get(format!("{REPOSITORY}/compare/{commit}...main"))
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "GitHub can't be reached.")?;
    match answer.status().as_u16() {
        200 => {}
        // A commit that was never pushed: there's nothing to compare it with.
        404 => return Ok(News::None),
        403 | 429 => return Err("GitHub wants fewer questions for now. Look again later.".into()),
        status => return Err(format!("GitHub answered with an error ({status}).")),
    }
    let bytes = answer
        .bytes()
        .await
        .map_err(|_| "GitHub's answer broke off.")?;
    serde_json::from_slice(&bytes)
        .map(news)
        .map_err(|_| "GitHub's answer couldn't be read.".into())
}

/// The checkout to build in: the one that was chosen, else the one `exe` was built in, else
/// `stremio-zen` in the user's folder.
fn source(chosen: Option<&Path>, exe: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let usable = |folder: &&Path| why_not(folder).is_none();
    let beside_home = home.map(|home| home.join("stremio-zen"));
    chosen
        .filter(usable)
        .or_else(|| exe.ancestors().skip(1).find(usable))
        .or_else(|| beside_home.as_deref().filter(usable))
        .map(Path::to_path_buf)
}

/// Why `folder` can't be built from, in words, if it can't.
fn why_not(folder: &Path) -> Option<String> {
    let shown = folder.display();
    let manifest = fs::read_to_string(folder.join("crates/app/Cargo.toml")).unwrap_or_default();
    if !manifest.contains("name = \"stremio-zen\"") {
        Some(format!("{shown} isn't Stremio Zen's source folder."))
    } else if !folder.join(".git").exists() {
        Some(format!(
            "{shown} isn't a git checkout. Clone Stremio Zen with git to update from source."
        ))
    } else {
        None
    }
}

/// What a step is called while it's at it.
fn doing(step: Step) -> &'static str {
    match step {
        Step::Checking => "Looking at the source folder",
        Step::Getting => "Getting the new version",
        Step::Downloading => "Downloading what it's built with",
        Step::Building => "Building it",
        Step::Placing => "Putting it in place",
    }
}

/// How far it is, in figures, when that's known.
fn figures(progress: Progress) -> Option<String> {
    Some(match (progress.share?, progress.step) {
        (Share::Percent(number), _) => format!("{number:.0}%"),
        (Share::Of(done, all), Step::Building) => format!("{done} of {all} parts"),
        (Share::Of(done, all), _) => format!("{done} of {all}"),
    })
}

/// How long a step has taken, once it's long enough to wonder.
fn so_far(since: Instant) -> Option<String> {
    match since.elapsed().as_secs() / 60 {
        0 => None,
        1 => Some("A minute so far.".into()),
        minutes => Some(format!("{minutes} minutes so far.")),
    }
}

/// The page of it, and the work itself, which goes on whichever page shows.
pub struct UpdatesPage {
    shared: Shared,
    pub updates: Updates,
}

impl EventEmitter<Wants> for UpdatesPage {}

impl UpdatesPage {
    pub fn new(shared: &Shared) -> Self {
        Self {
            shared: shared.clone(),
            updates: Updates::new(shared.now.folder()),
        }
    }

    /// Looks now and then, for as long as the window is there.
    pub fn watch_for_updates(&mut self, window: &Window, cx: &Context<Self>) {
        self.updates.round = Some(cx.spawn_in(window, async move |this, cx| {
            let mut wait = FIRST;
            loop {
                cx.background_executor().timer(wait).await;
                wait = EACH;
                let looked = this.update_in(cx, |this, window, cx| {
                    if this.updates.kept.look && !this.updates.runs() {
                        this.look_for_updates(window, cx);
                    }
                });
                if looked.is_err() {
                    return;
                }
            }
        }));
    }

    fn look_for_updates(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.updates.now == Look::Looking || COMMIT.is_empty() {
            return;
        }
        self.updates.now = Look::Looking;
        cx.notify();
        let answer = self.shared.bridge.tokio().spawn(compare(COMMIT.to_owned()));
        self.updates.look = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = answer
                .await
                .unwrap_or_else(|_| Err("Looking stopped.".into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.updates.answered(answer);
                this.tell_of_updates(window, cx);
                cx.notify();
            });
        }));
    }

    /// Says once that there's something new. Not over a film, and not on the page that says so.
    fn tell_of_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let News::Some(count, _) = &self.updates.news else {
            return;
        };
        if self.updates.told >= *count
            || self.shared.now.watch().is_some()
            || self.shared.now.page() == Page::Updates
        {
            return;
        }
        self.updates.told = *count;
        let root = cx.entity();
        Toast::new("A new version of Stremio Zen")
            .description(on_github(*count))
            .action("Show", move |_, cx| {
                root.update(cx, |_, cx| cx.emit(Wants::Go(Page::Updates)));
            })
            .show(window, cx);
    }

    pub fn update_from_source(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.updates.runs() || self.updates.work == Work::Done {
            return;
        }
        let Some(exe) = EXE.get().cloned() else {
            self.updates.work = Work::Failed("Windows didn't say where this app is.".into());
            return cx.notify();
        };
        self.updates.find_source();
        let Some(folder) = self.updates.source.clone() else {
            self.updates.work = Work::Failed(NO_SOURCE.into());
            return cx.notify();
        };
        if self.updates.kept.source.as_ref() != Some(&folder) {
            self.updates.kept.source = Some(folder.clone());
            self.updates.keep();
        }
        self.updates.work = Work::Running(Progress {
            step: Step::Checking,
            share: None,
            since: Instant::now(),
        });
        self.updates.unsaid = false;
        cx.notify();
        let (tell, mut told) = unbounded();
        let plan = self.updates.plan(exe, folder);
        self.updates.stop = Some(build::start(plan, tell));
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let tick = cx.background_executor().timer(TICK);
                let next = match futures::future::select(told.next(), tick).await {
                    Either::Left((next, _)) => next,
                    // Its clock goes on.
                    Either::Right(_) => match this.update(cx, |_, cx| cx.notify()) {
                        Ok(()) => continue,
                        Err(_) => return,
                    },
                };
                let ended = match next {
                    Some(Told::Progress(progress)) => {
                        let _ = this.update(cx, |this, cx| {
                            if this.updates.work != Work::Stopping {
                                this.updates.work = Work::Running(progress);
                                cx.notify();
                            }
                        });
                        continue;
                    }
                    Some(Told::End(outcome)) => outcome,
                    None => Outcome::Failed("The update stopped without saying why.".into()),
                };
                let _ = this.update_in(cx, |this, window, cx| this.update_ended(ended, window, cx));
                return;
            }
        })
        .detach();
    }

    fn stop_updating(&mut self, cx: &mut Context<Self>) {
        if let Some(stop) = &self.updates.stop {
            stop.stop();
            self.updates.work = Work::Stopping;
            cx.notify();
        }
    }

    fn update_ended(&mut self, outcome: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        self.updates.stop = None;
        self.updates.work = match outcome {
            Outcome::Updated => Work::Done,
            Outcome::Stopped => Work::None,
            Outcome::Nothing => {
                self.updates.answered(Ok(News::None));
                Work::None
            }
            Outcome::Failed(why) => Work::Failed(why),
        };
        cx.notify();
        if self.shared.now.page() == Page::Updates && self.shared.now.watch().is_none() {
            return;
        }
        // Never over a film: then it's said when the film is left.
        self.updates.unsaid = matches!(self.updates.work, Work::Done | Work::Failed(_));
        if self.shared.now.watch().is_none() {
            self.tell_how_it_ended(window, cx);
        }
    }

    /// Whether there was an update to tell of.
    fn tell_how_it_ended(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !std::mem::take(&mut self.updates.unsaid) {
            return false;
        }
        let root = cx.entity();
        if self.updates.work == Work::Done {
            Toast::new("The new version is ready")
                .description("It's there from the next start.")
                .action("Restart now", move |_, cx| {
                    root.update(cx, |this, cx| this.start_new_version(cx));
                })
                .show(window, cx);
        } else {
            Toast::new("Stremio Zen didn't update")
                .description("You still have the version you had.")
                .action("Show why", move |_, cx| {
                    root.update(cx, |_, cx| cx.emit(Wants::Go(Page::Updates)));
                })
                .show(window, cx);
        }
        true
    }

    /// As if an update ran.
    #[cfg(test)]
    pub fn pretend(&mut self, runs: bool) {
        self.updates.work = if runs { Work::Stopping } else { Work::None };
    }

    /// How far an update is, for the title bar: it goes on whatever page is shown.
    pub fn updating(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let says = match self.updates.work {
            Work::Running(progress) => {
                let figures = figures(progress).map(|figures| format!(", {figures}"));
                format!(
                    "Updating: {}{}",
                    doing(progress.step).to_lowercase(),
                    figures.unwrap_or_default()
                )
            }
            Work::Stopping => "Cancelling the update".into(),
            _ => return None,
        };
        let says = SharedString::from(says);
        let share = match self.updates.work {
            Work::Running(progress) => progress.share,
            _ => None,
        };
        let button = Button::new("updating")
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Icon)
            .label(says.clone())
            .child(match share {
                Some(share) => ProgressRing::new("updating-ring", share.done(), says.clone())
                    .size(20.0)
                    .stroke(3.0)
                    .into_any_element(),
                None => Spinner::new().size(px(20.0)).into_any_element(),
            })
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Go(Page::Updates))));
        Some(hint("updating", says, button))
    }

    fn ask_for_source(&self, cx: &Context<Self>) -> impl Future<Output = Option<PathBuf>> + use<> {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose the stremio-zen source folder".into()),
        });
        async move { picked.await.ok()?.ok()??.into_iter().next() }
    }

    fn change_source(&mut self, window: &Window, cx: &mut Context<Self>) {
        let ask = self.ask_for_source(cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(folder) = ask.await else { return };
            let _ = this.update(cx, |this, cx| {
                match why_not(&folder) {
                    Some(why) => this.updates.work = Work::Failed(why),
                    None => {
                        this.updates.kept.source = Some(folder);
                        this.updates.keep();
                        this.updates.find_source();
                        this.updates.work = Work::None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_new_version(&mut self, cx: &mut Context<Self>) {
        AGAIN.store(true, Ordering::SeqCst);
        cx.quit();
    }

    /// The player was left, and an update may have ended meanwhile.
    pub fn updated_while_watching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tell_how_it_ended(window, cx) {
            self.tell_of_updates(window, cx);
        }
    }
}

impl HasSheet for UpdatesPage {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let updates = &self.updates;
        let quiet = |text: String| div().text(TextSize::Sm).text_color(muted).child(text);
        let (says, about) = match &updates.work {
            Work::Running(_) => (
                "Updating Stremio Zen".into(),
                if tray::stays(&looks(&self.shared.bridge)) {
                    "You can go on using it, and watch something. It goes on if you close the \
                     window."
                } else {
                    "You can go on using it, and watch something. Closing the window stops it."
                }
                .into(),
            ),
            Work::Stopping => ("Cancelling the update".into(), String::new()),
            Work::Done => (
                "The new version is ready".into(),
                "It's there from the next start, or now if you restart.".into(),
            ),
            Work::None | Work::Failed(_) => updates.says(),
        };
        let look = || {
            Button::new("look")
                .variant(ButtonVariant::Outline)
                .loading(updates.now == Look::Looking)
                .child("Check now")
                .on_click(cx.listener(|this, _, window, cx| this.look_for_updates(window, cx)))
        };
        let mut again = None;
        let button = if updates.runs() {
            // The swap takes a moment, and is finished once it's begun.
            let placing = matches!(updates.work, Work::Running(now) if now.step == Step::Placing);
            Button::new("cancel")
                .variant(ButtonVariant::Outline)
                .loading(updates.work == Work::Stopping)
                .disabled(placing)
                .child("Cancel")
                .on_click(cx.listener(|this, _, _, cx| this.stop_updating(cx)))
        } else if updates.work == Work::Done {
            Button::new("restart")
                .child("Restart now")
                .on_click(cx.listener(|this, _, _, cx| this.start_new_version(cx)))
        } else if matches!(updates.news, News::Some(..)) || COMMIT.is_empty() {
            again = (!COMMIT.is_empty()).then(look);
            Button::new("update")
                .child("Update from source")
                .on_click(cx.listener(|this, _, window, cx| this.update_from_source(window, cx)))
        } else {
            look()
        };
        let meter = match updates.work {
            Work::Running(now) => {
                let last = (now.step == Step::Building).then_some("The last part takes longest.");
                let notes = so_far(now.since).into_iter().chain(last.map(Into::into));
                let share = now.share.map_or(0.0, Share::done);
                let mut meter = Meter::new("update-meter", f64::from(share) * 100.0)
                    .w_full()
                    .tone(MeterTone::Default)
                    .label(doing(now.step))
                    .hint(notes.collect::<Vec<_>>().join(" "));
                if let Some(figures) = figures(now) {
                    meter = meter.value_text(figures.clone()).detail(figures);
                }
                Some(meter)
            }
            _ => None,
        };
        let failed = match &updates.work {
            Work::Failed(why) => Some(
                Alert::new()
                    .w_full()
                    .tone(Tone::Negative)
                    .title("That didn't update, so you have the version you had")
                    .child(why.clone()),
            ),
            _ => None,
        };
        let open_log = (failed.is_some() && updates.log.is_file()).then(|| {
            let log = updates.log.clone();
            Button::new("update-log")
                .variant(ButtonVariant::Outline)
                .child("Open the log")
                .on_click(move |_, _, cx| cx.open_with_system(&log))
        });
        let state = titled(says).child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(16.0))
                .children(meter)
                .children((!about.is_empty()).then(|| quiet(about)))
                .children(failed)
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(button)
                        .children(again)
                        .children(open_log),
                ),
        );
        let new = match &updates.news {
            News::Some(count, names) if updates.work != Work::Done => {
                let more = count.saturating_sub(names.len());
                let list = titled("What's new")
                    .children(
                        names
                            .iter()
                            .map(|name| div().py(px(6.0)).child(name.clone())),
                    )
                    .children((more > 0).then(|| quiet(format!("and {more} more")).py(px(6.0))));
                Some(Block::new(70.0 + 32.0 * names.len() as f32, list))
            }
            _ => None,
        };
        let folder = updates.source.as_ref().map_or_else(
            || "Not found. Choose where it is, to update from it.".into(),
            |folder| folder.display().to_string(),
        );
        let root = cx.entity();
        let looks = Toggle::new("look-by-itself")
            .label("Check automatically")
            .checked(updates.kept.look)
            .on_change(move |on, _, cx| {
                root.update(cx, |this, cx| {
                    this.updates.kept.look = on;
                    this.updates.keep();
                    cx.notify();
                });
            });
        let change = Button::new("source")
            .variant(ButtonVariant::Outline)
            .child("Change")
            .on_click(cx.listener(|this, _, window, cx| this.change_source(window, cx)));
        let settings = vec![
            Setting::new("Check automatically", looks).says("Once an hour, at GitHub."),
            Setting::new("Source folder", change).says(folder),
        ];
        let mut blocks = vec![Block::new(150.0, state)];
        blocks.extend(new);
        blocks.push(part("How it updates", settings, cx));
        let short = COMMIT.get(..8).unwrap_or(COMMIT);
        let badge = |says: &str| {
            Badge::new()
                .variant(BadgeVariant::Outline)
                .child(says.to_owned())
        };
        let mut own = vec![Setting::new("Version", badge(env!("CARGO_PKG_VERSION")))];
        if !short.is_empty() {
            own.push(Setting::new("Commit", badge(short)));
        }
        blocks.push(part("What you have", own, cx));
        Sheet::new(columns(blocks, window), &self.updates.scroll)
    }
}

fn on_github(count: usize) -> String {
    match count {
        1 => "1 new commit on main".into(),
        _ => format!("{count} new commits on main"),
    }
}

fn ago(looked: Option<Instant>) -> String {
    match looked.map(|at| at.elapsed().as_secs() / 60) {
        None => String::new(),
        Some(0) => "just now".into(),
        Some(1) => "a minute ago".into(),
        Some(minutes @ ..60) => format!("{minutes} minutes ago"),
        Some(..120) => "an hour ago".into(),
        Some(minutes) => format!("{} hours ago", minutes / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout(folder: &Path) -> PathBuf {
        fs::create_dir_all(folder.join(".git")).unwrap();
        fs::create_dir_all(folder.join("crates/app")).unwrap();
        let manifest = "[package]\nname = \"stremio-zen\"\n";
        fs::write(folder.join("crates/app/Cargo.toml"), manifest).unwrap();
        folder.to_path_buf()
    }

    #[test]
    fn the_checkout_is_the_chosen_one_then_where_it_was_built_then_at_home() {
        let place = tempfile::tempdir().unwrap();
        let built = checkout(&place.path().join("code/zen"));
        let home = place.path().join("home");
        let at_home = checkout(&home.join("stremio-zen"));
        let chosen = checkout(&place.path().join("elsewhere"));
        let inside = built.join("target/release/stremio-zen.exe");
        let outside = place.path().join("apps/stremio-zen.exe");

        let found = |chosen, exe| source(chosen, exe, Some(&home));
        assert_eq!(found(Some(&chosen), &inside), Some(chosen.clone()));
        assert_eq!(found(None, &inside), Some(built));
        assert_eq!(found(None, &outside), Some(at_home.clone()));
        // One that was chosen and has gone since.
        assert_eq!(found(Some(&home), &outside), Some(at_home));
        assert_eq!(source(None, &outside, None), None);
    }

    #[test]
    fn a_folder_that_cant_be_built_from_says_why() {
        let place = tempfile::tempdir().unwrap();
        let folder = checkout(place.path());
        assert_eq!(why_not(&folder), None);
        fs::remove_dir(folder.join(".git")).unwrap();
        assert!(why_not(&folder).unwrap().contains("git checkout"));
        fs::write(folder.join("crates/app/Cargo.toml"), "name = \"another\"").unwrap();
        assert!(why_not(&folder).unwrap().contains("source folder"));
    }

    #[test]
    fn news_is_the_newest_commits_first_lines() {
        let read = |text: &str| news(serde_json::from_str(text).unwrap());
        assert_eq!(read(r#"{"ahead_by":0,"commits":[]}"#), News::None);
        let two = r#"{"ahead_by":2,"commits":[
            {"commit":{"message":"First\n\nMore of it"}},{"commit":{"message":"Second"}}]}"#;
        assert_eq!(
            read(two),
            News::Some(2, vec!["Second".into(), "First".into()])
        );
    }

    #[test]
    fn a_version_that_was_found_stays_whatever_the_next_check_does() {
        let place = tempfile::tempdir().unwrap();
        let mut updates = Updates::new(place.path());
        assert!(!updates.waiting());
        updates.answered(Err("GitHub can't be reached.".into()));
        assert!(updates.looked.is_none());
        let (title, about) = updates.says();
        assert_eq!(title, "Couldn't check for a new version");
        assert_eq!(about, "GitHub can't be reached.");

        updates.answered(Ok(News::Some(2, vec!["Second".into(), "First".into()])));
        let found = updates.says();
        updates.now = Look::Looking;
        assert!(updates.waiting());
        assert_eq!(updates.says(), found);
        let looked = updates.looked;
        updates.answered(Err("GitHub can't be reached.".into()));
        assert!(updates.waiting());
        assert_eq!(updates.looked, looked);
        let (title, about) = updates.says();
        assert_eq!(title, found.0);
        let why = "GitHub can't be reached. The last check that worked was just now.";
        assert!(about.ends_with(why), "{about}");

        // Nothing new is known in the same way.
        updates.answered(Ok(News::None));
        assert!(!updates.waiting());
        updates.now = Look::Looking;
        assert_eq!(updates.says().0, "Stremio Zen is up to date");
        updates.answered(Err("GitHub can't be reached.".into()));
        let (title, about) = updates.says();
        assert_eq!(title, "Couldn't check for a new version");
        assert!(about.ends_with("It was up to date just now."), "{about}");
    }

    #[test]
    fn only_what_an_update_left_is_deleted() {
        let place = tempfile::tempdir().unwrap();
        let names = [
            "stremio-zen.exe",
            "stremio-zen.exe.old",
            "stremio-zen.exe.old-123",
            "libmpv-2.dll",
        ];
        for name in names {
            fs::write(place.path().join(name), "").unwrap();
        }
        assert!(remove_old(place.path(), "stremio-zen.exe"));
        let mut left: Vec<_> = fs::read_dir(place.path())
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["libmpv-2.dll", "stremio-zen.exe"]);
    }
}
