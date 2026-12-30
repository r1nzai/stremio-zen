//! Watching: the picture, and the controls over it.
//!
//! On Windows the picture is in this window, below what the app draws, and shows where it draws
//! nothing (see `player::window`). Elsewhere, where this is only developed, mpv opens its own.
//!
//! Going back while something plays puts it in a corner of the pages, where it plays on (`mini`).

mod about;
mod acts;
mod anew;
mod awake;
mod bar;
mod episodes;
mod glass;
mod light;
mod media;
pub mod outside;
mod playback;
mod side;
mod skip;
mod small;
mod tracks;
mod view;

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use bridge::{
    Autoplay, Bridge, Details, Episode, Lead, Moment, Ours, Playback, Title, ToWatch, Watching,
};
use futures::{
    StreamExt,
    channel::{
        mpsc::{UnboundedReceiver, unbounded},
        oneshot,
    },
    future::{Either, select},
};
use gpui::{
    AnyWindowHandle, Context, Entity, EventEmitter, FocusHandle, Pixels, Point, ScrollHandle, Task,
    Window, WindowBackgroundAppearance,
};
use player::{Failure, Library, Media, Options, Phase, Player, Scale, State};
use url::Url;
use zen::Icon;

pub use self::tracks::audio_languages;
use self::{
    anew::Anew,
    glass::Glass,
    outside::Outside,
    side::{Clear, Side},
    skip::Skips,
    tracks::Tracks,
};
use crate::{
    art::Art,
    mini::{Mini, Place},
    remembered::{change, looks},
    trakt::Following,
};

/// How often a changing time is worth drawing: the seek bar moves by itself in between.
const EACH: Duration = Duration::from_millis(200);
/// And in the corner, where it's a thin line and the whole page is drawn with it.
const EACH_SMALL: Duration = Duration::from_millis(1000);
/// Waiting shorter than this isn't worth a spinner.
const PATIENCE: Duration = Duration::from_millis(400);
/// From the top of the bar to the foot of the window.
const BAR: f32 = 138.0;
/// A seek that hasn't got there by now went somewhere else.
const LOST: Duration = Duration::from_secs(20);
const FADE: Duration = Duration::from_millis(180);
/// mpv ends in a blink. One that hasn't by now is stuck, and isn't waited for.
const ENDS: Duration = Duration::from_secs(2);

pub enum Happened {
    /// It went into its corner, and the pages show.
    Shrunk,
    /// It has the whole window again.
    Grown,
    /// Its other releases are to be listed over the film.
    Releases,
    /// It wants to change to this episode, once there's a release of it.
    Episode(String),
    /// This episode is likely to be wanted soon.
    Nearly(String),
    /// The stream broke off, and it's to go on from there.
    Again,
    /// A name in what's told of it was pressed, and it's small now.
    Leads(Lead),
    /// Nothing is watched any more, and mpv has let go of its window.
    Closed,
}

/// What's to be played, before there's a release of it.
pub struct Asks {
    pub title: Title,
    /// The film's or the episode's id.
    pub video: String,
    pub name: String,
    pub backdrop: Option<Url>,
}

/// An episode as the player's title bar has it.
pub fn named(title: &Title, episode: &Episode) -> String {
    let Episode {
        season,
        number,
        name,
        ..
    } = episode;
    if *number == 0 {
        return format!("{} · {name}", title.name);
    }
    format!("{} · S{season} E{number} · {name}", title.name)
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
    video: player::window::VideoWindow,
    changes: UnboundedReceiver<()>,
    folder: PathBuf,
}

pub struct Watch {
    /// None once it's closing.
    player: Option<Player>,
    #[cfg(windows)]
    video: Option<player::window::VideoWindow>,
    /// The app's, for another mpv.
    folder: PathBuf,
    anew: Anew,
    state: State,
    asked: Asked,
    bridge: Bridge,
    /// Keeps the position. None once it's closing.
    kept: Option<Watching>,
    /// Tells Trakt of it, while that's connected.
    told: Option<Following>,
    /// The film, or the series it's of, once core has it.
    series: Option<Details>,
    /// The pictures of episodes that weren't watched are blurred.
    hides_unseen: bool,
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
    /// What's left free under it.
    clear: Option<Clear>,
    scroll: ScrollHandle,
    /// How far up subtitles are at least, in percent: clear of the bar.
    lifted: f64,
    glass: Rc<Glass>,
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
    /// That's the timeline.
    drags_time: bool,
    /// The keyboard went to one of the controls.
    tabbed_to: bool,
    /// A list of choices was opened by a click. The keys are its own until it's closed.
    choosing: bool,
    hide: Option<Task<()>>,
    /// mpv tells more of what it does.
    details: bool,
    /// Windows' own panel and the media keys.
    panel: Option<media::Panel>,
    /// So many times larger the graphics card makes the picture.
    upscaled: Option<f64>,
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
    pub fn start(media: &Media, folder: &Path, window: &Window) -> Result<Playing, WatchError> {
        #[cfg(windows)]
        let video = picture_in(window)?;
        #[cfg(windows)]
        let within = Some(video.handle());
        #[cfg(not(windows))]
        let within = {
            let _ = window;
            None
        };
        let (player, changes) = run(folder, within)?;
        player.load(media);
        Ok(Playing {
            player,
            #[cfg(windows)]
            video,
            changes,
            folder: folder.to_path_buf(),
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
                drop(end(player));
            }
            #[cfg(windows)]
            std::mem::forget(this.video.take());
        })
        .detach();
        let Playing {
            player,
            #[cfg(windows)]
            video,
            changes,
            folder,
        } = playing;
        let listen = Self::listen(changes, window, cx);
        #[cfg(windows)]
        let panel = Self::hear_media_keys(window, cx);
        #[cfg(not(windows))]
        let panel = None;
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
        cx.observe_window_activation(window, |this, window, cx| {
            let active = window.is_window_active();
            // For the log alone: whether another window was in front when a film got stuck.
            tracing::info!("in front of the others: {active}");
            // Nobody tells of keys that are let go in another window.
            if !active {
                this.let_go(cx);
            }
        })
        .detach();
        let this = Self {
            state,
            player: Some(player),
            #[cfg(windows)]
            video: Some(video),
            folder,
            anew: Anew::default(),
            kept: Some(bridge.watching(asked.keep.clone())),
            told,
            hides_unseen: bridge.read(|model| model.hides_unseen()),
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
            clear: None,
            scroll: ScrollHandle::new(),
            lifted: 0.0,
            glass: Rc::default(),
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
            drags_time: false,
            tabbed_to: false,
            choosing: false,
            hide: None,
            details: false,
            panel,
            upscaled: None,
            waiting_since: Some(Instant::now()),
            first_picture: None,
            going_to: None,
            did: None,
            was_fullscreen: window.is_fullscreen(),
            _changes: listen,
        };
        #[cfg(windows)]
        player::card::first(true);
        this.look();
        Self::look_after(window, cx);
        this
    }

    /// Takes in what mpv tells, as often as it's worth it.
    fn listen(mut changes: UnboundedReceiver<()>, window: &Window, cx: &Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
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
        })
    }

    #[cfg(windows)]
    fn hear_media_keys(window: &Window, cx: &mut Context<Self>) -> Option<media::Panel> {
        let (pressed, mut keys) = unbounded();
        let panel = media::Panel::of(handle(window).ok()?, pressed)?;
        cx.spawn(async move |this, cx| {
            while let Some(what) = keys.next().await {
                let heard = this.update(cx, |this, cx| this.pressed(what, cx));
                if heard.is_err() {
                    return;
                }
            }
        })
        .detach();
        Some(panel)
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

    pub fn is_closing(&self) -> bool {
        self.player.is_none()
    }

    pub fn has_failed(&self) -> bool {
        matches!(self.state.phase, Phase::Failed(_))
    }

    pub fn is_paused(&self) -> bool {
        self.state.paused
    }

    /// Whether the pages show, with this in a corner, on its way out of one, or in a window of its
    /// own.
    pub fn is_small(&self) -> bool {
        self.mini.is_some() || self.outside.is_some()
    }

    /// Plays something else with the same mpv, large or small as it is.
    pub fn play_instead(
        &mut self,
        asked: Asked,
        told: Option<Following>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.player.is_none() {
            return;
        }
        // With this mpv nothing would play.
        if self.state.phase == Phase::Failed(Failure::Stuck) && !self.another_mpv(window, cx) {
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
        self.ask_for_details();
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
        // With another film it's asked anyway.
        if state.phase == Phase::Showing && self.state.phase == Phase::Showing {
            let (before, now) = (&self.state.hardware, &state.hardware);
            self.anew.decodes(before.as_deref(), now.as_deref());
        }
        let over = state.phase == Phase::Ended;
        self.state = state;
        self.keep_shape(cx);
        self.keep();
        self.tell_the_panel();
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
        let outside = self.outside.as_ref().and_then(|outside| outside.place);
        change(&self.bridge, |looks| {
            looks.outside = outside.or(looks.outside);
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
        self.goes_on_in(&mut asked.media);
        asked
    }

    /// Has another release of it start where this one is, or where it would have.
    pub fn goes_on_in(&self, media: &mut Media) {
        let (start, of, rough) = if self.first_picture.is_some() {
            (self.state.time, self.state.duration, false)
        } else {
            let asked = &self.asked.media;
            (asked.start, asked.start_of, asked.start_rough)
        };
        (media.start, media.start_of, media.start_rough) = (start, of, rough);
    }

    /// How much of it was seen, 0 to 1.
    pub fn share(&self) -> f64 {
        let whole = self.state.duration.filter(|whole| *whole > 0.0);
        whole.map_or(0.0, |whole| self.state.time / whole)
    }

    /// It's to go without anything after it.
    pub fn end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows = None;
        self.close(window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // While its state is still what it was.
        self.save();
        let Some(player) = self.player.take() else {
            return;
        };
        // Now, and not once mpv has ended: by then the next film may be there.
        #[cfg(windows)]
        player::card::first(false);
        self.show_pointer(true);
        self.panel = None;
        if !self.is_small() {
            self.leave_fullscreen(window);
        }
        cx.notify();
        // mpv ends on another thread: it waits for its own window, whose parent is this thread's.
        let ended = end(player);
        cx.spawn_in(window, async move |this, cx| {
            let late = cx.background_executor().timer(ENDS);
            let stuck = matches!(select(ended, late).await, Either::Right(_));
            if stuck {
                tracing::warn!("mpv doesn't end; it's left behind");
            }
            let _ = this.update_in(cx, |this, _, cx| {
                #[cfg(windows)]
                match this.video.take() {
                    Some(video) if stuck => video.leave(),
                    video => drop(video),
                }
                this.shut_outside(cx);
                cx.emit(Happened::Closed);
            });
        })
        .detach();
    }
}

/// An mpv that draws in the window `within`, and what tells of its changes.
fn run(
    folder: &Path,
    within: Option<isize>,
) -> Result<(Player, UnboundedReceiver<()>), WatchError> {
    let library = Library::load().map_err(|missing| {
        tracing::warn!("{missing}; looked in {:?}", missing.looked_in);
        WatchError(format!(
            "{missing}. It comes with the official Stremio app; or put it beside this one."
        ))
    })?;
    let (changed, changes) = unbounded();
    let options = Options {
        window: within,
        glass: Some(folder.join("glass.glsl")),
        extra: own_options(folder)
            .into_iter()
            .chain(extra_options())
            .collect(),
    };
    let player = Player::new(&library, options, move || {
        let _ = changed.unbounded_send(());
    })
    .map_err(|failure| WatchError(failure.reason()))?;
    Ok((player, changes))
}

/// Ends mpv on a thread of its own: one that's stuck keeps it for good. Tells when it has.
fn end(player: Player) -> oneshot::Receiver<()> {
    let (ended, hears) = oneshot::channel();
    std::thread::spawn(move || {
        drop(player);
        let _ = ended.send(());
    });
    hears
}

/// Tells one release of one film or episode from all others, the next time too: the link won't.
fn release_key(asked: &Asked) -> String {
    let keep = &asked.keep;
    let file = keep.filename.as_deref().unwrap_or(&asked.about);
    format!("{} {file}", keep.video)
}

/// What mpv's own file of options is called, in the app's folder.
pub const OWN_OPTIONS: &str = "mpv.conf";

/// Has mpv read that file, if there is one.
fn own_options(folder: &Path) -> Vec<(String, String)> {
    if !folder.join(OWN_OPTIONS).is_file() {
        return vec![];
    }
    let folder = folder.to_string_lossy().into_owned();
    vec![
        ("config-dir".into(), folder),
        ("config".into(), "yes".into()),
    ]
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

/// The picture's window, in the app's.
#[cfg(windows)]
fn picture_in(window: &Window) -> Result<player::window::VideoWindow, WatchError> {
    player::window::VideoWindow::within(handle(window)?)
        .map_err(|error| WatchError(format!("Its window didn't open: {error}")))
}

#[cfg(windows)]
fn handle(window: &Window) -> Result<isize, WatchError> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Ok(handle.hwnd.get()),
        _ => Err(WatchError("This window has no handle".into())),
    }
}
