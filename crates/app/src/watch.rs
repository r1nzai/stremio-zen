//! Watching: the picture, and the controls over it.
//!
//! On Windows the picture is in a window of its own right under this one, which is see-through
//! while something plays (see `player::window`). Elsewhere, where this is only developed, mpv
//! opens its own.

use std::time::{Duration, Instant};

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, KeyDownEvent, Render,
    Task, Window, WindowBackgroundAppearance, WindowControlArea, black, div, linear_color_stop,
    linear_gradient, prelude::*, px, white,
};
use player::{Library, Media, Options, Phase, Player, State, Track, TrackKind};
use url::Url;
use zen::{
    Button, ButtonSize, ButtonVariant, Icon, IconName, Menu, MenuEntry, MenuRadioGroup, PlayerBar,
    SeekBar, Slider, Spinner, TextSize, ZenTextExt,
};

use crate::{
    art::Art,
    card::{look, picture},
    frame::{TOP, icon_button, window_buttons},
};

/// The controls go this long after the pointer stops.
const LINGER: Duration = Duration::from_millis(2500);
/// How often a changing time is worth drawing: the seek bar moves by itself in between.
const EACH: Duration = Duration::from_millis(200);
/// Waiting shorter than this isn't worth a spinner.
const PATIENCE: Duration = Duration::from_millis(400);
/// As tall as `PlayerBar` is with buttons in it.
const BAR: f32 = 65.0;
const STEP: f64 = 10.0;
const FADE: Duration = Duration::from_millis(180);

/// Nothing is watched any more, and mpv has let go of its window.
pub struct Closed;

pub struct WatchError(pub String);

pub struct Playing {
    player: Player,
    #[cfg(windows)]
    under: player::window::VideoWindow,
    changes: futures::channel::mpsc::UnboundedReceiver<()>,
}

pub struct Watch {
    /// None once it's closing.
    player: Option<Player>,
    #[cfg(windows)]
    under: Option<player::window::VideoWindow>,
    state: State,
    name: String,
    about: String,
    backdrop: Option<Url>,
    art: Entity<Art>,
    focus: FocusHandle,
    controls: bool,
    menu_open: bool,
    hide: Option<Task<()>>,
    waiting_since: Option<Instant>,
    first_picture: Option<u64>,
    was_fullscreen: bool,
    _changes: Task<()>,
}

impl EventEmitter<Closed> for Watch {}

impl Watch {
    /// Starts mpv on `media`. Apart from [`Watch::new`], so that what goes wrong can be told.
    pub fn start(media: &Media, window: &Window) -> Result<Playing, WatchError> {
        let library = Library::load().map_err(|missing| {
            tracing::warn!("{missing}; looked in {:?}", missing.looked_in);
            WatchError(format!(
                "{missing}. It comes with the official Stremio app; or put it beside this one."
            ))
        })?;
        #[cfg(windows)]
        let under = player::window::VideoWindow::under(handle(window)?)
            .map_err(|error| WatchError(format!("Its window didn't open: {error}")))?;
        #[cfg(windows)]
        let within = Some(under.handle());
        #[cfg(not(windows))]
        let within = {
            let _ = window;
            None
        };
        let (changed, changes) = unbounded();
        let options = Options {
            window: within,
            extra: extra_options(),
        };
        let player = Player::new(&library, options, move || {
            let _ = changed.unbounded_send(());
        })
        .map_err(|failure| WatchError(failure.reason()))?;
        player.load(media);
        Ok(Playing {
            player,
            #[cfg(windows)]
            under,
            changes,
        })
    }

    pub fn new(
        playing: Playing,
        name: String,
        about: String,
        backdrop: Option<Url>,
        art: Entity<Art>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window.set_background_appearance(WindowBackgroundAppearance::Transparent);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.on_release(|this, _| {
            // The app is going, and mpv mustn't hold it up. Windows takes the rest.
            if let Some(player) = this.player.take() {
                std::thread::spawn(move || drop(player));
            }
            #[cfg(windows)]
            std::mem::forget(this.under.take());
        })
        .detach();
        let Playing {
            player,
            #[cfg(windows)]
            under,
            mut changes,
        } = playing;
        let listen = cx.spawn(async move |this, cx| {
            while changes.next().await.is_some() {
                while changes.try_recv().is_ok() {}
                if this.update(cx, |this, cx| this.changed(cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(EACH).await;
            }
        });
        Self {
            state: player.state(),
            player: Some(player),
            #[cfg(windows)]
            under: Some(under),
            name,
            about,
            backdrop,
            art,
            focus,
            controls: true,
            menu_open: false,
            hide: None,
            waiting_since: Some(Instant::now()),
            first_picture: None,
            was_fullscreen: window.is_fullscreen(),
            _changes: listen,
        }
    }

    /// From asking for it to its first picture, in milliseconds.
    pub fn started_in(&self) -> Option<u64> {
        self.first_picture
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let Some(player) = &self.player else {
            return;
        };
        let state = player.state();
        if state == self.state {
            return;
        }
        let waits = state.phase == Phase::Loading || state.buffering;
        if !waits {
            self.waiting_since = None;
        } else if self.waiting_since.is_none() {
            self.waiting_since = Some(Instant::now());
        }
        if self.state.phase == Phase::Loading && state.phase == Phase::Showing {
            self.first_picture = state.first_frame_ms;
            tracing::info!(
                "showing after {:?} ms, {:?}, decoded by {}",
                state.first_frame_ms,
                state.size,
                state.hardware.as_deref().unwrap_or("software"),
            );
            self.linger(cx);
        }
        self.state = state;
        cx.notify();
    }

    /// Changes something and shows it at once, without waiting to hear it back.
    fn with(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&Player, &mut State)) {
        if let Some(player) = &self.player {
            act(player, &mut self.state);
        }
        self.wake(cx);
    }

    /// Shows the controls, and has them go again.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if !self.controls {
            self.controls = true;
            #[cfg(windows)]
            if let Some(under) = &self.under {
                under.hide_pointer(false);
            }
        }
        self.linger(cx);
        cx.notify();
    }

    fn linger(&mut self, cx: &mut Context<Self>) {
        self.hide = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LINGER).await;
            let _ = this.update(cx, |this, cx| {
                let still = this.state.phase == Phase::Showing && !this.state.paused;
                if still && !this.menu_open {
                    this.controls = false;
                    #[cfg(windows)]
                    if let Some(under) = &this.under {
                        under.hide_pointer(true);
                    }
                    cx.notify();
                }
            });
        }));
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            if state.phase == Phase::Ended {
                player.seek_to(0.0);
                player.set_paused(false);
            } else {
                state.paused = !state.paused;
                player.set_paused(state.paused);
            }
        });
    }

    fn seek(&mut self, by: f64, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            player.seek_by(by);
            state.time = (state.time + by).max(0.0);
        });
    }

    fn volume(&mut self, to: f64, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            state.volume = to.clamp(0.0, 100.0);
            player.set_volume(state.volume);
            if state.muted {
                state.muted = false;
                player.set_muted(false);
            }
        });
    }

    fn mute(&mut self, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            state.muted = !state.muted;
            player.set_muted(state.muted);
        });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(player) = self.player.take() else {
            return;
        };
        if window.is_fullscreen() && !self.was_fullscreen {
            window.toggle_fullscreen();
        }
        cx.notify();
        // mpv ends on another thread: it waits for its own window, whose parent is this thread's.
        let ended = cx.background_spawn(async move { drop(player) });
        cx.spawn_in(window, async move |this, cx| {
            ended.await;
            let _ = this.update_in(cx, |this, _, cx| {
                #[cfg(windows)]
                drop(this.under.take());
                #[cfg(not(windows))]
                let _ = this;
                cx.emit(Closed);
            });
        })
        .detach();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // An open menu has the keys to itself.
        if self.menu_open || event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "space" | "k" => self.pause(cx),
            "left" | "j" => self.seek(-STEP, cx),
            "right" | "l" => self.seek(STEP, cx),
            "up" => self.volume(self.state.volume + 5.0, cx),
            "down" => self.volume(self.state.volume - 5.0, cx),
            "m" => self.mute(cx),
            "f" | "f11" => window.toggle_fullscreen(),
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            "escape" | "backspace" => self.close(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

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

    fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let state = &self.state;
        let button = |id: &'static str, label: &'static str, icon: Icon| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Icon)
                .focusable(false)
                .label(label)
                .child(icon.size(px(22.0)))
        };
        let playing = state.phase == Phase::Showing && !state.paused;
        let silent = state.muted || state.volume == 0.0;
        let duration = state.duration.unwrap_or(0.0);
        PlayerBar::new("controls")
            .aria_label("Playing")
            .gap(px(8.0))
            .child(
                button(
                    "pause",
                    if playing { "Pause" } else { "Play" },
                    Icon::new(if playing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    }),
                )
                .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
            )
            .child(
                button("behind", "10 seconds back", Icon::new(IconName::Backward))
                    .on_click(cx.listener(|this, _, _, cx| this.seek(-STEP, cx))),
            )
            .child(
                button("ahead", "10 seconds on", Icon::new(IconName::Forward))
                    .on_click(cx.listener(|this, _, _, cx| this.seek(STEP, cx))),
            )
            .child(
                SeekBar::new("seek", state.time, duration, {
                    let this = cx.weak_entity();
                    move |to, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.with(cx, |player, state| {
                                player.seek_to(to);
                                state.time = to;
                            });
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
            .child(
                button(
                    "mute",
                    if silent { "Sound on" } else { "Mute" },
                    Icon::new(if silent {
                        IconName::SpeakerXMark
                    } else {
                        IconName::SpeakerWave
                    }),
                )
                .on_click(cx.listener(|this, _, _, cx| this.mute(cx))),
            )
            .child(
                div().w(px(96.0)).flex_none().child(
                    Slider::new("volume")
                        .label("Volume")
                        .range(0.0, 100.0)
                        .value(if state.muted { 0.0 } else { state.volume })
                        .on_change({
                            let this = cx.weak_entity();
                            move |to, _, cx| {
                                let _ = this.update(cx, |this, cx| this.volume(to, cx));
                            }
                        }),
                ),
            )
            .children(self.tracks(TrackKind::Audio, cx))
            .children(self.tracks(TrackKind::Subtitle, cx))
            .child(
                button(
                    "fullscreen",
                    "Fullscreen",
                    if window.is_fullscreen() {
                        Icon::path("windowed.svg")
                    } else {
                        Icon::path("fullscreen.svg")
                    },
                )
                .on_click(|_, window, _| window.toggle_fullscreen()),
            )
    }
}

impl Render for Watch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = window.viewport_size();
        let state = &self.state;
        // Until there's a picture, the title's own; once there is, nothing in front of it.
        let covered = self.player.is_none() || matches!(state.phase, Phase::Idle | Phase::Loading);
        let failed = match &state.phase {
            Phase::Failed(failure) => Some(failure.reason()),
            _ => None,
        };
        let still = (covered || failed.is_some())
            .then_some(self.backdrop.as_ref())
            .flatten()
            .map(|link| look(&self.art, link, view, window, cx))
            .and_then(|look| picture(look, view, 0.0));
        let waits = self.waiting_since.is_some_and(|since| {
            let long = since.elapsed() > PATIENCE;
            if !long {
                window.request_animation_frame();
            }
            long
        }) && self.player.is_some()
            && failed.is_none();
        let controls = self.controls || covered || failed.is_some();
        let seen = if controls { 1.0 } else { 0.0 };
        let top = div()
            .id("above")
            // What's under a bar isn't pressed with it.
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOP * 2.0))
            .flex()
            .items_start()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(black().opacity(0.72), 0.0),
                linear_color_stop(black().opacity(0.0), 1.0),
            ))
            .transition(FADE, zen::ease::out())
            .opacity(seen)
            .child(
                div()
                    .w_full()
                    .h(px(TOP))
                    .pl(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        icon_button("leave", "Back", Icon::new(IconName::ArrowLeft), cx)
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text(TextSize::Xs)
                                    .text_color(white().opacity(0.66))
                                    .child(self.about.clone()),
                            ),
                    )
                    .child(window_buttons(white(), window, cx)),
            );
        div()
            .id("watch")
            .relative()
            .size_full()
            .text_color(white())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|this, _, _, cx| this.wake(cx)))
            .when(covered || failed.is_some(), |whole| whole.bg(black()))
            .children(still.map(|still| {
                div()
                    .absolute()
                    .inset_0()
                    .child(still)
                    .child(div().absolute().inset_0().bg(black().opacity(0.55)))
            }))
            .child(
                div()
                    .id("picture")
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                        // The second click of two takes back what the first did.
                        this.pause(cx);
                        if event.click_count() == 2 {
                            window.toggle_fullscreen();
                        }
                    }))
                    .children(waits.then(|| Spinner::new().size(px(44.0)).color(white())))
                    .children(failed.map(|why| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(16.0))
                            .child(div().text(TextSize::Xl).child("This one doesn't play"))
                            .child(div().text_color(white().opacity(0.7)).child(why))
                            .child(Button::new("another").child("Choose another").on_click(
                                cx.listener(|this, _, window, cx| this.close(window, cx)),
                            ))
                    })),
            )
            .child(top)
            .when(
                !covered && !matches!(self.state.phase, Phase::Failed(_)),
                |whole| {
                    whole.child(
                        div()
                            .id("below")
                            .occlude()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(BAR))
                            .transition(FADE, zen::ease::out())
                            .opacity(seen)
                            .child(self.bar(window, cx)),
                    )
                },
            )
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

/// mpv options to try something out with: `STREMIO_ZEN_MPV_OPTIONS="hwdec=no vo=gpu"`.
fn extra_options() -> Vec<(String, String)> {
    std::env::var("STREMIO_ZEN_MPV_OPTIONS")
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|option| option.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

#[cfg(windows)]
fn handle(window: &Window) -> Result<isize, WatchError> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Ok(handle.hwnd.get()),
        _ => Err(WatchError("This window has no handle".into())),
    }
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
