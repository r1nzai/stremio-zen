//! What can be played: AIOStreams' results for the film or the episode picked, in its order.

use aiostreams::{SearchData, Stream, play_best};
use gpui::{
    AnyElement, App, ClipboardItem, ClipboardKind, Context, Div, FontWeight, Hsla, IntoElement,
    Pixels, Point, ScrollHandle, SharedString, Stateful, WeakEntity, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Alert, Align, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, EmptyState,
    IconName, MenuEntry, MenuItem, Pill, Pills, PressableExt, ScrollArea, Select, SelectItem,
    Skeleton, Spinner, TextSize, Toast, Tooltip, ZenTextExt, virtual_rows,
};

use crate::{
    caching::State,
    grid::rows_below,
    look::{MARGIN, round},
    menus::{icon, ours, with_menu},
    remembered::{Showing, change_habits},
    shared::{Page, Shared, Wants},
    streams::Streams,
    title::{Opened, Takes, TitlePage},
    waits::{self, CONTROL},
};

pub const RELEASE: f32 = 80.0;
/// In a release's box: what its resolution has, its sound, its size with how it stands, and its
/// first line.
const RESOLUTION: f32 = 60.0;
const SOUND: f32 = 170.0;
const SIZES: f32 = 100.0;
const FIRST: f32 = 22.0;
/// Wide enough for the sound to have a column of its own.
const COLUMNS: f32 = 700.0;

/// Which releases show in a list of them, and how far down.
pub struct Listing {
    pub showing: Showing,
    /// Only this addon's.
    pub from: Option<String>,
    pub scroll: ScrollHandle,
}

impl Listing {
    pub fn new(showing: Showing) -> Self {
        Self {
            showing,
            from: None,
            scroll: ScrollHandle::new(),
        }
    }

    /// What shows of `data`, with the one at `first` before the others.
    pub fn of(&self, data: &SearchData, first: Option<usize>) -> Shown {
        let results = &data.results;
        let mut addons: Vec<String> = vec![];
        for addon in results.iter().filter_map(|one| one.addon.as_ref()) {
            if !addons.contains(addon) {
                addons.push(addon.clone());
            }
        }
        // It may have none of the episode that was chosen since.
        let from = self.from.as_ref().filter(|from| addons.contains(from));
        let fitting = |showing| {
            let fits = move |at: &usize| {
                let one = &results[*at];
                fits(one, showing) && from.is_none_or(|from| one.addon.as_ref() == Some(from))
            };
            (0..results.len()).filter(fits)
        };
        // Chosen for another title, it may leave nothing of this one.
        let showing = match self.showing {
            other if fitting(other).next().is_none() => Showing::All,
            showing => showing,
        };
        let mut rows: Vec<usize> = fitting(showing).collect();
        if let Some(at) = rows.iter().position(|at| Some(*at) == first) {
            rows[..=at].rotate_right(1);
        }
        Shown {
            showing,
            counts: SHOWING.map(|(showing, _)| fitting(showing).count()),
            from: from.cloned(),
            addons,
            rows,
        }
    }
}

const SHOWING: [(Showing, &str); 3] = [
    (Showing::All, "All"),
    (Showing::Cached, "Cached"),
    (Showing::FourK, "4K"),
];

/// What a [`Listing`] shows of what was found.
pub struct Shown {
    showing: Showing,
    /// How many each of [`SHOWING`] has.
    counts: [usize; 3],
    from: Option<String>,
    addons: Vec<String>,
    /// Places in what was found.
    pub rows: Vec<usize>,
}

impl Shown {
    /// All, what's cached, or what's 4K.
    pub fn pills<L: Lists>(&self, cx: &mut Context<L>) -> Pills {
        let mut counts = self.counts.into_iter();
        let pills = SHOWING.map(|(showing, name)| {
            Pill::new(name)
                .active(self.showing == showing)
                .child(format!("{name} {}", counts.next().unwrap_or_default()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let listing = this.listing();
                    listing.showing = showing;
                    listing.scroll.set_offset(Point::default());
                    change_habits(&this.shared().bridge, |habits| habits.releases = showing);
                    cx.notify();
                }))
        });
        Pills::new("showing", pills)
    }
}

/// A place that has a list of releases: a title's page, and the player.
pub trait Lists: Sized + 'static {
    fn shared(&self) -> &Shared;
    fn listing(&mut self) -> &mut Listing;
    /// Plays the one at `at` in what was found.
    fn play_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>);
    /// Has the debrid service get that one.
    fn cache_at(&mut self, at: usize, cx: &mut Context<Self>);
    /// The color of what's said by the way.
    fn quiet(cx: &App) -> Hsla {
        cx.theme().tokens.muted_foreground.color(1.0)
    }
}

/// Over a list, which of its releases show; `from` is what chooses an addon.
pub fn choices(pills: impl IntoElement, from: Option<AnyElement>) -> Div {
    div()
        .flex_none()
        .h(px(CONTROL))
        .debug_selector(|| "release-choices".into())
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(pills)
        .children(from)
}

/// How wide what chooses an addon is, in so much `room`.
fn from_wide(room: Pixels) -> f32 {
    if room < px(480.0) { 130.0 } else { 170.0 }
}

/// Takes the place of [`choices`] while there's nothing to choose from.
pub fn choices_wait(from: Option<Pixels>) -> Div {
    let control = |id: &'static str, wide: f32| Skeleton::new(id).w(px(wide)).h(px(CONTROL));
    let from = from.map(|room| control("from-waits", from_wide(room)).into_any_element());
    choices(control("showing-waits", 230.0).rounded_full(), from)
}

/// The box of one release.
fn laid<E: Styled + InteractiveElement>(row: E, at: usize, cx: &App) -> E {
    let t = cx.theme().tokens;
    row.h(px(RELEASE - 6.0))
        .debug_selector(move || format!("release-{at}"))
        .px(px(16.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(round(cx))
        .bg(t.tint.color(0.04))
        .border_1()
        .border_color(t.tint.color(0.06))
}

/// Takes the place of the list while there's none, `room` across: as many as the window is high.
pub fn waits(room: Pixels, window: &Window, cx: &App) -> Div {
    let line = |n: &str, at: usize, wide: f32, high: f32| {
        waits::words(SharedString::from(format!("{n}-waits-{at}")), wide, high)
    };
    let row = move |at: usize| {
        let some = (at * 61 % 120) as f32;
        let row = laid(div(), at, cx)
            .child(
                line("resolution", at, 32.0, 28.0)
                    .flex_none()
                    .w(px(RESOLUTION)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line("made", at, 180.0 + some, FIRST))
                    .child(line("file", at, 340.0 - some, TextSize::Xs.line_height()))
                    .child(line("from", at, 220.0, TextSize::Xs.line_height())),
            )
            .children((room >= px(COLUMNS)).then(|| {
                div()
                    .flex_none()
                    .w(px(SOUND))
                    .child(line("sound", at, 110.0, FIRST))
                    .child(line("spoken", at, 70.0, TextSize::Xs.line_height()))
            }))
            .child(
                div()
                    .flex_none()
                    .w(px(SIZES))
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(line("size", at, 56.0, FIRST))
                    .child(line("state", at, 48.0, TextSize::Xs.line_height())),
            );
        div().flex_none().h(px(RELEASE)).child(row)
    };
    let some = waits::enough(window.viewport_size().height, RELEASE, 0.0);
    div().children((0..some).map(row))
}

impl TitlePage {
    /// The releases, `room` across: scrolling by themselves if they stand `alone`, else part of
    /// the page they're on.
    pub fn releases(
        &self,
        room: Pixels,
        alone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let page = &self.page;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let asked = self.shared.finder.read(cx).still_asked(page.video());
        // Which episode's they are: the list they came from may be out of sight.
        let which = page.number().map(|number| match page.chosen() {
            Some(episode) => format!("{number}  ·  {}", episode.name),
            None => number,
        });
        let head = div()
            .flex_none()
            .pb(px(12.0))
            .flex()
            .items_baseline()
            .gap(px(10.0))
            .child(
                div()
                    .flex_none()
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Releases"),
            )
            .children(which.map(|which| {
                div()
                    .min_w_0()
                    .truncate()
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child(which)
            }))
            .children(
                (asked > 0 && matches!(page.streams, Streams::Ready(_))).then(|| {
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text(TextSize::Sm)
                        .text_color(muted)
                        .child(Spinner::new().size(px(12.0)))
                        .child(match asked {
                            1 => "One more addon".to_owned(),
                            more => format!("{more} more addons"),
                        })
                }),
            );
        let body = match &page.streams {
            Streams::None | Streams::Waiting => div()
                .when(alone, |pane| pane.flex_1().min_h_0().overflow_hidden())
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(choices_wait(Some(room)))
                .child(waits(room, window, cx))
                .into_any_element(),
            Streams::Nobody => EmptyState::new("None of your addons has releases")
                .description("Install one that does, like AIOStreams.")
                .child(
                    Button::new("to-addons")
                        .variant(ButtonVariant::Outline)
                        .child("Addons")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Go(Page::Addons)))),
                )
                .into_any_element(),
            Streams::Failed(why) => EmptyState::new("The releases didn't load")
                .description(why.clone())
                .child(
                    Button::new("releases-again")
                        .variant(ButtonVariant::Outline)
                        .child("Try again")
                        .on_click(cx.listener(|this, _, window, cx| this.again(window, cx))),
                )
                .into_any_element(),
            Streams::Ready(data) if data.results.is_empty() && data.errors.is_empty() => {
                EmptyState::new("No releases yet")
                    .description("None of your addons has this one.")
                    .into_any_element()
            }
            Streams::Ready(data) => self.release_list(page, data, room, alone, window, cx),
        };
        div()
            .when(alone, |pane| pane.flex_1().min_h_0())
            .flex()
            .flex_col()
            .child(head)
            .child(body)
            .into_any_element()
    }

    fn release_list(
        &self,
        page: &Opened,
        data: &SearchData,
        room: Pixels,
        alone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let best = play_best(&data.results);
        let last = page.takes(data).filter(|(_, takes)| *takes == Takes::Again);
        let last = last.map(|(at, _)| at);
        let forgets = page.has_chosen();
        // The one used last is first: it's what's most often looked for.
        let shown = page.listing.of(data, last);
        let kept = &shown.rows;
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
                .title("Some sources had trouble")
                .child(sources.join("\n"))
        });
        // At the foot of a pane it pushes nothing down as it comes. A list that's part of its page
        // has its foot far down, and nobody would see it there.
        let (over, under) = if alone && !kept.is_empty() {
            (None, trouble)
        } else {
            (trouble, None)
        };
        let foot = self.shared.now.foot();
        let mut draw = |rows: std::ops::Range<usize>| {
            let drawn: Vec<_> = rows
                .clone()
                .map(|n| {
                    let (at, stream) = (kept[n], &data.results[kept[n]]);
                    let marks = [
                        (last == Some(at)).then_some("Last used"),
                        (best == Some(at)).then_some("Best"),
                    ];
                    let caching = page
                        .video()
                        .and_then(|video| self.shared.finder.read(cx).caching.state(video, stream));
                    let row = Row {
                        at,
                        marks,
                        caching,
                        room,
                        on: None,
                    };
                    let link = stream.playable().ok().map(|link| link.to_string().into());
                    let asks = asking(caching);
                    let can = caching.is_none_or(|state| state == State::NoSign);
                    let caches = stream.is_to_be_cached().then_some((asks, can));
                    let row = release(row, stream, &page.title.name, cx);
                    div().h(px(RELEASE)).child(with_menu(
                        ("release-menu", at),
                        round(cx),
                        true,
                        row.into_any_element(),
                        release_menu(&cx.weak_entity(), at, link, caches, forgets),
                        cx,
                    ))
                })
                .collect();
            div()
                .child(div().h(px(RELEASE * rows.start as f32)))
                .children(drawn)
                .child(div().h(px(RELEASE * (kept.len() - rows.end) as f32)))
        };
        let list = if alone {
            let rows = virtual_rows(&page.listing.scroll, kept.len(), px(RELEASE), window).range;
            ScrollArea::new("releases")
                .track_scroll(&page.listing.scroll)
                .flex_1()
                // To the pane's edge, so the bar is there and not over the sizes.
                .mr(px(-10.0))
                .stable_gutter()
                .child(draw(rows).when(under.is_none(), |list| list.pb(foot)))
                .into_any_element()
        } else {
            let above = window.viewport_size().height + px(400.0);
            let rows = rows_below(above, &page.scroll, kept.len(), px(RELEASE), window);
            draw(rows.range).into_any_element()
        };
        let from = (shown.addons.len() > 1).then(|| {
            let each = shown.addons.iter();
            let each = each.map(|addon| SelectItem::new(addon.clone(), addon.clone()));
            Select::new("from-addon")
                .value(Some(shown.from.clone().unwrap_or_default()))
                .item(SelectItem::new("", "Every addon"))
                .items(each)
                .on_change(cx.listener(|this, to: &SharedString, _, cx| {
                    let page = &mut this.page;
                    page.listing.from = (!to.is_empty()).then(|| to.to_string());
                    page.listing.scroll.set_offset(Point::default());
                    cx.notify();
                }))
                .w(px(from_wide(room)))
                .into_any_element()
        });
        div()
            .when(alone, |pane| pane.flex_1().min_h_0())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(over)
            .child(choices(shown.pills(cx), from))
            .child(list)
            .children(under.map(|trouble| {
                let clear = foot - px(MARGIN - 16.0);
                div().flex_none().pb(clear).child(trouble)
            }))
            .into_any_element()
    }
}

fn fits(stream: &Stream, showing: Showing) -> bool {
    match showing {
        Showing::All => true,
        Showing::Cached => stream.cached == Some(true),
        Showing::FourK => stream.parsed_file.resolution.as_deref() == Some("2160p"),
    }
}

fn joined<'a>(parts: impl IntoIterator<Item = &'a Option<String>>) -> String {
    let parts: Vec<_> = parts.into_iter().flatten().cloned().collect();
    parts.join(" · ")
}

/// What a file is called: with its folder in front when it doesn't name the title itself, as
/// `01.mkv` doesn't, nor a file of something else that was filed under it.
fn file_name(stream: &Stream, title: &str) -> Option<String> {
    let words = |text: &str| {
        let parts = text.split(|c: char| !c.is_alphanumeric());
        let parts = parts.filter(|part| !part.is_empty()).map(str::to_lowercase);
        parts.collect::<Vec<_>>()
    };
    // What other addons say first is most often the torrent's name.
    let folder = stream.folder_name.as_ref().or(stream.said.as_ref());
    let Some(file) = &stream.filename else {
        return folder.cloned();
    };
    let has = words(file);
    let named = words(title).iter().all(|word| has.contains(word));
    Some(match folder.filter(|folder| !named && *folder != file) {
        Some(folder) => format!("{folder} / {file}"),
        None => file.clone(),
    })
}

/// How a release stands in the list.
pub struct Row {
    /// Its place in what was found.
    pub at: usize,
    pub marks: [Option<&'static str>; 2],
    pub caching: Option<State>,
    pub room: Pixels,
    /// What's said of the one that's on.
    pub on: Option<&'static str>,
}

fn release_menu(
    this: &WeakEntity<TitlePage>,
    at: usize,
    link: Option<SharedString>,
    // It isn't cached: what asking for it is called, and whether it can be now.
    caches: Option<(&'static str, bool)>,
    forgets: bool,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let this = this.clone();
    move |_, _| {
        let this = this.clone();
        let copied = link.clone();
        let forget = this.clone();
        let first = match caches {
            None => MenuItem::new("Play")
                .icon(icon(IconName::Play))
                .disabled(link.is_none())
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.play(Some(at), window, cx));
                }),
            Some((asks, can)) => MenuItem::new(asks)
                .icon(ours("cache.svg"))
                .disabled(!can)
                .on_select(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.cache_at(at, cx));
                }),
        };
        let mut entries = vec![
            first.into(),
            MenuItem::new("Copy link")
                .icon(ours("link.svg"))
                .disabled(link.is_none())
                .on_select(move |window, cx| {
                    if let Some(link) = &copied {
                        cx.write_clipboard(
                            ClipboardKind::Standard,
                            ClipboardItem::new_string(link.to_string()),
                        );
                        Toast::new("Link copied")
                            .description("It's a private one: whoever has it can play this.")
                            .show(window, cx);
                    }
                })
                .into(),
        ];
        if forgets {
            entries.push(
                MenuItem::new("Forget the release I chose")
                    .icon(icon(IconName::XMark))
                    .on_select(move |window, cx| {
                        let _ = forget.update(cx, |this, cx| this.forget_played(window, cx));
                    })
                    .into(),
            );
        }
        entries
    }
}

/// What asking the debrid service for it is called.
fn asking(caching: Option<State>) -> &'static str {
    match caching {
        Some(State::NoSign) => "Ask again",
        _ => "Start caching",
    }
}

/// One release, read across like a table: the same thing at the same place in each.
pub fn release<L: Lists>(
    row: Row,
    stream: &Stream,
    title: &str,
    cx: &mut Context<L>,
) -> Stateful<Div> {
    let Row {
        at,
        marks,
        caching,
        room,
        on,
    } = row;
    let t = cx.theme().tokens;
    let muted = L::quiet(cx);
    let file = &stream.parsed_file;
    let playable = stream.playable();
    let resolution = match file.resolution.as_deref() {
        Some("2160p") => "4K".to_owned(),
        Some(other) => other.to_owned(),
        None => "·".into(),
    };
    let made = joined([&file.quality, &file.encode, &file.release_group]);
    let name = file_name(stream, title);
    // With nothing known of how it was made, its name is the first line.
    let (first, name) = if made.is_empty() {
        (name, None)
    } else {
        (Some(made), name)
    };
    let sound = file
        .audio_tags
        .iter()
        .chain(file.audio_channels.first())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let spoken: Vec<_> = file.languages.iter().take(4).cloned().collect();
    let spoken = spoken.join(", ");
    let from = joined([&stream.service, &stream.addon, &stream.indexer]);
    let columns = room >= px(COLUMNS);
    let under = if columns {
        from
    } else {
        // Without a column for the sound it's said here, and where it comes from goes last.
        let parts = [sound.clone(), spoken.clone(), from];
        let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join("  ·  ")
    };
    let line = |text: String| {
        div()
            .text(TextSize::Xs)
            .text_color(muted)
            .truncate()
            .child(text)
    };
    let badge = |text: String| Badge::new().variant(BadgeVariant::Outline).child(text);
    let asks = asking(caching);
    let state = div().text(TextSize::Xs).text_color(muted);
    let state = match (&playable, stream.cached) {
        _ if let Some(says) = on => state.child(says),
        (Err(why), _) => state.child(why.reason()),
        (_, Some(true)) => state
            .flex()
            .items_center()
            .justify_end()
            .gap(px(6.0))
            .child(div().size(px(7.0)).rounded_full().bg(t.primary.color(1.0)))
            .child("Cached"),
        (_, Some(false)) if caching == Some(State::Coming) => state.child("Being cached"),
        (_, Some(false)) if caching == Some(State::Asked) => state.child("Asked for"),
        (_, Some(false)) => state.flex().justify_end().child(
            Button::new(("cache", at))
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Xs)
                .loading(caching == Some(State::Asking))
                .label(format!("{asks} {}", stream.summary()))
                .child(asks)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cache_at(at, cx);
                })),
        ),
        (_, None) => state,
    };
    // What isn't there yet has a button for getting it, and doesn't play.
    let to_be_cached = stream.is_to_be_cached();
    let row = div().id(("release", at));
    let row = if to_be_cached || on.is_some() {
        row
    } else {
        row.pressable(format!("Play {}", stream.summary()), cx)
            .hover(|s| s.bg(t.tint.color(0.08)).border_color(t.tint.color(0.16)))
            // The second click of a pair was meant for the episode that stood here.
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() < 2 {
                        this.play_at(at, window, cx);
                    }
                }),
            )
    };
    laid(row, at, cx)
        .when(on.is_some(), |row| row.bg(t.primary.color(0.15)))
        .when(playable.is_err() && stream.page().is_none(), |row| {
            row.opacity(0.45)
        })
        .child(
            div()
                .flex_none()
                .w(px(RESOLUTION))
                .text(TextSize::Lg)
                .font_weight(FontWeight::SEMIBOLD)
                .child(resolution),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .h(px(FIRST))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .children(
                            marks
                                .into_iter()
                                .flatten()
                                .map(|mark| Badge::new().flex_none().child(mark)),
                        )
                        .children(
                            file.visual_tags
                                .iter()
                                .cloned()
                                .map(|tag| badge(tag).flex_none()),
                        )
                        .children(first.map(|first| div().min_w_0().truncate().child(first))),
                )
                .children(name.map(|name| {
                    let whole = SharedString::from(&name);
                    // It's often longer than there's room for.
                    Tooltip::new(("file", at))
                        .align(Align::Start)
                        .trigger(line(name))
                        .child(whole)
                }))
                .child(line(under)),
        )
        .children(columns.then(|| {
            div()
                .flex_none()
                .w(px(SOUND))
                .child(div().h(px(FIRST)).truncate().child(sound))
                .child(line(spoken))
        }))
        .child(
            div()
                .flex_none()
                .w(px(if playable.is_ok() { SIZES } else { 134.0 }))
                .text_right()
                .child(div().h(px(FIRST)).children(stream.size_label()))
                .child(state),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(file: Option<&str>, folder: Option<&str>) -> Option<String> {
        let stream = Stream {
            filename: file.map(str::to_owned),
            folder_name: folder.map(str::to_owned),
            ..Stream::default()
        };
        file_name(&stream, "The Quiet Harbor")
    }

    #[test]
    fn lists_what_fits_with_the_first_one_first() {
        let one = |cached, resolution: &str, addon: &str| {
            let mut stream = Stream {
                cached: Some(cached),
                addon: Some(addon.to_owned()),
                ..Stream::default()
            };
            stream.parsed_file.resolution = Some(resolution.to_owned());
            stream
        };
        let data = SearchData {
            results: vec![
                one(true, "2160p", "A"),
                one(false, "2160p", "B"),
                one(true, "1080p", "A"),
            ],
            ..SearchData::default()
        };
        let mut listing = Listing::new(Showing::Cached);
        let shown = listing.of(&data, Some(2));
        assert_eq!((shown.rows, shown.counts), (vec![2, 0], [3, 2, 2]));
        // B has none that's cached: all of its own show, and the choice stays for the next title.
        listing.from = Some("B".into());
        assert_eq!(listing.of(&data, Some(2)).rows, [1]);
        // An addon that has none of this one doesn't count.
        listing.from = Some("C".into());
        assert_eq!(listing.of(&data, None).rows, [0, 2]);
    }

    #[test]
    fn the_folder_shows_when_the_file_doesnt_say_the_title() {
        let folder = Some("The Quiet Harbor S01 1080p");
        let own = "the.quiet.harbor.s01e01.mkv";
        assert_eq!(named(Some(own), folder).unwrap(), own);
        for other in ["01.mkv", "Another.Show.S01E01.mkv"] {
            let shown = format!("The Quiet Harbor S01 1080p / {other}");
            assert_eq!(named(Some(other), folder).unwrap(), shown);
            assert_eq!(named(Some(other), None).unwrap(), other);
        }
        assert_eq!(named(Some("a.mkv"), Some("a.mkv")).unwrap(), "a.mkv");
        assert_eq!(named(None, folder).as_deref(), folder);
        assert_eq!(named(None, None), None);
    }
}
