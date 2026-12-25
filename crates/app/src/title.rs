//! One film or series: its picture, one button that plays, and the releases to choose from.

use aiostreams::{Again, Known, SearchData, Stream, play_best};
use serde::{Deserialize, Serialize};

use bridge::{Details, Episode, Left, Title};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Pixels, Point, ScrollHandle, SharedString, Size,
    Window, div, linear_color_stop, linear_gradient, prelude::*, px, size,
};
use zen::{
    ActiveTheme, Alert, Button, ButtonSize, ButtonVariant, GlassExt, Icon, IconName, PressableExt,
    ScrollArea, Select, SelectItem, Skeleton, TextSize, Toast, Tone, ZenTextExt,
};

use crate::{
    card::{episode, look, picture, progress, still, tick},
    frame::{MARGIN, TOP, hint},
    grid::rows_below,
    look::{round, round_card, round_inside},
    menus::{What, episode_menu, has_episodes, mark_words, season_name, with_menu},
    root::Root,
    streams::{Asks, Streams, named},
    watch::Watch,
};

/// With this much width the releases stand beside the title; with less it's one or the other.
const BESIDE: f32 = 1000.0;
/// So wide at most is what's read on the left.
const READ: f32 = 1120.0;
/// How far the name in the title bar takes to come in.
const COMES_IN: f32 = 24.0;

pub struct TitlePage {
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
    pub showing: Showing,
    pub scroll: ScrollHandle,
    pub releases_scroll: ScrollHandle,
    /// One pane fits, and it's a series: its releases show in place of its episodes.
    one_pane: bool,
    on_releases: bool,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Showing {
    #[default]
    All,
    Cached,
    FourK,
}

impl TitlePage {
    pub fn new(
        title: Title,
        video: Option<String>,
        left: Option<Left>,
        played: Option<Played>,
        showing: Showing,
    ) -> Self {
        Self {
            season: video
                .as_deref()
                .and_then(episode)
                .map_or(1, |(season, _)| season),
            title,
            details: None,
            video,
            left,
            played,
            streams: Streams::None,
            play_soon: false,
            showing,
            scroll: ScrollHandle::new(),
            releases_scroll: ScrollHandle::new(),
            one_pane: false,
            on_releases: false,
        }
    }

    /// What Play takes of `data`.
    pub fn takes(&self, data: &SearchData) -> Option<(usize, Takes)> {
        Played::next(self.played.as_ref(), self.start() > 0.0, data)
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
        let gone = self.lead(view) + 40.0 - TOP;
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

    /// Year, length and rating, as far as they're known.
    pub fn facts(&self) -> Vec<String> {
        let details = self.details();
        let year = details.and_then(|d| d.title.year).or(self.title.year);
        let rating = details
            .and_then(|d| d.title.rating.clone())
            .or_else(|| self.title.rating.clone());
        [
            year.map(|year| year.to_string()),
            details.and_then(|d| d.runtime.clone()),
            rating.map(|rating| format!("IMDb {rating}")),
        ]
        .into_iter()
        .flatten()
        .collect()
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

impl Root {
    pub fn read_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        let was = page.details.is_some();
        page.details = self.bridge.read(|model| model.details());
        let ours = self.bridge.read(|model| model.left(&page.title));
        page.left = self.trakt.left(&page.title, ours);
        if !was && let Some(season) = page.chosen().map(|episode| episode.season) {
            page.season = season;
        }
        let (nowhere, play_soon) = (page.video.is_none(), page.play_soon);
        let next = self.title.as_ref().filter(|_| nowhere).and_then(|page| {
            let next = page.next_up(|episode| self.has_seen(&page.title, episode))?;
            Some((next.id.clone(), next.season))
        });
        if let Some((id, season)) = next
            && let Some(page) = &mut self.title
        {
            page.season = season;
            self.choose(id, window, cx);
            if play_soon {
                self.play(None, window, cx);
            }
        }
    }

    pub fn choose(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        page.video = Some(video.clone());
        page.play_soon = false;
        page.releases_scroll.set_offset(Point::default());
        self.find_streams(video, window, cx);
        cx.notify();
    }

    /// An episode was pressed: its releases show, beside the list or in its place.
    fn pick(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.show_releases(window, cx);
        let already = |page: &TitlePage| page.video.as_ref() == Some(&video);
        if !self.title.as_ref().is_some_and(already) {
            self.choose(video, window, cx);
        }
    }

    pub fn play_episode(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(video, window, cx);
        self.play(None, window, cx);
    }

    fn show_releases(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        page.on_releases = true;
        if page.one_pane {
            // What was pressed goes away, and the keys with it.
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Back from the releases to the episodes, where only one of them fits. Says whether it was so.
    pub fn back_to_episodes(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(page) = &mut self.title else {
            return false;
        };
        let was = page.only_releases();
        page.on_releases = false;
        cx.notify();
        was
    }

    /// Plays the release at `chosen`, or the best one.
    pub fn play(&mut self, chosen: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if chosen.is_none()
            && let Some(watch) = self.watching(cx).cloned()
        {
            watch.update(cx, |watch, cx| watch.grow(window, cx));
            return;
        }
        let Some(page) = &mut self.title else {
            return;
        };
        let data = match &page.streams {
            Streams::Ready(data) => data.clone(),
            // None is a series whose episodes aren't known yet: the first one starts when they are.
            Streams::Waiting | Streams::None => {
                page.play_soon = true;
                return cx.notify();
            }
            Streams::Failed(_) => return,
        };
        let Some(page) = &self.title else {
            return;
        };
        let takes = page.takes(&data);
        let at = chosen.or(takes.map(|(at, _)| at));
        let Some(stream) = at.and_then(|at| data.results.get(at)) else {
            if data.results.iter().any(Stream::is_to_be_cached) {
                Toast::new("No release of it is cached yet")
                    .description("Start caching one, and it's ready here once that's done.")
                    .show(window, cx);
                self.show_releases(window, cx);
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
        let mut asked = match self.ask(page.asks(), stream) {
            Ok(asked) => asked,
            Err(why) => {
                Toast::new("This one can't be played")
                    .description(why)
                    .show(window, cx);
                return;
            }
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
        self.keep_played(&key, stream, chosen.is_some());
        // It's being watched again, so it stays where it was going to be taken from.
        self.later.drop_for(What::StopResuming, &asked.title);
        // Another release of what's playing goes on from the same second.
        if let Some(watch) = self.watching(cx) {
            (asked.media.start, asked.media.start_of) = watch.read(cx).time();
            asked.media.start_rough = false;
        }
        self.watch_this(asked, window, cx);
    }

    /// Remembers what's played of the title with this key. What was chosen from the list stays
    /// until another is, also while it isn't there.
    pub fn keep_played(&mut self, key: &str, stream: &Stream, chosen: bool) {
        let before = self.bridge.played_of(key);
        if !chosen && before.is_some_and(|before: Played| before.chosen) {
            return;
        }
        let played = Played {
            what: stream.into(),
            chosen,
        };
        self.set_played(key, Some(played));
    }

    /// From now on Play takes the best one again.
    pub fn forget_played(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.title.as_ref().map(|page| page.title.key().to_owned()) else {
            return;
        };
        self.set_played(&key, None);
        cx.notify();
    }

    fn set_played(&mut self, key: &str, played: Option<Played>) {
        self.bridge.set_played(key, played.as_ref());
        if let Some(page) = &mut self.title
            && page.title.key() == key
        {
            page.played = played;
        }
    }

    /// The player in its corner, if it's on what this page is on.
    fn watching(&self, cx: &gpui::App) -> Option<&gpui::Entity<Watch>> {
        let video = self.title.as_ref()?.video.as_deref()?;
        self.watch
            .as_ref()
            .filter(|watch| watch.read(cx).video() == Some(video))
    }

    pub fn title_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let view = window.viewport_size();
        let wide = view.width;
        let beside = beside(view);
        let Some(page) = &mut self.title else {
            return div().into_any_element();
        };
        page.one_pane = !beside && !page.is_film();
        let Some(page) = &self.title else {
            return div().into_any_element();
        };
        // The picture stays where it is and goes dark as the page moves over it, so that what's
        // read is never read off a picture.
        let area = size(wide, (wide * 0.5625).min(view.height));
        let backdrop = page
            .backdrop()
            .map(|link| look(&self.art, &link, area, window, cx))
            .and_then(|look| picture(look, area, px(0.0)));
        let gone = (-page.scroll.offset().y / view.height * 2.5).clamp(0.0, 1.0);
        let gone = if page.only_releases() { 1.0 } else { gone };
        let base = |amount| t.background.color(amount);
        let behind = div()
            .absolute()
            .top_0()
            .left_0()
            .w(area.width)
            .h(area.height)
            .children(backdrop)
            // In from the left under the words, and down into the page.
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.0,
                linear_color_stop(base(0.82), 0.0),
                linear_color_stop(base(0.1), 0.75),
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
                    .pb(self.foot(window, cx))
                    .child(self.hero(cx))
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

    /// The name, the facts, the button and what it's about.
    fn hero(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let Some(page) = &self.title else {
            return div().into_any_element();
        };
        let details = page.details();
        let about = details
            .and_then(|details| details.title.about.clone())
            .or_else(|| page.title.about.clone());
        let mut facts = page.facts();
        facts.extend(details.filter(|d| !d.genres.is_empty()).map(|d| {
            let some: Vec<_> = d.genres.iter().take(3).cloned().collect();
            some.join(", ")
        }));
        div()
            .max_w(px(760.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text(TextSize::Xl4)
                    .font_weight(FontWeight::BOLD)
                    .tracking_tight()
                    .line_clamp(2)
                    .child(page.title.name.clone()),
            )
            .child(
                div()
                    .h(px(20.0))
                    .text(TextSize::Sm)
                    .text_color(t.muted_foreground.color(1.0))
                    .child(facts.join("  ·  ")),
            )
            .child(self.play_row(cx))
            .child(
                div()
                    .min_h(px(72.0))
                    .text(TextSize::Base)
                    .line_height(px(24.0))
                    .text_color(t.foreground.color(0.82))
                    .line_clamp(3)
                    .children(about),
            )
            .into_any_element()
    }

    /// The one bright button, and what it will play.
    fn play_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(page) = &self.title else {
            return div().into_any_element();
        };
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let does = if self.watching(cx).is_some() {
            "Back to"
        } else if page.start() > 0.0 {
            "Resume"
        } else {
            "Play"
        };
        let label = match page.video.as_deref().and_then(episode) {
            Some((season, number)) => format!("{does} S{season} E{number}"),
            None if does == "Back to" => "Back to it".into(),
            None => does.into(),
        };
        let (what, able) = match &page.streams {
            Streams::None => (String::new(), false),
            Streams::Waiting if page.play_soon => {
                ("Starts as soon as a release is found".into(), false)
            }
            Streams::Waiting => ("Finding releases".into(), true),
            Streams::Failed(why) => (why.clone(), false),
            Streams::Ready(data) => match page.takes(data) {
                Some((at, takes)) => {
                    let what = data.results[at].summary();
                    let what = match takes {
                        Takes::Best => what,
                        Takes::Again => format!("Last used: {what}"),
                        Takes::Nearest => format!("Nearest to your last choice: {what}"),
                        Takes::BestInstead => format!("Your last choice is gone. The best: {what}"),
                    };
                    (what, true)
                }
                None if page.video.as_ref().is_some_and(|v| self.caching.has(v)) => {
                    let coming = page
                        .video
                        .as_ref()
                        .is_some_and(|v| self.caching.is_coming(v));
                    let what = if coming {
                        "Being cached. It can be played once that's done."
                    } else {
                        "Asked for. It can be played once it's cached."
                    };
                    (what.into(), false)
                }
                None if data.results.iter().any(Stream::is_to_be_cached) => (
                    "No release of it is cached yet. Start caching one of them.".into(),
                    false,
                ),
                None => ("No release that plays was found".into(), false),
            },
        };
        div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                Button::new("play")
                    .size(ButtonSize::Lg)
                    .disabled(!able && !page.play_soon)
                    .loading(page.play_soon)
                    .child(Icon::new(IconName::Play).size(px(20.0)))
                    .child(label)
                    .on_click(cx.listener(|this, _, window, cx| this.play(None, window, cx))),
            )
            .child(self.keeps(&page.title, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .line_clamp(2)
                    .child(what),
            )
            .children(page.one_pane.then(|| {
                Button::new("releases")
                    .variant(ButtonVariant::Outline)
                    .child("Releases")
                    .on_click(cx.listener(|this, _, window, cx| this.show_releases(window, cx)))
            }))
            .into_any_element()
    }

    /// Whether it's in the library, and with Trakt in its watchlist and rated.
    fn keeps(&self, title: &Title, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tone = cx.theme().tokens.primary.color(1.0);
        let button = |id: &'static str, says: String, icon: &'static str, on: bool| {
            let icon = Icon::path(icon)
                .size(px(20.0))
                .when(on, |icon| icon.color(tone));
            let button = Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Icon)
                .label(says.clone())
                .child(icon);
            (id, says, button)
        };
        let shown = |(id, says, button): (&'static str, String, Button),
                     does: fn(&mut Root, Title, &mut Window, &mut Context<Root>),
                     cx: &mut Context<Self>| {
            let title = title.clone();
            let button = button.on_click(
                cx.listener(move |this, _, window, cx| does(this, title.clone(), window, cx)),
            );
            hint(id, says, button)
        };
        let library = if self.standing(title).in_library {
            shown(
                button("keep", "Remove from library".into(), "bookmark.svg", true),
                |this, title, window, cx| this.change_later(What::LeaveLibrary, title, window, cx),
                cx,
            )
        } else {
            let add = button("keep", "Add to library".into(), "bookmark-empty.svg", false);
            shown(add, Root::add_to_library, cx)
        };
        let trakts = self.trakt.is_on() && title.key().starts_with("tt");
        let watchlist = trakts.then(|| {
            let says = if self.trakt.in_watchlist(title) {
                "Remove from Trakt watchlist"
            } else {
                "Add to Trakt watchlist"
            };
            shown(
                button(
                    "list",
                    says.into(),
                    "list.svg",
                    self.trakt.in_watchlist(title),
                ),
                |this, title, window, cx| {
                    let there = this.trakt.in_watchlist(&title);
                    this.set_in_watchlist(title, !there, window, cx);
                },
                cx,
            )
        });
        let rating = trakts.then(|| {
            let (says, icon) = match self.trakt.rating(title) {
                Some(rating) => (format!("You gave it {rating} of 10"), "star-full.svg"),
                None => ("Rate on Trakt".into(), "star.svg"),
            };
            let rated = self.trakt.rating(title).is_some();
            shown(
                button("rate-it", says, icon, rated),
                |this, title, _, cx| this.ask_for_rating(title, cx),
                cx,
            )
        });
        // None where there's nothing to mark.
        let watched = if title.kind == "movie" {
            Some(self.standing(title).watched)
        } else {
            self.all_seen(None).filter(|_| has_episodes(title))
        };
        let seen = watched.map(|watched| {
            shown(
                button("seen", mark_words(!watched).into(), "watched.svg", watched),
                |this, title, window, cx| {
                    if title.kind == "movie" {
                        let watched = this.standing(&title).watched;
                        return this.mark_film(title, !watched, window, cx);
                    }
                    let watched = this.all_seen(None) == Some(true);
                    this.mark_series(title, None, !watched, window, cx);
                },
                cx,
            )
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(library)
            .children(seen)
            .children(watchlist)
            .children(rating)
    }

    /// Whether an episode of the page's series is watched, whoever says so.
    fn has_seen(&self, title: &Title, episode: &Episode) -> bool {
        let trakt = || self.trakt.has_seen(title, episode.season, episode.number);
        let was = episode.watched || trakt();
        self.later.is_watched(title, episode, was)
    }

    /// Whether everything that's out of the page's series, or of one season, is watched. None if
    /// nothing is out.
    fn all_seen(&self, season: Option<u32>) -> Option<bool> {
        let page = self.title.as_ref()?;
        let now = chrono::Utc::now();
        let mut out = page
            .episodes()
            .iter()
            .filter(|at| season.map_or(at.season != 0, |season| at.season == season))
            .filter(|at| at.is_out(now))
            .map(|at| self.has_seen(&page.title, at));
        let first = out.next()?;
        Some(first && out.all(|seen| seen))
    }

    /// The episodes, in `room` across.
    fn episode_list(
        &self,
        room: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let page = self.title.as_ref()?;
        if page.is_film() {
            return None;
        }
        let markable = has_episodes(&page.title);
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let inset = |child: AnyElement| {
            div()
                .relative()
                .pt(px(24.0))
                .child(child)
                .into_any_element()
        };
        let still_size = if room > px(900.0) {
            size(px(176.0), px(99.0))
        } else {
            size(px(128.0), px(72.0))
        };
        let height = still_size.height + px(16.0);
        match &page.details {
            None => {
                return Some(inset(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children((0..5).map(|n| {
                            Skeleton::new(("episode-wait", n as usize))
                                .w_full()
                                .h(height - px(8.0))
                                .rounded(round(cx))
                        }))
                        .into_any_element(),
                ));
            }
            Some(Err(why)) => {
                return Some(inset(
                    Alert::new()
                        .title("The episodes didn't load")
                        .child(why.clone())
                        .into_any_element(),
                ));
            }
            Some(Ok(_)) => {}
        }
        let mut seasons: Vec<u32> = page.episodes().iter().map(|e| e.season).collect();
        seasons.dedup();
        let choose = Select::new("season")
            .value(Some(page.season.to_string()))
            .items(
                seasons
                    .iter()
                    .map(|season| SelectItem::new(season.to_string(), season_name(*season))),
            )
            .on_change(cx.listener(|this, season: &SharedString, _, cx| {
                if let (Some(page), Ok(season)) = (&mut this.title, season.parse()) {
                    page.season = season;
                    cx.notify();
                }
            }))
            .w(px(180.0));
        let season_seen = self.all_seen(Some(page.season));
        let mark_season = season_seen.map(|seen| {
            let (title, season) = (page.title.clone(), page.season);
            let name = season_name(season).to_lowercase();
            let says = if seen { "unwatched" } else { "watched" };
            Button::new("mark-season")
                .variant(ButtonVariant::Ghost)
                .child(Icon::path(if seen { "undone.svg" } else { "watched.svg" }).size(px(18.0)))
                .child(format!("Mark {name} as {says}"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.mark_series(title.clone(), Some(season), !seen, window, cx);
                }))
        });
        let now = chrono::Utc::now();
        let this = cx.weak_entity();
        let season: Vec<&Episode> = page
            .episodes()
            .iter()
            .filter(|episode| episode.season == page.season)
            .collect();
        // Some have hundreds, each with a still to be had.
        let above = window.viewport_size().height + px(400.0);
        let rows = rows_below(above, &page.scroll, season.len(), height, window);
        let episodes: Vec<_> = season[rows.range.clone()]
            .iter()
            .map(|&at| {
                let chosen = page.video.as_ref() == Some(&at.id);
                let out = at.is_out(now);
                let id = at.id.clone();
                let watched = self.has_seen(&page.title, at);
                let still = at
                    .still
                    .as_ref()
                    .map(|link| look(&self.art, link, still_size, window, cx))
                    .and_then(|look| picture(look, still_size, round_inside(cx)));
                let when = at
                    .released
                    .map(|released| released.format("%b %-d, %Y").to_string());
                let left = page.left.as_ref();
                let left = left.filter(|left| left.video == at.id && left.at > 0.0);
                let row = div()
                    .id(SharedString::from(format!("episode {}", at.id)))
                    .pressable(at.name.clone(), cx)
                    .h(height)
                    .p(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .rounded(round(cx))
                    .when(chosen, |row| row.bg(t.primary.color(0.15)))
                    .when(!out, |row| row.opacity(0.5))
                    .hover(|s| s.bg(t.tint.color(0.07)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(still_size.width)
                            .h(still_size.height)
                            .rounded(round_inside(cx))
                            .bg(t.muted.color(0.5))
                            .children(still)
                            .children(left.map(|left| progress(left.progress, 8.0, cx)))
                            .children(watched.then(|| tick().top(px(4.0)).right(px(4.0)))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!("{}. {}", at.number, at.name)),
                            )
                            .child(
                                div()
                                    .pt(px(2.0))
                                    .text(TextSize::Sm)
                                    .text_color(muted)
                                    .line_clamp(2)
                                    .children(at.about.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(88.0))
                            .text_right()
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .children(when),
                    )
                    .children(markable.then(|| {
                        let (title, id) = (page.title.clone(), at.id.clone());
                        let tone = t.primary.color(1.0);
                        let icon = Icon::path("watched.svg").size(px(20.0));
                        let says = mark_words(!watched);
                        let name = SharedString::from(format!("mark {}", at.id));
                        let button = Button::new(name.clone())
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Icon)
                            .label(format!("{says}: {}", at.name))
                            .child(if watched {
                                icon.color(tone)
                            } else {
                                icon.color(muted)
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                // The row under it isn't pressed with it.
                                cx.stop_propagation();
                                let (title, id) = (title.clone(), id.clone());
                                this.mark_episode(title, id, !watched, window, cx);
                            }));
                        hint(name, says, button)
                    }))
                    .on_click(
                        cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            this.pick(id.clone(), window, cx);
                            if event.click_count() > 1 {
                                this.play(None, window, cx);
                            }
                        }),
                    );
                with_menu(
                    SharedString::from(format!("episode-menu {}", at.id)),
                    round(cx),
                    true,
                    row.into_any_element(),
                    episode_menu(
                        &this,
                        &page.title,
                        at,
                        (watched, season_seen == Some(true)),
                        left.is_some(),
                    ),
                    cx,
                )
            })
            .collect();
        Some(inset(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(choose)
                        .children(mark_season.filter(|_| markable)),
                )
                // The stills' edge lines up with the words above them.
                .child(
                    div()
                        .mx(px(-8.0))
                        .child(div().h(rows.before))
                        .children(episodes)
                        .child(div().h(rows.after)),
                )
                .into_any_element(),
        ))
    }
}

fn beside(view: Size<Pixels>) -> bool {
    view.width >= px(BESIDE)
}

impl TitlePage {
    /// Where the name starts, down the page: under enough of the picture to know it by. A film
    /// beside its releases has nothing below, so it stands lower.
    fn lead(&self, view: Size<Pixels>) -> f32 {
        let high = view.height.as_f32();
        if self.is_film() && beside(view) {
            return (high * 0.48).max(TOP + 24.0);
        }
        (high * 0.24).clamp(TOP + 24.0, 340.0)
    }

    fn backdrop(&self) -> Option<url::Url> {
        match &self.details {
            Some(Ok(details)) if details.backdrop.is_some() => details.backdrop.clone(),
            _ => still(&self.title),
        }
    }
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
    use super::*;

    fn page() -> TitlePage {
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
        TitlePage::new(title, Some("tt1:2:5".into()), None, None, Showing::All)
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
        let next = |page: &TitlePage, seen: &[&str]| {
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
}
