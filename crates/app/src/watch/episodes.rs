//! Other episodes, without leaving the player: the one before and after, all of them in a panel
//! over the picture, and the next one at the end.

use bridge::{Details, Episode, Title};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Pixels, Point, ScrollHandle, SharedString, Size,
    Window, div, prelude::*, px, size, white,
};
use player::Phase;
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, Icon, PressableExt, ScrollArea, Select,
    SelectItem, Spinner, TextSize, Toggle, ZenTextExt, format_duration, virtual_rows,
};

use super::{
    BAR, Happened, Watch,
    bar::ROUND_IT,
    side::{PANEL, Side},
};
use crate::{
    card::{picture, progress, still_of, tick},
    frame::TOP,
    look::{ink, round, round_card, round_inside},
    streams::{Asks, named},
};

const ROW: f32 = 84.0;
const STILL: Size<Pixels> = size(px(120.0), px(68.0));
/// Searched for when this much is left, if not already: long enough for a slow search, and short
/// enough for what's found to still be there.
const AHEAD: f64 = 300.0;
/// As much of the credits as plays when they're skipped without asking.
const CREDITS: f64 = 10.0;

pub struct Panel {
    season: u32,
    scroll: ScrollHandle,
}

impl Watch {
    pub fn title(&self) -> &Title {
        &self.asked.title
    }

    /// The release it plays.
    pub fn release(&self) -> &aiostreams::Stream {
        &self.asked.release
    }

    /// The episode it's been asked to change to and is waiting for.
    pub fn wants(&self) -> Option<&String> {
        self.wants.as_ref()
    }

    pub fn asks(&self, video: &str) -> Option<Asks> {
        let series = self.series.as_ref()?;
        let episode = series.episodes.iter().find(|e| e.id == video)?;
        Some(Asks {
            name: named(&self.asked.title, episode),
            title: self.asked.title.clone(),
            video: video.to_owned(),
            backdrop: series.backdrop.clone().or(self.asked.backdrop.clone()),
        })
    }

    /// Reads what core has of what's playing.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.kept.as_ref().is_none_or(|kept| !kept.has_begun()) {
            return;
        }
        let (series, autoplay) = self
            .bridge
            .read(|model| (model.playing(), model.autoplay()));
        // While it's being asked for again, what's known stays.
        let series = series.or_else(|| self.series.take());
        if (&series, autoplay) != (&self.series, self.autoplay) {
            (self.series, self.autoplay) = (series, autoplay);
            cx.notify();
        }
        self.read_settings();
        self.read_tracks(cx);
    }

    /// What was changed on the Settings page, while this plays in its corner.
    fn read_settings(&mut self) {
        self.ours = self.bridge.ours();
        let (playback, hides) = self
            .bridge
            .read(|model| (model.playback(), model.hides_unseen()));
        self.hides_unseen = hides;
        if playback != self.playback {
            self.playback = playback;
            if let Some(player) = &self.player {
                player.set_decoding(playback.hardware, playback.passthrough);
            }
        }
    }

    fn episodes(&self) -> &[Episode] {
        self.series.as_ref().map_or(&[], |series| &series.episodes)
    }

    /// The one before and the one after.
    pub(super) fn around(&self) -> (Option<&Episode>, Option<&Episode>) {
        self.series.as_ref().map_or((None, None), |series| {
            series.around(&self.asked.keep.video, chrono::Utc::now())
        })
    }

    pub(super) fn go_to(&mut self, video: String, cx: &mut Context<Self>) {
        if self.asked.keep.video == video || self.wants.as_ref() == Some(&video) {
            return;
        }
        self.wants = Some(video.clone());
        self.found_nothing = None;
        self.wake(cx);
        cx.emit(Happened::Episode(video));
    }

    pub(super) fn go_next(&mut self, cx: &mut Context<Self>) {
        if let (_, Some(next)) = self.around() {
            let next = next.id.clone();
            self.go_to(next, cx);
        }
    }

    pub(super) fn go_back_one(&mut self, cx: &mut Context<Self>) {
        if let (Some(before), _) = self.around() {
            let before = before.id.clone();
            self.go_to(before, cx);
        }
    }

    /// There's no release of the episode it wanted. What's on stays on. If that's over, the
    /// episode's page has the rest: why, and what can be done.
    pub fn found_nothing(&mut self, why: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.wants.take() else {
            return;
        };
        if self.state.phase == Phase::Ended {
            return self.close_for(video, window, cx);
        }
        let which = self.number(&video);
        self.found_nothing = Some(format!(
            "{} can't be played. {why}",
            which.unwrap_or_default()
        ));
        self.wake(cx);
    }

    fn number(&self, video: &str) -> Option<String> {
        let episode = self.episodes().iter().find(|e| e.id == video)?;
        Some(format!("S{} E{}", episode.season, episode.number))
    }

    /// With each new time: finds the next episode's releases in good time.
    pub(super) fn look_ahead(&mut self, cx: &mut Context<Self>) {
        let near = self.left_to_play().is_some_and(|left| left < AHEAD);
        if !near || self.looked_ahead || self.state.phase != Phase::Showing {
            return;
        }
        if let (_, Some(next)) = self.around() {
            let next = next.id.clone();
            self.looked_ahead = true;
            cx.emit(Happened::Nearly(next));
        }
    }

    fn left_to_play(&self) -> Option<f64> {
        let whole = self.state.duration.filter(|whole| *whole > 0.0)?;
        Some((whole - self.state.time).max(0.0))
    }

    pub(super) fn has_next(&self) -> bool {
        self.around().1.is_some()
    }

    /// It has just ended. Goes on to the next episode if it may, and says whether it does.
    pub(super) fn goes_on(&mut self, cx: &mut Context<Self>) -> bool {
        if self.has_next() && self.autoplay.on && !self.stays {
            self.go_next(cx);
        }
        self.wants.is_some()
    }

    /// The next episode, while it's announced: near the end, or after it if it doesn't come by
    /// itself.
    pub(super) fn up_next(&self) -> Option<&Episode> {
        if self.wants.is_some() || self.found_nothing.is_some() {
            return None;
        }
        let next = self.around().1?;
        let soon = match self.state.phase {
            Phase::Ended => true,
            Phase::Showing => self.autoplay.on && !self.stays && self.near_the_end(),
            _ => false,
        };
        soon.then_some(next)
    }

    /// The credits are on, or it's as near the end as the next one is announced.
    fn near_the_end(&self) -> bool {
        let credits = self.skips.credits;
        credits.is_some_and(|credits| self.state.time >= credits)
            || self
                .left_to_play()
                .is_some_and(|left| left <= self.autoplay.notice)
    }

    /// How long until the next one starts. Titles that are skipped without asking go for the
    /// credits too: a little of them, to say no in.
    fn starts_in(&self) -> Option<f64> {
        let left = self.left_to_play()?;
        let Some(seen) = self.skips.credits_seen else {
            return Some(left);
        };
        Some((seen + CREDITS - self.state.time).clamp(0.0, left))
    }

    /// With each new time: goes on a little into the credits, if that's what they want.
    pub(super) fn leave_credits(&mut self, cx: &mut Context<Self>) {
        let on = self.skips.credits.is_some_and(|at| self.state.time >= at);
        if !on || !self.ours.skips || self.up_next().is_none() || self.state.paused {
            // Gone back to before them, they count again.
            if !on {
                self.skips.credits_seen = None;
            }
            return;
        }
        let now = self.state.time;
        let seen = *self.skips.credits_seen.get_or_insert(now);
        // Moved about in them, not played.
        if now < seen || now > seen + CREDITS + 3.0 {
            self.skips.credits_seen = Some(now);
        } else if now >= seen + CREDITS {
            self.go_next(cx);
        }
    }

    pub(super) fn stay(&mut self, cx: &mut Context<Self>) {
        self.stays = true;
        cx.notify();
    }

    pub(super) fn toggle_episodes(&mut self, cx: &mut Context<Self>) {
        if !self.episodes().is_empty() {
            self.toggle_side(Side::Episodes(self.panel()), cx);
        }
    }

    /// The list, on the season that's playing.
    fn panel(&self) -> Panel {
        let playing = &self.asked.keep.video;
        let season = self
            .episodes()
            .iter()
            .find(|episode| &episode.id == playing)
            .map_or(1, |episode| episode.season);
        let scroll = ScrollHandle::new();
        // The one that's playing, with the one before it above.
        let at = self
            .episodes()
            .iter()
            .filter(|episode| episode.season == season)
            .position(|episode| &episode.id == playing)
            .unwrap_or(0);
        let above = at.saturating_sub(1) as f32 * ROW;
        scroll.set_offset(Point::new(px(0.0), px(-above)));
        Panel { season, scroll }
    }

    /// Previous and next, on each side of pause. Nothing for a film.
    pub(super) fn episode_button(
        &self,
        next: bool,
        size: ButtonSize,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if self.episodes().is_empty() {
            return None;
        }
        let around = self.around();
        let to = if next { around.1 } else { around.0 };
        let (id, label, icon) = if next {
            ("next-episode", "Next episode", "next.svg")
        } else {
            ("previous-episode", "Previous episode", "previous.svg")
        };
        Some(
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .color(ink())
                .size(size)
                .focusable(size != ButtonSize::Icon)
                .label(label)
                .disabled(to.is_none())
                .child(Icon::path(icon).size(px(20.0)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if next {
                        this.go_next(cx);
                    } else {
                        this.go_back_one(cx);
                    }
                })),
        )
    }

    pub(super) fn has_episodes(&self) -> bool {
        !self.episodes().is_empty()
    }

    /// What's being waited for, or why it doesn't come.
    pub(super) fn waiting_for(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let line = |child: AnyElement| {
            div()
                .absolute()
                .top(px(TOP + 36.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(child)
                .into_any_element()
        };
        let pill = || {
            div()
                .id("waiting-for")
                .occlude()
                .min_h(px(40.0))
                .max_w(px(640.0))
                .px(px(16.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .map(|pill| self.on_film(pill, round(cx), false, cx))
        };
        if let Some(video) = &self.wants {
            let which = self.number(video).unwrap_or_default();
            return Some(line(
                pill()
                    .child(Spinner::new().size(px(18.0)).color(white()))
                    .child(format!("Finding a release of {which}"))
                    .child(
                        Button::new("stop-finding")
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.wants = None;
                                this.stay(cx);
                            })),
                    )
                    .into_any_element(),
            ));
        }
        let why = self.found_nothing.clone()?;
        Some(line(
            pill()
                .child(div().flex_1().min_w_0().child(why))
                .child(
                    Button::new("all-right")
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .child("OK")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.found_nothing = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        ))
    }

    /// The next episode, bottom right, with the time until it starts.
    pub(super) fn up_next_card(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = cx.theme().tokens;
        let next = self.up_next()?;
        let ended = self.state.phase == Phase::Ended;
        let when = if ended {
            "Next episode".to_owned()
        } else {
            let left = self.starts_in().unwrap_or_default();
            format!("Next episode in {}", format_duration(left.ceil()))
        };
        let shown = size(px(152.0), px(86.0));
        let still = next
            .still
            .as_ref()
            .map(|link| {
                let hidden = self.hides_unseen && !next.watched;
                still_of(&self.art, link, shown, hidden, window, cx)
            })
            .and_then(|look| picture(look, shown, round_inside(cx)));
        let aside = if self.side.is_some() { PANEL } else { 0.0 };
        Some(
            div()
                .id("up-next")
                .occlude()
                .absolute()
                .right(px(ROUND_IT + aside))
                .bottom(px(BAR + 24.0))
                .w(px(440.0))
                .p(px(12.0))
                .flex()
                .gap(px(14.0))
                .child(
                    div()
                        .flex_none()
                        .w(shown.width)
                        .h(shown.height)
                        .rounded(round_inside(cx))
                        .bg(t.tint.color(0.07))
                        .children(still),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text(TextSize::Xs)
                                .tabular_nums()
                                .text_color(t.muted_foreground.color(1.0))
                                .child(when),
                        )
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!(
                                    "S{} E{} · {}",
                                    next.season, next.number, next.name
                                )),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(
                                    Button::new("play-next")
                                        .size(ButtonSize::Sm)
                                        .child("Play now")
                                        .on_click(cx.listener(|this, _, _, cx| this.go_next(cx))),
                                )
                                .when(!ended, |row| {
                                    row.child(
                                        Button::new("stay")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ButtonSize::Sm)
                                            .child("Stay on this one")
                                            .on_click(cx.listener(|this, _, _, cx| this.stay(cx))),
                                    )
                                }),
                        ),
                )
                .map(|card| self.on_film(card, round_card(cx), false, cx))
                .into_any_element(),
        )
    }

    /// All its episodes: what's above them, and the list.
    pub(super) fn episodes_panel(
        &self,
        panel: &Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, AnyElement)> {
        let Details {
            title, episodes, ..
        } = self.series.as_ref()?;
        let t = cx.theme().tokens;
        let mut seasons: Vec<u32> = episodes.iter().map(|episode| episode.season).collect();
        seasons.dedup();
        let named = |season: u32| match season {
            0 => "Specials".to_owned(),
            season => format!("Season {season}"),
        };
        let choose = Select::new("panel-season")
            .value(Some(panel.season.to_string()))
            .items(
                seasons
                    .iter()
                    .map(|season| SelectItem::new(season.to_string(), named(*season))),
            )
            .on_change(cx.listener(|this, season: &SharedString, window, cx| {
                this.chosen(window, cx);
                if let (Some(Side::Episodes(panel)), Ok(season)) = (&mut this.side, season.parse())
                {
                    panel.season = season;
                    panel.scroll.set_offset(Point::default());
                    cx.notify();
                }
            }))
            .w(px(168.0));
        let now = chrono::Utc::now();
        let left = self.bridge.read(|model| model.left(&self.asked.title));
        let season: Vec<&Episode> = episodes
            .iter()
            .filter(|episode| episode.season == panel.season)
            .collect();
        let shown = virtual_rows(&panel.scroll, season.len(), px(ROW), window);
        let rows: Vec<_> = season[shown.range.clone()]
            .iter()
            .map(|&at| {
                let playing = at.id == self.asked.keep.video;
                let wanted = self.wants.as_ref() == Some(&at.id);
                let out = at.is_out(now);
                let still = at
                    .still
                    .as_ref()
                    .map(|link| {
                        let hidden = self.hides_unseen && !at.watched && !playing;
                        still_of(&self.art, link, STILL, hidden, window, cx)
                    })
                    .and_then(|look| picture(look, STILL, round_inside(cx)));
                let done = left
                    .as_ref()
                    .filter(|left| left.video == at.id && left.at > 0.0)
                    .map(|left| left.progress);
                let note = match (playing, wanted, at.watched, at.released) {
                    (true, ..) => Some("Playing now".to_owned()),
                    (_, true, ..) => Some("Finding a release".to_owned()),
                    _ if !out => at
                        .released
                        .map(|day| format!("Comes out {}", day.format("%b %-d, %Y"))),
                    (_, _, true, _) => Some("Watched".to_owned()),
                    _ => None,
                };
                let id = at.id.clone();
                div()
                    .id(SharedString::from(format!("panel {}", at.id)))
                    .pressable(at.name.clone(), cx)
                    .h(px(ROW))
                    .p(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(round(cx))
                    .when(playing, |row| row.bg(t.primary.color(0.15)))
                    .when(!out, |row| row.opacity(0.5))
                    .hover(|s| s.bg(t.tint.color(0.07)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(STILL.width)
                            .h(STILL.height)
                            .rounded(round_inside(cx))
                            .bg(t.tint.color(0.07))
                            .children(still)
                            .children(done.map(|done| progress(done, 8.0, cx)))
                            .when(at.watched, |still| {
                                still.child(tick().top(px(4.0)).right(px(4.0)))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .line_clamp(2)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!("{}. {}", at.number, at.name)),
                            )
                            .children(note.map(|note| {
                                div()
                                    .pt(px(2.0))
                                    .text(TextSize::Xs)
                                    .text_color(t.muted_foreground.color(1.0))
                                    .child(note)
                            })),
                    )
                    .when(out, |row| {
                        row.on_click(cx.listener(move |this, _, _, cx| this.go_to(id.clone(), cx)))
                    })
            })
            .collect();
        let head = div()
            .truncate()
            .text(TextSize::Lg)
            .font_weight(FontWeight::SEMIBOLD)
            .child(title.name.clone());
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(16.0))
                    .py(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.list(choose, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text(TextSize::Sm)
                            .child("Autoplay next")
                            .child(
                                Toggle::new("autoplay")
                                    .checked(self.autoplay.on)
                                    .label("Autoplay next")
                                    .on_change({
                                        let this = cx.weak_entity();
                                        move |on, _, cx| {
                                            let _ = this.update(cx, |this, cx| {
                                                this.bridge.set_autoplay(on);
                                                this.stays = false;
                                                this.read(cx);
                                            });
                                        }
                                    }),
                            ),
                    ),
            )
            .child(
                ScrollArea::new("panel-episodes")
                    .track_scroll(&panel.scroll)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .px(px(8.0))
                            .pb(px(8.0))
                            .child(div().h(shown.before))
                            .children(rows)
                            .child(div().h(shown.after)),
                    ),
            );
        Some((head.into_any_element(), body.into_any_element()))
    }
}
