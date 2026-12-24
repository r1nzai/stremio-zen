//! Watching: the picture, and the controls over it.
//!
//! On Windows the picture is in a window of its own right under this one, which is see-through
//! while something plays (see `player::window`). Elsewhere, where this is only developed, mpv
//! opens its own.
//!
//! Going back while something plays puts it in a corner of the pages, where it plays on (`mini`).

use std::time::{Duration, Instant};

use bridge::{Bridge, Moment, ToWatch, Watching};
use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, DispatchPhase, Entity, EventEmitter, FocusHandle,
    FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Role, Task, Window,
    WindowBackgroundAppearance, WindowControlArea, black, canvas, div, linear_color_stop,
    linear_gradient, prelude::*, px, white,
};
use player::{LOUDEST, Library, Media, Options, Phase, Player, State, Track, TrackKind};
use url::Url;
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, Icon, IconName, Menu, MenuEntry,
    MenuRadioGroup, PlayerBar, SeekBar, Slider, Spinner, TextSize, ZenTextExt,
};

use crate::{
    art::Art,
    card::{look, picture},
    frame::{TOP, icon_button, window_buttons},
    mini::{self, Mini, Place},
};

/// The controls go this long after the pointer stops.
const LINGER: Duration = Duration::from_millis(2500);
/// How often a changing time is worth drawing: the seek bar moves by itself in between.
const EACH: Duration = Duration::from_millis(200);
/// And in the corner, where it's a thin line and the whole page is drawn with it.
const EACH_SMALL: Duration = Duration::from_millis(1000);
/// Waiting shorter than this isn't worth a spinner.
const PATIENCE: Duration = Duration::from_millis(400);
/// As tall as `PlayerBar` is with buttons in it.
const BAR: f32 = 65.0;
const STEP: f64 = 10.0;
/// A seek that hasn't got there by now went somewhere else.
const LOST: Duration = Duration::from_secs(20);
/// What a key did is shown this long.
const TOLD: Duration = Duration::from_millis(1000);
const FADE: Duration = Duration::from_millis(180);

pub enum Happened {
    /// It went into its corner, and the pages show.
    Shrunk,
    /// It has the whole window again.
    Grown,
    /// Nothing is watched any more, and mpv has let go of its window.
    Closed,
}

/// What to watch, and what it's called.
#[derive(Clone)]
pub struct Asked {
    pub media: Media,
    /// The same for the library, where the position is kept.
    pub keep: ToWatch,
    pub name: String,
    pub about: String,
    pub backdrop: Option<Url>,
}

pub struct WatchError(pub String);

struct GoingTo {
    time: f64,
    asked: Instant,
}

/// Told on the picture, where it's looked for.
struct Did {
    text: String,
    icon: Icon,
    /// How far keys pressed one after another have gone in all.
    by: f64,
    _goes: Task<()>,
}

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
    asked: Asked,
    bridge: Bridge,
    /// Keeps the position. None once it's closing.
    kept: Option<Watching>,
    /// Small, in a corner of the pages. None when it has the window.
    mini: Option<Mini>,
    /// Where it was the last time it was small.
    place: Place,
    pointed_at: bool,
    mini_focus: FocusHandle,
    art: Entity<Art>,
    focus: FocusHandle,
    controls: bool,
    menu_open: bool,
    pointer: Option<Point<Pixels>>,
    /// The pointer is on a bar.
    on_controls: bool,
    /// One of its buttons is down.
    pressed: bool,
    /// The keyboard went to one of the controls.
    tabbed_to: bool,
    hide: Option<Task<()>>,
    waiting_since: Option<Instant>,
    first_picture: Option<u64>,
    /// Where a seek is going. Shown as if it were there, and the next one goes on from it.
    going_to: Option<GoingTo>,
    /// What a key just did, shown for a moment.
    did: Option<Did>,
    was_fullscreen: bool,
    _changes: Task<()>,
}

impl EventEmitter<Happened> for Watch {}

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
        asked: Asked,
        art: Entity<Art>,
        bridge: Bridge,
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
        let listen = cx.spawn_in(window, async move |this, cx| {
            while changes.next().await.is_some() {
                while changes.try_recv().is_ok() {}
                let went = this.update_in(cx, |this, window, cx| {
                    this.changed(window, cx);
                    if this.mini.is_some() {
                        EACH_SMALL
                    } else {
                        EACH
                    }
                });
                let Ok(rest) = went else {
                    return;
                };
                cx.background_executor().timer(rest).await;
            }
        });
        Self {
            state: player.state(),
            player: Some(player),
            #[cfg(windows)]
            under: Some(under),
            kept: Some(bridge.watching(asked.keep.clone())),
            bridge,
            asked,
            mini: None,
            place: Place::default(),
            pointed_at: false,
            mini_focus: cx.focus_handle(),
            art,
            focus,
            controls: true,
            menu_open: false,
            pointer: None,
            on_controls: false,
            pressed: false,
            tabbed_to: false,
            hide: None,
            waiting_since: Some(Instant::now()),
            first_picture: None,
            going_to: None,
            did: None,
            was_fullscreen: window.is_fullscreen(),
            _changes: listen,
        }
    }

    /// From asking for it to its first picture, in milliseconds.
    pub fn started_in(&self) -> Option<u64> {
        self.first_picture
    }

    /// The film or episode it's on, unless it's on its way out.
    pub fn video(&self) -> Option<&str> {
        self.player.as_ref()?;
        Some(&self.asked.keep.video)
    }

    pub fn time(&self) -> f64 {
        self.state.time
    }

    pub fn is_closing(&self) -> bool {
        self.player.is_none()
    }

    /// Whether the pages show, with this in a corner or on its way out of one.
    pub fn is_small(&self) -> bool {
        self.mini.is_some()
    }

    /// How much of the bottom of a page the small one covers.
    pub fn covers(&self, window: &Window) -> Pixels {
        self.mini.as_ref().map_or(px(0.0), |mini| {
            mini.place.covers(window.viewport_size(), self.aspect())
        })
    }

    /// Plays something else in the same place, with the same mpv.
    pub fn play_instead(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() {
            return;
        }
        // The one before is saved before this one begins.
        self.save();
        let Some(player) = &self.player else {
            return;
        };
        player.load(&asked.media);
        self.going_to = None;
        // A boost was for that one's sound. Another title mustn't start with it.
        if asked.keep.title != self.asked.keep.title && self.state.volume > 100.0 {
            player.set_volume(100.0);
        }
        self.state = player.state();
        self.kept = Some(self.bridge.watching(asked.keep.clone()));
        self.asked = asked;
        self.first_picture = None;
        self.waiting_since = Some(Instant::now());
        self.grow(window, cx);
    }

    /// What Back does. What's playing plays on in a corner; what isn't, goes.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() || self.mini.is_some() {
            return;
        }
        // mpv doesn't always call a seek to the very end the end.
        let over = |whole| self.state.time > whole - 1.0;
        if self.state.phase != Phase::Showing || self.state.duration.is_some_and(over) {
            return self.close(window, cx);
        }
        self.keep();
        self.leave_fullscreen(window);
        self.mini = Some(Mini::at(self.place));
        self.hide = None;
        self.pointed_at = false;
        self.show_pointer(true);
        cx.emit(Happened::Shrunk);
        cx.notify();
    }

    /// Gives it the whole window again.
    pub fn grow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() {
            return;
        }
        if let Some(mini) = self.mini.take() {
            self.place = mini.place;
            self.was_fullscreen = window.is_fullscreen();
        }
        self.controls = true;
        self.focus.focus(window, cx);
        self.linger(cx);
        cx.emit(Happened::Grown);
        cx.notify();
    }

    fn leave_fullscreen(&self, window: &Window) {
        if window.is_fullscreen() && !self.was_fullscreen {
            window.toggle_fullscreen();
        }
    }

    fn aspect(&self) -> f32 {
        match self.state.size {
            Some((width, height)) if width > 0 && height > 0 => width as f32 / height as f32,
            _ => 16.0 / 9.0,
        }
    }

    /// Where the pages mustn't be drawn, and puts the picture there.
    pub fn hole(&self, window: &Window) -> Option<Bounds<Pixels>> {
        self.player.as_ref()?;
        let at = self.mini.as_ref()?.now(self.aspect(), window);
        #[cfg(windows)]
        if let Some(under) = &self.under {
            let device =
                |length: Pixels| (f32::from(length) * window.scale_factor()).round() as i32;
            under.place(Some(player::window::Part {
                x: device(at.left()),
                y: device(at.top()),
                width: device(at.size.width),
                height: device(at.size.height),
            }));
        }
        Some(at)
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(player) = &self.player else {
            return;
        };
        let mut state = player.state();
        if let Some(going) = &self.going_to {
            let there = !state.seeking && (state.time - going.time).abs() < 1.5;
            if there || going.asked.elapsed() > LOST {
                self.going_to = None;
            } else {
                state.time = going.time;
            }
        }
        if state == self.state {
            return;
        }
        let waits = state.phase == Phase::Loading || state.buffering || state.seeking;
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
        let over = state.phase == Phase::Ended;
        self.state = state;
        self.keep();
        cx.notify();
        // Nobody left it in a corner to look at its last picture.
        if over && self.mini.is_some() {
            self.close(window, cx);
        }
    }

    /// Tells the library how far it is.
    fn keep(&mut self) {
        let Some(kept) = &mut self.kept else {
            return;
        };
        let state = &self.state;
        match state.phase {
            Phase::Idle | Phase::Loading => {}
            Phase::Showing | Phase::Ended => kept.follow(Moment {
                time: state.time,
                duration: state.duration,
                speed: state.speed,
                paused: state.paused,
                ended: state.phase == Phase::Ended,
            }),
            Phase::Failed(_) => kept.broke(),
        }
    }

    /// Saves where it is and stops keeping it.
    pub fn save(&mut self) {
        self.keep();
        self.kept = None;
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
        self.controls = true;
        self.show_pointer(true);
        self.linger(cx);
        cx.notify();
    }

    /// Hides them once nobody has done anything for a while, and the pointer with them.
    fn linger(&mut self, cx: &mut Context<Self>) {
        self.hide = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LINGER).await;
                let used = this.update(cx, |this, cx| {
                    if this.in_use() {
                        return true;
                    }
                    let still = this.state.phase == Phase::Showing && !this.state.paused;
                    if still && this.mini.is_none() {
                        this.controls = false;
                        this.show_pointer(false);
                        cx.notify();
                    }
                    false
                });
                if !used.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// Whether the controls are being used, or could be at any moment.
    fn in_use(&self) -> bool {
        self.menu_open || self.pressed || self.on_controls || self.tabbed_to
    }

    /// The one place that says whether the pointer shows.
    fn show_pointer(&self, show: bool) {
        #[cfg(windows)]
        if let Some(under) = &self.under {
            under.hide_pointer(!show);
        }
        #[cfg(not(windows))]
        let _ = show;
    }

    /// Hears the pointer over everything: the picture hears nothing of it while it's on the bar.
    fn hear_pointer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let (moves, presses, lets_go) = (this.clone(), this.clone(), this.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moves.update(cx, |this, cx| {
                            // Windows also tells of moves that weren't any.
                            if this.pointer.replace(event.position) == Some(event.position) {
                                return;
                            }
                            let below = window.viewport_size().height - event.position.y;
                            this.on_controls = event.position.y < px(TOP) || below < px(BAR);
                            this.pressed = event.pressed_button.is_some();
                            this.wake(cx);
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = presses.update(cx, |this, cx| {
                            this.pressed = true;
                            this.wake(cx);
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = lets_go.update(cx, |this, cx| {
                            this.pressed = false;
                            this.wake(cx);
                            // What was clicked doesn't keep the keys: after a click on the volume
                            // the arrows would be the slider's.
                            cx.defer_in(window, |this, window, cx| {
                                if !this.menu_open && this.mini.is_none() {
                                    this.focus.focus(window, cx);
                                }
                            });
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = this.update(cx, |this, _| {
                            this.pointer = None;
                            this.on_controls = false;
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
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

    /// Goes there. What's asked while it's still on its way elsewhere counts from there.
    fn seek_to(&mut self, to: f64, cx: &mut Context<Self>) {
        let to = to.clamp(0.0, self.state.duration.unwrap_or(f64::MAX));
        self.going_to = Some(GoingTo {
            time: to,
            asked: Instant::now(),
        });
        self.with(cx, |player, state| {
            player.seek_to(to);
            state.time = to;
        });
    }

    fn seek(&mut self, by: f64, cx: &mut Context<Self>) {
        self.seek_to(self.state.time + by, cx);
        let before = self.did.as_ref().map_or(0.0, |did| did.by);
        let by = if before * by > 0.0 { before + by } else { by };
        let (icon, way) = if by < 0.0 {
            (IconName::Backward, "back")
        } else {
            (IconName::Forward, "on")
        };
        let to = zen::format_duration(self.state.time);
        self.tell(
            format!("{} s {way}  ·  {to}", by.abs()),
            Icon::new(icon),
            by,
            cx,
        );
    }

    fn tell(&mut self, text: String, icon: Icon, by: f64, cx: &mut Context<Self>) {
        let goes = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOLD).await;
            let _ = this.update(cx, |this, cx| {
                this.did = None;
                cx.notify();
            });
        });
        self.did = Some(Did {
            text,
            icon,
            by,
            _goes: goes,
        });
        cx.notify();
    }

    fn volume_by(&mut self, by: f64, cx: &mut Context<Self>) {
        self.volume_to(self.state.volume + by, cx);
    }

    fn volume_to(&mut self, to: f64, cx: &mut Context<Self>) {
        self.volume(to, cx);
        self.tell(
            format!("Volume {:.0}%", self.state.volume),
            Icon::new(IconName::SpeakerWave),
            0.0,
            cx,
        );
    }

    fn volume(&mut self, to: f64, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            state.volume = to.clamp(0.0, LOUDEST);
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
        // While its state is still what it was.
        self.save();
        let Some(player) = self.player.take() else {
            return;
        };
        self.show_pointer(true);
        if self.mini.is_none() {
            self.leave_fullscreen(window);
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
                cx.emit(Happened::Closed);
            });
        })
        .detach();
    }

    /// The arrows seek and set the volume whatever was clicked last. The bar's own controls would
    /// take them: after a click on the volume, left would turn it down.
    fn arrow(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            event.keystroke.key.as_str(),
            "left" | "right" | "up" | "down"
        ) {
            self.key(event, window, cx);
        }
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
            "up" => self.volume_by(5.0, cx),
            "down" => self.volume_by(-5.0, cx),
            "m" => self.mute(cx),
            "f" | "f11" => window.toggle_fullscreen(),
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            "escape" | "backspace" => self.leave(window, cx),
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

/// The slider holds on to 100 a little, so that it's easy to let go there.
fn settled(volume: f64) -> f64 {
    if (volume - 100.0).abs() < 4.0 {
        100.0
    } else {
        volume.round()
    }
}

impl Render for Watch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.mini.is_some() {
            return self.small(window, cx);
        }
        #[cfg(windows)]
        if let Some(under) = &self.under {
            under.place(None);
        }
        self.tabbed_to = window.last_input_was_keyboard() && !self.focus.is_focused(window);
        let view = window.viewport_size();
        let state = &self.state;
        // Until there's a picture, the title's own; once there is, nothing in front of it.
        let covered = self.player.is_none() || matches!(state.phase, Phase::Idle | Phase::Loading);
        let failed = match &state.phase {
            Phase::Failed(failure) => Some(failure.reason()),
            _ => None,
        };
        let still = (covered || failed.is_some())
            .then_some(self.asked.backdrop.as_ref())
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
                            .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.asked.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text(TextSize::Xs)
                                    .text_color(white().opacity(0.66))
                                    .child(self.asked.about.clone()),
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
            .capture_key_down(cx.listener(Self::arrow))
            .on_key_down(cx.listener(Self::key))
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
            .child(self.hear_pointer(cx))
            .children(self.did.as_ref().map(|did| {
                div()
                    .absolute()
                    .top(px(TOP + 36.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .h(px(40.0))
                            .px(px(16.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .rounded_full()
                            .bg(black().opacity(0.72))
                            .tabular_nums()
                            .font_weight(FontWeight::MEDIUM)
                            .child(did.icon.clone().size(px(18.0)))
                            .child(did.text.clone()),
                    )
            }))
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
            .into_any_element()
    }
}

impl Watch {
    /// In its corner: the picture, and over it a few buttons while it's pointed at.
    fn small(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (Some(at), Some(mini)) = (self.hole(window), &self.mini) else {
            return div().into_any_element();
        };
        let t = cx.theme().tokens;
        let state = &self.state;
        let playing = state.phase == Phase::Showing && !state.paused;
        let waits = state.buffering && self.waiting_since.is_some_and(|s| s.elapsed() > PATIENCE);
        let failed = matches!(state.phase, Phase::Failed(_));
        let held = mini.is_held();
        let busy = self.pointed_at || held || self.mini_focus.contains_focused(window, cx);
        let seen = if busy || state.paused || failed {
            1.0
        } else {
            0.0
        };
        let button = |id: &'static str, label: &'static str, icon: Icon| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconSm)
                .label(label)
                .child(icon.size(px(18.0)))
        };
        // Its buttons are pressed without taking hold of it.
        let apart = || div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let done = state
            .duration
            .filter(|whole| *whole > 0.0)
            .map_or(0.0, |whole| (state.time / whole) as f32);
        let (grip_right, grip_bottom) = mini.place.grip();
        let grip = div()
            .id("size")
            .absolute()
            .size(px(18.0))
            .map(|g| if grip_right { g.right_0() } else { g.left_0() })
            .map(|g| if grip_bottom { g.bottom_0() } else { g.top_0() })
            .cursor(if grip_right == grip_bottom {
                CursorStyle::ResizeUpLeftDownRight
            } else {
                CursorStyle::ResizeUpRightDownLeft
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(mini) = &mut this.mini {
                        mini.hold(event.position, at, true);
                    }
                }),
            );
        div()
            .id("mini")
            .role(Role::Region)
            .aria_label(format!("Playing: {}", self.asked.name))
            .track_focus(&self.mini_focus)
            .absolute()
            .left(at.left())
            .top(at.top())
            .w(at.size.width)
            .h(at.size.height)
            .rounded(px(mini::RADIUS))
            .text_color(white())
            // The page behind still scrolls.
            .block_mouse_except_scroll()
            .cursor(CursorStyle::PointingHand)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.pointed_at = *over;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if let Some(mini) = &mut this.mini {
                        mini.hold(event.position, at, false);
                        cx.notify();
                    }
                }),
            )
            .when(failed, |whole| whole.bg(black()))
            .child(
                div()
                    .id("mini-controls")
                    .absolute()
                    .inset_0()
                    .rounded(px(mini::RADIUS))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(black().opacity(0.72), 0.0),
                        linear_color_stop(black().opacity(0.2), 0.6),
                    ))
                    .transition(FADE, zen::ease::out())
                    .opacity(seen)
                    .child(
                        div()
                            .absolute()
                            .top(px(6.0))
                            .left(px(14.0))
                            .right(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text(TextSize::Sm)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(if failed {
                                        "This one stopped".to_owned()
                                    } else {
                                        self.asked.name.clone()
                                    }),
                            )
                            .child(
                                apart()
                                    .flex()
                                    .child(
                                        button(
                                            "grow",
                                            "Back to the player",
                                            Icon::path("fullscreen.svg"),
                                        )
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.grow(window, cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        button("stop", "Stop", Icon::new(IconName::XMark))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.close(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .when(!failed && !waits, |over| {
                        over.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    apart().child(
                                        Button::new("small-pause")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ButtonSize::IconLg)
                                            .rounded_full()
                                            .label(if playing { "Pause" } else { "Play" })
                                            .child(
                                                Icon::new(if playing {
                                                    IconName::Pause
                                                } else {
                                                    IconName::Play
                                                })
                                                .size(px(22.0)),
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
                                    ),
                                ),
                        )
                    }),
            )
            .children(waits.then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Spinner::new().size(px(28.0)).color(white()))
            }))
            .child(
                div()
                    .absolute()
                    .left(px(12.0))
                    .right(px(12.0))
                    .bottom(px(8.0))
                    .h(px(3.0))
                    .rounded_full()
                    .bg(white().opacity(0.3))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(done.clamp(0.0, 1.0)))
                            .rounded_full()
                            .bg(t.primary.color(1.0)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(mini::RADIUS))
                    .border_1()
                    .border_color(t.tint.color(0.16)),
            )
            .child(grip)
            .child(self.follow_pointer(cx))
            .into_any_element()
    }

    /// While it's held, hears the pointer wherever that goes. It listens before that too: a tap
    /// can let go before the next frame is drawn.
    fn follow_pointer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let moves = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moves.update(cx, |this, cx| {
                            let aspect = this.aspect();
                            if let Some(mini) = &mut this.mini
                                && mini.drag(event.position, aspect)
                            {
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = this.update(cx, |this, cx| {
                            if !this.mini.as_ref().is_some_and(Mini::is_held) {
                                return;
                            }
                            let aspect = this.aspect();
                            let pressed = this
                                .mini
                                .as_mut()
                                .is_some_and(|mini| mini.release(aspect, window));
                            if pressed {
                                this.grow(window, cx);
                            }
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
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
