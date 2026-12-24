//! One film or series: its picture, one button that plays, and the releases to choose from.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use aiostreams::{SearchData, Stream, play_best};
use bridge::{Details, Episode, Title};
use gpui::{
    AnyElement, AppContext, Context, FontWeight, IntoElement, ScrollHandle, SharedString, Window,
    div, linear_color_stop, linear_gradient, prelude::*, px, size,
};
use player::Media;
use zen::{
    ActiveTheme, Alert, Badge, BadgeVariant, Button, ButtonSize, GlassExt, Icon, IconName, Pill,
    Pills, PressableExt, ScrollArea, Select, SelectItem, Skeleton, TextSize, Toast, Tone,
    ZenTextExt, virtual_rows,
};

use crate::{
    board::{episode, still},
    card::{look, picture},
    frame::{MARGIN, SIDE},
    root::Root,
    watch::{Watch, WatchError},
};

/// Links from a debrid service last hours; what's cached there changes sooner.
const FRESH: Duration = Duration::from_secs(10 * 60);
const RELEASE: f32 = 60.0;
const EPISODE: f32 = 84.0;

pub struct TitlePage {
    pub title: Title,
    details: Option<Result<Details, String>>,
    /// The film, or the episode chosen.
    video: Option<String>,
    /// What was left halfway, and at which second.
    left: Option<(String, f64)>,
    season: u32,
    streams: Streams,
    /// Play was pressed before there was anything to play.
    play_soon: bool,
    showing: Showing,
    scroll: ScrollHandle,
}

enum Streams {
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
enum Showing {
    All,
    Cached,
    FourK,
}

impl TitlePage {
    pub fn new(title: Title, video: Option<String>, left: Option<(String, f64)>) -> Self {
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
        }
    }

    pub fn at_top(&self) -> bool {
        self.scroll.offset().y > px(-24.0)
    }

    fn episodes(&self) -> &[Episode] {
        match &self.details {
            Some(Ok(details)) => &details.episodes,
            _ => &[],
        }
    }

    fn chosen(&self) -> Option<&Episode> {
        let video = self.video.as_ref()?;
        self.episodes().iter().find(|episode| &episode.id == video)
    }

    /// The second to start at.
    fn start(&self) -> f64 {
        match &self.left {
            Some((video, at)) if self.video.as_ref() == Some(video) => *at,
            _ => 0.0,
        }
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
        page.details = self.bridge.read(|model| model.details());
        if page.video.is_none()
            && let Some(first) = page.episodes().first()
        {
            let (id, season) = (first.id.clone(), first.season);
            page.season = season;
            self.choose(id, window, cx);
        }
    }

    fn choose(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        page.video = Some(video.clone());
        page.play_soon = false;
        self.find_streams(video, window, cx);
        cx.notify();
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
    fn play(&mut self, chosen: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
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
            Streams::None | Streams::Failed(_) => return,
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
        let media = Media {
            url: link.into(),
            headers: stream.request_headers.clone(),
            start: page.start(),
            ..Media::default()
        };
        let (name, about) = (page.name(), stream.summary());
        self.watch_media(media, name, about, window, cx);
    }

    pub fn watch_media(
        &mut self,
        media: Media,
        name: String,
        about: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let backdrop = self.title.as_ref().and_then(|page| page.backdrop());
        match Watch::start(&media, window) {
            Ok(playing) => {
                let art = self.art.clone();
                let watch =
                    cx.new(|cx| Watch::new(playing, name, about, backdrop, art, window, cx));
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
        let Some(page) = &self.title else {
            return div().into_any_element();
        };
        let view = window.viewport_size();
        let wide = view.width - px(SIDE);
        let tall = (wide * 0.5625).min(view.height * 0.86);
        let area = size(wide, tall);
        let backdrop = page
            .backdrop()
            .map(|link| look(&self.art, &link, area, window, cx))
            .and_then(|look| picture(look, area, 0.0));
        let muted = t.muted_foreground.color(1.0);
        let details = page.details.as_ref().and_then(|d| d.as_ref().ok());
        let about = details
            .and_then(|details| details.title.about.clone())
            .or_else(|| page.title.about.clone());
        let mut facts: Vec<String> = vec![];
        facts.extend(
            details
                .and_then(|d| d.title.year)
                .or(page.title.year)
                .map(|year| year.to_string()),
        );
        facts.extend(details.and_then(|d| d.runtime.clone()));
        facts.extend(
            details
                .and_then(|d| d.title.rating.clone())
                .or_else(|| page.title.rating.clone())
                .map(|rating| format!("IMDb {rating}")),
        );
        facts.extend(details.filter(|d| !d.genres.is_empty()).map(|d| {
            d.genres
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        }));
        let hero = div()
            .relative()
            .px(px(MARGIN))
            .pt(tall * 0.42)
            .max_w(px(820.0))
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
                    .text_color(muted)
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
            );
        let episodes = self.episode_list(window, cx);
        let releases = self.releases(window, cx);
        ScrollArea::new("title")
            .track_scroll(&page.scroll)
            .size_full()
            .child(
                div()
                    .relative()
                    .pb(px(MARGIN))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w_full()
                            .h(tall)
                            .children(backdrop)
                            // Down into the page, and in from the left under the words.
                            .child(div().absolute().inset_0().bg(linear_gradient(
                                90.0,
                                linear_color_stop(t.background.color(0.78), 0.0),
                                linear_color_stop(t.background.color(0.0), 0.7),
                            )))
                            .child(div().absolute().inset_0().bg(linear_gradient(
                                180.0,
                                linear_color_stop(t.background.color(0.1), 0.35),
                                linear_color_stop(t.background.color(1.0), 1.0),
                            ))),
                    )
                    .child(hero)
                    .children(episodes)
                    .child(releases),
            )
            .into_any_element()
    }

    /// The one bright button, and what it will play.
    fn play_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(page) = &self.title else {
            return div().into_any_element();
        };
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let does = if page.start() > 0.0 { "Resume" } else { "Play" };
        let label = match page.video.as_deref().and_then(episode) {
            Some((season, number)) => format!("{does} S{season} E{number}"),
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
            .into_any_element()
    }

    fn episode_list(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = self.title.as_ref()?;
        if page.title.kind == "movie" {
            return None;
        }
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let inset = |child: AnyElement| {
            div()
                .relative()
                .px(px(MARGIN))
                .pt(px(24.0))
                .child(child)
                .into_any_element()
        };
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
                                .h(px(EPISODE - 8.0))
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
        let still_size = size(px(120.0), px(EPISODE - 16.0));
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
                div()
                    .id(SharedString::from(format!("episode {}", at.id)))
                    .pressable(at.name.clone(), cx)
                    .h(px(EPISODE))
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
                            .children(still),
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
                                    .text(TextSize::Xs)
                                    .text_color(muted)
                                    .line_clamp(2)
                                    .children(at.about.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .children(when),
                    )
                    .on_click(
                        cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                            this.choose(id.clone(), window, cx);
                            if event.click_count() > 1 {
                                this.play(None, window, cx);
                            }
                        }),
                    )
            })
            .collect();
        Some(inset(
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(choose)
                .child(div().children(episodes))
                .into_any_element(),
        ))
    }

    fn releases(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let Some(page) = &self.title else {
            return div().into_any_element();
        };
        let body = match &page.streams {
            Streams::None | Streams::Failed(_) => return div().into_any_element(),
            Streams::Waiting => div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children((0..6).map(|n| {
                    Skeleton::new(("release-wait", n as usize))
                        .w_full()
                        .h(px(RELEASE - 6.0))
                        .rounded(px(12.0))
                }))
                .into_any_element(),
            Streams::Ready(data) => {
                let best = play_best(&data.results, None).map(|choice| choice.index);
                let count = |showing| {
                    data.results
                        .iter()
                        .filter(|stream| fits(stream, showing))
                        .count()
                };
                let pills = [
                    (Showing::All, "All"),
                    (Showing::Cached, "Cached"),
                    (Showing::FourK, "4K"),
                ]
                .map(|(showing, name)| {
                    Pill::new(name)
                        .active(page.showing == showing)
                        .child(format!("{name} {}", count(showing)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(page) = &mut this.title {
                                page.showing = showing;
                                cx.notify();
                            }
                        }))
                });
                let kept: Vec<usize> = (0..data.results.len())
                    .filter(|&at| fits(&data.results[at], page.showing))
                    .collect();
                let rows = virtual_rows(&page.scroll, kept.len(), px(RELEASE), window);
                // The list starts some way down its page, so a little more is drawn than shows.
                let rows = rows.range.start.saturating_sub(24)..rows.range.end;
                let drawn: Vec<_> = rows
                    .clone()
                    .map(|n| release(kept[n], &data.results[kept[n]], best, cx))
                    .collect();
                let trouble = (!data.errors.is_empty()).then(|| {
                    let sources: Vec<_> = data
                        .errors
                        .iter()
                        .map(|note| match note.description.as_str() {
                            "" => note.title.clone(),
                            why => format!("{}: {why}", note.title),
                        })
                        .collect();
                    Alert::new()
                        .title("Some of its sources had trouble")
                        .child(sources.join("\n"))
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .children(trouble)
                    .child(Pills::new("showing", pills))
                    .child(
                        div()
                            .child(div().h(px(RELEASE * rows.start as f32)))
                            .children(drawn)
                            .child(div().h(px(RELEASE * (kept.len() - rows.end) as f32))),
                    )
                    .into_any_element()
            }
        };
        div()
            .relative()
            .px(px(MARGIN))
            .pt(px(28.0))
            .child(
                div()
                    .pb(px(12.0))
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.foreground.color(1.0))
                    .child("Releases"),
            )
            .child(body)
            .into_any_element()
    }
}

impl TitlePage {
    fn backdrop(&self) -> Option<url::Url> {
        match &self.details {
            Some(Ok(details)) if details.backdrop.is_some() => details.backdrop.clone(),
            _ => still(&self.title),
        }
    }
}

fn fits(stream: &Stream, showing: Showing) -> bool {
    match showing {
        Showing::All => true,
        Showing::Cached => stream.cached == Some(true),
        Showing::FourK => stream.parsed_file.resolution.as_deref() == Some("2160p"),
    }
}

/// One release, read across like a table: the same thing at the same place in each.
fn release(
    at: usize,
    stream: &Stream,
    best: Option<usize>,
    cx: &mut Context<Root>,
) -> impl IntoElement + use<> {
    let theme = *cx.theme();
    let t = theme.tokens;
    let muted = t.muted_foreground.color(1.0);
    let file = &stream.parsed_file;
    let playable = stream.playable();
    let resolution = match file.resolution.as_deref() {
        Some("2160p") => "4K".to_owned(),
        Some(other) => other.to_owned(),
        None => "·".into(),
    };
    let made = [&file.quality, &file.encode, &file.release_group]
        .into_iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    let sound = file
        .audio_tags
        .iter()
        .chain(file.audio_channels.first())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let from = [&stream.service, &stream.addon, &stream.indexer]
        .into_iter()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
    let first = if made.is_empty() {
        stream.filename.clone().unwrap_or_default()
    } else {
        made
    };
    let badge = |text: String| Badge::new().variant(BadgeVariant::Outline).child(text);
    let two = |top: AnyElement, under: String| {
        div()
            .child(top)
            .child(
                div()
                    .text(TextSize::Xs)
                    .text_color(muted)
                    .truncate()
                    .child(under),
            )
            .min_w_0()
    };
    div().h(px(RELEASE)).child(
        div()
            .id(("release", at))
            .pressable(format!("Play {}", stream.summary()), cx)
            .h(px(RELEASE - 6.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .rounded(px(12.0))
            .glass(&theme)
            .when(playable.is_err(), |row| row.opacity(0.45))
            .hover(|s| s.border_color(t.tint.color(0.2)))
            .child(
                div()
                    .flex_none()
                    .w(px(64.0))
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(resolution),
            )
            .child(
                two(
                    div()
                        .h(px(22.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .overflow_hidden()
                        .children((best == Some(at)).then(|| Badge::new().child("Best")))
                        .children(file.visual_tags.iter().cloned().map(badge))
                        .when(file.visual_tags.is_empty(), |row| {
                            row.child(div().truncate().child(first.clone()))
                        })
                        .into_any_element(),
                    if file.visual_tags.is_empty() {
                        from.clone()
                    } else {
                        first
                    },
                )
                .flex_1(),
            )
            .child(
                two(
                    div().h(px(22.0)).truncate().child(sound).into_any_element(),
                    file.languages
                        .iter()
                        .take(4)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", "),
                )
                .w(px(190.0)),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(76.0))
                    .text_right()
                    .children(stream.size_label()),
            )
            .child(
                two(
                    match (&playable, stream.cached) {
                        (Err(why), _) => div().text_color(muted).child(why.reason()),
                        (_, Some(true)) => div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().size(px(8.0)).rounded_full().bg(gpui::rgb(0x4ade80)))
                            .child("Cached"),
                        (_, Some(false)) => div().text_color(muted).child("Not cached"),
                        (_, None) => div(),
                    }
                    .h(px(22.0))
                    .into_any_element(),
                    from,
                )
                .flex_none()
                .w(px(170.0)),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.play(Some(at), window, cx))),
    )
}
