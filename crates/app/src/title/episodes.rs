//! The episodes of a series, under what's said of it.

use bridge::plain_name;
use gpui::{Div, WeakEntity, canvas};
use zen::{Input, MenuEntry, MenuItem, NumberField};

use super::{about::words_wide, *};
use crate::{
    art::Look,
    look::Lines,
    menus::{Titles, episode_mark, icon, series_mark},
    waits::{BODY, CONTROL},
};

/// With more than this in a season, the one it goes on at may be far down.
const FAR: usize = 8;
/// How wide what chooses the season is, what finds an episode, and an episode's day.
const SEASON: f32 = 180.0;
const FIND: f32 = 200.0;
const DAY: f32 = 88.0;

/// What finds an episode: its number, its season with it, or a part of its name or its day.
#[derive(Default)]
pub(super) struct Finding {
    text: String,
    /// Goes up as something else than the keyboard empties its box.
    emptied: usize,
}

impl Opened {
    /// The episodes that show: those of the season, or whatever is looked for.
    fn shown(&self) -> Vec<&Episode> {
        let all = self.episodes().iter();
        if self.finding.text.is_empty() {
            return all.filter(|at| at.season == self.season).collect();
        }
        all.filter(|at| self.finding.finds(at)).collect()
    }

    /// The chosen one's season, number and place in it, if it isn't among the first that show.
    fn far_down(&self) -> Option<(u32, u32, usize)> {
        let chosen = self.chosen().filter(|at| at.number > 0)?;
        let mut season = self
            .episodes()
            .iter()
            .filter(|at| at.season == chosen.season);
        let at = season.position(|at| at.id == chosen.id)?;
        let here = chosen.season == self.season && self.finding.text.is_empty();
        (at > FAR || !here).then_some((chosen.season, chosen.number, at))
    }

    /// Scrolls to what's so far down the list.
    fn bring_up(&self, down: Pixels) {
        let offset = self.scroll.offset();
        let to = px(TOP + 96.0) - self.list_top.get() - down;
        self.scroll
            .set_offset(Point::new(offset.x, (offset.y + to).min(px(0.0))));
    }
}

impl Finding {
    fn empty(&mut self) {
        self.text.clear();
        self.emptied += 1;
    }

    fn finds(&self, episode: &Episode) -> bool {
        let numbers = |by: &str| {
            let (season, number) = self.text.trim_start_matches('s').split_once(by)?;
            Some((
                season.trim().parse::<u32>().ok()?,
                number.trim().parse::<u32>().ok()?,
            ))
        };
        if let Some(both) = ["e", "x"].iter().find_map(|by| numbers(by)) {
            return both == (episode.season, episode.number);
        }
        let on = |day: chrono::DateTime<chrono::Utc>| {
            let day = day.format("%B %-d, %Y %Y-%m-%d").to_string();
            day.to_lowercase().contains(&self.text)
        };
        self.text.parse() == Ok(episode.number)
            || plain_name(&episode.name).contains(&plain_name(&self.text))
            || self.text.len() > 3 && episode.released.is_some_and(on)
    }
}

/// How an episode stands, for its line.
struct Line {
    markable: bool,
    chosen: bool,
    watched: bool,
    /// Whether all of its season is.
    season: bool,
    /// Its picture gives something away.
    hidden: bool,
    /// Its season is said with its number.
    of_any: bool,
    still: Size<Pixels>,
}

impl TitlePage {
    /// Whether an episode of the page's series is watched, whoever says so.
    pub(super) fn has_seen(&self, episode: &Episode, cx: &App) -> bool {
        let title = &self.page.title;
        let trakt = || {
            self.shared
                .trakt
                .read(cx)
                .has_seen(title, episode.season, episode.number)
        };
        let was = episode.watched || trakt();
        self.shared
            .titles
            .read(cx)
            .later
            .is_watched(title, episode, was)
    }

    /// Whether everything that's out of the page's series, or of one season, is watched. None if
    /// nothing is out.
    pub(super) fn all_seen(&self, season: Option<u32>, cx: &App) -> Option<bool> {
        let page = &self.page;
        let now = chrono::Utc::now();
        let mut out = page
            .episodes()
            .iter()
            .filter(|at| season.map_or(at.season != 0, |season| at.season == season))
            .filter(|at| at.is_out(now))
            .map(|at| self.has_seen(at, cx));
        let first = out.next()?;
        Some(first && out.all(|seen| seen))
    }

    /// The episodes, in `room` across.
    pub(super) fn episode_list(
        &self,
        room: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let page = Some(&self.page).filter(|page| !page.is_film())?;
        let still = if room > px(900.0) {
            size(px(176.0), px(99.0))
        } else {
            size(px(128.0), px(72.0))
        };
        let height = still.height + px(16.0);
        let list = match &page.details {
            // A channel on the air has none.
            None if !has_episodes(&page.title) => return None,
            None => {
                let some = waits::enough(window.viewport_size().height, height.into(), 0.0);
                let rows = (0..some).map(|at| waiting(at, still, cx));
                laid(head_waits(page.season, room, window), div().children(rows)).into_any_element()
            }
            Some(Err(why)) => EmptyState::new("The episodes didn't load")
                .description(why.clone())
                .child(
                    Button::new("episodes-again")
                        .variant(ButtonVariant::Outline)
                        .child("Try again")
                        .on_click(cx.listener(|this, _, window, cx| this.again(window, cx))),
                )
                .into_any_element(),
            Some(Ok(_)) if page.episodes().is_empty() => {
                // A channel plays as it is.
                if page.title.kind != "series" {
                    return None;
                }
                self.by_number(page, cx)
            }
            Some(Ok(_)) => {
                let shown = page.shown();
                // Some have hundreds, each with a still to be had.
                let above = window.viewport_size().height + px(400.0);
                let rows = rows_below(above, &page.scroll, shown.len(), height, window);
                let season = self.all_seen(Some(page.season), cx) == Some(true);
                let hides = self.shared.bridge.read(|model| model.hides_unseen());
                let lines: Vec<_> = shown[rows.range.clone()]
                    .iter()
                    .map(|&at| {
                        let watched = self.has_seen(at, cx);
                        let line = Line {
                            markable: has_episodes(&page.title),
                            chosen: page.video.as_ref() == Some(&at.id),
                            watched,
                            season,
                            hidden: hides && !watched,
                            of_any: !page.finding.text.is_empty(),
                            still,
                        };
                        self.episode_line(page, at, line, window, cx)
                    })
                    .collect();
                let top = page.list_top.clone();
                let measure = canvas(move |bounds, _, _| top.set(bounds.top()), |_, _, _, _| {});
                let none = shown.is_empty().then(|| {
                    div()
                        .p(px(8.0))
                        .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                        .child("No episode like that")
                });
                let lines = div()
                    .child(measure.w_full().h_0())
                    .child(div().h(rows.before))
                    .children(lines)
                    .children(none)
                    .child(div().h(rows.after));
                laid(self.episodes_head(page, room, height, cx), lines).into_any_element()
            }
        };
        Some(div().relative().pt(px(24.0)).child(list).into_any_element())
    }

    /// Which season, what marks it, where it goes on, and what finds an episode in all of them.
    fn episodes_head(
        &self,
        page: &Opened,
        room: Pixels,
        height: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut seasons: Vec<u32> = page.episodes().iter().map(|e| e.season).collect();
        seasons.dedup();
        // A channel's videos have none.
        let counted = page.episodes().iter().any(|at| at.number > 0);
        let choose = Select::new("season")
            .value(Some(page.season.to_string()))
            .items(
                seasons
                    .iter()
                    .map(|season| SelectItem::new(season.to_string(), season_name(*season))),
            )
            .on_change(cx.listener(|this, season: &SharedString, _, cx| {
                if let Ok(season) = season.parse() {
                    let page = &mut this.page;
                    page.season = season;
                    page.finding.empty();
                    cx.notify();
                }
            }))
            .w(px(SEASON));
        let seen = self
            .all_seen(Some(page.season), cx)
            .filter(|_| has_episodes(&page.title));
        let mark = seen.map(|seen| {
            let (title, season) = (page.title.clone(), page.season);
            Button::new("mark-season")
                .variant(ButtonVariant::Ghost)
                .child(Icon::path(if seen { "undone.svg" } else { "watched.svg" }).size(px(18.0)))
                .child(marks_season(season, seen))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let (titles, title) = (&this.shared.titles, title.clone());
                    titles.update(cx, |titles, cx| {
                        titles.mark_series(title, Some(season), !seen, window, cx);
                    });
                }))
        });
        let far = page.far_down().map(|(season, number, at)| {
            Button::new("to-chosen")
                .variant(ButtonVariant::Ghost)
                .child(Icon::new(IconName::ChevronDown).size(px(18.0)))
                .child(format!("Go to S{season} E{number}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let page = &mut this.page;
                    page.season = season;
                    page.finding.empty();
                    page.bring_up(height * at as f32);
                    cx.notify();
                }))
        });
        let find = Input::new(("find-episode", page.finding.emptied))
            .placeholder("Find an episode")
            .aria_label("Find an episode by its name, number or day")
            .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                let page = &mut this.page;
                page.finding.text = text.trim().to_lowercase();
                cx.notify();
            }))
            .w(px(FIND));
        // A channel's videos have nothing to choose by.
        let chooses = (counted || mark.is_some()).then(|| {
            div()
                .children(counted.then_some(choose))
                .children(mark)
                .children(far)
        });
        head_laid(chooses, find, room)
    }

    /// Of a series whose addon tells of no episodes: which one it's to be.
    fn by_number(&self, page: &Opened, cx: &mut Context<Self>) -> AnyElement {
        let (season, number) = page.by_number;
        let field =
            |id: &'static str, name: &'static str, now: u32, set: fn(&mut (u32, u32), u32)| {
                let this = cx.weak_entity();
                div().flex().items_center().gap(px(10.0)).child(name).child(
                    NumberField::new(id)
                        .aria_label(name)
                        .value(Some(f64::from(now)))
                        .min(0.0)
                        .max(9999.0)
                        .on_value_change(move |to, _, _, cx| {
                            let Some(to) = to else { return };
                            let _ = this.update(cx, |this, cx| {
                                let page = &mut this.page;
                                set(&mut page.by_number, to as u32);
                                cx.notify();
                            });
                        })
                        .w(px(120.0)),
                )
            };
        let find = Button::new("by-number")
            .child("Find releases")
            .on_click(cx.listener(move |this, _, window, cx| {
                let video = format!("{}:{season}:{number}", this.page.title.key());
                this.pick(video, window, cx);
            }));
        let says = div()
            .w_full()
            .text(TextSize::Sm)
            .text_color(cx.theme().tokens.muted_foreground.color(1.0))
            .child("Its addon doesn't say which episodes there are.");
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(20.0))
            .child(says)
            .child(field("season-number", "Season", season, |of, to| of.0 = to))
            .child(field("episode-number", "Episode", number, |of, to| {
                of.1 = to
            }))
            .child(find)
            .into_any_element()
    }

    fn episode_line(
        &self,
        page: &Opened,
        at: &Episode,
        line: Line,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let area = line.still;
        let watched = line.watched;
        let out = at.is_out(chrono::Utc::now());
        let id = at.id.clone();
        let still = at
            .still
            .as_ref()
            .map(|link| still_of(&self.shared.art, link, area, line.hidden, window, cx))
            .unwrap_or(Look::Missing);
        let day = at
            .released
            .map(|released| released.format("%b %-d, %Y").to_string());
        let left = page.left.as_ref();
        let left = left.filter(|left| left.video == at.id && left.at > 0.0);
        let note = match left.and_then(Left::minutes) {
            Some(minutes) => Some(format!("{minutes} min left")),
            None if !out => Some("Upcoming".to_owned()),
            None => None,
        };
        let name = match at.number {
            0 => at.name.clone(),
            number if line.of_any => format!("S{} E{number} · {}", at.season, at.name),
            number => format!("{number}. {}", at.name),
        };
        let mark = line.markable.then(|| {
            let (title, id) = (page.title.clone(), at.id.clone());
            let tone = if watched { t.primary.color(1.0) } else { muted };
            let says = mark_words(!watched);
            let name = SharedString::from(format!("mark {}", at.id));
            let button = Button::new(name.clone())
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Icon)
                .label(format!("{says}: {}", at.name))
                .child(Icon::path("watched.svg").size(px(20.0)).color(tone))
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The line under it isn't pressed with it.
                    cx.stop_propagation();
                    let (title, id) = (title.clone(), id.clone());
                    this.shared.titles.update(cx, |titles, cx| {
                        titles.mark_episode(title, id, !watched, window, cx);
                    });
                }));
            hint(name, says, button)
        });
        let row = line_laid(
            area,
            div().id(SharedString::from(format!("episode {}", at.id))),
        )
        .pressable(at.name.clone(), cx)
        .rounded(round(cx))
        .when(line.chosen, |row| row.bg(t.primary.color(0.15)))
        .when(!out, |row| row.opacity(0.5))
        .hover(|s| s.bg(t.tint.color(0.07)))
        .child(
            still_laid(area, at.number as usize)
                .child(waits::picture("still", still, area, round_inside(cx), cx))
                .children(left.map(|left| progress(left.progress, 8.0, cx)))
                .children(watched.then(|| tick().top(px(4.0)).right(px(4.0)))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                .child(
                    div()
                        .pt(px(2.0))
                        .text(TextSize::Sm)
                        .text_color(muted)
                        .lines(2)
                        .children(at.about.clone()),
                ),
        )
        .child(
            div()
                .flex_none()
                .w(px(DAY))
                .text_right()
                .text(TextSize::Xs)
                .text_color(muted)
                .children(day)
                .children(note.map(|note| {
                    let note = div().child(note);
                    note.when(left.is_some(), |note| note.text_color(t.primary.color(1.0)))
                })),
        )
        .children(mark)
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
                &cx.weak_entity(),
                &self.shared.titles,
                &page.title,
                at,
                (watched, line.season),
                left.is_some(),
            ),
            cx,
        )
    }
}

/// What chooses among the episodes, over them. The stills' edge lines up with the words above.
fn laid(head: Div, lines: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(head.debug_selector(|| "episodes-head".into()))
        .child(
            div()
                .mx(px(-8.0))
                .debug_selector(|| "episodes".into())
                .child(lines),
        )
}

/// What chooses a season, and at the end what finds an episode.
fn head_laid(chooses: Option<Div>, find: impl IntoElement, room: Pixels) -> Div {
    let wide = room > px(820.0);
    let one = |of: Div| of.flex().flex_wrap().items_center().gap(px(8.0));
    one(div())
        .children(chooses.map(one))
        .child(div().when(wide, |last| last.ml_auto()).child(find))
}

fn line_laid<E: Styled>(still: Size<Pixels>, line: E) -> E {
    line.h(still.height + px(16.0))
        .p(px(8.0))
        .flex()
        .items_center()
        .gap(px(16.0))
}

/// Of the episode with this number.
fn still_laid(area: Size<Pixels>, number: usize) -> Div {
    div()
        .relative()
        .flex_none()
        .w(area.width)
        .h(area.height)
        .debug_selector(move || format!("still-{number}"))
}

/// Until the seasons are known.
fn head_waits(season: u32, room: Pixels, window: &Window) -> Div {
    // As wide as what marks it will be, or the line would break somewhere else.
    let marks = marks_season(season, false);
    let mark = words_wide(&marks, TextSize::Sm.size(), window) + px(2.0 * 16.0 + 18.0 + 8.0);
    let control = |id: &'static str, wide: f32| Skeleton::new(id).w(px(wide)).h(px(CONTROL));
    let chooses = div().child(control("season-waits", SEASON)).child(
        waits::words("mark-waits", f32::from(mark) - 32.0, CONTROL / 2.0)
            .w(mark)
            .h(px(CONTROL))
            .px(px(16.0)),
    );
    head_laid(Some(chooses), control("find-waits", FIND), room)
}

/// In place of the episode `at`.
fn waiting(at: usize, still: Size<Pixels>, cx: &App) -> AnyElement {
    let line = |n: &str, wide: f32, high: f32| {
        waits::words(SharedString::from(format!("{n}-waits-{at}")), wide, high)
    };
    // As names are: no two of one length.
    let name = 150.0 + (at * 53 % 90) as f32;
    line_laid(still, div())
        .child(
            still_laid(still, at + 1).child(
                Skeleton::new(("still-waits", at))
                    .size_full()
                    .rounded(round_inside(cx)),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(line("episode", name, BODY))
                .child(line("about", 320.0, TextSize::Sm.line_height()).mt(px(2.0))),
        )
        .child(
            div()
                .flex_none()
                .w(px(DAY))
                .flex()
                .justify_end()
                .child(line("day", 64.0, TextSize::Xs.line_height())),
        )
        // Where what marks it comes.
        .child(div().flex_none().size(px(CONTROL)))
        .into_any_element()
}

/// What marking a season is called, by whether all of it was watched.
fn marks_season(season: u32, seen: bool) -> String {
    let name = season_name(season).to_lowercase();
    let to = if seen { "unwatched" } else { "watched" };
    format!("Mark {name} as {to}")
}

/// `season` is whether all of the episode's own was watched.
fn episode_menu(
    this: &WeakEntity<TitlePage>,
    titles: &Entity<Titles>,
    title: &Title,
    episode: &Episode,
    (watched, season): (bool, bool),
    left: bool,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let (this, titles) = (this.clone(), titles.clone());
    let (title, id) = (title.clone(), episode.id.clone());
    let of = episode.season;
    move |_, _| {
        let plays = {
            let (this, id) = (this.clone(), id.clone());
            MenuItem::new(if left { "Resume" } else { "Play" })
                .icon(icon(IconName::Play))
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.play_episode(id.clone(), window, cx);
                    });
                })
        };
        let whole = marks_season(of, season);
        vec![
            plays.into(),
            MenuEntry::separator(),
            episode_mark(&titles, &title, mark_words(!watched), &id, !watched),
            series_mark(&titles, &title, whole, Some(of), !season),
        ]
    }
}
