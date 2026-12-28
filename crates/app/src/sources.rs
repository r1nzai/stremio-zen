//! AIOStreams' part of Settings: which sources and debrids it asks and what it leaves out. That's
//! its configuration at its own server, so what's changed here is changed for every device.

use std::path::{Path, PathBuf};

use aiostreams::{Client, Config, Error, Posters, RESOLUTIONS, Source, Switches};
use gpui::{
    AnyElement, Context, EventEmitter, IntoElement, ScrollHandle, SharedString, Task, Window, div,
    prelude::*, px,
};
use serde::{Deserialize, Serialize};
use zen::{
    ActiveTheme, Alert, Button, ButtonVariant, Card, Input, Skeleton, TextSize, Toast, Toggle,
    ToggleGroup, ToggleGroupItem, Tone, ZenTextExt,
};

use crate::{
    place::{Block, HasSheet, Sheet, columns, lines, listed, part, switch_waits, titled, waiting},
    secrets,
    shared::{Page, Shared, Wants},
    tastes::{Setting, toggle},
    waits,
};

/// How wide the switches for the resolutions are together.
const RESOLUTIONS_WIDE: f32 = 450.0;

/// Kept so that only this Windows account can read it.
#[derive(Clone, Serialize, Deserialize)]
struct Mine {
    /// Whose password it is. Another configuration has another.
    uuid: String,
    password: String,
    /// Who puts ratings on posters, if AIOStreams knows of one.
    posters: Option<Posters>,
    /// Whether they're shown everywhere.
    rated: bool,
    /// How many debrids and sources there were when it was read last: as many stand in for them.
    #[serde(default)]
    many: [usize; 2],
}

#[derive(Default)]
struct Sources {
    file: PathBuf,
    mine: Option<Mine>,
    typed: String,
    wrong: Option<String>,
    /// As AIOStreams has them, and as they're to be.
    had: Option<Switches>,
    now: Switches,
    parent: bool,
    doing: Option<(Doing, Task<()>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Doing {
    Reading,
    Saving,
}

impl Sources {
    /// Those of whoever `whose` is.
    fn new(folder: &Path, whose: &str) -> Self {
        let file = secrets::file(folder, "aiostreams", whose);
        let mine = secrets::read(&file).and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            file,
            mine,
            ..Self::default()
        }
    }

    fn keep(&self) {
        let bytes = self.mine.as_ref().map(serde_json::to_vec);
        let bytes = bytes.map(|bytes| bytes.expect("it's plain"));
        if let Err(error) = secrets::keep(&self.file, bytes.as_deref()) {
            tracing::error!("AIOStreams' password couldn't be kept: {error}");
        }
    }

    /// Whose ratings are to be on every poster.
    fn posters(&self) -> Option<Posters> {
        let mine = self.mine.as_ref().filter(|mine| mine.rated)?;
        mine.posters.clone()
    }

    fn is(&self, doing: Doing) -> bool {
        self.doing.as_ref().is_some_and(|(now, _)| *now == doing)
    }

    fn unsaved(&self) -> bool {
        self.had.as_ref().is_some_and(|had| *had != self.now)
    }

    fn take(&mut self, config: &Config) {
        let switches = config.switches();
        self.had = Some(switches.clone());
        self.now = switches;
        self.parent = config.has_a_parent();
    }

    fn trouble(&self, what: &'static str) -> Option<AnyElement> {
        let alert = Alert::new().tone(Tone::Negative).title(what);
        Some(alert.child(self.wrong.clone()?).into_any_element())
    }

    /// What's left out in the order it was, if it's the same again: nothing to save then.
    fn tidy(&mut self) {
        let Some(had) = &self.had else { return };
        let same = |a: &[String], b: &[String]| a.iter().all(|one| b.contains(one));
        if same(&had.without, &self.now.without) && same(&self.now.without, &had.without) {
            self.now.without = had.without.clone();
        }
    }

    /// Whether the password is for this configuration.
    fn is_for(&self, client: &Client) -> bool {
        let uuid = client.account().uuid();
        self.mine.as_ref().is_some_and(|mine| mine.uuid == uuid)
    }
}

/// The part of Settings that shows them.
pub struct SourcesPage {
    shared: Shared,
    pub scroll: ScrollHandle,
    sources: Sources,
}

impl EventEmitter<Wants> for SourcesPage {}

impl SourcesPage {
    pub fn new(shared: &Shared) -> Self {
        Self {
            shared: shared.clone(),
            sources: Sources::new(shared.now.folder(), &shared.bridge.whose()),
            scroll: ScrollHandle::new(),
        }
    }

    /// Of whoever is here now.
    pub fn begin_again(&mut self, cx: &mut Context<Self>) {
        self.sources = Sources::new(self.shared.now.folder(), &self.shared.bridge.whose());
        self.rate_posters(cx);
    }

    /// Asks AIOStreams for the configuration, as its settings come up.
    pub fn read(&mut self, window: &Window, cx: &mut Context<Self>) {
        let sources = &self.sources;
        let Some(client) = &self.shared.now.aiostreams() else {
            return;
        };
        if !sources.is_for(client) || sources.doing.is_some() || sources.unsaved() {
            return;
        }
        if let Some(mine) = &sources.mine {
            self.open(mine.password.clone(), window, cx);
        }
    }

    fn open(&mut self, password: String, window: &Window, cx: &mut Context<Self>) {
        let Some(client) = self.shared.now.aiostreams() else {
            return;
        };
        self.sources.wrong = None;
        let job = self.shared.bridge.tokio().spawn({
            let (client, password) = (client.clone(), password.clone());
            async move { client.configuration(&password).await }
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let answer = job.await.unwrap_or(Err(Error::Timeout));
            let _ = this.update(cx, |this, cx| {
                this.sources.doing = None;
                match answer {
                    Ok(config) => {
                        let switches = config.switches();
                        let rated = this.sources.mine.as_ref().is_some_and(|mine| mine.rated);
                        this.sources.mine = Some(Mine {
                            uuid: client.account().uuid().to_owned(),
                            password,
                            posters: client.posters(&config),
                            rated,
                            many: [switches.debrids.len(), switches.sources.len()],
                        });
                        this.sources.typed.clear();
                        this.sources.take(&config);
                        this.sources.keep();
                        this.rate_posters(cx);
                    }
                    Err(error) => {
                        // The password may have been changed there. Then the new one is needed.
                        if matches!(error, Error::Credentials) {
                            this.forget(cx);
                        }
                        this.sources.wrong = Some(says(&error));
                    }
                }
                cx.notify();
            });
        });
        self.sources.doing = Some((Doing::Reading, task));
        cx.notify();
    }

    fn save(&mut self, window: &Window, cx: &mut Context<Self>) {
        let sources = &mut self.sources;
        let (Some(client), Some(mine), Some(from)) =
            (self.shared.now.aiostreams(), &sources.mine, &sources.had)
        else {
            return;
        };
        if sources.doing.is_some() {
            return;
        }
        let (password, from, to) = (mine.password.clone(), from.clone(), sources.now.clone());
        sources.wrong = None;
        let job = self
            .shared
            .bridge
            .tokio()
            .spawn(async move { client.change(&password, &from, &to).await });
        let task = cx.spawn_in(window, async move |this, cx| {
            let answer = job.await.unwrap_or(Err(Error::Timeout));
            let _ = this.update_in(cx, |this, window, cx| {
                this.sources.doing = None;
                match answer {
                    Ok(config) => {
                        this.sources.take(&config);
                        this.shared
                            .finder
                            .update(cx, |finder, _| finder.forget_found());
                        Toast::new("Saved at AIOStreams")
                            .description("It counts from the next search, on all your devices.")
                            .show(window, cx);
                    }
                    // What was to be changed stays as it is, to try again.
                    Err(error) => this.sources.wrong = Some(says(&error)),
                }
                cx.notify();
            });
        });
        self.sources.doing = Some((Doing::Saving, task));
        cx.notify();
    }

    fn forget(&mut self, cx: &mut Context<Self>) {
        self.sources = Sources {
            file: std::mem::take(&mut self.sources.file),
            ..Sources::default()
        };
        self.sources.keep();
        self.rate_posters(cx);
        cx.notify();
    }

    /// By hand, so there's a way back.
    fn forget_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mine = self.sources.mine.clone();
        self.forget(cx);
        let (this, since) = (cx.entity(), self.shared.now.since());
        Toast::new("Password forgotten")
            .description("Nothing at AIOStreams has changed.")
            .action("Undo", move |window, cx| {
                this.update(cx, |this, cx| {
                    // Not for somebody else, nor over one that was typed since.
                    if this.shared.now.since() == since && this.sources.mine.is_none() {
                        this.sources.mine = mine.clone();
                        this.sources.keep();
                        this.rate_posters(cx);
                        this.read(window, cx);
                        cx.notify();
                    }
                });
            })
            .show(window, cx);
    }

    /// Every poster there is follows.
    pub fn rate_posters(&mut self, cx: &mut Context<Self>) {
        let posters = self.sources.posters();
        self.shared.art.update(cx, |art, _| art.rate(posters));
    }

    fn parts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Block> {
        let Some(client) = &self.shared.now.aiostreams() else {
            let addons = Button::new("to-addons")
                .variant(ButtonVariant::Outline)
                .child("Open Addons")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Go(Page::Addons))));
            let none = Setting::new("AIOStreams isn't installed", addons)
                .says("Add it by your own link. Then you choose here what it searches.");
            return vec![part("AIOStreams", vec![none], cx)];
        };
        let page = client.account().page();
        let host = client.account().server().host_str().unwrap_or_default();
        let host = host.to_owned();
        if !self.sources.is_for(client) {
            let opens = Button::new("sources-page")
                .variant(ButtonVariant::Outline)
                .child("Open in browser")
                .on_click(move |_, _, cx| cx.open_url(page.as_str()));
            let there = Setting::new(host, opens).says("Everything it can do is set there.");
            return vec![self.locked(cx), part("Your configuration", vec![there], cx)];
        }
        let mut parts = vec![];
        if !self.sources.unsaved() {
            let trouble = self.sources.trouble("Your configuration didn't load");
            parts.extend(trouble.map(|trouble| Block::new(90.0, trouble)));
        }
        let forget = Button::new("forget-sources")
            .variant(ButtonVariant::Ghost)
            .child("Forget")
            .on_click(cx.listener(|this, _, window, cx| this.forget_password(window, cx)));
        let opens = Button::new("sources-page")
            .variant(ButtonVariant::Outline)
            .child("Open in browser")
            .on_click(move |_, _, cx| cx.open_url(page.as_str()));
        let says = if self.sources.parent {
            "Part of it comes from another configuration, which isn't shown here."
        } else {
            "What you change counts on all your devices."
        };
        let account = vec![
            Setting::new(host, opens).says(says),
            Setting::new("Password", forget).says("Kept on this PC, encrypted."),
        ];
        parts.push(part("Your configuration", account, cx));
        let is_there = self.sources.had.is_some();
        if !is_there && !self.sources.is(Doing::Reading) {
            return parts;
        }
        let now = &self.sources.now;
        let busy = self.sources.is(Doing::Saving);
        let (cached, resolutions) = if is_there {
            let cached = toggle(
                "cached-only",
                "Cached releases only",
                now.cached_only,
                cx,
                |this, on, _| this.sources.now.cached_only = on,
            );
            let resolutions = self.resolutions(busy, cx).into_any_element();
            (cached.into_any_element(), resolutions)
        } else {
            let all = Skeleton::new("resolutions-wait");
            let all = all.w(px(RESOLUTIONS_WIDE)).h(px(waits::CONTROL));
            (switch_waits("cached-waits"), all.into_any_element())
        };
        let mut more = vec![
            Setting::new("Cached releases only", cached)
                .says("Hides what your debrid would have to download first."),
            Setting::new("Resolutions", resolutions).says("Those that are off aren't shown."),
        ];
        let mine = self.sources.mine.as_ref();
        if let Some(posters) = mine.and_then(|mine| mine.posters.as_ref()) {
            let by = posters.by().to_owned();
            let rated = mine.is_some_and(|mine| mine.rated);
            more.push(
                Setting::new(
                    "Ratings on posters",
                    toggle("rated", "Ratings on posters", rated, cx, |this, on, cx| {
                        if let Some(mine) = &mut this.sources.mine {
                            mine.rated = on;
                        }
                        this.sources.keep();
                        this.rate_posters(cx);
                    }),
                )
                .says(format!(
                    "From {by}, on every page. This is for this PC alone."
                )),
            );
        }
        parts.push(part("Releases", more, cx));
        let many = self.sources.mine.as_ref().map(|mine| mine.many);
        let kinds = [("Debrids", What::Debrids), ("Sources", What::Sources)];
        for ((name, what), many) in kinds.into_iter().zip(many.unwrap_or_default()) {
            let all = what.of(&self.sources.now);
            let (count, rows) = if is_there {
                let rows = all.iter().enumerate();
                let rows = rows.map(|(at, one)| switch(what, at, one, busy, cx));
                (all.len(), lines(rows.collect(), cx))
            } else {
                (many, waiting(name, many, cx))
            };
            if count > 0 {
                let scroll = window.use_keyed_state(name, cx, |_, _| ScrollHandle::new());
                let scroll = scroll.read(cx).clone();
                let whole = count as f32 * 60.0 - 10.0;
                parts.push(listed(name, whole, &scroll, rows, window));
            }
        }
        parts
    }

    fn resolutions(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let without = &self.sources.now.without;
        let shown = RESOLUTIONS.into_iter();
        let shown = shown.filter(|one| !without.iter().any(|left| left == one));
        let this = cx.weak_entity();
        ToggleGroup::new(
            "resolutions",
            RESOLUTIONS.map(|one| {
                let name = match one {
                    "2160p" => "4K",
                    "Unknown" => "Other",
                    name => name.trim_end_matches('p'),
                };
                ToggleGroupItem::new(one)
                    .label(name)
                    .disabled(busy)
                    .child(name)
            }),
        )
        .aria_label("Resolutions")
        .multiple(true)
        .value(shown)
        .on_change(move |shown: &[SharedString], _, cx| {
            let _ = this.update(cx, |this, cx| {
                // Others it knows stay as they are.
                let without = &mut this.sources.now.without;
                for one in RESOLUTIONS {
                    let (shows, had) = (
                        shown.iter().any(|shown| shown == one),
                        without.iter().any(|left| left == one),
                    );
                    if shows {
                        without.retain(|left| left != one);
                    } else if !had {
                        without.push(one.to_owned());
                    }
                }
                this.sources.tidy();
                cx.notify();
            });
        })
    }

    fn locked(&self, cx: &mut Context<Self>) -> Block {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let reading = self.sources.is(Doing::Reading);
        let input = Input::new("sources-password")
            .password()
            .placeholder("Password")
            .aria_label("AIOStreams password")
            .value(self.sources.typed.clone())
            .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                this.sources.typed = text.to_string();
                this.sources.wrong = None;
                cx.notify();
            }))
            .on_submit(cx.listener(|this, _: &SharedString, window, cx| {
                this.unlock(window, cx);
            }));
        let open = Button::new("open-sources")
            .disabled(self.sources.typed.is_empty())
            .loading(reading)
            .child("Open")
            .on_click(cx.listener(|this, _, window, cx| this.unlock(window, cx)));
        let says = "Choose which sources and debrids it searches, and what it leaves out. It needs \
                    the password you chose when you set AIOStreams up. That's kept on this PC, \
                    encrypted for your Windows account.";
        let form = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(div().flex_1().min_w_0().child(input))
            .child(open);
        let card = titled("Change AIOStreams from here").child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(div().text(TextSize::Sm).text_color(muted).child(says))
                .children(self.sources.trouble("It didn't open"))
                .child(form),
        );
        Block::new(220.0, card)
    }

    fn unlock(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.sources.typed.is_empty() && self.sources.doing.is_none() {
            self.open(self.sources.typed.clone(), window, cx);
        }
    }

    /// Under the page while there's something to save. Nothing in it moves for that.
    fn to_save(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let saving = self.sources.is(Doing::Saving);
        if !self.sources.unsaved() && !saving {
            return None;
        }
        let says = if saving {
            "AIOStreams checks every source first. That can take a while."
        } else {
            "Not saved yet"
        };
        let undo = Button::new("undo-sources")
            .variant(ButtonVariant::Ghost)
            .disabled(saving)
            .child("Undo")
            .on_click(cx.listener(|this, _, _, cx| {
                this.sources.now = this.sources.had.clone().unwrap_or_default();
                this.sources.wrong = None;
                cx.notify();
            }));
        let save = Button::new("save-sources")
            .loading(saving)
            .child("Save")
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        let bar = Card::new()
            .px(px(20.0))
            .py(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(div().flex_1().child(says))
            .child(undo)
            .child(save);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(self.sources.trouble("AIOStreams didn't save it"))
                .child(bar)
                .into_any_element(),
        )
    }
}

impl HasSheet for SourcesPage {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        let body = columns(self.parts(window, cx), window);
        Sheet::new(body, &self.scroll).foot(self.to_save(cx))
    }
}

#[derive(Clone, Copy)]
enum What {
    Sources,
    Debrids,
}

impl What {
    fn of(self, all: &Switches) -> &Vec<Source> {
        match self {
            Self::Sources => &all.sources,
            Self::Debrids => &all.debrids,
        }
    }
}

fn switch(
    what: What,
    at: usize,
    one: &Source,
    busy: bool,
    cx: &mut Context<SourcesPage>,
) -> Setting {
    let this = cx.weak_entity();
    let id = one.id.clone();
    let turns = Toggle::new(SharedString::from(format!("{at}-{id}")))
        .checked(one.on)
        .disabled(busy)
        .label(one.name.clone())
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                let now = &mut this.sources.now;
                let all = match what {
                    What::Sources => &mut now.sources,
                    What::Debrids => &mut now.debrids,
                };
                if let Some(one) = all.iter_mut().find(|one| one.id == id) {
                    one.on = on;
                }
                cx.notify();
            });
        });
    Setting::new(one.name.clone(), turns)
}

fn says(error: &Error) -> String {
    match error {
        Error::Credentials => "That isn't this configuration's password.".into(),
        Error::Refused(why) => why.clone(),
        error => format!("{error}."),
    }
}
