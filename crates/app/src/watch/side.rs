//! What opens at the right, over the picture: the episodes, the subtitles, the sound and how it
//! plays. One at a time, and the picture plays on beside it.

use bridge::{Tastes, Timing};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, PathPromptOptions, ScrollHandle, SharedString,
    Window, div, prelude::*, px, white,
};
use player::Look;
use subtitles::language;
use zen::{
    ActiveTheme, Badge, BadgeVariant, Button, ButtonSize, ButtonVariant, Icon, IconName,
    PressableExt, ScrollArea, Segmented, SegmentedItem, Select, SelectItem, Slider, Spinner,
    TextSize, Toggle, ZenTextExt, format_duration,
};

use super::{
    BAR, Watch,
    episodes::Panel,
    tracks::{Fitting, Key, Variant, in_words},
};
use crate::frame::TOP;
use crate::look::{OnPicture, round, round_card};

/// With the space beside it.
pub const PANEL: f32 = 420.0;
/// Of one language, before the rest are asked for.
const FIRST: usize = 6;
/// Lines listed around the one that should be heard, in seconds each way.
const AROUND: f64 = 75.0;

pub enum Side {
    Episodes(Panel),
    Subtitles,
    Sound,
    Playback,
}

impl Side {
    fn tab(&self) -> &'static str {
        match self {
            Self::Episodes(_) => "episodes",
            Self::Subtitles => "subtitles",
            Self::Sound => "sound",
            Self::Playback => "playback",
        }
    }
}

const TEXTS: [(&str, &str); 4] = [
    ("White", "#FFFFFFFF"),
    ("Soft", "#D9D9D9FF"),
    ("Yellow", "#FFE066FF"),
    ("Green", "#9BE88FFF"),
];
const BEHIND: [(&str, &str); 3] = [
    ("Nothing", "#00000000"),
    ("Shade", "#00000099"),
    ("Black", "#000000FF"),
];

impl Watch {
    /// Opens it, or closes it when it's what is open.
    pub(super) fn toggle_side(&mut self, side: Side, cx: &mut Context<Self>) {
        let same = self
            .side
            .as_ref()
            .is_some_and(|open| open.tab() == side.tab());
        self.tracks.by_ear = None;
        self.side = (!same).then_some(side);
        let details = matches!(self.side, Some(Side::Playback));
        if let Some(player) = &self.player {
            player.tell_details(details);
        }
        self.scroll = ScrollHandle::new();
        self.wake(cx);
    }

    pub(super) fn close_side(&mut self, cx: &mut Context<Self>) {
        if self.side.take().is_some() {
            self.tracks.by_ear = None;
            if let Some(player) = &self.player {
                player.tell_details(false);
            }
            self.wake(cx);
        }
    }

    pub(super) fn side_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (head, body) = match self.side.as_ref()? {
            Side::Episodes(panel) => self.episodes_panel(panel, window, cx)?,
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
                .right(px(12.0))
                .bottom(px(BAR + 12.0))
                .w(px(PANEL - 12.0))
                .rounded(round_card(cx))
                .on_picture(cx)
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
                        .child(
                            Button::new("close-side")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::IconSm)
                                .label("Close")
                                .child(Icon::new(IconName::XMark).size(px(18.0)))
                                .on_click(cx.listener(|this, _, _, cx| this.close_side(cx))),
                        ),
                )
                .child(body)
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
                .child(
                    Button::new("open-file")
                        .variant(ButtonVariant::Outline)
                        .size(ButtonSize::Sm)
                        .child("Open a file")
                        .on_click(cx.listener(|this, _, window, cx| this.ask_for_file(window, cx))),
                )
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
                note("Asking your addons for more", cx)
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
                    cx,
                )
                .into_any_element(),
            );
        }
        if let Some(trouble) = &self.tracks.trouble {
            rows.push(
                note(trouble.clone(), cx)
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
                    .text_color(t.muted_foreground.color(1.0))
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
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_fitting();
                                    this.tracks.said = None;
                                    this.set_timing(Timing::default(), cx);
                                }))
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
                        .text_color(t.muted_foreground.color(1.0))
                        .child(Spinner::new().size(px(14.0)).color(white()))
                        .child(status)
                }))
                .children(self.tracks.said.as_ref().map(|said| {
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .text(TextSize::Sm)
                        .text_color(t.muted_foreground.color(1.0))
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
                            .text_color(t.muted_foreground.color(1.0))
                            .child(format_duration(at(cue.start).max(0.0))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text(TextSize::Sm)
                            .line_height(px(18.0))
                            .line_clamp(2)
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
        let tastes = &self.tracks.tastes;
        let slide = |id: &'static str,
                     name: &'static str,
                     value: u8,
                     range: (f64, f64),
                     set: fn(&mut Tastes, u8),
                     cx: &mut Context<Self>| {
            let this = cx.weak_entity();
            field(
                name,
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div().w(px(160.0)).child(
                            Slider::new(id)
                                .label(name)
                                .range(range.0, range.1)
                                .step(1.0)
                                .value(f64::from(value))
                                .on_change(move |to, _, cx| {
                                    let _ = this.update(cx, |this, cx| {
                                        this.taste(cx, |tastes| set(tastes, to as u8));
                                    });
                                }),
                        ),
                    )
                    .child(
                        div()
                            .w(px(40.0))
                            .text_right()
                            .text(TextSize::Sm)
                            .tabular_nums()
                            .child(format!("{value}%")),
                    ),
            )
        };
        let one_of = |id: &'static str,
                      name: &'static str,
                      all: &[(&'static str, &'static str)],
                      now: &str,
                      set: fn(&mut Tastes, String),
                      cx: &mut Context<Self>| {
            let this = cx.weak_entity();
            let now = all
                .iter()
                .find(|(_, colour)| colour.eq_ignore_ascii_case(now));
            field(
                name,
                Segmented::new(
                    id,
                    all.iter()
                        .map(|(name, colour)| SegmentedItem::new(*colour).child(*name))
                        .collect::<Vec<_>>(),
                )
                .aria_label(name)
                .value(now.map(|(_, colour)| *colour))
                .on_change(move |to, _, cx| {
                    let to = to.to_string();
                    let _ = this.update(cx, |this, cx| this.taste(cx, |tastes| set(tastes, to)));
                }),
            )
        };
        let part = section("Look", cx)
            .child(slide(
                "size",
                "Size",
                tastes.size,
                (50.0, 250.0),
                |t, to| t.size = to,
                cx,
            ))
            .child(slide(
                "height",
                "Height",
                tastes.up,
                (0.0, 90.0),
                |t, to| t.up = to,
                cx,
            ))
            .child(one_of(
                "colour",
                "Colour",
                &TEXTS,
                &tastes.text,
                |t, to| t.text = to,
                cx,
            ))
            .child(one_of(
                "behind",
                "Behind",
                &BEHIND,
                &tastes.behind,
                |t, to| t.behind = to,
                cx,
            ))
            .child(self.switch("bold", "Bold", tastes.bold, |t, on| t.bold = on, cx))
            .child(self.switch(
                "over-theirs",
                "Apply to styled subtitles too",
                tastes.over_theirs,
                |t, on| t.over_theirs = on,
                cx,
            ));
        part.into_any_element()
    }

    fn switch(
        &self,
        id: &'static str,
        name: &'static str,
        on: bool,
        set: fn(&mut Tastes, bool),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let this = cx.weak_entity();
        field(
            name,
            Toggle::new(id)
                .checked(on)
                .label(name)
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| this.taste(cx, |tastes| set(tastes, on)));
                }),
        )
    }

    /// The languages to choose by themselves, in every film.
    pub(super) fn wanted_languages(&self, subtitles: bool, cx: &mut Context<Self>) -> AnyElement {
        let tastes = &self.tracks.tastes;
        let now = if subtitles {
            &tastes.subtitles
        } else {
            &tastes.audio
        };
        let choose = |place: usize, cx: &mut Context<Self>| {
            let this = cx.weak_entity();
            let none = match (subtitles, place) {
                (false, 0) => "The film's own",
                _ => "None",
            };
            let value = now[place]
                .as_deref()
                .map(language::code)
                .unwrap_or_default();
            let names = language::all();
            let id = match (subtitles, place) {
                (true, 0) => "subtitles-first",
                (true, _) => "subtitles-second",
                (false, 0) => "sound-first",
                _ => "sound-second",
            };
            let list = Select::new(id)
                .value(Some(value))
                .item(SelectItem::new("", none))
                .items(
                    names
                        .into_iter()
                        .map(|(code, name)| SelectItem::new(code, name)),
                )
                .on_change(move |to: &SharedString, window, cx| {
                    let to = (!to.is_empty()).then(|| to.to_string());
                    let _ = this.update(cx, |this, cx| {
                        this.chosen(window, cx);
                        this.taste(cx, |tastes| {
                            let all = if subtitles {
                                &mut tastes.subtitles
                            } else {
                                &mut tastes.audio
                            };
                            all[place] = to;
                        });
                    });
                })
                .w(px(190.0));
            self.list(list, cx)
        };
        let part = section("Default languages", cx);
        let part = if subtitles {
            part.child(self.switch(
                "show-subtitles",
                "Turn on automatically",
                tastes.show_subtitles,
                |t, on| t.show_subtitles = on,
                cx,
            ))
        } else {
            part
        };
        part.child(field("First choice", choose(0, cx)))
            .child(field("Second choice", choose(1, cx)))
            .child(note("A choice made above is kept for the whole series.", cx).px_0())
            .into_any_element()
    }

    pub(super) fn taste(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Tastes)) {
        change(&mut self.tracks.tastes);
        self.bridge.set_tastes(self.tracks.tastes.clone());
        self.look();
        self.wake(cx);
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

pub(super) fn note(text: impl Into<SharedString>, cx: &gpui::App) -> gpui::Div {
    div()
        .px(px(8.0))
        .py(px(6.0))
        .text(TextSize::Sm)
        .text_color(cx.theme().tokens.muted_foreground.color(1.0))
        .child(text.into())
}

pub(super) fn section(name: &'static str, cx: &gpui::App) -> gpui::Div {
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
                .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                .child(name),
        )
}

pub(super) fn field(name: &'static str, control: impl IntoElement) -> gpui::Div {
    div()
        .min_h(px(32.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(div().min_w_0().child(name))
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
                        .text_color(t.muted_foreground.color(1.0))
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
