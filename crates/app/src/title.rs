//! One film or series: its picture, one button that plays, and the releases to choose from.

mod about;
mod episodes;
mod hero;

use std::{cell::Cell, rc::Rc};

use aiostreams::{Again, Known, SearchData, Stream, play_best};
use serde::{Deserialize, Serialize};

use bridge::{Details, Episode, Left, Title};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, IntoElement, Pixels, Point, ScrollHandle,
    SharedString, Size, Window, div, linear_color_stop, linear_gradient, prelude::*, px, size,
};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, GlassExt, Icon, IconName,
    PressableExt, ScrollArea, Select, SelectItem, Skeleton, TextSize, Toast, Tone, ZenTextExt,
};

use episodes::Finding;
pub use hero::lettering;

use crate::{
    card::{episode, look, picture, progress, still, still_of, tick},
    frame::hint,
    grid::rows_below,
    look::{MARGIN, TOP, round, round_card, round_inside},
    menus::{What, episode_menu, has_episodes, mark_words, season_name, with_menu},
    root::Root,
    streams::{Asks, Streams, named},
    watch::Watch,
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
    /// Only this addon's releases show.
    pub from: Option<String>,
    pub scroll: ScrollHandle,
    pub releases_scroll: ScrollHandle,
    /// One pane fits, and it's a series: its releases show in place of its episodes.
    one_pane: bool,
    on_releases: bool,
    /// Only its id was given, and it may be a series.
    guessed: bool,
    /// Everything that's known of it shows over the page.
    tells_all: bool,
    finding: Finding,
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
            showing,
            from: None,
            scroll: ScrollHandle::new(),
            releases_scroll: ScrollHandle::new(),
            one_pane: false,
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

impl Root {
    pub fn read_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        let was = page.details.is_some();
        page.details = self.bridge.read(|model| model.details());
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
            self.title = None;
            return self.open(title, None, window, cx);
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
        let ours = self.bridge.read(|model| model.left(&page.title));
        page.left = self.trakt.left(&page.title, ours);
        if !was && let Some(season) = page.chosen().map(|episode| episode.season) {
            page.season = season;
        }
        let (nowhere, play_soon) = (page.video.is_none(), page.play_soon);
        let plays = self.title.as_ref().filter(|_| nowhere);
        if let Some(video) = plays.and_then(|page| page.details()?.plays.clone()) {
            self.choose(video, window, cx);
            if play_soon {
                self.play(None, window, cx);
            }
            return;
        }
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

    /// The title that was just opened as a film was only given by its id.
    pub fn may_be_a_series(&mut self) {
        if let Some(page) = &mut self.title {
            page.guessed = true;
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
            Streams::Nobody | Streams::Failed(_) => return,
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
        // As far as the words go in a small window too.
        let words_end = (px(MARGIN + WORDS * 1.5) / area.width).max(0.75);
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
                    .pb(self.foot(window, cx))
                    .child(self.hero(window, cx))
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

impl TitlePage {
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
