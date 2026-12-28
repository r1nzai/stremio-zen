//! One film or series: its picture, one button that plays, and the releases to choose from.

mod about;
mod episodes;
mod hero;

use std::{cell::Cell, rc::Rc};

use aiostreams::{Again, Known, SearchData, Stream, play_best};
use serde::{Deserialize, Serialize};

use bridge::{Bridge, Details, Episode, Left, Title};
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, Pixels,
    Point, ScrollHandle, SharedString, Size, Subscription, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px, size,
};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, GlassExt, Icon, IconName,
    PressableExt, ScrollArea, Select, SelectItem, Skeleton, TextSize, Toast, Tone, ZenTextExt,
};

use episodes::Finding;
pub use hero::lettering;

use crate::{
    art::Look,
    buttons::hint,
    card::{episode, look, picture, progress, still, still_of, tick},
    grid::rows_below,
    look::{MARGIN, TOP, round, round_card, round_inside},
    menus::{What, has_episodes, mark_words, season_name, with_menu},
    releases::{Listing, Lists},
    remembered::{Showing, habits},
    shared::{Drawn, Page, Shared, Wants},
    streams::{Says, Streams, take_over},
    waits,
    watch::{Asks, Watch, named},
};

/// With this much width the releases stand beside the title; with less it's one or the other.
const BESIDE: f32 = 1000.0;
/// So wide at most is what's read on the left.
const READ: f32 = 1120.0;
/// No wider are the lines that tell of it.
const WORDS: f32 = 760.0;
/// How high the box is that the name stands at the foot of, or its logo.
const NAME: f32 = 88.0;
/// How far the name in the title bar takes to come in.
const COMES_IN: f32 = 24.0;

/// A title as it was opened, and what shows of it.
pub struct Opened {
    pub title: Title,
    details: Option<Result<Details, String>>,
    /// The film, or the episode chosen.
    video: Option<String>,
    /// Where the account has it, up to now.
    left: Option<Left>,
    /// The release that was played last.
    played: Option<Played>,
    season: u32,
    pub streams: Streams,
    /// Play was pressed before there was anything to play.
    pub play_soon: bool,
    pub listing: Listing,
    pub scroll: ScrollHandle,
    /// One pane fits, and it's a series: its releases show in place of its episodes.
    one_pane: bool,
    on_releases: bool,
    /// Only its id was given, and it may be a series.
    guessed: bool,
    /// Everything that's known of it shows over the page.
    tells_all: bool,
    finding: Finding,
    /// It was on show before more was known of it than what it was opened with.
    waited: Cell<bool>,
    /// Where the episodes begin, down the window, as they were drawn last.
    list_top: Rc<Cell<Pixels>>,
    /// The season and the episode asked for, where no list of them is known.
    by_number: (u32, u32),
    /// Of the button that plays, which is where the keyboard starts.
    pub play: Option<FocusHandle>,
}

/// The release of a film or a series that was played last.
#[derive(Clone, Serialize, Deserialize)]
pub struct Played {
    pub what: Known,
    /// Chosen from the list, and not by Play.
    pub chosen: bool,
}

/// What Play takes, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    Best,
    /// What was chosen last, or was left halfway.
    Again,
    /// What was chosen isn't there: the nearest to it.
    Nearest,
    /// Nor is anything like it.
    BestInstead,
}

impl Played {
    /// Remembers what's played of the title with this key. What was chosen from the list stays
    /// until another is, also while it isn't there.
    pub fn keep(bridge: &Bridge, key: &str, stream: &Stream, chosen: bool) {
        let before = bridge.played_of(key);
        if !chosen && before.is_some_and(|before: Self| before.chosen) {
            return;
        }
        let what = stream.into();
        bridge.set_played(key, Some(&Self { what, chosen }));
    }

    /// What Play takes of `data`. What was chosen from the list counts from then on, for all of a
    /// series. What Play took by itself counts only while it's halfway: something better may have
    /// come by the next time.
    pub fn next(played: Option<&Self>, halfway: bool, data: &SearchData) -> Option<(usize, Takes)> {
        let best = play_best(&data.results)?;
        let Some(Self { what, chosen }) = played.filter(|played| played.chosen || halfway) else {
            return Some((best, Takes::Best));
        };
        Some(match what.find(&data.results) {
            Some((found, Again::File | Again::Same)) => (found, Takes::Again),
            Some((found, Again::Close)) if *chosen => (found, Takes::Nearest),
            None if *chosen => (best, Takes::BestInstead),
            _ => (best, Takes::Best),
        })
    }
}

impl Opened {
    pub fn new(
        title: Title,
        video: Option<String>,
        left: Option<Left>,
        played: Option<Played>,
        showing: Showing,
    ) -> Self {
        let (season, number) = video.as_deref().and_then(episode).unwrap_or((1, 1));
        Self {
            season,
            title,
            details: None,
            video,
            left,
            played,
            streams: Streams::None,
            play_soon: false,
            listing: Listing::new(showing),
            scroll: ScrollHandle::new(),
            one_pane: false,
            waited: Cell::new(false),
            on_releases: false,
            guessed: false,
            tells_all: false,
            finding: Finding::default(),
            list_top: Rc::default(),
            by_number: (season, number),
            play: None,
        }
    }

    /// What Play takes of `data`.
    pub fn takes(&self, data: &SearchData) -> Option<(usize, Takes)> {
        Played::next(self.played.as_ref(), self.start() > 0.0, data)
    }

    /// Whether none of the addons said what it is.
    pub fn is_untold(&self) -> bool {
        matches!(self.details, Some(Err(_)))
    }

    /// Whether there's a choice of theirs to forget.
    pub fn has_chosen(&self) -> bool {
        self.played.as_ref().is_some_and(|played| played.chosen)
    }

    fn only_releases(&self) -> bool {
        self.one_pane && self.on_releases
    }

    pub fn video(&self) -> Option<&String> {
        self.video.as_ref()
    }

    pub fn at_top(&self) -> bool {
        !self.only_releases() && self.scroll.offset().y > px(-24.0)
    }

    /// How much of the name shows in the title bar: none while it can be read on the page.
    pub fn in_header(&self, view: Size<Pixels>) -> f32 {
        if self.only_releases() {
            return 1.0;
        }
        let gone = self.lead(view) + NAME - TOP;
        ((-self.scroll.offset().y.as_f32() - gone) / COMES_IN).clamp(0.0, 1.0)
    }

    /// The episode picked, as "S1 E3".
    pub fn number(&self) -> Option<String> {
        let (season, number) = self.video.as_deref().and_then(episode)?;
        Some(format!("S{season} E{number}"))
    }

    pub fn is_film(&self) -> bool {
        self.title.kind == "movie"
    }

    fn details(&self) -> Option<&Details> {
        self.details.as_ref()?.as_ref().ok()
    }

    /// Year and length, as far as they're known.
    fn measures(&self) -> impl Iterator<Item = String> {
        let details = self.details();
        let year = details.and_then(|d| d.title.year).or(self.title.year);
        let runtime = details.and_then(|d| d.runtime.clone());
        year.map(|year| year.to_string()).into_iter().chain(runtime)
    }

    fn rating(&self) -> Option<String> {
        let details = self.details().and_then(|d| d.title.rating.as_ref());
        let rating = details.or(self.title.rating.as_ref())?;
        Some(format!("IMDb {rating}"))
    }

    /// Year, length and rating, as far as they're known.
    pub fn facts(&self) -> Vec<String> {
        self.measures().chain(self.rating()).collect()
    }

    fn episodes(&self) -> &[Episode] {
        match &self.details {
            Some(Ok(details)) => &details.episodes,
            _ => &[],
        }
    }

    pub fn chosen(&self) -> Option<&Episode> {
        let video = self.video.as_ref()?;
        self.episodes().iter().find(|episode| &episode.id == video)
    }

    /// The second to start at.
    fn start(&self) -> f64 {
        let left = self.left.as_ref();
        left.filter(|left| self.is_film() || self.video.as_ref() == Some(&left.video))
            .map_or(0.0, |left| left.at)
    }

    /// Where to go on in a series: at what was left, or if that was watched at the next that
    /// wasn't. `seen` says of an episode whether it is.
    fn next_up(&self, seen: impl Fn(&Episode) -> bool) -> Option<&Episode> {
        let now = chrono::Utc::now();
        let episodes = self.episodes();
        let is_out = |episode: &&Episode| episode.is_out(now);
        let left = self.left.as_ref();
        let at = left.and_then(|left| episodes.iter().position(|e| e.id == left.video));
        let Some(at) = at else {
            // Never played here, but it can have been marked.
            let mut all = episodes.iter().filter(|e| e.season != 0).filter(is_out);
            return all.find(|e| !seen(e)).or(episodes.first());
        };
        let stands = &episodes[at];
        if left.is_some_and(|left| left.at > 0.0) || !seen(stands) {
            return Some(stands);
        }
        // Specials go on with specials.
        let mut after = episodes[at + 1..]
            .iter()
            .take_while(|e| (e.season == 0) == (stands.season == 0))
            .filter(is_out)
            .peekable();
        // All of them seen, it's being watched again.
        let again = after.peek().copied();
        after.find(|e| !seen(e)).or(again).or(Some(stands))
    }

    /// What it is that's to be played.
    pub fn asks(&self) -> Asks {
        Asks {
            title: self.title.clone(),
            video: self.video.clone().unwrap_or_default(),
            name: self.name(),
            backdrop: self.backdrop(),
        }
    }

    fn name(&self) -> String {
        match (self.chosen(), self.video.as_deref().and_then(episode)) {
            (Some(at), _) => named(&self.title, at),
            (None, Some((season, number))) => {
                format!("{} · S{season} E{number}", self.title.name)
            }
            _ => self.title.name.clone(),
        }
    }
}

/// The page of a title.
pub struct TitlePage {
    pub shared: Shared,
    pub page: Opened,
    _hears: Subscription,
}

impl EventEmitter<Wants> for TitlePage {}

impl TitlePage {
    /// On the episode `from` or where it was left. `guessed` if only its id was given, and it may
    /// be a series and no film.
    pub fn new(
        shared: &Shared,
        title: Title,
        from: Option<String>,
        guessed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let bridge = &shared.bridge;
        let id = title.key().to_owned();
        bridge.open_title(&title.kind, &id);
        let film = title.kind == "movie";
        let played = bridge.played_of(&id);
        let showing = habits(bridge).releases;
        let left = shared.titles.read(cx).left_of(&title, cx);
        shared
            .trakt
            .update(cx, |trakt, cx| trakt.read_episodes(&title, cx));
        let halfway = left.as_ref().filter(|left| left.at > 0.0);
        let video = film
            .then_some(id)
            .or(from)
            .or_else(|| halfway.map(|left| left.video.clone()));
        let mut page = Opened::new(title, video, left, played, showing);
        page.play = Some(cx.focus_handle());
        page.guessed = guessed;
        let mut this = Self {
            _hears: cx.subscribe_in(&shared.finder, window, |this, _, says, window, cx| {
                this.hear(says, window, cx);
            }),
            shared: shared.clone(),
            page,
        };
        this.find(window, cx);
        this.read(window, cx);
        this
    }

    pub fn title(&self) -> &Title {
        &self.page.title
    }

    /// Of which title and which episode it is, and what's known of them by now.
    pub fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.page;
        let was = page.details.is_some();
        page.details = self.shared.bridge.read(|model| model.details());
        let kind = match &page.details {
            Some(Ok(details)) => Some(&*details.title.kind),
            // There's no such film.
            Some(Err(_)) => Some("series"),
            None => None,
        };
        if page.guessed
            && let Some(kind) = kind.filter(|kind| *kind != page.title.kind)
        {
            let title = Title::unknown(kind.to_owned(), page.title.key().to_owned());
            page.guessed = false;
            return cx.emit(Wants::Instead(title));
        }
        // It was opened by its id alone.
        if page.title.name.is_empty()
            && let Some(Ok(details)) = &page.details
        {
            page.title = Title {
                kind: page.title.kind.clone(),
                ..details.title.clone()
            };
        }
        page.left = self.shared.titles.read(cx).left_of(&page.title, cx);
        if !was && let Some(season) = page.chosen().map(|episode| episode.season) {
            page.season = season;
        }
        if self.page.video.is_some() {
            return;
        }
        let play_soon = self.page.play_soon;
        let plays = self.page.details().and_then(|told| told.plays.clone());
        let next = || {
            let next = self.page.next_up(|episode| self.has_seen(episode, cx))?;
            Some((next.id.clone(), Some(next.season)))
        };
        let Some((video, season)) = plays.map(|video| (video, None)).or_else(next) else {
            return;
        };
        if let Some(season) = season {
            self.page.season = season;
        }
        self.choose(video, window, cx);
        if play_soon {
            self.play(None, window, cx);
        }
    }

    /// It's about this film or episode from now on.
    pub fn choose(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.page.video = Some(video);
        self.page.play_soon = false;
        self.page.listing.scroll.set_offset(Point::default());
        self.find(window, cx);
    }

    /// Finds releases of what's chosen. They show as they come.
    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.page.video.clone() else {
            return;
        };
        let (finder, kind) = (&self.shared.finder, &self.page.title.kind);
        let streams = finder.update(cx, |finder, cx| finder.ask(kind, &video, cx));
        self.found(streams, window, cx);
    }

    fn found(&mut self, streams: Streams, window: &mut Window, cx: &mut Context<Self>) {
        let there = !matches!(streams, Streams::Waiting);
        self.page.streams = streams;
        if there && std::mem::take(&mut self.page.play_soon) {
            self.play(None, window, cx);
        }
        cx.notify();
    }

    fn hear(&mut self, says: &Says, window: &mut Window, cx: &mut Context<Self>) {
        let of_it = |video: &String| self.page.video.as_ref() == Some(video);
        match says {
            Says::Found(video, streams) if of_it(video) => {
                self.found(streams.clone(), window, cx);
            }
            Says::Cached(video, both) if of_it(video) => {
                let (what, there) = &**both;
                if let Streams::Ready(data) = &mut self.page.streams {
                    take_over(data, what, there);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Asks once more for whatever didn't come.
    pub fn again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page.is_untold() {
            let title = &self.page.title;
            self.shared
                .bridge
                .open_title_again(&title.kind, title.key());
        }
        if matches!(self.page.streams, Streams::Failed(_)) {
            self.find(window, cx);
        }
        cx.notify();
    }

    /// Another takes its place. What was asked of it isn't wanted any more.
    pub fn leave(&mut self) {
        self.page.play_soon = false;
    }

    /// It's gone back to, as it was left.
    pub fn come_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = &self.page.title;
        self.shared.bridge.open_title(&title.kind, title.key());
        self.find(window, cx);
        self.read(window, cx);
    }

    /// An episode was pressed: its releases show, beside the list or in its place.
    fn pick(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_releases(cx);
        if self.page.video.as_ref() != Some(&video) {
            self.choose(video, window, cx);
        }
    }

    pub fn play_episode(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(video, window, cx);
        self.play(None, window, cx);
    }

    fn show_releases(&mut self, cx: &mut Context<Self>) {
        let page = &mut self.page;
        page.on_releases = true;
        if page.one_pane {
            // What was pressed goes away, and the keys with it.
            cx.emit(Wants::Keys);
        }
        cx.notify();
    }

    /// Back from the releases to the episodes, where only one of them fits. Says whether it was so.
    pub fn back_to_episodes(&mut self, cx: &mut Context<Self>) -> bool {
        let page = &mut self.page;
        let was = page.only_releases();
        page.on_releases = false;
        cx.notify();
        was
    }

    /// Plays the release at `chosen`, or the best one.
    pub fn play(&mut self, chosen: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if chosen.is_none()
            && let Some(watch) = self.watching(cx)
        {
            watch.update(cx, |watch, cx| watch.grow(window, cx));
            return;
        }
        let page = &mut self.page;
        let data = match &page.streams {
            Streams::Ready(data) => data.clone(),
            // None is a series whose episodes aren't known yet: the first one starts when they are.
            Streams::Waiting | Streams::None => {
                page.play_soon = true;
                return cx.notify();
            }
            Streams::Nobody | Streams::Failed(_) => return,
        };
        let takes = page.takes(&data);
        let at = chosen.or(takes.map(|(at, _)| at));
        let Some(stream) = at.and_then(|at| data.results.get(at)) else {
            if data.results.iter().any(Stream::is_to_be_cached) {
                Toast::new("No release of it is cached yet")
                    .description("Start caching one, and it's ready here once that's done.")
                    .show(window, cx);
                self.show_releases(cx);
                return;
            }
            Toast::new("Nothing here can be played")
                .tone(Tone::Negative)
                .show(window, cx);
            return;
        };
        // It has a button of its own.
        if stream.is_to_be_cached() {
            return;
        }
        if let Some(page) = stream.page() {
            cx.open_url(page.as_str());
            return;
        }
        let mut asked = match self.shared.finder.read(cx).made(page.asks(), stream) {
            Ok(asked) => asked,
            Err(why) => return cant_play(why, window, cx),
        };
        asked.media.start = page.start();
        asked.media.start_of = page.left.as_ref().and_then(|left| left.whole);
        asked.media.start_rough = page.left.as_ref().is_some_and(|left| left.rough);
        if chosen.is_none()
            && let Some((_, takes)) = takes
        {
            say_instead(takes, stream, window, cx);
        }
        let key = asked.keep.title.clone();
        Played::keep(&self.shared.bridge, &key, stream, chosen.is_some());
        self.read_played();
        // It's being watched again, so it stays where it was going to be taken from.
        self.shared.titles.update(cx, |titles, _| {
            titles.later.drop_for(What::StopResuming, &asked.title);
        });
        // Another release of what's playing goes on from the same second.
        if let Some(watch) = self.watching(cx) {
            watch.read(cx).goes_on_in(&mut asked.media);
        }
        cx.emit(Wants::Watch(Box::new(asked)));
    }

    /// What's remembered of it may be another by now.
    pub fn read_played(&mut self) {
        self.page.played = self.shared.bridge.played_of(self.page.title.key());
    }

    /// From now on Play takes the best one again.
    pub fn forget_played(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(was) = self.page.played.take() else {
            return;
        };
        let key = self.page.title.key();
        self.shared.bridge.set_played(key, None::<&Played>);
        let (this, since) = (cx.entity(), self.shared.now.since());
        Toast::new("The release you chose is forgotten")
            .description("Play takes the best one again.")
            .action("Undo", move |_, cx| {
                this.update(cx, |this, cx| {
                    this.read_played();
                    // Not for somebody else, nor over one that was chosen since.
                    if this.shared.now.since() == since && !this.page.has_chosen() {
                        let key = this.page.title.key();
                        this.shared.bridge.set_played(key, Some(&was));
                        this.read_played();
                        cx.notify();
                    }
                });
            })
            .show(window, cx);
        cx.notify();
    }

    /// The player in its corner, if it's on what this page is on.
    fn watching(&self, cx: &App) -> Option<Entity<Watch>> {
        let video = self.page.video.as_deref()?;
        let watch = self.shared.now.watch()?;
        (watch.read(cx).video() == Some(video)).then_some(watch)
    }
}

impl Lists for TitlePage {
    fn shared(&self) -> &Shared {
        &self.shared
    }

    fn listing(&mut self) -> &mut Listing {
        &mut self.page.listing
    }

    fn play_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.play(Some(at), window, cx);
    }

    fn cache_at(&mut self, at: usize, cx: &mut Context<Self>) {
        let Streams::Ready(data) = &self.page.streams else {
            return;
        };
        let (asks, data) = (self.page.asks(), data.clone());
        self.shared
            .finder
            .update(cx, |finder, cx| finder.start_caching(asks, at, &data, cx));
    }
}

impl Drawn for TitlePage {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let view = window.viewport_size();
        let wide = view.width;
        let beside = beside(view);
        let page = &mut self.page;
        page.one_pane = !beside && !page.is_film();
        let page = &self.page;
        if page.details.is_none() {
            page.waited.set(true);
        }
        // The picture stays where it is and goes dark as the page moves over it, so that what's
        // read is never read off a picture.
        let area = size(wide, (wide * 0.5625).min(view.height));
        let mut seen = |link: url::Url| look(&self.shared.art, &link, area, window, cx);
        let backdrop = page.backdrop().map(&mut seen);
        // The one that showed before its addon told of its own stays under that until it's there.
        let there = matches!(backdrop, Some(Look::Ready(_, faded)) if faded == 1.0);
        let before = still(&page.title).filter(|_| !there && page.waited.get());
        let before = before.map(&mut seen);
        let backdrops = [before, backdrop].into_iter().flatten();
        let backdrops: Vec<_> = backdrops
            .filter_map(|look| picture(look, area, px(0.0)))
            .collect();
        let gone = (-page.scroll.offset().y / view.height * 2.5).clamp(0.0, 1.0);
        let gone = if page.only_releases() { 1.0 } else { gone };
        let base = |amount| t.background.color(amount);
        // As far as the words go in a small window too.
        let words_end = (px(MARGIN + WORDS * 1.5) / area.width).max(0.75);
        let behind = div()
            .absolute()
            .top_0()
            .left_0()
            .w(area.width)
            .h(area.height)
            .children(backdrops)
            // In from the left under the words, and down into the page.
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.0,
                linear_color_stop(base(0.88), 0.0),
                linear_color_stop(base(0.1), words_end),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.0,
                linear_color_stop(base(0.0), 0.2),
                linear_color_stop(base(1.0), 0.85),
            )))
            .child(div().absolute().inset_0().bg(base(0.9 * gone)));
        let whole = div().relative().size_full().child(behind);
        if page.only_releases() {
            return whole
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .pt(px(TOP + 16.0))
                        .px(px(MARGIN))
                        .flex()
                        .flex_col()
                        .child(self.releases(wide - px(2.0 * MARGIN), true, window, cx)),
                )
                .into_any_element();
        }
        let right = if beside {
            (wide * 0.46).clamp(px(500.0), px(1080.0))
        } else {
            px(0.0)
        };
        let read = (wide - right).min(px(READ));
        let left = ScrollArea::new("title")
            .track_scroll(&page.scroll)
            .flex_1()
            .h_full()
            .child(
                div()
                    .max_w(px(READ))
                    .px(px(MARGIN))
                    .pt(px(page.lead(view) - TOP))
                    .pb(self.shared.now.foot())
                    .child(self.hero(read - px(2.0 * MARGIN), window, cx))
                    .children(self.episode_list(read, window, cx))
                    .children((!beside && page.is_film()).then(|| {
                        div().pt(px(28.0)).child(self.releases(
                            wide - px(2.0 * MARGIN),
                            false,
                            window,
                            cx,
                        ))
                    })),
            );
        let theme = *cx.theme();
        whole
            .child(
                div()
                    .absolute()
                    .inset_0()
                    // Under the title bar, so that the scrollbar isn't behind its buttons.
                    .pt(px(TOP))
                    .flex()
                    .child(left)
                    .children(beside.then(|| {
                        let inside = right - px(20.0 + 2.0 * 16.0);
                        div()
                            .flex_none()
                            .w(right)
                            .h_full()
                            .pt(px(8.0))
                            .pb(px(20.0))
                            .pr(px(20.0))
                            .child(
                                div()
                                    .size_full()
                                    .pt(px(16.0))
                                    .px(px(16.0))
                                    .flex()
                                    .flex_col()
                                    .rounded(round_card(cx))
                                    .overflow_hidden()
                                    .glass(&theme)
                                    .glass_blur()
                                    .child(self.releases(inside, true, window, cx)),
                            )
                    })),
            )
            .into_any_element()
    }
}

fn beside(view: Size<Pixels>) -> bool {
    view.width >= px(BESIDE)
}

impl Opened {
    /// Where the name starts, down the page: under enough of the picture to know it by. A film
    /// beside its releases has nothing below, so it stands lower.
    fn lead(&self, view: Size<Pixels>) -> f32 {
        let high = view.height.as_f32();
        if self.is_film() && beside(view) {
            // All of it fits, and low enough to leave most of the picture.
            return (high * 0.48).min(high - 440.0).max(TOP + 24.0);
        }
        (high * 0.24 - 120.0).clamp(TOP + 24.0, 200.0)
    }

    fn backdrop(&self) -> Option<url::Url> {
        match &self.details {
            Some(Ok(details)) if details.backdrop.is_some() => details.backdrop.clone(),
            _ => still(&self.title),
        }
    }
}

pub fn cant_play(why: String, window: &mut Window, cx: &mut App) {
    Toast::new("This one can't be played")
        .description(why)
        .show(window, cx);
}

/// Says so when it isn't the release that was chosen.
pub fn say_instead(takes: Takes, stream: &Stream, window: &mut Window, cx: &mut gpui::App) {
    let this = match takes {
        Takes::Best | Takes::Again => return,
        Takes::Nearest => "Playing the nearest to it",
        Takes::BestInstead => "Playing the best one",
    };
    Toast::new("The release you chose isn't there now")
        .description(format!("{this}: {}", stream.summary()))
        .show(window, cx);
}

#[cfg(test)]
mod tests {
    use bridge::{Credits, Person};

    use super::*;
    use crate::stage::{self, Stage};

    fn page() -> Opened {
        let title = Title {
            id: "tt1".into(),
            imdb: None,
            kind: "series".into(),
            name: "One".into(),
            year: None,
            poster: None,
            shape: Default::default(),
            about: None,
            rating: None,
        };
        Opened::new(title, Some("tt1:2:5".into()), None, None, Showing::All)
    }

    #[test]
    fn the_name_is_in_the_title_bar_once_it_has_left_the_page() {
        let view = size(px(1320.0), px(840.0));
        let page = page();
        let shown = |y| {
            page.scroll.set_offset(gpui::point(px(0.0), px(y)));
            page.in_header(view)
        };
        assert_eq!(shown(0.0), 0.0);
        assert_eq!(shown(-100.0), 0.0);
        assert_eq!(shown(-400.0), 1.0);
    }

    #[test]
    fn goes_on_at_the_next_that_wasnt_watched() {
        let mut page = page();
        let episodes = [(1, 1), (1, 2), (1, 3), (2, 1), (0, 1)].map(|(season, number)| Episode {
            id: format!("tt1:{season}:{number}"),
            season,
            number,
            ..Episode::default()
        });
        page.details = Some(Ok(Details {
            title: page.title.clone(),
            episodes: episodes.into(),
            ..Details::default()
        }));
        let next = |page: &Opened, seen: &[&str]| {
            let next = page.next_up(|episode| seen.contains(&&episode.id[4..]));
            next.unwrap().id[4..].to_owned()
        };
        // Only marked, never played.
        assert_eq!(next(&page, &[]), "1:1");
        assert_eq!(next(&page, &["1:1", "1:3"]), "1:2");
        let left = |video: &str, at| Left {
            video: format!("tt1:{video}"),
            at,
            ..Left::default()
        };
        page.left = Some(left("1:1", 0.0));
        assert_eq!(next(&page, &["1:1", "1:2"]), "1:3");
        assert_eq!(next(&page, &["1:2"]), "1:1");
        assert_eq!(next(&page, &["1:1", "1:2", "1:3", "2:1"]), "1:2");
        // Halfway in one that was watched before.
        page.left = Some(left("1:1", 60.0));
        assert_eq!(next(&page, &["1:1"]), "1:1");
        page.left = Some(left("2:1", 0.0));
        assert_eq!(next(&page, &["2:1"]), "2:1");
        page.left = Some(left("0:1", 0.0));
        assert_eq!(next(&page, &["0:1"]), "0:1");
    }

    #[test]
    fn only_a_narrow_window_puts_the_releases_in_the_episodes_place() {
        let mut page = page();
        page.on_releases = true;
        assert!(!page.only_releases());
        page.one_pane = true;
        assert!(page.only_releases());
        assert_eq!(page.in_header(size(px(700.0), px(500.0))), 1.0);
        assert_eq!(page.number().as_deref(), Some("S2 E5"));
    }

    #[gpui::test]
    fn sends_who_has_no_addons_to_where_they_are_added(cx: &mut gpui::TestAppContext) {
        let film = stage::title("tt0000003", "movie", "Paper Harbour");
        let mut stage = Stage::new(cx, |shared, window, cx| {
            TitlePage::new(shared, film, None, false, window, cx)
        });
        stage.change(|page, window, cx| page.read(window, cx));
        let wants = stage.press("to-addons");
        assert!(matches!(wants[..], [Wants::Go(Page::Addons)]));
    }

    /// Everything on the page is where it stays, before anything is known of the title.
    #[gpui::test]
    fn nothing_moves_as_the_page_is_told_more(cx: &mut gpui::TestAppContext) {
        let person = |at: usize, face: bool| Person {
            name: format!("Somebody With a Name {at}"),
            role: face.then(|| "The baker".into()),
            photo: face.then(|| "http://127.0.0.1:1/face.png".parse().unwrap()),
        };
        let tells = |cast: usize, face: bool| Details {
            title: Title {
                about: Some("Many words. ".repeat(40)),
                ..stage::title("tt5", "series", "Paper Harbour")
            },
            runtime: Some("52m".into()),
            trailer: "http://127.0.0.1:1/trailer".parse().ok(),
            credits: Credits {
                cast: (0..cast).map(|at| person(at, face)).collect(),
                directors: (0..cast.min(2)).map(|at| person(at, false)).collect(),
                ..Credits::default()
            },
            episodes: (1..=20)
                .map(|number| Episode {
                    id: format!("tt5:1:{number}"),
                    name: format!("Part {number}"),
                    season: 1,
                    number,
                    about: Some("What it's about.".into()),
                    released: chrono::DateTime::from_timestamp(1_500_000_000, 0),
                    ..Episode::default()
                })
                .collect(),
            ..Details::default()
        };
        let releases = || {
            let one = |at: usize| Stream {
                addon: Some(format!("Addon {}", at % 2)),
                filename: Some(format!("Paper.Harbour.{at}.mkv")),
                ..Stream::default()
            };
            std::sync::Arc::new(SearchData {
                results: (0..30).map(one).collect(),
                errors: vec![],
            })
        };
        let series = stage::title("tt5", "series", "Paper Harbour");
        let mut stage = Stage::new(cx, |shared, window, cx| {
            TitlePage::new(shared, series, None, false, window, cx)
        });
        for wide in [2560.0, 1600.0, 1000.0, 720.0] {
            stage.resize(wide);
            let mut parts = vec![
                "play",
                "keep",
                "seen",
                "credits",
                "episodes-head",
                "episodes",
                "still-1",
                "still-2",
            ];
            if wide >= BESIDE {
                parts.extend(["release-choices", "release-0", "release-1"]);
            }
            stage.change(|page, _, _| {
                page.page.details = None;
                page.page.streams = Streams::Waiting;
            });
            let before = stage.places(&parts);
            for (cast, face) in [(0, false), (1, false), (30, false), (3, true), (30, true)] {
                stage.change(|page, _, _| {
                    page.page.details = Some(Ok(tells(cast, face)));
                    page.page.video = Some("tt5:1:1".into());
                    page.page.streams = Streams::Ready(releases());
                });
                let there = stage.places(&parts);
                for (n, part) in parts.iter().enumerate() {
                    let (before, there) = (before[n], there[n]);
                    let says = format!("{part} at {wide}, with {cast}");
                    if *part == "episodes" {
                        // How many there are isn't known.
                        assert_eq!(before.origin, there.origin, "{says}");
                        assert_eq!(before.size.width, there.size.width, "{says}");
                    } else {
                        assert_eq!(before, there, "{says}");
                    }
                }
            }
        }
    }
}
