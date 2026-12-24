//! Updating from source: the app looks at whether its repository's main has commits it
//! wasn't built from, and on a press builds them on this machine (`tools/update-from-source.ps1`).
//!
//! Nothing is downloaded to run and nothing builds by itself: looking asks GitHub one public
//! question, and the rest waits for the button.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, Context, IntoElement, PathPromptOptions, Task, Window, div, prelude::*, px,
};
use serde::{Deserialize, Serialize};
use zen::{
    ActiveTheme, Alert, Button, ButtonVariant, Card, ScrollArea, TextSize, Toast, Toggle, Tone,
    ZenTextExt,
};

use crate::{
    board::head,
    desktop::{installed_version, let_go},
    frame::{MARGIN, TOP},
    root::{Page, Root},
};

/// The commit this was built from (`build.rs`); empty outside a git checkout.
pub const COMMIT: &str = env!("STREMIO_ZEN_COMMIT");
const REPOSITORY: &str = "https://api.github.com/repos/r1nzai/stremio-zen";
const SCRIPT: &str = "tools/update-from-source.ps1";
/// An installed copy may be on a PC that never built one.
const NO_SOURCE: &str = "Updating builds the new version on this PC. That takes Git, Rust and a \
    copy of Stremio Zen's source. If you have the source, choose its folder below. If not, this \
    gets it: git clone https://github.com/r1nzai/stremio-zen \"%USERPROFILE%\\stremio-zen\"";
/// The script's exit code for "there's something new".
const NEWS: i32 = 10;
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

/// Starts the updated app, if it was asked to, once this one has written everything down.
pub fn start_again() {
    if AGAIN.load(Ordering::SeqCst)
        && let Some(exe) = EXE.get()
        && let () = let_go()
        && let Err(error) = std::process::Command::new(exe).spawn()
    {
        tracing::error!("the new version didn't start: {error}");
    }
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

#[derive(Clone, Debug, PartialEq)]
enum News {
    NotLooked,
    Looking,
    None,
    /// How many commits, and what the newest of them say.
    Some(usize, Vec<String>),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Work {
    None,
    /// The script looks at the checkout.
    Checking,
    /// The build's window is open.
    Building,
    /// The new version is in place, and starts next.
    Done,
    Failed(String),
}

pub struct Updates {
    file: PathBuf,
    kept: Kept,
    news: News,
    looked: Option<Instant>,
    work: Work,
    /// The commits that were last told of in a toast.
    told: usize,
    look: Option<Task<()>>,
    round: Option<Task<()>>,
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
            kept,
            news: News::NotLooked,
            looked: None,
            work: Work::None,
            told: 0,
            look: None,
            round: None,
        }
    }

    /// Whether there's something to press.
    pub fn waiting(&self) -> bool {
        matches!(self.news, News::Some(..)) || self.work == Work::Done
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
    } else if !folder.join(SCRIPT).is_file() {
        Some(format!(
            "{shown} has no {SCRIPT}. Run \"git pull\" in it, then try again."
        ))
    } else {
        None
    }
}

fn last_line(bytes: &[u8]) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(str::to_owned)
}

/// The script in `folder`: hidden to look, in a window of its own to build.
fn script(folder: &Path, exe: &Path, look: bool) -> tokio::process::Command {
    let mut run = tokio::process::Command::new(if cfg!(windows) {
        "powershell.exe"
    } else {
        "pwsh"
    });
    let mut args: Vec<OsString> = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]
        .map(Into::into)
        .into();
    args.extend([folder.join(SCRIPT).into(), "-Exe".into(), exe.into()]);
    if !COMMIT.is_empty() {
        args.extend(["-Built".into(), COMMIT.into()]);
    }
    if look {
        args.push("-Check".into());
        run.stdin(Stdio::null());
    }
    run.args(args).current_dir(folder);
    #[cfg(windows)]
    {
        const NO_WINDOW: u32 = 0x0800_0000;
        const NEW_CONSOLE: u32 = 0x0000_0010;
        run.creation_flags(if look { NO_WINDOW } else { NEW_CONSOLE });
    }
    run
}

enum Looked {
    Nothing,
    Building(Box<tokio::process::Child>),
}

/// Has the script look at the checkout, and starts the build when there's something to build.
async fn begin(folder: PathBuf, exe: PathBuf) -> Result<Looked, String> {
    let no_shell = |error| format!("PowerShell didn't start: {error}");
    let out = script(&folder, &exe, true)
        .output()
        .await
        .map_err(no_shell)?;
    let said = last_line(&out.stdout).or_else(|| last_line(&out.stderr));
    tracing::info!("the update script looked: {:?}", out.status.code());
    match out.status.code() {
        Some(0) => Ok(Looked::Nothing),
        Some(NEWS) => script(&folder, &exe, false)
            .spawn()
            .map(|build| Looked::Building(Box::new(build)))
            .map_err(no_shell),
        _ => Err(said.unwrap_or_else(|| "The check stopped without saying why.".into())),
    }
}

impl Root {
    /// Looks now and then, for as long as the window is there.
    pub fn watch_for_updates(&mut self, window: &Window, cx: &Context<Self>) {
        self.updates.round = Some(cx.spawn_in(window, async move |this, cx| {
            let mut wait = FIRST;
            loop {
                cx.background_executor().timer(wait).await;
                wait = EACH;
                let looked = this.update_in(cx, |this, window, cx| {
                    if this.updates.kept.look && this.updates.work == Work::None {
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
        if self.updates.news == News::Looking || COMMIT.is_empty() {
            return;
        }
        self.updates.news = News::Looking;
        cx.notify();
        let answer = self.bridge.tokio().spawn(compare(COMMIT.to_owned()));
        self.updates.look = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = answer
                .await
                .unwrap_or_else(|_| Err("Looking stopped.".into()));
            let _ = this.update_in(cx, |this, window, cx| {
                this.updates.looked = Some(Instant::now());
                this.updates.news = answer.unwrap_or_else(News::Failed);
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
        if self.updates.told >= *count || self.watch.is_some() || self.page == Page::Updates {
            return;
        }
        self.updates.told = *count;
        let root = cx.entity();
        Toast::new("A new version of Stremio Zen")
            .description(on_github(*count))
            .action("Show", move |window, cx| {
                root.update(cx, |this, cx| this.go(Page::Updates, window, cx));
            })
            .show(window, cx);
    }

    fn update_from_source(&mut self, window: &Window, cx: &mut Context<Self>) {
        if matches!(
            self.updates.work,
            Work::Checking | Work::Building | Work::Done
        ) {
            return;
        }
        let Some(exe) = EXE.get().cloned() else {
            self.updates.work = Work::Failed("Windows didn't say where this app is.".into());
            return cx.notify();
        };
        let home = dirs::home_dir();
        let found = source(self.updates.kept.source.as_deref(), &exe, home.as_deref());
        let Some(folder) = found else {
            self.updates.work = Work::Failed(NO_SOURCE.into());
            return cx.notify();
        };
        self.updates.work = Work::Checking;
        cx.notify();
        let tokio = self.bridge.tokio();
        cx.spawn_in(window, async move |this, cx| {
            let set = |work: Work, cx: &mut gpui::AsyncWindowContext| {
                let _ = this.update(cx, |this, cx| {
                    this.updates.work = work;
                    cx.notify();
                });
            };
            let _ = this.update(cx, |this, _| {
                if this.updates.kept.source.as_ref() != Some(&folder) {
                    this.updates.kept.source = Some(folder.clone());
                    this.updates.keep();
                }
            });
            let begun = tokio.spawn(begin(folder, exe)).await;
            let mut build = match begun.unwrap_or_else(|_| Err("The check stopped.".into())) {
                Ok(Looked::Building(build)) => build,
                Ok(Looked::Nothing) => {
                    let _ = this.update(cx, |this, _| this.updates.news = News::None);
                    return set(Work::None, cx);
                }
                Err(why) => return set(Work::Failed(why), cx),
            };
            set(Work::Building, cx);
            let ended = tokio.spawn(async move { build.wait().await }).await;
            if !matches!(ended, Ok(Ok(status)) if status.success()) {
                let why = "The build didn't finish, so this version stays. \
                           target\\update-from-source.log in the source folder says why.";
                return set(Work::Failed(why.into()), cx);
            }
            set(Work::Done, cx);
            let _ = this.update_in(cx, |this, _, cx| {
                // Never in the middle of a film: then it's said when the film is left.
                if this.watch.is_none() {
                    this.start_new_version(cx);
                }
            });
        })
        .detach();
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

    /// The player was left, and a new version may have been built meanwhile.
    pub fn updated_while_watching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.updates.work != Work::Done {
            return self.tell_of_updates(window, cx);
        }
        let root = cx.entity();
        Toast::new("Stremio Zen is updated")
            .description("The new version is there from the next start.")
            .action("Restart now", move |_, cx| {
                root.update(cx, |this, cx| this.start_new_version(cx));
            })
            .show(window, cx);
    }

    pub fn updates_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let updates = &self.updates;
        let quiet = |text: String| div().text(TextSize::Sm).text_color(muted).child(text);
        let (says, about) = match (&updates.work, &updates.news) {
            (Work::Checking, _) => ("Checking the source folder".into(), String::new()),
            (Work::Building, _) => (
                "Building the new version".into(),
                "Its progress shows in a window of its own. Stremio Zen restarts once it has \
                 built, and not while you're watching something."
                    .into(),
            ),
            (Work::Done, _) => (
                "The new version is ready".into(),
                "It's there from the next start.".into(),
            ),
            (_, News::Some(count, _)) => (
                on_github(*count),
                "Built on this PC from your source folder. Nothing runs until you press Update."
                    .into(),
            ),
            (_, News::None) => ("Stremio Zen is up to date".into(), ago(updates.looked)),
            (_, News::Looking) => ("Looking for a new version".into(), String::new()),
            (_, News::Failed(why)) => ("Couldn't look for a new version".into(), why.clone()),
            (_, News::NotLooked) if COMMIT.is_empty() => (
                "This build doesn't know its commit".into(),
                "Build it in a git checkout to see what's new.".into(),
            ),
            (_, News::NotLooked) => ("Not looked yet".into(), String::new()),
        };
        let busy = matches!(updates.work, Work::Checking | Work::Building);
        let button = if updates.work == Work::Done {
            Button::new("restart")
                .child("Restart now")
                .on_click(cx.listener(|this, _, _, cx| this.start_new_version(cx)))
        } else if busy || matches!(updates.news, News::Some(..)) || COMMIT.is_empty() {
            Button::new("update")
                .loading(busy)
                .child("Update from source")
                .on_click(cx.listener(|this, _, window, cx| this.update_from_source(window, cx)))
        } else {
            Button::new("look")
                .variant(ButtonVariant::Outline)
                .loading(updates.news == News::Looking)
                .child("Look now")
                .on_click(cx.listener(|this, _, window, cx| this.look_for_updates(window, cx)))
        };
        let state = Card::new()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(says)
                            .children((!about.is_empty()).then(|| quiet(about))),
                    )
                    .child(div().flex_none().child(button)),
            )
            .children(match &updates.work {
                Work::Failed(why) => Some(
                    Alert::new()
                        .tone(Tone::Negative)
                        .title("That didn't update")
                        .child(why.clone()),
                ),
                _ => None,
            });
        let new = match &updates.news {
            News::Some(count, names) if updates.work != Work::Done => {
                let more = count.saturating_sub(names.len());
                Some(
                    div().child(head("What's new", "", cx)).child(
                        div().px(px(MARGIN)).pb(px(28.0)).child(
                            Card::new()
                                .px(px(20.0))
                                .py(px(12.0))
                                .children(
                                    names
                                        .iter()
                                        .map(|name| div().py(px(6.0)).child(name.clone())),
                                )
                                .children(
                                    (more > 0)
                                        .then(|| quiet(format!("and {more} more")).py(px(6.0))),
                                ),
                        ),
                    ),
                )
            }
            _ => None,
        };
        let row = |name: &'static str, about: String, control: AnyElement| {
            div()
                .py(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .child(div().flex_1().min_w_0().child(name).child(quiet(about)))
                .child(div().flex_none().child(control))
        };
        let exe = EXE.get().cloned().unwrap_or_default();
        let home = dirs::home_dir();
        let folder = source(updates.kept.source.as_deref(), &exe, home.as_deref()).map_or_else(
            || "Not found. Choose where it is, to update from it.".into(),
            |folder| folder.display().to_string(),
        );
        let root = cx.entity();
        let settings = Card::new()
            .px(px(20.0))
            .py(px(8.0))
            .child(row(
                "Look by itself",
                "Once an hour, by asking GitHub for the newest commits.".into(),
                Toggle::new("look-by-itself")
                    .label("Look by itself")
                    .checked(updates.kept.look)
                    .on_change(move |on, _, cx| {
                        root.update(cx, |this, cx| {
                            this.updates.kept.look = on;
                            this.updates.keep();
                            cx.notify();
                        });
                    })
                    .into_any_element(),
            ))
            .child(row(
                "Source folder",
                folder,
                Button::new("source")
                    .variant(ButtonVariant::Outline)
                    .child("Change")
                    .on_click(cx.listener(|this, _, window, cx| this.change_source(window, cx)))
                    .into_any_element(),
            ));
        let short = COMMIT.get(..8).unwrap_or("");
        ScrollArea::new("updates")
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .pb(self.foot(window, cx))
                    .max_w(px(720.0))
                    .child(head(
                        concat!("Stremio Zen ", env!("CARGO_PKG_VERSION")),
                        short.to_owned(),
                        cx,
                    ))
                    .child(div().px(px(MARGIN)).pb(px(28.0)).child(state))
                    .children(new)
                    .child(head("How it updates", "", cx))
                    .child(div().px(px(MARGIN)).child(settings)),
            )
            .into_any_element()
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
        Some(0) => "Looked just now.".into(),
        Some(1) => "Looked a minute ago.".into(),
        Some(minutes) => format!("Looked {minutes} minutes ago."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout(folder: &Path) -> PathBuf {
        fs::create_dir_all(folder.join(".git")).unwrap();
        fs::create_dir_all(folder.join("crates/app")).unwrap();
        fs::create_dir_all(folder.join("tools")).unwrap();
        fs::write(folder.join(SCRIPT), "").unwrap();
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
        fs::remove_file(folder.join(SCRIPT)).unwrap();
        assert!(why_not(&folder).unwrap().contains("git pull"));
        fs::remove_dir(folder.join(".git")).unwrap();
        assert!(why_not(&folder).unwrap().contains("git checkout"));
        fs::write(folder.join("crates/app/Cargo.toml"), "name = \"kaze\"").unwrap();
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
