//! What can be played: AIOStreams' results for the film or the episode picked, in its order.

use aiostreams::{Stream, play_best};
use gpui::{
    AnyElement, App, ClipboardItem, ClipboardKind, Context, FontWeight, IntoElement, Pixels,
    SharedString, WeakEntity, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Alert, Align, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, EmptyState,
    IconName, MenuEntry, MenuItem, Pill, Pills, PressableExt, ScrollArea, Select, SelectItem,
    Skeleton, Spinner, TextSize, Toast, Tooltip, ZenTextExt, virtual_rows,
};

use crate::{
    caching::State,
    grid::rows_below,
    look::round,
    menus::{icon, ours, with_menu},
    remembered::{Showing, change_habits},
    shared::{Page, Wants},
    streams::Streams,
    title::{Opened, Takes, TitlePage},
};

const RELEASE: f32 = 80.0;
/// Wide enough for the sound to have a column of its own.
const COLUMNS: f32 = 700.0;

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
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children((0..8).map(|n| {
                    Skeleton::new(("release-wait", n as usize))
                        .w_full()
                        .h(px(RELEASE - 6.0))
                        .rounded(round(cx))
                }))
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
        data: &aiostreams::SearchData,
        room: Pixels,
        alone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let best = play_best(&data.results);
        let last = page.takes(data).filter(|(_, takes)| *takes == Takes::Again);
        let last = last.map(|(at, _)| at);
        let forgets = page.has_chosen();
        let mut addons: Vec<&String> = vec![];
        for addon in data.results.iter().filter_map(|one| one.addon.as_ref()) {
            if !addons.contains(&addon) {
                addons.push(addon);
            }
        }
        // It may have none of the episode that was chosen since.
        let from = page.from.as_ref().filter(|from| addons.contains(from));
        let fitting = |showing| {
            (0..data.results.len()).filter(move |&at| {
                let one = &data.results[at];
                fits(one, showing) && from.is_none_or(|from| one.addon.as_ref() == Some(from))
            })
        };
        // Chosen for another title, it may leave nothing of this one.
        let now = match page.showing {
            other if fitting(other).next().is_none() => Showing::All,
            showing => showing,
        };
        let pills = [
            (Showing::All, "All"),
            (Showing::Cached, "Cached"),
            (Showing::FourK, "4K"),
        ]
        .map(|(showing, name)| {
            Pill::new(name)
                .active(now == showing)
                .child(format!("{name} {}", fitting(showing).count()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let page = &mut this.page;
                    page.showing = showing;
                    change_habits(&this.shared.bridge, |habits| habits.releases = showing);
                    page.releases_scroll.set_offset(gpui::Point::default());
                    cx.notify();
                }))
        });
        // The one used last is first: it's what's most often looked for.
        let mut kept: Vec<usize> = fitting(now).collect();
        if let Some(at) = kept.iter().position(|at| Some(*at) == last) {
            kept[..=at].rotate_right(1);
        }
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
                        forgets,
                        caching,
                        room,
                    };
                    release(row, stream, &page.title.name, cx)
                })
                .collect();
            div()
                .child(div().h(px(RELEASE * rows.start as f32)))
                .children(drawn)
                .child(div().h(px(RELEASE * (kept.len() - rows.end) as f32)))
        };
        let list = if alone {
            let rows = virtual_rows(&page.releases_scroll, kept.len(), px(RELEASE), window).range;
            ScrollArea::new("releases")
                .track_scroll(&page.releases_scroll)
                .flex_1()
                // To the pane's edge, so the bar is there and not over the sizes.
                .mr(px(-10.0))
                .stable_gutter()
                .child(draw(rows).pb(foot))
                .into_any_element()
        } else {
            let above = window.viewport_size().height + px(400.0);
            let rows = rows_below(above, &page.scroll, kept.len(), px(RELEASE), window);
            draw(rows.range).into_any_element()
        };
        div()
            .when(alone, |pane| pane.flex_1().min_h_0())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(trouble)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(Pills::new("showing", pills))
                    .children((addons.len() > 1).then(|| {
                        Select::new("from-addon")
                            .value(Some(from.cloned().unwrap_or_default()))
                            .item(SelectItem::new("", "Every addon"))
                            .items(
                                addons
                                    .iter()
                                    .map(|&addon| SelectItem::new(addon.clone(), addon.clone())),
                            )
                            .on_change(cx.listener(|this, to: &SharedString, _, cx| {
                                let page = &mut this.page;
                                page.from = (!to.is_empty()).then(|| to.to_string());
                                page.releases_scroll.set_offset(gpui::Point::default());
                                cx.notify();
                            }))
                            .w(px(if room < px(480.0) { 130.0 } else { 170.0 }))
                    })),
            )
            .child(list)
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
struct Row {
    /// Its place in what was found.
    at: usize,
    marks: [Option<&'static str>; 2],
    /// There's a choice of theirs to forget.
    forgets: bool,
    caching: Option<State>,
    room: Pixels,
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
                    let _ = this.update(cx, |this, cx| this.start_caching(at, cx));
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
                    .on_select(move |_, cx| {
                        let _ = forget.update(cx, |this, cx| this.forget_played(cx));
                    })
                    .into(),
            );
        }
        entries
    }
}

/// One release, read across like a table: the same thing at the same place in each.
fn release(
    row: Row,
    stream: &Stream,
    title: &str,
    cx: &mut Context<TitlePage>,
) -> impl IntoElement + use<> {
    let Row {
        at,
        marks,
        forgets,
        caching,
        room,
    } = row;
    let t = cx.theme().tokens;
    let muted = t.muted_foreground.color(1.0);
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
    let again = caching == Some(State::NoSign);
    let asks = if again { "Ask again" } else { "Start caching" };
    let state = div().text(TextSize::Xs).text_color(muted);
    let state = match (&playable, stream.cached) {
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
                    this.start_caching(at, cx);
                })),
        ),
        (_, None) => state,
    };
    let link = playable.as_ref().ok().map(|link| link.to_string().into());
    // What isn't there yet has a button for getting it, and doesn't play.
    let to_be_cached = stream.is_to_be_cached();
    let row = div().id(("release", at));
    let row = if to_be_cached {
        row
    } else {
        row.pressable(format!("Play {}", stream.summary()), cx)
            .hover(|s| s.bg(t.tint.color(0.08)).border_color(t.tint.color(0.16)))
            // The second click of a pair was meant for the episode that stood here.
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    if event.click_count() < 2 {
                        this.play(Some(at), window, cx);
                    }
                }),
            )
    };
    let row = row
        .h(px(RELEASE - 6.0))
        .px(px(16.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(round(cx))
        .bg(t.tint.color(0.04))
        .border_1()
        .border_color(t.tint.color(0.06))
        .when(playable.is_err() && stream.page().is_none(), |row| {
            row.opacity(0.45)
        })
        .child(
            div()
                .flex_none()
                .w(px(60.0))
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
                        .h(px(22.0))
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
                .w(px(170.0))
                .child(div().h(px(22.0)).truncate().child(sound))
                .child(line(spoken))
        }))
        .child(
            div()
                .flex_none()
                .w(px(if playable.is_ok() { 100.0 } else { 134.0 }))
                .text_right()
                .child(div().h(px(22.0)).children(stream.size_label()))
                .child(state),
        );
    let caches = to_be_cached.then_some((asks, caching.is_none() || again));
    div().h(px(RELEASE)).child(with_menu(
        ("release-menu", at),
        round(cx),
        true,
        row.into_any_element(),
        release_menu(&cx.weak_entity(), at, link, caches, forgets),
        cx,
    ))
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
