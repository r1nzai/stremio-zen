//! The bar over the foot of the picture: a pane of Zen's glass, with where it is along the top.

use gpui::{
    Bounds, Context, Div, IntoElement, Pixels, Role, SharedString, Window, black, div, point,
    prelude::*, px, size, white,
};
use player::{LOUDEST, Phase};
use subtitles::language;
use zen::{Button, ButtonSize, ButtonVariant, Card, Icon, IconName, SeekBar, Slider, Tooltip};

use super::{BAR, Watch, glass::Is, light::Lit, side::Side, tracks::sound_in_short};
use crate::{
    frame::hint,
    look::{ink, round_card, tint},
};

/// Between it and the window's edges.
pub(super) const ROUND_IT: f32 = 20.0;
/// Wider, the eye would have far to go from one end of it to the other.
const WIDEST: f32 = 1240.0;

fn bar_width(window: &Window) -> Pixels {
    let room = window.viewport_size().width - px(2.0 * ROUND_IT);
    room.min(px(WIDEST))
}

/// Where it is, and the edge under it.
pub(super) fn bar_place(window: &Window) -> Bounds<Pixels> {
    let view = window.viewport_size();
    let wide = bar_width(window);
    Bounds::new(
        point((view.width - wide) / 2.0, view.height - px(BAR)),
        size(wide, px(BAR)),
    )
}

impl Watch {
    pub(super) fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.state;
        let step = self.playback.step;
        // Narrower, words give way first, and then what the wheel does too.
        let width = window.viewport_size().width;
        let wide = width >= px(1160.0);
        let playing = state.phase == Phase::Showing && !state.paused;
        let duration = state.duration.unwrap_or(0.0);
        let transport = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(
                self.episode_button(false, ButtonSize::Icon, cx)
                    .map(|button| hint("previous-episode", "Previous episode (P)", button)),
            )
            .child(button(
                "behind",
                format!("{step} seconds back (←)"),
                Icon::new(IconName::Backward),
                cx,
                |this, _, cx| this.seek(-f64::from(this.playback.step), cx),
            ))
            .child({
                let (says, icon) = if playing {
                    ("Pause (Space)", IconName::Pause)
                } else {
                    ("Play (Space)", IconName::Play)
                };
                let button = Button::new("pause")
                    .size(ButtonSize::IconLg)
                    .focusable(false)
                    .label(says)
                    .child(Icon::new(icon).size(px(24.0)))
                    .on_click(cx.listener(|this, _, _, cx| this.pause(cx)));
                let button = hint("pause", says, button);
                div()
                    .relative()
                    .child(self.gives_light(Lit::Play))
                    .child(button)
            })
            .child(button(
                "ahead",
                format!("{step} seconds on (→)"),
                Icon::new(IconName::Forward),
                cx,
                |this, _, cx| this.seek(f64::from(this.playback.step), cx),
            ))
            .children(
                self.episode_button(true, ButtonSize::Icon, cx)
                    .map(|button| hint("next-episode", "Next episode (N)", button)),
            );
        let seek = SeekBar::new("seek", state.time, duration, {
            let this = cx.weak_entity();
            move |to, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.seek_to(to, cx);
                });
            }
        })
        .buffered(state.buffered)
        .playing(playing && !state.buffering)
        .playback_rate(state.speed)
        .disabled(duration == 0.0);
        let side = || div().flex_1().min_w_0().flex().items_center().gap(px(4.0));
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                side()
                    .child(self.mute_button(cx))
                    .when(width >= px(860.0), |side| side.child(self.loudness(cx))),
            )
            .child(transport)
            .child(self.chooses(side().justify_end(), wide, window, cx));
        Card::new()
            .id("controls")
            .element(|card| card.occlude().role(Role::Region).aria_label("Playing"))
            .relative()
            .w(bar_width(window))
            .flex()
            .flex_col()
            .gap(px(10.0))
            // Zen's glass is made for a page: over a film it's clearer, or darker if there's nothing
            // soft behind it.
            .map(|card| match state.has_glass {
                true => card.border_0().bg(tint()),
                false => card.bg(black().opacity(0.8)),
            })
            .child(self.pane(round_card(cx), Is::TheBar))
            .child(self.light(cx))
            .child(
                div()
                    .relative()
                    .child(self.gives_light(Lit::Timeline))
                    .child(seek),
            )
            .child(row)
    }

    fn mute_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.state;
        let (says, icon) = if state.muted || state.volume == 0.0 {
            ("Sound on (M)", IconName::SpeakerXMark)
        } else {
            ("Mute (M)", IconName::SpeakerWave)
        };
        button("mute", says, Icon::new(icon), cx, |this, _, cx| {
            this.mute(cx)
        })
    }

    fn loudness(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.state;
        // As loud as the film is by itself. Below the track, which grows when it's pointed at.
        let mark = div()
            .absolute()
            .left_1_2()
            .bottom_0()
            .w(px(2.0))
            .h(px(4.0))
            .ml(px(-1.0))
            .rounded_full()
            .bg(white().opacity(0.6));
        let slider = Slider::new("volume")
            .label("Volume")
            .range(0.0, LOUDEST)
            .value(if state.muted { 0.0 } else { state.volume })
            .value_text(|volume| format!("{volume:.0}%"))
            .on_change({
                let this = cx.weak_entity();
                move |to, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.volume_to(settled(to), cx);
                    });
                }
            });
        div()
            .relative()
            .w(px(112.0))
            .flex_none()
            .child(self.gives_light(Lit::Volume))
            .child(mark)
            .child(slider)
    }

    /// What's chosen, and where the rest is.
    fn chooses(&self, side: Div, wide: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        side.child({
            let playing = self.sounds().find(|track| track.selected);
            let name = playing.map_or("No sound".into(), sound_in_short);
            let icon = Icon::new(IconName::MusicalNote);
            self.named("sound", "Sound (A)", icon, name, wide, cx, || Side::Sound)
        })
        .child({
            let name = match (self.shown(), &self.tracks.fetching) {
                (_, Some(_)) => "Fetching".into(),
                (Some(shown), _) => language::name(&shown.lang),
                _ => "Off".into(),
            };
            let icon = Icon::path("subtitles.svg");
            self.named("subtitles", "Subtitles (S)", icon, name, wide, cx, || {
                Side::Subtitles
            })
        })
        .children(self.has_episodes().then(|| {
            button(
                "episodes",
                "Episodes (E)",
                Icon::new(IconName::QueueList),
                cx,
                |this, _, cx| this.toggle_episodes(cx),
            )
        }))
        .child(button(
            "playback",
            "Speed, picture and details (D)",
            Icon::new(IconName::Settings),
            cx,
            |this, _, cx| this.toggle_side(Side::Playback, cx),
        ))
        .child(button(
            "outside",
            "Picture in picture (W)",
            Icon::path("outside.svg"),
            cx,
            |this, _, cx| this.go_outside(cx),
        ))
        .child({
            let (says, icon) = if window.is_fullscreen() {
                ("Leave fullscreen (F)", "windowed.svg")
            } else {
                ("Fullscreen (F)", "fullscreen.svg")
            };
            button("fullscreen", says, Icon::path(icon), cx, |_, window, _| {
                window.toggle_fullscreen();
            })
        })
    }
}

impl Watch {
    /// A button that says what's chosen.
    #[expect(clippy::too_many_arguments, reason = "each is one of its parts")]
    fn named(
        &self,
        id: &'static str,
        says: &'static str,
        icon: Icon,
        name: String,
        wide: bool,
        cx: &mut Context<Self>,
        opens: fn() -> Side,
    ) -> Tooltip {
        let button = Button::new(id)
            .variant(ButtonVariant::Ghost)
            .color(ink())
            .size(if wide {
                ButtonSize::Default
            } else {
                ButtonSize::Icon
            })
            .focusable(false)
            .label(format!("{says}: {name}"))
            .child(icon.size(px(22.0)))
            .when(wide, |button| {
                button.child(div().max_w(px(140.0)).truncate().child(name))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_side(opens(), cx)));
        hint(id, says, button)
    }
}

/// One of the bar's buttons, which say what they do when pointed at.
fn button(
    id: &'static str,
    says: impl Into<SharedString>,
    icon: Icon,
    cx: &mut Context<Watch>,
    does: impl Fn(&mut Watch, &mut Window, &mut Context<Watch>) + 'static,
) -> Tooltip {
    let says = says.into();
    let button = Button::new(id)
        .variant(ButtonVariant::Ghost)
        .color(ink())
        .size(ButtonSize::Icon)
        .focusable(false)
        .label(says.clone())
        .child(icon.size(px(22.0)))
        .on_click(cx.listener(move |this, _, window, cx| does(this, window, cx)));
    hint(id, says, button)
}

/// The slider holds on to 100 a little, so that it's easy to let go there.
fn settled(volume: f64) -> f64 {
    if (volume - 100.0).abs() < 4.0 {
        100.0
    } else {
        volume.round()
    }
}
