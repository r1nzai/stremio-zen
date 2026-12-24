//! One film or series: its picture, one button that plays, and the releases to choose from.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use aiostreams::{SearchData, play_best};
use bridge::{Details, Episode, Left, Title, ToWatch};
use gpui::{
    AnyElement, AppContext, Context, FontWeight, IntoElement, Pixels, Point, ScrollHandle,
    SharedString, Size, Window, div, linear_color_stop, linear_gradient, prelude::*, px, size,
};
use player::Media;
use zen::{
    ActiveTheme, Alert, Button, ButtonSize, ButtonVariant, GlassExt, Icon, IconName, PressableExt,
    ScrollArea, Select, SelectItem, Skeleton, TextSize, Toast, Tone, ZenTextExt,
};

use crate::{
    board::{episode, still},
    card::{look, picture, progress},
    frame::{MARGIN, SIDE, TOP},
    menus::{What, episode_menu, with_menu},
    root::Root,
    watch::{Asked, Watch, WatchError},
};

/// Links from a debrid service last hours; what's cached there changes sooner.
const FRESH: Duration = Duration::from_secs(10 * 60);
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
    season: u32,
    pub streams: Streams,
    /// Play was pressed before there was anything to play.
    play_soon: bool,
    pub showing: Showing,
    pub scroll: ScrollHandle,
    pub releases_scroll: ScrollHandle,
    /// One pane fits, and it's a series: its releases show in place of its episodes.
    one_pane: bool,
    on_releases: bool,
}

pub enum Streams {
    None,
    Waiting,
    Ready(Arc<SearchData>),
    Failed(String),
}

#[derive(Clone)]
pub struct Found {
    at: Instant,
    data: Arc<SearchData>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Showing {
    All,
    Cached,
    FourK,
}

impl TitlePage {
    pub fn new(title: Title, video: Option<String>, left: Option<Left>) -> Self {
        Self {
            season: video
                .as_deref()
                .and_then(episode)
                .map_or(1, |(season, _)| season),
            title,
            details: None,
            video,
            left,
            streams: Streams::None,
            play_soon: false,
            showing: Showing::All,
            scroll: ScrollHandle::new(),
            releases_scroll: ScrollHandle::new(),
            one_pane: false,
            on_releases: false,
        }
    }

    fn only_releases(&self) -> bool {
        self.one_pane && self.on_releases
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

    /// Where to go on in a series: at what was left, or after it if that was watched.
    fn next_up(&self) -> Option<&Episode> {
        let episodes = self.episodes();
        let left = self.left.as_ref();
        let at = left.and_then(|left| episodes.iter().position(|e| e.id == left.video));
        let Some(at) = at else {
            return episodes.first();
        };
        let now = chrono::Utc::now();
        let next = episodes.get(at + 1).filter(|next| {
            let left = &episodes[at];
            left.watched
                && self.left.as_ref().is_some_and(|left| left.at == 0.0)
                && (left.season == 0) == (next.season == 0)
                && next.released.is_none_or(|released| released <= now)
        });
        next.or(episodes.get(at))
    }

    fn name(&self) -> String {
        match (self.chosen(), self.video.as_deref().and_then(episode)) {
            (Some(at), _) => format!(
                "{} · S{} E{} · {}",
                self.title.name, at.season, at.number, at.name
            ),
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
        (page.details, page.left) = self
            .bridge
            .read(|model| (model.details(), model.left(&page.title)));
        if !was && let Some(season) = page.chosen().map(|episode| episode.season) {
            page.season = season;
        }
        if page.video.is_none()
            && let Some(next) = page.next_up()
        {
            let (id, season) = (next.id.clone(), next.season);
            page.season = season;
            let play_soon = page.play_soon;
            self.choose(id, window, cx);
            if play_soon {
                self.play(None, window, cx);
            }
        }
    }

    fn choose(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Asks AIOStreams for `video`, unless it was asked lately.
    pub fn find_streams(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        self.found.retain(|_, found| found.at.elapsed() < FRESH);
        if let Some(found) = self.found.get(&video) {
            page.streams = Streams::Ready(found.data.clone());
            return;
        }
        let Some(client) = self.aiostreams.clone() else {
            page.streams = Streams::Failed(
                "Install the AIOStreams addon in your Stremio account to find streams.".into(),
            );
            return;
        };
        let asked = Instant::now();
        page.streams = Streams::Waiting;
        let kind = page.title.kind.clone();
        let job = self.bridge.tokio().spawn({
            let video = video.clone();
            async move { client.search(&kind, &video).await }
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let streams = match answer {
                    Ok(Ok(data)) => {
                        this.speed.searched(asked.elapsed());
                        let data = Arc::new(data);
                        this.found.insert(
                            video.clone(),
                            Found {
                                at: Instant::now(),
                                data: data.clone(),
                            },
                        );
                        Streams::Ready(data)
                    }
                    Ok(Err(error)) => Streams::Failed(error.to_string()),
                    Err(_) => Streams::Failed("The search stopped".into()),
                };
                // They may be on another episode by now.
                if let Some(page) = &mut this.title
                    && page.video.as_ref() == Some(&video)
                {
                    page.streams = streams;
                    if std::mem::take(&mut page.play_soon) {
                        this.play(None, window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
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
            Streams::Waiting => {
                page.play_soon = true;
                cx.notify();
                return;
            }
            // A series whose episodes aren't known yet: the first one starts when they are.
            Streams::None => {
                page.play_soon = true;
                return;
            }
            Streams::Failed(_) => return,
        };
        let at = chosen.or_else(|| play_best(&data.results, None).map(|choice| choice.index));
        let Some(stream) = at.and_then(|at| data.results.get(at)) else {
            Toast::new("Nothing here can be played")
                .tone(Tone::Negative)
                .show(window, cx);
            return;
        };
        let link = match stream.playable() {
            Ok(link) => link,
            Err(why) => {
                Toast::new("This one can't be played")
                    .description(why.reason())
                    .show(window, cx);
                return;
            }
        };
        let keep = ToWatch {
            kind: page.title.kind.clone(),
            title: page.title.key().to_owned(),
            video: page.video.clone().unwrap_or_default(),
            addon: match self.addons.iter().find(|addon| is_aiostreams(addon)) {
                Some(addon) => addon.link.clone(),
                // Only with the account that's for testing.
                None => link.clone(),
            },
            link: link.clone(),
            filename: stream.filename.clone(),
            size: stream.size.map(|size| size as u64),
            binge_group: stream.binge_group.clone(),
        };
        let media = Media {
            url: link.into(),
            headers: stream.request_headers.clone(),
            start: page.start(),
            ..Media::default()
        };
        let mut asked = Asked {
            media,
            keep,
            name: page.name(),
            about: stream.summary(),
            backdrop: page.backdrop(),
        };
        // It's being watched again, so it stays where it was going to be taken from.
        self.later.drop_for(What::StopResuming, &page.title);
        // Another release of what's playing goes on from the same second.
        if let Some(watch) = self.watching(cx) {
            asked.media.start = watch.read(cx).time();
        }
        self.watch_this(asked, window, cx);
    }

    /// The player in its corner, if it's on what this page is on.
    fn watching(&self, cx: &gpui::App) -> Option<&gpui::Entity<Watch>> {
        let video = self.title.as_ref()?.video.as_deref()?;
        self.watch
            .as_ref()
            .filter(|watch| watch.read(cx).video() == Some(video))
    }

    /// Plays it, in the player there is or in a new one.
    pub fn watch_this(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(watch) = self.watch.clone() {
            if watch.read(cx).is_closing() {
                self.next = Some(asked);
            } else {
                watch.update(cx, |watch, cx| watch.play_instead(asked, window, cx));
            }
            return;
        }
        match Watch::start(&asked.media, window) {
            Ok(playing) => {
                let art = self.art.clone();
                let bridge = self.bridge.clone();
                let watch = cx.new(|cx| Watch::new(playing, asked, art, bridge, window, cx));
                self.start_watching(watch, window, cx);
            }
            Err(WatchError(why)) => {
                Toast::new("The player didn't start")
                    .description(why)
                    .tone(Tone::Negative)
                    .timeout(12_000)
                    .show(window, cx);
            }
        }
    }

    pub fn title_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let view = window.viewport_size();
        let wide = view.width - px(SIDE);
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
            .and_then(|look| picture(look, area, 0.0));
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
                                    .rounded(px(20.0))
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
            Streams::Ready(data) => match play_best(&data.results, None) {
                Some(choice) => (data.results[choice.index].summary(), true),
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
                                .rounded(px(12.0))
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
        let named = |season: u32| match season {
            0 => "Specials".to_owned(),
            season => format!("Season {season}"),
        };
        let choose = Select::new("season")
            .value(Some(page.season.to_string()))
            .items(
                seasons
                    .iter()
                    .map(|season| SelectItem::new(season.to_string(), named(*season))),
            )
            .on_change(cx.listener(|this, season: &SharedString, _, cx| {
                if let (Some(page), Ok(season)) = (&mut this.title, season.parse()) {
                    page.season = season;
                    cx.notify();
                }
            }))
            .w(px(180.0));
        let now = chrono::Utc::now();
        let this = cx.weak_entity();
        let episodes: Vec<_> = page
            .episodes()
            .iter()
            .filter(|episode| episode.season == page.season)
            .map(|at| {
                let chosen = page.video.as_ref() == Some(&at.id);
                let out = at.released.is_none_or(|released| released <= now);
                let id = at.id.clone();
                let still = at
                    .still
                    .as_ref()
                    .map(|link| look(&self.art, link, still_size, window, cx))
                    .and_then(|look| picture(look, still_size, 8.0));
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
                    .rounded(px(12.0))
                    .when(chosen, |row| row.bg(t.primary.color(0.14)))
                    .when(!out, |row| row.opacity(0.5))
                    .hover(|s| s.bg(t.tint.color(0.06)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(still_size.width)
                            .h(still_size.height)
                            .rounded(px(8.0))
                            .bg(t.muted.color(0.5))
                            .children(still)
                            .children(left.map(|left| progress(left.progress, 8.0, cx)))
                            .children(at.watched.then(|| {
                                div()
                                    .absolute()
                                    .top(px(6.0))
                                    .right(px(6.0))
                                    .size(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(gpui::black().opacity(0.7))
                                    .text_color(gpui::white())
                                    .child(Icon::new(IconName::CheckMicro).size(px(14.0)))
                            })),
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
                    12.0,
                    true,
                    row.into_any_element(),
                    episode_menu(&this, at, left.is_some()),
                    cx,
                )
            })
            .collect();
        Some(inset(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(choose)
                // The stills' edge lines up with the words above them.
                .child(div().mx(px(-8.0)).children(episodes))
                .into_any_element(),
        ))
    }
}

fn is_aiostreams(addon: &bridge::Addon) -> bool {
    aiostreams::Account::from_manifest(&addon.link).is_some()
}

fn beside(view: Size<Pixels>) -> bool {
    view.width - px(SIDE) >= px(BESIDE)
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
        TitlePage::new(title, Some("tt1:2:5".into()), None)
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
