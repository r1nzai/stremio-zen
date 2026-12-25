//! Watching: the picture, and the controls over it.
//!
//! On Windows the picture is in a window of its own right under this one, which is see-through
//! while something plays (see `player::window`). Elsewhere, where this is only developed, mpv
//! opens its own.
//!
//! Going back while something plays puts it in a corner of the pages, where it plays on (`mini`).

mod bar;
mod episodes;
pub mod outside;
mod playback;
mod side;
mod skip;
#[cfg(windows)]
mod stills;
mod tracks;

use std::time::{Duration, Instant};

use bridge::{Autoplay, Bridge, Details, Moment, Ours, Playback, Title, ToWatch, Watching};
use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{
    AnyElement, AnyWindowHandle, Bounds, Context, CursorStyle, DispatchPhase, Entity, EventEmitter,
    ExternalPaths, FocusHandle, FontWeight, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Role,
    ScrollDelta, ScrollEvent, ScrollHandle, Task, Window, WindowBackgroundAppearance,
    WindowControlArea, black, canvas, div, linear_color_stop, linear_gradient, prelude::*, px,
    white,
};
use player::{Failure, LOUDEST, Library, Media, Options, Phase, Player, Scale, State};
use url::Url;
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, Icon, IconName, Select, Spinner, TextSize,
    ZenTextExt,
};

pub use self::tracks::audio_languages;
use self::{outside::Outside, playback::SPEEDS, side::Side, skip::Skips, tracks::Tracks};
use crate::{
    art::Art,
    card::{look, picture},
    frame::{TOP, icon_button, window_buttons},
    look::{OnPicture, round, round_card},
    mini::{Mini, Place},
    remembered::{change, looks},
    tastes::HasTastes,
    trakt::Following,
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
/// A seek that hasn't got there by now went somewhere else.
const LOST: Duration = Duration::from_secs(20);
/// Space held this long plays faster, and let go before that pauses.
const HOLD: Duration = Duration::from_millis(350);
/// What a key did is shown this long.
const TOLD: Duration = Duration::from_millis(1000);
const FADE: Duration = Duration::from_millis(180);

pub enum Happened {
    /// It went into its corner, and the pages show.
    Shrunk,
    /// It has the whole window again.
    Grown,
    /// It wants to change to this episode, once there's a release of it.
    Episode(String),
    /// This episode is likely to be wanted soon.
    Nearly(String),
    /// The stream broke off, and it's to go on from there.
    Again,
    /// Nothing is watched any more, and mpv has let go of its window.
    Closed,
}

/// What to watch, and what it's called.
#[derive(Clone)]
pub struct Asked {
    pub media: Media,
    /// The same for the library, where the position is kept.
    pub keep: ToWatch,
    pub title: Title,
    pub release: aiostreams::Stream,
    pub name: String,
    pub about: String,
    pub backdrop: Option<Url>,
}

pub struct WatchError(pub String);

/// The speed from before, while Space is held.
struct Held {
    speed: f64,
    fast: bool,
    _waits: Task<()>,
}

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
    /// Brings the stills that Windows asks for.
    #[cfg(windows)]
    stills: Option<Task<()>>,
    /// When the last one was told to be old.
    #[cfg(windows)]
    told_old: Instant,
    state: State,
    asked: Asked,
    bridge: Bridge,
    /// Keeps the position. None once it's closing.
    kept: Option<Watching>,
    /// Tells Trakt of it, while that's connected.
    told: Option<Following>,
    /// The series it's of, once core has it.
    series: Option<Details>,
    autoplay: Autoplay,
    playback: Playback,
    /// Paused because the window was minimized.
    out_of_sight: bool,
    tracks: Tracks,
    skips: Skips,
    ours: Ours,
    scale: Scale,
    /// Space is down, and it plays at twice the speed until that's let go: the speed from before.
    held: Option<Held>,
    /// What's open at the right.
    side: Option<Side>,
    scroll: ScrollHandle,
    /// How far up subtitles are at least, in percent: clear of the bar.
    lifted: f64,
    /// The episode to change to, while a release is looked for.
    wants: Option<String>,
    /// Why the last one wanted didn't come.
    found_nothing: Option<String>,
    looked_ahead: bool,
    /// Whose page comes after it, once it's over.
    shows: Option<String>,
    /// Asked to stay on this one at its end.
    stays: bool,
    /// Small, in a corner of the pages. None when it has the window.
    mini: Option<Mini>,
    /// In a window of its own, over all others.
    outside: Option<Outside>,
    outside_focus: FocusHandle,
    /// The app's window.
    home: AnyWindowHandle,
    /// Where it was the last time it was small.
    place: Place,
    pointed_at: bool,
    mini_focus: FocusHandle,
    art: Entity<Art>,
    focus: FocusHandle,
    controls: bool,
    pointer: Option<Point<Pixels>>,
    /// The pointer is on a bar.
    on_controls: bool,
    /// One of its buttons is down.
    pressed: bool,
    /// The keyboard went to one of the controls.
    tabbed_to: bool,
    /// A list of choices was opened by a click. The keys are its own until it's closed.
    choosing: bool,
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
        told: Option<Following>,
        art: Entity<Art>,
        bridge: Bridge,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window.set_background_appearance(WindowBackgroundAppearance::Transparent);
        let tracks = Tracks::new(&bridge, &asked.keep.title, release_key(&asked));
        let ours = bridge.ours();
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
                    if this.is_small() { EACH_SMALL } else { EACH }
                });
                let Ok(rest) = went else {
                    return;
                };
                cx.background_executor().timer(rest).await;
            }
        });
        let looks = looks(&bridge);
        let mut state = player.state();
        if let Some(volume) = looks.volume {
            state.volume = volume.clamp(0.0, 100.0);
            player.set_volume(state.volume);
        }
        state.speed = tracks.title.speed.unwrap_or(1.0);
        player.set_speed(state.speed);
        let playback = bridge.read(|model| model.playback());
        player.set_decoding(playback.hardware, playback.passthrough);
        cx.observe_window_visibility(window, |this, visibility, _, cx| {
            this.seen(visibility.is_visible(), cx);
        })
        .detach();
        let this = Self {
            state,
            player: Some(player),
            #[cfg(windows)]
            under: Some(under),
            #[cfg(windows)]
            stills: None,
            #[cfg(windows)]
            told_old: Instant::now(),
            kept: Some(bridge.watching(asked.keep.clone())),
            told,
            autoplay: bridge.read(|model| model.autoplay()),
            playback,
            out_of_sight: false,
            bridge,
            asked,
            series: None,
            tracks,
            skips: Skips::default(),
            ours,
            scale: Scale::default(),
            held: None,
            side: None,
            scroll: ScrollHandle::new(),
            lifted: 0.0,
            wants: None,
            found_nothing: None,
            looked_ahead: false,
            shows: None,
            stays: false,
            mini: None,
            outside: None,
            outside_focus: cx.focus_handle(),
            home: window.window_handle(),
            place: looks.mini,
            pointed_at: false,
            mini_focus: cx.focus_handle(),
            art,
            focus,
            controls: true,
            pointer: None,
            on_controls: false,
            pressed: false,
            tabbed_to: false,
            choosing: false,
            hide: None,
            waiting_since: Some(Instant::now()),
            first_picture: None,
            going_to: None,
            did: None,
            was_fullscreen: window.is_fullscreen(),
            _changes: listen,
        };
        this.look();
        this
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

    /// Where it is, and in how long a file.
    pub fn time(&self) -> (f64, Option<f64>) {
        (self.state.time, self.state.duration)
    }

    pub fn is_closing(&self) -> bool {
        self.player.is_none()
    }

    /// Whether the pages show, with this in a corner, on its way out of one, or in a window of its
    /// own.
    pub fn is_small(&self) -> bool {
        self.mini.is_some() || self.outside.is_some()
    }

    /// How much of the bottom of a page the small one covers.
    pub fn covers(&self, window: &Window) -> Pixels {
        self.mini.as_ref().map_or(px(0.0), |mini| {
            mini.place.covers(window.viewport_size(), self.aspect())
        })
    }

    /// Plays something else with the same mpv, large or small as it is.
    pub fn play_instead(&mut self, asked: Asked, told: Option<Following>, cx: &mut Context<Self>) {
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
        let tracks = Tracks::new(&self.bridge, &asked.keep.title, release_key(&asked));
        player.set_speed(tracks.title.speed.unwrap_or(1.0));
        self.stop_fitting();
        self.tracks = tracks;
        self.skips = Skips::default();
        self.held = None;
        // Its panels show the one before. The list of episodes goes, having done its work.
        self.close_side(cx);
        let Some(player) = &self.player else {
            return;
        };
        self.state = player.state();
        self.state.speed = self.tracks.title.speed.unwrap_or(1.0);
        self.kept = Some(self.bridge.watching(asked.keep.clone()));
        self.told = told;
        if asked.keep.title != self.asked.keep.title {
            self.series = None;
        }
        self.asked = asked;
        self.first_picture = None;
        self.waiting_since = Some(Instant::now());
        self.wants = None;
        self.found_nothing = None;
        self.looked_ahead = false;
        self.stays = false;
        self.wake(cx);
    }

    /// What Back does. What's playing plays on in a corner; what isn't, goes.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() || self.is_small() {
            return;
        }
        // mpv doesn't always call a seek to the very end the end.
        let over = |whole| self.state.time > whole - 1.0;
        if self.state.phase != Phase::Showing || self.state.duration.is_some_and(over) {
            return self.close(window, cx);
        }
        self.keep();
        self.leave_fullscreen(window);
        self.close_side(cx);
        // There's no bar for the subtitles to be clear of.
        self.lifted = 0.0;
        self.look();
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
        if self.outside.is_some() {
            return self.come_inside(cx);
        }
        self.fill(window, cx);
    }

    /// All of the app's window is its own.
    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            // The page round it is there to be seen.
            under.stands_in(None);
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
        // A quick one can be showing before the first look at it.
        if state.phase == Phase::Showing && self.first_picture.is_none() {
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
        #[cfg(windows)]
        if let Some(under) = &self.under {
            under.stay();
            if self.told_old.elapsed() > stills::OLD {
                self.told_old = Instant::now();
                under.went_on();
            }
        }
        self.keep_shape(cx);
        self.keep();
        cx.notify();
        self.look_ahead(cx);
        self.settle(cx);
        self.follow_lines();
        self.read_skips();
        self.skip_by_itself(cx);
        self.leave_credits(cx);
        let goes_on = over && self.goes_on(cx);
        // Back to its page, unless there's a next one to be asked about. Nobody left it in a corner
        // to look at its last picture either.
        if over && !goes_on && (self.is_small() || !self.has_next()) {
            self.close_for(self.asked.keep.video.clone(), window, cx);
        }
    }

    /// The window was minimized, or is back.
    fn seen(&mut self, visible: bool, cx: &mut Context<Self>) {
        // In its own window it's seen whatever the app's does.
        if self.outside.is_some() {
            self.out_of_sight = false;
            return;
        }
        let pauses = !visible && self.playback.pause_minimized && !self.state.paused;
        let goes_on = visible && self.out_of_sight && self.state.paused;
        self.out_of_sight = pauses;
        if pauses || goes_on {
            self.pause(cx);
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
            Phase::Showing | Phase::Ended => {
                let now = Moment {
                    time: state.time,
                    duration: state.duration,
                    speed: state.speed,
                    paused: state.paused,
                    ended: state.phase == Phase::Ended,
                };
                kept.follow(now);
                if let Some(told) = &mut self.told {
                    told.moment(now);
                }
            }
            Phase::Failed(_) => kept.broke(),
        }
    }

    /// Saves where it is and stops keeping it.
    pub fn save(&mut self) {
        self.keep();
        self.kept = None;
        self.told = None;
        let place = self.mini.as_ref().map_or(self.place, |mini| mini.place);
        // A boost was for this one's sound.
        let volume = self.state.volume.min(100.0);
        change(&self.bridge, |looks| {
            looks.mini = place;
            looks.volume = Some(volume);
        });
    }

    /// Trakt isn't connected any more.
    pub fn untell(&mut self) {
        self.told = None;
    }

    /// The film or episode whose page comes next, if it closes because it's over.
    pub fn shows(&self) -> Option<&str> {
        self.shows.as_deref()
    }

    /// Closes at the end, for the page of `video`.
    fn close_for(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.shows = Some(video);
        self.close(window, cx);
    }

    /// The same once more, from where it is.
    pub fn once_more(&self) -> Asked {
        let mut asked = self.asked.clone();
        (asked.media.start, asked.media.start_of) = self.time();
        asked.media.start_rough = false;
        asked
    }

    /// How much of it was seen, 0 to 1.
    pub fn share(&self) -> f64 {
        let whole = self.state.duration.filter(|whole| *whole > 0.0);
        whole.map_or(0.0, |whole| self.state.time / whole)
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
                    if still && !this.is_small() {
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
        self.side.is_some() || self.pressed || self.on_controls || self.tabbed_to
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
                            // A press on one says so after this.
                            this.choosing = false;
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
                                if !this.is_small() && !this.choosing {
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

    /// Pauses when it's let go, unless it's held: then it plays at twice the speed until that.
    fn space_down(&mut self, again: bool, cx: &mut Context<Self>) {
        if again || self.held.is_some() {
            return;
        }
        let waits = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |this, cx| {
                let playing = this.state.phase == Phase::Showing && !this.state.paused;
                if let (Some(held), Some(player), true) = (&mut this.held, &this.player, playing) {
                    held.fast = true;
                    player.set_speed(2.0);
                    cx.notify();
                }
            });
        });
        self.held = Some(Held {
            speed: self.state.speed,
            fast: false,
            _waits: waits,
        });
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "space" {
            return;
        }
        match self.held.take() {
            Some(held) if held.fast => self.with(cx, |player, state| {
                state.speed = held.speed;
                player.set_speed(held.speed);
            }),
            Some(_) => self.pause(cx),
            None => {}
        }
    }

    /// For the rest of the series too.
    fn set_speed(&mut self, to: f64, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            state.speed = to;
            player.set_speed(to);
        });
        self.tracks.title.speed = Some(to).filter(|to| *to != 1.0);
        self.keep_choice();
        let text = if to == 1.0 {
            "Usual speed".to_owned()
        } else {
            format!("Speed {to}")
        };
        self.tell(text, Icon::path("gauge.svg"), 0.0, cx);
    }

    fn speed_by(&mut self, steps: isize, cx: &mut Context<Self>) {
        let now = self.state.speed;
        let near = |a: &f64, b: &f64| (a - now).abs().total_cmp(&(b - now).abs());
        let at = SPEEDS
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| near(a, b))
            .map_or(0, |(at, _)| at);
        let to = at.saturating_add_signed(steps).min(SPEEDS.len() - 1);
        self.set_speed(SPEEDS[to], cx);
    }

    fn set_scale(&mut self, scale: Scale, cx: &mut Context<Self>) {
        self.scale = scale;
        self.with(cx, |player, _| player.set_scale(scale));
    }

    fn next_scale(&mut self, cx: &mut Context<Self>) {
        let (to, text) = match self.scale {
            Scale::Fit => (Scale::Fill, "Picture fills, edges cut"),
            Scale::Fill => (Scale::Stretch, "Picture stretched"),
            Scale::Stretch => (Scale::Fit, "All of the picture"),
        };
        self.set_scale(to, cx);
        self.tell(text.into(), Icon::path("fullscreen.svg"), 0.0, cx);
    }

    fn size_by(&mut self, by: i16, cx: &mut Context<Self>) {
        self.taste(cx, |tastes| {
            tastes.size = (i16::from(tastes.size) + by).clamp(50, 250) as u8;
        });
        let text = format!("Subtitles {}%", self.tracks.tastes.size);
        self.tell(text, Icon::path("subtitles.svg"), 0.0, cx);
    }

    /// Auto sync, with what comes of it to be seen.
    fn fit_by_key(&mut self, cx: &mut Context<Self>) {
        if self.tracks.shown.is_none() {
            return self.tell(
                "Subtitles are off".into(),
                Icon::path("subtitles.svg"),
                0.0,
                cx,
            );
        }
        if !matches!(self.side, Some(Side::Subtitles)) {
            self.toggle_side(Side::Subtitles, cx);
        }
        self.fit(cx);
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
        if !self.is_small() {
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
                this.shut_outside(cx);
                cx.emit(Happened::Closed);
            });
        })
        .detach();
    }

    /// The arrows seek and set the volume whatever was clicked last. The bar's own controls would
    /// take them: after a click on the volume, left would turn it down.
    fn arrow(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let arrow = matches!(
            event.keystroke.key.as_str(),
            "left" | "right" | "up" | "down"
        );
        // Whoever went to a control with Tab wants to use it with the keys.
        if arrow && !self.tabbed_to && !self.choosing {
            self.key(event, window, cx);
        }
    }

    /// `list` with the keys to itself while it's open.
    fn list(&self, list: Select, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.choosing = true))
            .child(list)
    }

    /// It's closed.
    fn chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing = false;
        cx.defer_in(window, |this, window, cx| this.focus.focus(window, cx));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform || held.function {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.choosing {
            if key == "escape" {
                self.chosen(window, cx);
            }
            return;
        }
        if held.shift {
            match key {
                "=" | "+" => self.size_by(10, cx),
                "left" => self.seek(-f64::from(self.playback.short_step), cx),
                "right" => self.seek(f64::from(self.playback.short_step), cx),
                "n" => self.go_next(cx),
                "p" => self.go_back_one(cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        match key {
            "space" => self.space_down(event.is_held, cx),
            "k" => self.pause(cx),
            "left" | "j" => self.seek(-f64::from(self.playback.step), cx),
            "right" | "l" => self.seek(f64::from(self.playback.step), cx),
            "up" => self.volume_by(5.0, cx),
            "down" => self.volume_by(-5.0, cx),
            "m" => self.mute(cx),
            "f" | "f11" => window.toggle_fullscreen(),
            "enter" if self.offered_skip().is_some() => {
                if let Some(part) = self.offered_skip() {
                    self.skip(part, cx);
                }
            }
            "enter" if self.up_next().is_some() => self.go_next(cx),
            "n" => self.go_next(cx),
            "p" => self.go_back_one(cx),
            "e" | "i" => self.toggle_episodes(cx),
            "s" => self.toggle_side(Side::Subtitles, cx),
            "a" => self.toggle_side(Side::Sound, cx),
            "d" => self.toggle_side(Side::Playback, cx),
            "c" => self.toggle_subtitles(cx),
            "g" => self.move_subtitles(-0.1, cx),
            "h" => self.move_subtitles(0.1, cx),
            "t" => self.fit_by_key(cx),
            "-" => self.size_by(-10, cx),
            "=" | "+" => self.size_by(10, cx),
            "[" => self.speed_by(-1, cx),
            "]" => self.speed_by(1, cx),
            "r" => self.set_speed(1.0, cx),
            "v" => self.next_scale(cx),
            "w" => self.go_outside(cx),
            "escape" if self.side.is_some() => self.close_side(cx),
            "escape" if self.up_next().is_some() && self.state.phase != Phase::Ended => {
                self.stay(cx);
            }
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            "escape" | "backspace" => self.leave(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for Watch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_out_in(window) {
            return self.alone(window, cx);
        }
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
        let broke = matches!(state.phase, Phase::Failed(Failure::Broke));
        #[cfg(windows)]
        self.stand_in(!covered && failed.is_none(), cx);
        let still = (covered || failed.is_some())
            .then_some(self.asked.backdrop.as_ref())
            .flatten()
            .map(|link| look(&self.art, link, view, window, cx))
            .and_then(|look| picture(look, view, px(0.0)));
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
        let lifted = if controls && !covered {
            (f64::from(BAR) + 12.0) / f64::from(view.height) * 100.0
        } else {
            0.0
        };
        if lifted != self.lifted {
            self.lifted = lifted;
            self.look();
        }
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
                        icon_button("leave", "Back", Icon::new(IconName::ArrowLeft))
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
            .on_key_up(cx.listener(Self::key_up))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.open_file(path.clone(), cx);
                }
            }))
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
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let lines = event.delta.pixel_delta(px(1.0)).y;
                        // A wheel's notch is three lines or so, and a touchpad tells of pixels.
                        let by = match event.delta {
                            ScrollDelta::Lines(_) => f64::from(lines).signum() * 5.0,
                            ScrollDelta::Pixels(_) => f64::from(lines) / 10.0,
                        };
                        if lines != px(0.0) {
                            this.volume_by(by, cx);
                        }
                    }))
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
                            .child(div().text(TextSize::Xl).child(if broke {
                                "The stream broke off"
                            } else {
                                "This one doesn't play"
                            }))
                            .child(div().text_color(white().opacity(0.7)).child(why))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .children(broke.then(|| {
                                        Button::new("again").child("Go on").on_click(cx.listener(
                                            |_, _, _, cx| {
                                                cx.emit(Happened::Again);
                                            },
                                        ))
                                    }))
                                    .child(
                                        Button::new("another")
                                            .when(broke, |b| b.variant(ButtonVariant::Outline))
                                            .child("Choose another")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.close(window, cx);
                                            })),
                                    ),
                            )
                    })),
            )
            .child(top)
            .child(self.hear_pointer(cx))
            .children(self.waiting_for(cx))
            .children(self.side_panel(window, cx))
            .children(self.up_next_card(window, cx))
            .children(self.skip_button(cx))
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
                            .rounded(round(cx))
                            .on_picture(cx)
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
            .rounded(round_card(cx))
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
                    .rounded(round_card(cx))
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
                                            "outside",
                                            "Picture in picture",
                                            Icon::path("outside.svg"),
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.go_outside(cx);
                                            }),
                                        ),
                                    )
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
                                .gap(px(6.0))
                                .children(
                                    self.episode_button(false, ButtonSize::IconSm, cx)
                                        .map(|button| apart().child(button)),
                                )
                                .child(
                                    apart().child(
                                        Button::new("small-pause")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ButtonSize::IconLg)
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
                                )
                                .children(
                                    self.episode_button(true, ButtonSize::IconSm, cx)
                                        .map(|button| apart().child(button)),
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
                    .rounded(round_card(cx))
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

/// Tells one release of one film or episode from all others, the next time too: the link won't.
fn release_key(asked: &Asked) -> String {
    let keep = &asked.keep;
    let file = keep.filename.as_deref().unwrap_or(&asked.about);
    format!("{} {file}", keep.video)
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
