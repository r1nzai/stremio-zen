//! The bar under the picture.

use gpui::{Context, IntoElement, SharedString, Window, div, prelude::*, px, white};
use player::{LOUDEST, Phase};
use subtitles::language;
use zen::{Button, ButtonSize, ButtonVariant, Icon, IconName, PlayerBar, SeekBar, Slider, Tooltip};

use super::{Watch, side::Side, tracks::sound_in_short};
use crate::{frame::hint, look::ink};

impl Watch {
    pub(super) fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.state;
        let step = self.playback.step;
        // Narrower, the seek bar keeps its room and the rest gives way: words first, then what
        // the arrows and the wheel do too.
        let width = window.viewport_size().width;
        let wide = width >= px(1160.0);
        let playing = state.phase == Phase::Showing && !state.paused;
        let silent = state.muted || state.volume == 0.0;
        let duration = state.duration.unwrap_or(0.0);
        PlayerBar::new("controls")
            .aria_label("Playing")
            .gap(px(8.0))
            .children(
                self.episode_button(false, ButtonSize::Icon, cx)
                    .map(|button| hint("previous-episode", "Previous episode (P)", button)),
            )
            .child({
                let (says, icon) = if playing {
                    ("Pause (Space)", IconName::Pause)
                } else {
                    ("Play (Space)", IconName::Play)
                };
                button("pause", says, Icon::new(icon), cx, |this, _, cx| {
                    this.pause(cx)
                })
            })
            .children(
                self.episode_button(true, ButtonSize::Icon, cx)
                    .map(|button| hint("next-episode", "Next episode (N)", button)),
            )
            .when(width >= px(1000.0), |bar| {
                bar.child(button(
                    "behind",
                    format!("{step} seconds back (←)"),
                    Icon::new(IconName::Backward),
                    cx,
                    |this, _, cx| this.seek(-f64::from(this.playback.step), cx),
                ))
                .child(button(
                    "ahead",
                    format!("{step} seconds on (→)"),
                    Icon::new(IconName::Forward),
                    cx,
                    |this, _, cx| this.seek(f64::from(this.playback.step), cx),
                ))
            })
            .child(
                SeekBar::new("seek", state.time, duration, {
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
                .disabled(duration == 0.0)
                .flex_1()
                .mx(px(8.0)),
            )
            .child({
                let (says, icon) = if silent {
                    ("Sound on (M)", IconName::SpeakerXMark)
                } else {
                    ("Mute (M)", IconName::SpeakerWave)
                };
                button("mute", says, Icon::new(icon), cx, |this, _, cx| {
                    this.mute(cx)
                })
            })
            .when(width >= px(860.0), |bar| {
                bar.child(
                    div()
                        .relative()
                        .w(px(if width >= px(1300.0) { 144.0 } else { 104.0 }))
                        .flex_none()
                        // As loud as the film is by itself.
                        .child(
                            div()
                                .absolute()
                                .left_1_2()
                                .top_0()
                                .bottom_0()
                                .flex()
                                .items_center()
                                .child(
                                    div()
                                        .w(px(2.0))
                                        .h(px(12.0))
                                        .ml(px(-1.0))
                                        .rounded_full()
                                        .bg(white().opacity(0.45)),
                                ),
                        )
                        .child(
                            Slider::new("volume")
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
                                }),
                        ),
                )
            })
            .child({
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
