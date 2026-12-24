//! The bar under the picture.

use gpui::{Context, IntoElement, Window, div, prelude::*, px, white};
use player::{LOUDEST, Phase, Track, TrackKind};
use zen::{
    Button, ButtonSize, ButtonVariant, Icon, IconName, Menu, MenuEntry, MenuRadioGroup, PlayerBar,
    SeekBar, Slider, Tooltip,
};

use super::{STEP, Watch};
use crate::frame::hint;

impl Watch {
    /// The audio or subtitle tracks, as a menu.
    fn tracks(&self, kind: TrackKind, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let tracks: Vec<&Track> = self
            .state
            .tracks
            .iter()
            .filter(|track| track.kind == kind)
            .collect();
        let subtitles = kind == TrackKind::Subtitle;
        if tracks.is_empty() || tracks.len() == 1 && !subtitles {
            return None;
        }
        let chosen = tracks
            .iter()
            .find(|track| track.selected)
            .map_or_else(|| "off".to_owned(), |track| track.id.to_string());
        let mut list = MenuRadioGroup::new().value(chosen);
        if subtitles {
            list = list.item("off", "Off");
        }
        for track in tracks {
            list = list.item(track.id.to_string(), track_name(track));
        }
        let list = list.on_change(cx.listener(move |this, id: &gpui::SharedString, _, cx| {
            let id = id.parse().ok();
            this.with(cx, |player, state| {
                for track in state.tracks.iter_mut().filter(|track| track.kind == kind) {
                    track.selected = Some(track.id) == id;
                }
                if subtitles {
                    player.set_subtitle(id);
                } else {
                    player.set_audio(id);
                }
            });
        }));
        let (id, label, icon) = if subtitles {
            ("subtitles", "Subtitles", Icon::path("subtitles.svg"))
        } else {
            ("audio", "Audio", Icon::new(IconName::MusicalNote))
        };
        Some(
            Menu::new(id)
                .aria_label(label)
                .trigger(
                    Button::new((id, 1usize))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Icon)
                        .label(label)
                        .child(icon.size(px(22.0))),
                )
                .item(MenuEntry::from(list))
                .on_open_change({
                    let this = cx.weak_entity();
                    move |open, window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.menu_open = open;
                            if !open {
                                // Not to the menu's button: Space would open it again.
                                cx.defer_in(window, |this, window, cx| {
                                    this.focus.focus(window, cx);
                                });
                            }
                            this.wake(cx);
                        });
                    }
                }),
        )
    }

    pub(super) fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.state;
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
            .child(button(
                "behind",
                "10 seconds back (←)",
                Icon::new(IconName::Backward),
                cx,
                |this, _, cx| this.seek(-STEP, cx),
            ))
            .child(button(
                "ahead",
                "10 seconds on (→)",
                Icon::new(IconName::Forward),
                cx,
                |this, _, cx| this.seek(STEP, cx),
            ))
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
            .child(
                div()
                    .relative()
                    .w(px(144.0))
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
            .children(self.tracks(TrackKind::Audio, cx))
            .children(self.tracks(TrackKind::Subtitle, cx))
            .children(self.has_episodes().then(|| {
                button(
                    "episodes",
                    "Episodes (E)",
                    Icon::new(IconName::QueueList),
                    cx,
                    |this, _, cx| this.toggle_panel(cx),
                )
            }))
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

/// One of the bar's buttons, which say what they do when pointed at.
fn button(
    id: &'static str,
    says: &'static str,
    icon: Icon,
    cx: &mut Context<Watch>,
    does: impl Fn(&mut Watch, &mut Window, &mut Context<Watch>) + 'static,
) -> Tooltip {
    let button = Button::new(id)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Icon)
        .focusable(false)
        .label(says)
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

/// `English · Commentary · 5.1`, or its number when that's all there is.
fn track_name(track: &Track) -> String {
    let mut parts: Vec<String> = vec![];
    parts.extend(track.lang.as_deref().map(language));
    parts.extend(
        track
            .title
            .clone()
            .filter(|title| parts.first() != Some(title)),
    );
    parts.extend(track.channels.map(|channels| match channels {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        6 => "5.1".to_owned(),
        8 => "7.1".to_owned(),
        other => format!("{other} channels"),
    }));
    if track.forced {
        parts.push("Forced".into());
    }
    if parts.is_empty() {
        return format!("Track {}", track.id);
    }
    parts.join(" · ")
}

/// The commonest languages' names, by either of their codes.
fn language(code: &str) -> String {
    const NAMES: &[(&str, &str)] = &[
        ("en eng", "English"),
        ("hi hin", "Hindi"),
        ("ta tam", "Tamil"),
        ("te tel", "Telugu"),
        ("ml mal", "Malayalam"),
        ("kn kan", "Kannada"),
        ("bn ben", "Bengali"),
        ("mr mar", "Marathi"),
        ("pa pan", "Punjabi"),
        ("ja jpn", "Japanese"),
        ("ko kor", "Korean"),
        ("zh chi zho", "Chinese"),
        ("fr fre fra", "French"),
        ("de ger deu", "German"),
        ("es spa", "Spanish"),
        ("pt por", "Portuguese"),
        ("it ita", "Italian"),
        ("ru rus", "Russian"),
        ("ar ara", "Arabic"),
        ("tr tur", "Turkish"),
        ("pl pol", "Polish"),
        ("nl dut nld", "Dutch"),
        ("sv swe", "Swedish"),
        ("th tha", "Thai"),
        ("vi vie", "Vietnamese"),
        ("id ind", "Indonesian"),
        ("uk ukr", "Ukrainian"),
    ];
    let short = code.split('-').next().unwrap_or(code);
    NAMES
        .iter()
        .find(|(codes, _)| codes.split(' ').any(|known| known == short))
        .map_or_else(|| code.to_owned(), |(_, name)| (*name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_tracks_as_people_do() {
        let track = |json: &str| -> Track { serde_json::from_str(json).unwrap() };
        let named = |json| track_name(&track(json));
        assert_eq!(
            named(r#"{"id":1,"type":"audio","lang":"eng","demux-channel-count":6}"#),
            "English · 5.1"
        );
        assert_eq!(
            named(r#"{"id":2,"type":"sub","lang":"en-US","title":"SDH","forced":true}"#),
            "English · SDH · Forced"
        );
        assert_eq!(named(r#"{"id":3,"type":"sub"}"#), "Track 3");
    }
}
