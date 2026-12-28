//! What opens at the right, over the picture: the episodes, the releases, the subtitles, the
//! sound and how it plays. One at a time, and the picture plays on beside it.

use std::path::Path;

use bridge::{Tastes, Timing};
use gpui::{
    AnyElement, AnyView, Context, FontWeight, IntoElement, PathPromptOptions, Pixels, ScrollHandle,
    SharedString, Window, div, prelude::*, px, white,
};
use player::Look;
use subtitles::language;
use zen::{
    ActiveTheme, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Icon, IconName,
    PressableExt, ScrollArea, Segmented, SegmentedItem, Select, Spinner, TextSize, ZenTextExt,
    format_duration,
};

use super::{
    BAR, Happened, Watch,
    bar::ROUND_IT,
    episodes::Panel,
    tracks::{Fitting, Key, Variant, in_words},
};
use crate::{
    buttons::hint,
    look::{Lines, TOP, on_film, quiet, round, round_card},
    tastes::{self, HasTastes},
};

/// With the space beside it.
pub const PANEL: f32 = 420.0;
/// Of one language, before the rest are asked for.
const FIRST: usize = 6;
/// Lines listed around the one that should be heard, in seconds each way.
const AROUND: f64 = 75.0;

/// Room for subtitles, in shares of the picture's height.
pub struct Clear {
    /// From its foot.
    up: f32,
    high: f32,
}

impl Clear {
    /// How far from the foot of a picture `view` high something over them can come. The bar is
    /// under them while anything is open.
    fn over(&self, view: f32, bar: f32) -> f32 {
        let clear = bar.max(view * self.up) + view * self.high;
        // Or too little would be left to choose from.
        clear.min(view * 0.45).max(bar)
    }
}

pub enum Side {
    About,
    Episodes(Panel),
    /// What else there is of it. Drawn by whoever knows of releases, and so wide.
    Releases(AnyView, f32),
    Subtitles,
    Sound,
    Playback,
}

impl Side {
    fn tab(&self) -> &'static str {
        match self {
            Self::About => "about",
            Self::Episodes(_) => "episodes",
            Self::Releases(..) => "releases",
            Self::Subtitles => "subtitles",
            Self::Sound => "sound",
            Self::Playback => "playback",
        }
    }
}

impl HasTastes for Watch {
    fn tastes(&self) -> &Tastes {
        &self.tracks.tastes
    }

    fn taste(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Tastes)) {
        change(&mut self.tracks.tastes);
        self.bridge.set_tastes(self.tracks.tastes.clone());
        self.look();
        self.wake(cx);
    }

    fn list(&self, list: Select, cx: &mut Context<Self>) -> gpui::Div {
        self.list(list, cx)
    }

    fn chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen(window, cx);
    }
}

impl Watch {
    /// Opens it, or closes it when it's what is open.
    pub(super) fn toggle_side(&mut self, side: Side, cx: &mut Context<Self>) {
        let same = self
            .side
            .as_ref()
            .is_some_and(|open| open.tab() == side.tab());
        self.tracks.by_ear = None;
        self.side = (!same).then_some(side);
        self.clear = self.for_subtitles();
        self.ask_for_details();
        self.scroll = ScrollHandle::new();
        self.wake(cx);
    }

    /// mpv tells of them only while they show.
    pub(super) fn ask_for_details(&mut self) {
        let waits = self.playback.tells_loading && self.waiting_since.is_some();
        let details = waits || matches!(self.side, Some(Side::Playback));
        if details != self.details
            && let Some(player) = &self.player
        {
            player.tell_details(details);
            self.details = details;
        }
    }

    pub(super) fn close_side(&mut self, cx: &mut Context<Self>) {
        if self.side.take().is_some() {
            self.tracks.by_ear = None;
            self.ask_for_details();
            self.wake(cx);
        }
    }

    /// It lists the other releases, or stops. They come from outside.
    pub(super) fn toggle_releases(&mut self, cx: &mut Context<Self>) {
        if matches!(self.side, Some(Side::Releases(..))) {
            self.close_side(cx);
        } else if !self.asked.title.is_pasted() {
            cx.emit(Happened::Releases);
        }
    }

    pub fn show_releases(&mut self, list: AnyView, wide: f32, cx: &mut Context<Self>) {
        self.toggle_side(Side::Releases(list, wide), cx);
    }

    /// How much of the right is under what's open there.
    pub(super) fn aside(&self) -> f32 {
        match &self.side {
            Some(Side::Releases(_, wide)) => wide + ROUND_IT,
            Some(_) => PANEL,
            None => 0.0,
        }
    }

    /// What the subtitles take, for what opens now. It stays so while that's open: their size and
    /// place are changed there too.
    fn for_subtitles(&self) -> Option<Clear> {
        let has_them = self.tracks.shown.is_some();
        let may = matches!(
            self.side,
            Some(Side::Subtitles | Side::Sound | Side::Playback)
        );
        let player = self.player.as_ref().filter(|_| has_them || may)?;
        let tastes = &self.tracks.tastes;
        Some(Clear {
            up: tastes.up as f32 / 100.0,
            high: player.lines_take(2, f64::from(tastes.size) / 100.0) as f32,
        })
    }

    /// Subtitles came to show with something open already.
    pub(super) fn make_room(&mut self) {
        if self.side.is_some() && self.clear.is_none() {
            self.clear = self.for_subtitles();
        }
    }

    /// Where what's open at the right ends: over the bar, and over two lines of subtitles, which
    /// are as wide as the picture.
    fn under_side(&self, window: &Window) -> Pixels {
        let over_bar = BAR + 12.0;
        let view = window.viewport_size().height.as_f32();
        px(match &self.clear {
            Some(clear) => clear.over(view, over_bar),
            None => over_bar,
        })
    }

    pub(super) fn side_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (head, body) = match self.side.as_ref()? {
            Side::About => self.about_panel(window, cx)?,
            Side::Episodes(panel) => self.episodes_panel(panel, window, cx)?,
            Side::Releases(list, _) => {
                let head = div()
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Releases");
                (head.into_any_element(), list.clone().into_any_element())
            }
            Side::Subtitles => (self.tabs("subtitles", cx), self.subtitles_panel(cx)),
            Side::Sound => (self.tabs("sound", cx), self.sound_panel(cx)),
            Side::Playback => (self.tabs("playback", cx), self.playback_panel(cx)),
        };
        Some(
            div()
                .id("side")
                .occlude()
                .absolute()
                .top(px(TOP + 8.0))
                .right(px(ROUND_IT))
                .bottom(self.under_side(window))
                .w(px(self.aside() - ROUND_IT))
                .max_w(window.viewport_size().width - px(2.0 * ROUND_IT))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .pl(px(16.0))
                        .pr(px(8.0))
                        .pt(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(head))
                        .child(hint(
                            "close-side",
                            "Close (Esc)",
                            Button::new("close-side")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::IconSm)
                                .label("Close")
                                .child(Icon::new(IconName::XMark).size(px(18.0)))
                                .on_click(cx.listener(|this, _, _, cx| this.close_side(cx))),
                        )),
                )
                .child(body)
                .map(|panel| self.on_film(panel, round_card(cx), false, cx))
                .map(|panel| on_film(panel, cx))
                .into_any_element(),
        )
    }

    fn tabs(&self, open: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let tab = |value: &'static str, name: &'static str| SegmentedItem::new(value).child(name);
        let this = cx.weak_entity();
        Segmented::new(
            "side-tabs",
            [
                tab("subtitles", "Subtitles"),
                tab("sound", "Sound"),
                tab("playback", "Playback"),
            ],
        )
        .aria_label("What to change")
        .value(Some(open))
        .fill(true)
        .on_change(move |to, _, cx| {
            let side = match to.as_ref() {
                "subtitles" => Side::Subtitles,
                "sound" => Side::Sound,
                _ => Side::Playback,
            };
            let _ = this.update(cx, |this, cx| {
                if this
                    .side
                    .as_ref()
                    .is_some_and(|open| open.tab() != side.tab())
                {
                    this.toggle_side(side, cx);
                }
            });
        })
        .into_any_element()
    }

    pub(super) fn scrolls(&self, children: Vec<AnyElement>) -> AnyElement {
        ScrollArea::new("side-scroll")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .px(px(8.0))
                    .pt(px(8.0))
                    .pb(px(12.0))
                    .flex()
                    .flex_col()
                    .children(children),
            )
            .into_any_element()
    }

    fn subtitles_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(around) = self.tracks.by_ear {
            return self.lines_panel(around, cx);
        }
        let mut rows = self.languages(cx);
        rows.push(
            div()
                .pt(px(6.0))
                .px(px(8.0))
                .flex()
                .gap(px(6.0))
                .child(
                    Button::new("open-file")
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .child("Open a file")
                        .on_click(cx.listener(|this, _, window, cx| this.ask_for_file(window, cx))),
                )
                .children(self.file_shown().map(|_| {
                    Button::new("save-file")
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .child("Save as a file")
                        .on_click(cx.listener(|this, _, _, cx| this.save_file(cx)))
                }))
                .into_any_element(),
        );
        rows.push(self.look_part(cx));
        rows.push(self.wanted_languages(true, cx));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.scrolls(rows))
            .children(self.timing_part(cx))
            .into_any_element()
    }

    /// Off, then each language with what there is of it.
    fn languages(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let variants = self.variants();
        let shown = self.tracks.shown.as_ref();
        let fetching = self.tracks.fetching.as_ref().map(|(key, _)| key);
        let chosen = fetching.or(shown);
        let of_chosen = chosen.and_then(|key| {
            let mut all = variants.iter();
            all.find(|variant| &variant.key == key)
                .map(|variant| variant.lang.clone())
        });
        // The ones they want first, then by name.
        let wanted: Vec<String> = self
            .tracks
            .tastes
            .subtitles
            .iter()
            .flatten()
            .map(|lang| language::code(lang))
            .collect();
        let mut langs: Vec<String> = vec![];
        for variant in &variants {
            if !langs.contains(&variant.lang) {
                langs.push(variant.lang.clone());
            }
        }
        if self.tracks.tastes.only_wanted && !wanted.is_empty() {
            // Those of no language may be what's looked for, and what shows is there to be seen.
            langs.retain(|lang| {
                lang.is_empty() || wanted.contains(lang) || of_chosen.as_ref() == Some(lang)
            });
        }
        langs.sort_by_key(|lang| {
            let place = wanted.iter().position(|wanted| wanted == lang);
            (
                place.unwrap_or(usize::MAX),
                lang.is_empty(),
                language::name(lang),
            )
        });
        let open = self
            .tracks
            .open
            .clone()
            .or(of_chosen.clone())
            .or_else(|| langs.first().cloned());
        let mut rows = vec![pick_row(
            "subtitles-off".into(),
            chosen.is_none(),
            "Off".into(),
            None,
            None,
            cx,
            |this, cx| this.pick(None, cx),
        )];
        for lang in langs {
            let these: Vec<&Variant> = variants.iter().filter(|v| v.lang == lang).collect();
            let is_open = open.as_ref() == Some(&lang);
            rows.push(self.language_row(
                &lang,
                these.len(),
                is_open,
                of_chosen.as_ref() == Some(&lang),
                cx,
            ));
            if !is_open {
                continue;
            }
            let most = if self.tracks.all { usize::MAX } else { FIRST };
            let count = these.len();
            for (n, variant) in these.iter().enumerate() {
                let is_chosen = chosen == Some(&variant.key);
                let same = these[..n].iter().filter(|other| other.from == variant.from);
                let which = same.count() + 1;
                if n >= most && !is_chosen {
                    continue;
                }
                rows.push(variant_row(
                    variant,
                    which,
                    is_chosen,
                    fetching == Some(&variant.key),
                    cx,
                ));
            }
            if count > most {
                rows.push(
                    div()
                        .pl(px(44.0))
                        .flex()
                        .child(
                            Button::new("all-variants")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .child(format!("Show all {count}"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.tracks.all = true;
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                );
            }
        }
        if self.tracks.waiting {
            rows.push(
                note("Asking your addons for more")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(Spinner::new().size(px(14.0)).color(white()))
                    .into_any_element(),
            );
        } else if variants.is_empty() {
            rows.push(
                note(
                    "This file has none, and your addons found none for it. Open one of your own, \
                     or drop it on the picture.",
                )
                .into_any_element(),
            );
        }
        if let Some(trouble) = &self.tracks.trouble {
            rows.push(
                note(trouble.clone())
                    .text_color(warm(cx))
                    .into_any_element(),
            );
        }
        rows
    }

    fn language_row(
        &self,
        lang: &str,
        count: usize,
        open: bool,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.theme().tokens;
        let name = language::name(lang);
        let to = lang.to_owned();
        div()
            .id(SharedString::from(format!("language {lang}")))
            .pressable(name.clone(), cx)
            .h(px(40.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(round(cx))
            .hover(|s| s.bg(t.tint.color(0.07)))
            .child(
                Icon::new(if open {
                    IconName::ChevronDownMicro
                } else {
                    IconName::ChevronRightMicro
                })
                .size(px(16.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(chosen, |name| name.font_weight(FontWeight::SEMIBOLD))
                    .child(name),
            )
            .child(
                div()
                    .text(TextSize::Xs)
                    .tabular_nums()
                    .text_color(quiet())
                    .child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                // An empty one is no language at all, so that all can be closed.
                this.tracks.open = Some(if open { "-".into() } else { to.clone() });
                this.tracks.all = false;
                cx.notify();
            }))
            .into_any_element()
    }

    /// When they show. Stays in view below the list.
    fn timing_part(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = cx.theme().tokens;
        self.tracks.shown.as_ref()?;
        let timing = self.tracks.timing;
        let moved = timing != Timing::default();
        let step = |id: &'static str, text: &'static str, by: f64, cx: &mut Context<Self>| {
            Button::new(id)
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .flex_1()
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| this.move_subtitles(by, cx)))
        };
        let busy = !matches!(self.tracks.fitting, Fitting::No);
        let status = match &self.tracks.fitting {
            Fitting::No => None,
            Fitting::Asking(_) => Some("Asking Stremio how these fit".to_owned()),
            Fitting::Listening { heard, .. } if *heard > 0.0 => Some(format!(
                "Listening for speech · {} heard",
                format_duration(*heard)
            )),
            Fitting::Listening { .. } => Some("Listening for speech".to_owned()),
        };
        let has_lines = self.tracks.cues().is_some_and(|cues| !cues.is_empty());
        Some(
            div()
                .flex_none()
                .px(px(16.0))
                .pt(px(10.0))
                .pb(px(12.0))
                .border_t_1()
                .border_color(t.tint.color(0.07))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .tabular_nums()
                                .child(format!("Timing: {}", in_words(timing.delay))),
                        )
                        .children(moved.then(|| {
                            Button::new("reset-timing")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Xs)
                                .child("Reset")
                                .on_click(cx.listener(|this, _, _, cx| this.reset_timing(cx)))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(step("earlier-more", "-0.5 s", -0.5, cx))
                        .child(step("earlier", "-0.1 s", -0.1, cx))
                        .child(step("later", "+0.1 s", 0.1, cx))
                        .child(step("later-more", "+0.5 s", 0.5, cx)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(
                            Button::new("auto-sync")
                                .variant(if has_lines {
                                    ButtonVariant::Default
                                } else {
                                    ButtonVariant::Outline
                                })
                                .size(ButtonSize::Sm)
                                .flex_1()
                                .child(if busy { "Stop" } else { "Auto sync" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if busy {
                                        this.stop_fitting();
                                        cx.notify();
                                    } else {
                                        this.fit(cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("by-ear")
                                .variant(ButtonVariant::Outline)
                                .size(ButtonSize::Sm)
                                .flex_1()
                                .disabled(!has_lines)
                                .child("Match by ear")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_fitting();
                                    this.list_lines();
                                    cx.notify();
                                })),
                        ),
                )
                .children(status.map(|status| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text(TextSize::Sm)
                        .tabular_nums()
                        .text_color(quiet())
                        .child(Spinner::new().size(px(14.0)).color(white()))
                        .child(status)
                }))
                .children(self.tracks.said.as_ref().map(|said| {
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .text(TextSize::Sm)
                        .text_color(quiet())
                        .child(div().flex_1().min_w_0().child(said.text.clone()))
                        .children(said.undo.map(|_| {
                            Button::new("undo-timing")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Xs)
                                .child("Undo")
                                .on_click(cx.listener(|this, _, _, cx| this.undo_timing(cx)))
                        }))
                }))
                .into_any_element(),
        )
    }

    /// Lists the lines around now, the one that should be heard in the middle.
    fn list_lines(&mut self) {
        let Some(cues) = self.tracks.cues() else {
            return;
        };
        let now = self.state.time;
        self.tracks.by_ear = Some(now);
        let timing = self.tracks.timing;
        let at = |start: f64| start * timing.speed + timing.delay;
        let before = cues
            .iter()
            .filter(|cue| at(cue.start) > now - AROUND && at(cue.start) < now)
            .count();
        let above = (before as f32 * LINE - 200.0).max(0.0);
        self.scroll = ScrollHandle::new();
        self.scroll.set_offset(gpui::point(px(0.0), px(-above)));
    }

    /// Keeps up with a film that has gone on past them.
    pub(super) fn follow_lines(&mut self) {
        let far = |around: f64| (self.state.time - around).abs() > AROUND * 0.6;
        if self.tracks.by_ear.is_some_and(far) {
            self.list_lines();
        }
    }

    /// The lines around that time: press the one that's heard.
    fn lines_panel(&self, around: f64, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let cues = self.tracks.cues().unwrap_or_default();
        let timing = self.tracks.timing;
        let now = self.state.time;
        let at = |start: f64| start * timing.speed + timing.delay;
        let near: Vec<_> = cues
            .iter()
            .filter(|cue| (at(cue.start) - around).abs() < AROUND)
            .collect();
        let rows: Vec<AnyElement> = near
            .iter()
            .enumerate()
            .map(|(n, cue)| {
                let start = cue.start;
                let showing = at(cue.start) <= now && now < cue.end * timing.speed + timing.delay;
                div()
                    .id(("line", n))
                    .pressable(cue.text.clone(), cx)
                    .h(px(LINE))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(round(cx))
                    .when(showing, |row| row.bg(t.tint.color(0.1)))
                    .hover(|s| s.bg(t.tint.color(0.07)))
                    .child(
                        div()
                            .flex_none()
                            .w(px(52.0))
                            .text(TextSize::Xs)
                            .tabular_nums()
                            .text_color(quiet())
                            .child(format_duration(at(cue.start).max(0.0))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text(TextSize::Sm)
                            .line_height(px(18.0))
                            .lines(2)
                            .child(cue.text.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.heard_line(start, cx)))
                    .into_any_element()
            })
            .collect();
        let none = near.is_empty();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(16.0))
                    .pt(px(12.0))
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().text(TextSize::Sm).child(if none {
                        "Nothing is said around here. Go to where people talk."
                    } else {
                        "Press the line you hear, as it begins."
                    }))
                    .child(
                        Button::new("leave-lines")
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Xs)
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tracks.by_ear = None;
                                this.scroll = ScrollHandle::new();
                                cx.notify();
                            })),
                    ),
            )
            .child(self.scrolls(rows))
            .into_any_element()
    }

    /// How all subtitles look. The picture shows it at once.
    fn look_part(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = tastes::look(self, cx).into_iter();
        let part = section("Look");
        part.children(settings.map(|one| field(one.name, one.control)))
            .into_any_element()
    }

    /// The languages to choose by themselves, in every film.
    pub(super) fn wanted_languages(&self, subtitles: bool, cx: &mut Context<Self>) -> AnyElement {
        let settings = tastes::languages(self, subtitles, cx).into_iter();
        section("Default languages")
            .children(settings.map(|one| field(one.name, one.control)))
            .child(note("A choice made above is kept for the whole series.").px_0())
            .into_any_element()
    }

    /// Hands mpv the look, clear of the bar while that shows.
    pub(super) fn look(&self) {
        let tastes = &self.tracks.tastes;
        if let Some(player) = &self.player {
            player.set_look(&Look {
                size: f64::from(tastes.size) / 100.0,
                up: f64::from(tastes.up).max(self.lifted),
                text: tastes.text.clone(),
                outline: tastes.outline.clone(),
                behind: tastes.behind.clone(),
                bold: tastes.bold,
                over_theirs: tastes.over_theirs,
            });
        }
    }

    /// Asks where the subtitles that show are to be kept, and puts them there.
    fn save_file(&mut self, cx: &mut Context<Self>) {
        let Some(from) = self.file_shown().map(Path::to_path_buf) else {
            return;
        };
        // Beside the film it would be called like that: `Film.2020.eng.srt`.
        let film = self.asked.keep.filename.as_deref().map(Path::new);
        let film = film.and_then(Path::file_stem).map_or_else(
            || self.asked.name.replace(['/', '\\', ':'], " "),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let lang = self.shown().map(|shown| shown.lang).unwrap_or_default();
        let kind = from.extension().unwrap_or_default().to_string_lossy();
        let name = [&*film, &*lang, &*kind]
            .into_iter()
            .filter(|part| !part.is_empty());
        let name = name.collect::<Vec<_>>().join(".");
        let folder = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let asked = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(to))) = asked.await else {
                return;
            };
            let copies = cx.background_spawn(async move { std::fs::copy(&from, &to) });
            let kept = copies.await;
            let _ = this.update(cx, |this, cx| {
                let says = match kept {
                    Ok(_) => "Subtitles saved".to_owned(),
                    Err(error) => format!("They can't be saved there: {error}"),
                };
                this.tell(says, Icon::path("subtitles.svg"), 0.0, cx);
            });
        })
        .detach();
    }

    fn ask_for_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Show these subtitles".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = asked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.open_file(path, cx));
            }
        })
        .detach();
    }
}

/// As high as a line in the list to match by ear.
const LINE: f32 = 48.0;

fn warm(cx: &gpui::App) -> gpui::Hsla {
    cx.theme().tokens.destructive.color(1.0)
}

pub(super) fn note(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .px(px(8.0))
        .py(px(6.0))
        .text(TextSize::Sm)
        .text_color(quiet())
        .child(text.into())
}

pub(super) fn section(name: &'static str) -> gpui::Div {
    div()
        .mt(px(14.0))
        .px(px(8.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .text(TextSize::Sm)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(quiet())
                .child(name),
        )
}

pub(super) fn field(name: impl Into<SharedString>, control: impl IntoElement) -> gpui::Div {
    div()
        .min_h(px(32.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(div().min_w_0().child(name.into()))
        .child(control)
}

/// One to choose of several, with a tick on the one that is.
pub(super) fn pick_row(
    id: SharedString,
    chosen: bool,
    name: String,
    details: Option<String>,
    tag: Option<AnyElement>,
    cx: &mut Context<Watch>,
    pick: impl Fn(&mut Watch, &mut Context<Watch>) + 'static,
) -> AnyElement {
    let t = cx.theme().tokens;
    div()
        .id(id)
        .pressable(name.clone(), cx)
        .min_h(px(40.0))
        .px(px(8.0))
        .py(px(6.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(round(cx))
        .when(chosen, |row| row.bg(t.primary.color(0.15)))
        .hover(|s| s.bg(t.tint.color(0.07)))
        .child(
            div()
                .flex_none()
                .size(px(16.0))
                .children(chosen.then(|| Icon::new(IconName::CheckMicro).size(px(16.0)))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .when(chosen, |name| name.font_weight(FontWeight::MEDIUM))
                        .child(name),
                )
                .children(details.map(|details| {
                    div()
                        .truncate()
                        .text(TextSize::Xs)
                        .text_color(quiet())
                        .child(details)
                })),
        )
        .children(tag)
        .on_click(cx.listener(move |this, _, _, cx| pick(this, cx)))
        .into_any_element()
}

fn variant_row(
    variant: &Variant,
    which: usize,
    chosen: bool,
    fetching: bool,
    cx: &mut Context<Watch>,
) -> AnyElement {
    let own = matches!(variant.key, Key::InFile(_));
    let name = match (variant.title.is_empty(), own) {
        (false, _) => variant.title.clone(),
        (true, true) => "In the film's file".into(),
        (true, false) => format!("{} {which}", variant.from),
    };
    let source = if own {
        "In the film's file".to_owned()
    } else {
        variant.from.clone()
    };
    let mut details = vec![];
    if !name.starts_with(&source) {
        details.push(source);
    }
    details.push(variant.kind.clone());
    if variant.forced {
        details.push("Foreign parts only".into());
    }
    if variant.sdh {
        details.push("For the hard of hearing".into());
    }
    details.retain(|part| !part.is_empty());
    let tag = if fetching {
        Some(
            Spinner::new()
                .size(px(14.0))
                .color(white())
                .into_any_element(),
        )
    } else {
        variant.fits.map(|_| {
            Badge::new()
                .variant(BadgeVariant::Secondary)
                .child("Fits this file")
                .into_any_element()
        })
    };
    let key = variant.key.clone();
    let row = pick_row(
        SharedString::from(format!("variant {:?}", variant.key)),
        chosen,
        name,
        (!details.is_empty()).then(|| details.join(" · ")),
        tag,
        cx,
        move |this, cx| this.pick(Some(key.clone()), cx),
    );
    div().pl(px(24.0)).child(row).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_open_ends_over_the_subtitles() {
        let clear = |up, high| Clear { up, high }.over(1000.0, 130.0);
        // Over the bar, which is over where they'd be.
        assert_eq!(clear(0.05, 0.16), 290.0);
        // Moved up by hand.
        assert_eq!(clear(0.2, 0.16), 360.0);
        // Never so far that nothing's left of it, nor under the bar.
        assert_eq!(clear(0.6, 0.3), 450.0);
        assert_eq!(Clear { up: 0.0, high: 0.2 }.over(200.0, 130.0), 130.0);
    }
}
