//! The panel's other two tabs: the sound, and how it plays.

use gpui::{AnyElement, ClipboardItem, ClipboardKind, Context, IntoElement, div, prelude::*, px};
use player::Scale;
use zen::{
    Button, ButtonSize, ButtonVariant, Icon, IconName, Segmented, SegmentedItem, TextSize, Toggle,
    ZenTextExt, format_duration,
};

use crate::{keys, look::quiet};

use super::{
    Watch,
    side::{field, note, pick_row, section},
    tracks::{in_words, sound_details, sound_name},
};

/// The fastest and the slowest, as in the official app.
pub const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

impl Watch {
    pub(super) fn sound_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = vec![];
        let count = self.sounds().count();
        for track in self.sounds() {
            let id = track.id;
            rows.push(pick_row(
                format!("sound {id}").into(),
                track.selected,
                sound_name(track),
                Some(sound_details(track)).filter(|details| !details.is_empty()),
                None,
                cx,
                move |this, cx| this.pick_sound(id, cx),
            ));
        }
        let said = match count {
            0 => Some("This film has no sound."),
            1 => Some("It's the only one in this release. Another release may have more."),
            _ => None,
        };
        rows.extend(said.map(|said| note(said).into_any_element()));
        let delay = self.tracks.audio_delay;
        // The same button, so that whoever pressed it by a key still has it.
        let resets = match self.tracks.audio_was {
            _ if delay != 0.0 => Some(("Reset", None)),
            Some(was) => Some(("Undo", Some(was))),
            None => None,
        };
        let step = |id: &'static str, text: &'static str, by: f64, cx: &mut Context<Self>| {
            Button::new(id)
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .flex_1()
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.move_sound(this.tracks.audio_delay + by, cx);
                }))
        };
        rows.push(
            section("Timing")
                .child(
                    div()
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(if delay == 0.0 {
                            "On time".to_owned()
                        } else {
                            in_words(delay)
                        })
                        .children(resets.map(|(says, was)| {
                            Button::new("reset-sound")
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Xs)
                                .child(says)
                                .on_click(cx.listener(move |this, _, _, cx| match was {
                                    Some(was) => this.move_sound(was, cx),
                                    None => this.reset_sound(cx),
                                }))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .child(step("sound-earlier-more", "-0.25 s", -0.25, cx))
                        .child(step("sound-earlier", "-0.05 s", -0.05, cx))
                        .child(step("sound-later", "+0.05 s", 0.05, cx))
                        .child(step("sound-later-more", "+0.25 s", 0.25, cx)),
                )
                .into_any_element(),
        );
        rows.push(self.wanted_languages(false, cx));
        self.scrolls(rows)
    }

    pub(super) fn playback_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let speed = section("Speed").child(
            Segmented::new(
                "speed",
                SPEEDS[1..]
                    .iter()
                    .map(|speed| SegmentedItem::new(speed.to_string()).child(speed.to_string()))
                    .collect::<Vec<_>>(),
            )
            .aria_label("Speed")
            .value(Some(self.state.speed.to_string()))
            .fill(true)
            .on_change(move |to, _, cx| {
                if let Ok(to) = to.parse() {
                    let _ = this.update(cx, |this, cx| this.set_speed(to, cx));
                }
            }),
        );
        let this = cx.weak_entity();
        let scales = [
            ("fit", "Fit", Scale::Fit),
            ("fill", "Fill", Scale::Fill),
            ("stretch", "Stretch", Scale::Stretch),
        ];
        let now = scales.iter().find(|(.., scale)| *scale == self.scale);
        let picture = section("Picture").child(
            Segmented::new(
                "scale",
                scales
                    .iter()
                    .map(|(value, name, _)| SegmentedItem::new(*value).child(*name))
                    .collect::<Vec<_>>(),
            )
            .aria_label("Picture")
            .value(now.map(|(value, ..)| *value))
            .fill(true)
            .on_change(move |to, _, cx| {
                if let Some((.., scale)) = scales.iter().find(|(value, ..)| to == value) {
                    let _ = this.update(cx, |this, cx| this.set_scale(*scale, cx));
                }
            }),
        );
        let facts = self.facts();
        let copied = facts
            .iter()
            .map(|(name, value)| format!("{name}: {value}"))
            .collect::<Vec<_>>()
            .join("\n");
        let link = self.asked.media.url.clone();
        let info = section("Details")
            .children(facts.into_iter().map(|(name, value)| {
                div()
                    .flex()
                    .gap(px(12.0))
                    .text(TextSize::Sm)
                    .child(
                        div()
                            .flex_none()
                            .w(px(84.0))
                            .text_color(quiet())
                            .child(name),
                    )
                    .child(div().flex_1().min_w_0().tabular_nums().child(value))
            }))
            .child(
                div()
                    .pt(px(4.0))
                    .flex()
                    .gap(px(6.0))
                    .child(
                        Button::new("copy-facts")
                            .variant(ButtonVariant::Outline)
                            .size(ButtonSize::Sm)
                            .child("Copy details")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_clipboard(
                                    ClipboardKind::Standard,
                                    ClipboardItem::new_string(copied.clone()),
                                );
                                this.tell(
                                    "Copied".into(),
                                    Icon::new(IconName::CheckMicro),
                                    0.0,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("copy-link")
                            .variant(ButtonVariant::Outline)
                            .size(ButtonSize::Sm)
                            .child("Copy the video link")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_clipboard(
                                    ClipboardKind::Standard,
                                    ClipboardItem::new_string(link.clone()),
                                );
                                this.tell("Link copied".into(), Icon::path("link.svg"), 0.0, cx);
                            })),
                    ),
            );
        let mut parts = vec![speed.into_any_element(), picture.into_any_element()];
        if self.skips.premium {
            let this = cx.weak_entity();
            let name = "Skip intros without asking";
            let switch = Toggle::new("skips")
                .checked(self.ours.skips)
                .label(name)
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.ours.skips = on;
                        this.bridge.change_ours(|ours| ours.skips = on);
                        cx.notify();
                    });
                });
            let part = section("Intros and credits")
                .child(field(name, switch))
                .child(note("Recaps too. The next episode starts 10 s into the credits.").px_0());
            parts.push(part.into_any_element());
        }
        parts.push(info.into_any_element());
        parts.push(
            section("Keys")
                .gap(px(2.0))
                .children(
                    keys::PLAYER
                        .iter()
                        .flat_map(|(_, keys)| keys.iter())
                        .map(keys::line),
                )
                .into_any_element(),
        );
        self.scrolls(parts)
    }

    /// What's known of the file and how it plays, in the order it's looked for.
    fn facts(&self) -> Vec<(&'static str, String)> {
        let state = &self.state;
        let told = |name: &str| state.details.get(name).filter(|value| !value.is_empty());
        let number = |name: &str| told(name).and_then(|value| value.parse::<f64>().ok());
        let mbps = |name: &str| {
            number(name).map(|bits| match bits / 1e6 {
                rate if rate < 1.0 => format!("{:.0} kb/s", rate * 1000.0),
                rate => format!("{rate:.1} Mb/s"),
            })
        };
        let join = |parts: Vec<Option<String>>| {
            let parts: Vec<String> = parts.into_iter().flatten().collect();
            (!parts.is_empty()).then(|| parts.join(" · "))
        };
        let size = match (number("video-params/w"), number("video-params/h")) {
            (Some(width), Some(height)) => Some(format!("{width} × {height}")),
            _ => None,
        };
        let range = told("video-params/gamma").map(|gamma| match gamma.as_str() {
            "pq" => "HDR10".to_owned(),
            "hlg" => "HLG".to_owned(),
            _ => "SDR".to_owned(),
        });
        let frames = number("container-fps").map(|fps| {
            let text = format!("{fps:.3}");
            format!("{} fps", text.trim_end_matches('0').trim_end_matches('.'))
        });
        // `H.264 / AVC / MPEG-4 AVC (High)`
        let short = |name: &str| {
            let codec = told(name)?;
            let end = codec.find(" (").into_iter().chain(codec.find(" / ")).min();
            Some(codec[..end.unwrap_or(codec.len())].to_owned())
        };
        let decoder = match &state.hardware {
            Some(name) => format!("graphics card, {name}"),
            None => "processor".into(),
        };
        let drawer = told("current-vo").map(|name| {
            let how = told("current-gpu-context").map(|how| format!(" by {how}"));
            let glass = if state.has_glass { "" } else { ", no glass" };
            format!("{name}{}{glass}", how.unwrap_or_default())
        });
        let sound = self
            .sounds()
            .find(|track| track.selected)
            .map(sound_details);
        let file = self.asked.keep.filename.clone();
        let dropped = match state.dropped_frames {
            0 => "none".into(),
            count => count.to_string(),
        };
        let rate = number("cache-speed")
            .filter(|bytes| *bytes > 1e4)
            .map(|bytes| format!("{:.1} Mb/s now", bytes * 8.0 / 1e6));
        let ahead = (state.buffered - state.time).max(0.0);
        [
            ("File", file),
            (
                "Size",
                number("file-size").map(|bytes| match bytes / 1e9 {
                    size if size < 1.0 => format!("{:.0} MB", size * 1000.0),
                    size => format!("{size:.2} GB"),
                }),
            ),
            ("Picture", join(vec![size, range, frames])),
            (
                "Video",
                join(vec![short("video-codec"), mbps("video-bitrate")]),
            ),
            ("Decoded by", Some(decoder)),
            ("Drawn by", drawer),
            ("Sound", join(vec![sound, mbps("audio-bitrate")])),
            ("Dropped", Some(dropped)),
            ("Read ahead", join(vec![Some(format_duration(ahead)), rate])),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect()
    }
}
