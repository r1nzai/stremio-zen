//! One mpv, its events on a thread of their own.

use std::{
    collections::HashMap,
    ffi::{CStr, c_char},
    path::{Path, PathBuf},
    ptr,
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use serde::de::DeserializeOwned;

use crate::{
    Failure, Glass, Library, Phase, State, Stuck,
    ffi::{Format, Handle, RawEndFile, RawEvent, RawLog, RawProperty, c, end, event},
    glass,
    pulse::{Look as Beat, Pulse},
};

/// Something to play.
#[derive(Clone, Default)]
pub struct Media {
    /// Often a credential, so there's no `Debug`.
    pub url: String,
    pub headers: HashMap<String, String>,
    /// Seconds.
    pub start: f64,
    /// How long the file was that `start` is a place in, if it may have been another.
    pub start_of: Option<f64>,
    /// Only what share of `start_of` it is counts, and not the seconds.
    pub start_rough: bool,
    /// How many bytes the file has, as far as whoever listed it says.
    pub size: Option<u64>,
    /// Languages in order of preference, as `eng` or `en`. Empty leaves it to the file.
    pub audio: Vec<String>,
}

impl Media {
    /// How much of the file comes before where it starts, if that's how it's known.
    fn share(&self) -> Option<f64> {
        let whole = self.start_of.filter(|whole| *whole > 0.0)?;
        (self.start_rough && self.start > 0.0).then(|| (self.start / whole).min(0.99))
    }
}

/// How subtitles look. Those with a look of their own (ASS) only take the size and the place,
/// unless `over_theirs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// 1 is as large as usual.
    pub size: f64,
    /// How far up, in percent of the picture's height.
    pub up: f64,
    /// Colours as `#RRGGBBAA`.
    pub text: String,
    pub outline: String,
    /// Behind the words. See-through for none.
    pub behind: String,
    pub bold: bool,
    pub over_theirs: bool,
}

/// How the picture fills a window of another shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scale {
    /// All of it, with black beside it.
    #[default]
    Fit,
    /// No black, and its edges cut off.
    Fill,
    /// No black and nothing cut off, out of shape.
    Stretch,
}

#[derive(Default)]
pub struct Options {
    /// The window to draw in. None lets mpv open its own.
    pub window: Option<isize>,
    /// Where the shader for [`Player::set_glass`] is put. There's no glass without.
    pub glass: Option<PathBuf>,
    /// Options of mpv's own, set after ours.
    pub extra: Vec<(String, String)>,
}

/// How far the volume goes, in percent: as far as in the official app.
pub const LOUDEST: f64 = 200.0;
/// What the answer to making it louder comes back with.
const LOUDER: u64 = 1;
/// And what's only asked to see whether there's an answer.
const PING: u64 = 3;
/// And the glass's numbers.
const GLASS: u64 = 4;

/// mpv, running. Its commands return at once: what comes of them shows in [`Player::state`].
pub struct Player {
    mpv: Mpv,
    shared: Arc<Mutex<Shared>>,
    events: Option<JoinHandle<()>>,
    /// What somebody's own options tell their own shaders.
    shader_opts: Option<String>,
    pulse: Pulse,
}

#[derive(Default)]
struct Shared {
    state: State,
    asked_at: Option<Instant>,
    /// Above 100, which mpv isn't told as its volume.
    louder: Option<f64>,
    /// The file asked for last has begun: what's heard before that is of the one before.
    begun: bool,
    /// Where it was told to start, and in how long a file, until it's known how long this one is.
    start: Option<(f64, Option<f64>)>,
    /// On its way to where it starts instead. It hasn't begun before it's there.
    going: Option<f64>,
    /// How many bytes it should have.
    size: Option<u64>,
    /// There's a picture or sound.
    restarted: bool,
    /// [`PING`] was asked, and isn't answered yet.
    pinged: bool,
    /// The graphics card is gone for what mpv draws with. mpv doesn't look for it again.
    card_lost: bool,
    lines: Lines,
    glass: Told,
}

/// Numbers for the glass. mpv does nothing else until its picture has taken them in, sound
/// included, and with a slow card that takes long. So it has one set at a time, and what was new
/// in between is left out.
#[derive(Default)]
struct Told {
    /// Since when it hasn't taken those it was told last.
    since: Option<Instant>,
    /// These are newer.
    next: Option<String>,
    /// How long it took with the last.
    took: Duration,
}

/// Longer than this and the picture can't follow what moves.
const SLOW: Duration = Duration::from_millis(80);

/// How large subtitles are, in a picture 720 high.
#[derive(Clone, Copy)]
struct Lines {
    size: f64,
    /// Under them.
    margin: f64,
}

impl Default for Lines {
    /// mpv's own.
    fn default() -> Self {
        Self {
            size: 38.0,
            margin: 34.0,
        }
    }
}

/// What mpv knows of the file, as long as that matters: until it has begun.
#[derive(Default)]
struct File {
    bytes: Option<f64>,
    seconds: Option<f64>,
}

impl Shared {
    /// It has begun, as soon as it has a picture and is where it should start.
    fn has_begun(&self) -> bool {
        let there = self.restarted && self.start.is_none() && self.going.is_none();
        there && self.state.phase == Phase::Loading
    }
}

/// Whether a file of so many bytes and seconds is a notice in the place of one that should have
/// `size` bytes. Addons have a player told that way what came of a link: that it's being cached,
/// or why not. Taken for the film, it would be watched to its end in seconds.
fn is_a_notice(size: u64, bytes: f64, seconds: f64) -> bool {
    size > 100 << 20 && bytes > 0.0 && bytes < size as f64 / 20.0 && seconds < 180.0
}

#[derive(Clone)]
struct Mpv {
    library: Library,
    handle: *mut Handle,
}

// SAFETY: mpv's client API may be called from any thread. Only `wait_event` mustn't be called from
// two at once, and only the events thread calls it.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

const OBSERVED: &[(&str, Format)] = &[
    ("pause", Format::Flag),
    ("paused-for-cache", Format::Flag),
    ("seeking", Format::Flag),
    ("eof-reached", Format::Flag),
    // They're told in this order: how long it is, and then where in that.
    ("duration", Format::Double),
    ("time-pos", Format::Double),
    ("demuxer-cache-time", Format::Double),
    ("volume", Format::Double),
    ("mute", Format::Flag),
    ("speed", Format::Double),
    ("track-list", Format::String),
    ("chapter-list", Format::String),
    ("dwidth", Format::Int),
    ("dheight", Format::Int),
    ("hwdec-current", Format::String),
    ("current-vo", Format::String),
    ("frame-drop-count", Format::Int),
    ("sub-font-size", Format::Double),
    ("sub-margin-y", Format::Double),
];

/// Told only while somebody looks at them: some change with every frame.
const DETAILS: &[&str] = &[
    "video-codec",
    "video-params/w",
    "video-params/h",
    "video-params/pixelformat",
    "video-params/gamma",
    "video-params/primaries",
    "container-fps",
    "video-bitrate",
    "audio-codec-name",
    "audio-params/samplerate",
    "audio-params/channel-count",
    "audio-bitrate",
    "current-vo",
    "current-gpu-context",
    "current-ao",
    "file-size",
    "cache-speed",
];
/// What they're observed under.
const DETAIL: u64 = 2;

/// See `specs/player.md` for why each.
const DEFAULTS: &[(&str, &str)] = &[
    ("vo", "gpu-next,gpu"),
    ("hwdec", "auto-safe"),
    ("target-colorspace-hint", "auto"),
    ("keep-open", "yes"),
    ("idle", "yes"),
    ("ytdl", "no"),
    ("osc", "no"),
    ("osd-level", "0"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("input-cursor", "no"),
    ("cursor-autohide", "no"),
    ("cache", "yes"),
    // Going back within what's kept is at once; beyond it the server is asked again.
    ("demuxer-max-bytes", "225MiB"),
    ("demuxer-max-back-bytes", "125MiB"),
    ("network-timeout", "20"),
    // Since 2026 FFmpeg asks for what a seek needs over the connection it has, though it told the
    // server to close that. Without these, on Windows, the film then ends where it was.
    // `%7%` says how long the list with a comma in it is.
    (
        "stream-lavf-o",
        "reconnect=1,reconnect_on_network_error=1,reconnect_on_http_error=%7%429,503,\
         reconnect_delay_max=10",
    ),
    // Which subtitles show is ours to say, once it's known what there is.
    ("sid", "no"),
    ("sub-auto", "no"),
    ("sub-ass-override", "scale"),
    // Only for an mpv that can't take `louder`.
    ("volume-max", "200"),
    ("audio-client-name", "Stremio Zen"),
    ("title", "Stremio Zen"),
];

#[cfg(windows)]
const FOR_THE_SYSTEM: &[(&str, &str)] = &[
    ("gpu-context", "d3d11"),
    // In a window that GPUI draws for, Windows shows a child's picture only this way.
    ("d3d11-flip", "yes"),
    // Not waiting for the screen with each frame, just as the app doesn't. Where that never comes,
    // mpv would stand still for good.
    ("d3d11-sync-interval", "0"),
    ("media-controls", "no"),
];
#[cfg(not(windows))]
const FOR_THE_SYSTEM: &[(&str, &str)] = &[];

impl Player {
    /// `changed` is called from another thread whenever the state is new; it should only pass that
    /// on.
    pub fn new(
        library: &Library,
        options: Options,
        changed: impl Fn() + Send + 'static,
    ) -> Result<Self, Failure> {
        let functions = &library.functions;
        // SAFETY: no arguments; the result is checked.
        let handle = unsafe { (functions.create)() };
        if handle.is_null() {
            return Err(Failure::Other("out of memory".into()));
        }
        let mpv = Mpv {
            library: library.clone(),
            handle,
        };
        for (name, value) in DEFAULTS.iter().chain(FOR_THE_SYSTEM) {
            mpv.option(name, value);
        }
        if let Some(window) = options.window {
            mpv.option("wid", &window.to_string());
        }
        for (name, value) in &options.extra {
            mpv.option(name, value);
        }
        // SAFETY: the handle is new and valid.
        let code = unsafe { (functions.initialize)(handle) };
        if code < 0 {
            // SAFETY: as above, and it isn't used again.
            unsafe { (functions.terminate_destroy)(handle) };
            return Err(Failure::from_code(code, library.error(code)));
        }
        #[cfg(windows)]
        crate::card::log_names();
        // SAFETY: mpv copies the level's name.
        unsafe { (functions.request_log_messages)(handle, c("warn").as_ptr()) };
        if let Some(path) = &options.glass {
            mpv.take_glass(path);
        }
        for (name, format) in OBSERVED {
            // SAFETY: mpv copies the name.
            unsafe { (functions.observe_property)(handle, 0, c(name).as_ptr(), *format as i32) };
        }
        let shared = Arc::new(Mutex::new(Shared::default()));
        let events = std::thread::Builder::new()
            .name("mpv events".into())
            .spawn({
                let (mpv, shared) = (mpv.clone(), shared.clone());
                move || mpv.listen(&shared, changed)
            })
            .expect("a thread starts");
        let own = options.extra.into_iter().rev();
        let mut own = own.filter(|(name, _)| name == "glsl-shader-opts");
        Ok(Self {
            mpv,
            shared,
            events: Some(events),
            shader_opts: own.next().map(|(_, value)| value),
            pulse: Pulse::default(),
        })
    }

    /// Puts glass over parts of the picture, if there is any: [`State::has_glass`].
    pub fn set_glass(&self, glass: &Glass) {
        let numbers = glass.numbers();
        let all = match &self.shader_opts {
            Some(own) => format!("{own},{numbers}"),
            None => numbers,
        };
        let glass = &mut self.shared.lock().expect("player").glass;
        if glass.since.is_some() {
            glass.next = Some(all);
        } else {
            glass.since = Some(Instant::now());
            self.mpv.tell_glass(&all);
        }
    }

    /// Whether glass that moves is too much for it now. Each step holds up the sound too, so then
    /// it's better told only where the glass comes to.
    pub fn is_slow(&self) -> bool {
        let glass = &self.shared.lock().expect("player").glass;
        let waits = glass.since.is_some_and(|since| since.elapsed() > SLOW);
        waits || glass.took > SLOW
    }

    pub fn state(&self) -> State {
        self.shared.lock().expect("player").state.clone()
    }

    /// Whether it's stuck and has to be made anew. To be asked once a second.
    pub fn check(&mut self) -> Option<Stuck> {
        let (state, answers, lost) = {
            let mut shared = self.shared.lock().expect("player");
            let answers = !std::mem::replace(&mut shared.pinged, true);
            (shared.state.clone(), answers, shared.card_lost)
        };
        if answers {
            // It does nothing, on the thread that does all the others.
            self.mpv.ask(PING, &["ignore"]);
        }
        let (stuck, says) = match self.pulse.look(&state, answers, lost) {
            Beat::Well => return None,
            Beat::HeldUp => (None, "the film is held up".into()),
            Beat::Again(after) => (None, format!("the film goes on after {after} s")),
            Beat::Stuck(stuck) => (Some(stuck), format!("mpv is stuck ({stuck:?})")),
        };
        tracing::warn!(
            "{says}: at {:.1} s, {:?}{}{}, decoded by {}, {} frames dropped; mpv {}",
            state.time,
            state.phase,
            if state.paused { ", paused" } else { "" },
            if state.has_glass { "" } else { ", no glass" },
            state.hardware.as_deref().unwrap_or("software"),
            state.dropped_frames,
            if answers { "answers" } else { "doesn't answer" },
        );
        #[cfg(windows)]
        crate::card::log_memory();
        stuck
    }

    /// It has been made anew often enough.
    pub fn give_up(&self) {
        self.shared.lock().expect("player").state.phase = Phase::Failed(Failure::Stuck);
        self.stop();
    }

    pub fn load(&self, media: &Media) {
        {
            let mut shared = self.shared.lock().expect("player");
            let State {
                volume,
                muted,
                speed,
                has_glass,
                ..
            } = shared.state;
            shared.state = State {
                phase: Phase::Loading,
                volume,
                muted,
                speed,
                has_glass,
                ..State::default()
            };
            shared.asked_at = Some(Instant::now());
            shared.begun = false;
            // mpv works out a share of the file itself.
            shared.start = (media.start > 0.0 && media.share().is_none())
                .then_some((media.start, media.start_of));
            shared.going = None;
            shared.size = media.size;
            shared.restarted = false;
        }
        let start = match media.share() {
            Some(share) => format!("{:.3}%", share * 100.0),
            None if media.start > 0.0 => format!("{:.3}", media.start),
            None => "none".into(),
        };
        self.mpv.set("start", &start);
        self.mpv.set("alang", &media.audio.join(","));
        // What was chosen for the one before isn't for this one.
        for (name, value) in [
            ("aid", "auto"),
            ("sid", "no"),
            ("sub-delay", "0"),
            ("sub-speed", "1"),
            ("audio-delay", "0"),
        ] {
            self.mpv.set(name, value);
        }
        // One by one: a list in one string would be split at the commas in it.
        self.mpv
            .command(&["change-list", "http-header-fields", "clr", ""]);
        for (name, value) in &media.headers {
            let header = format!("{name}: {value}").replace(['\r', '\n'], " ");
            self.mpv
                .command(&["change-list", "http-header-fields", "append", &header]);
        }
        self.mpv.set("pause", "no");
        self.mpv.command(&["loadfile", &media.url]);
    }

    pub fn stop(&self) {
        self.mpv.command(&["stop"]);
    }

    pub fn set_paused(&self, paused: bool) {
        // Playing on from the end starts again.
        if !paused && self.state().phase == Phase::Ended {
            self.seek_to(0.0);
        }
        self.mpv.set("pause", if paused { "yes" } else { "no" });
    }

    pub fn seek_to(&self, seconds: f64) {
        self.mpv
            .command(&["seek", &format!("{seconds:.3}"), "absolute"]);
        // mpv paused itself at the end. Back from there it plays on.
        if self.state().phase == Phase::Ended {
            self.mpv.set("pause", "no");
        }
    }

    pub fn set_volume(&self, volume: f64) {
        let volume = volume.clamp(0.0, LOUDEST);
        let louder = (volume > 100.0).then_some(volume);
        let was = {
            let mut shared = self.shared.lock().expect("player");
            shared.state.volume = volume;
            std::mem::replace(&mut shared.louder, louder)
        };
        if louder.is_some() || was.is_some() {
            let filter = louder.map(amplify).unwrap_or_default();
            self.mpv.ask(LOUDER, &["af", "set", &filter]);
        }
        self.mpv.set("volume", &volume.min(100.0).to_string());
    }

    pub fn set_muted(&self, muted: bool) {
        self.mpv.set("mute", if muted { "yes" } else { "no" });
    }

    pub fn set_speed(&self, speed: f64) {
        self.mpv.set("speed", &speed.clamp(0.25, 4.0).to_string());
    }

    pub fn set_audio(&self, track: Option<i64>) {
        self.mpv.set("aid", &id(track));
    }

    pub fn set_subtitle(&self, track: Option<i64>) {
        self.mpv.set("sid", &id(track));
    }

    /// Shows the subtitles in a file. They come up in [`State::tracks`] as chosen.
    pub fn show_subtitle_file(&self, path: &str, title: &str, lang: &str) {
        self.mpv.command(&["sub-add", path, "select", title, lang]);
    }

    /// A line at `t` shows at `t * speed + delay`, in seconds.
    pub fn set_subtitle_timing(&self, delay: f64, speed: f64) {
        self.mpv.set("sub-speed", &format!("{speed:.6}"));
        self.mpv.set("sub-delay", &format!("{delay:.3}"));
    }

    /// Later than the picture, or earlier.
    pub fn set_audio_delay(&self, seconds: f64) {
        self.mpv.set("audio-delay", &format!("{seconds:.3}"));
    }

    /// Has the graphics card make the picture so much larger and sharper, by what its maker put in
    /// it for that. Its own size is `None`. A card without it, or a picture that isn't decoded by
    /// it, stays as it is.
    pub fn set_upscaling(&self, times: Option<f64>) {
        self.mpv.command(&["vf", "remove", "@larger"]);
        if let Some(times) = times {
            let filter = format!("@larger:d3d11vpp=scaling-mode=nvidia:scale={times:.2}");
            self.mpv.command(&["vf", "add", &filter]);
        }
    }

    /// Whether the graphics card decodes, where it can, and whether the sound goes to the receiver
    /// as it's in the file.
    pub fn set_decoding(&self, hardware: bool, passthrough: bool) {
        let hwdec = if hardware { "auto-safe" } else { "no" };
        self.mpv.set("hwdec", hwdec);
        let codecs = if passthrough {
            "ac3,eac3,truehd,dts,dts-hd"
        } else {
            ""
        };
        self.mpv.set("audio-spdif", codecs);
    }

    /// Has the graphics card decode again, after mpv had given up on that. It goes over what it has
    /// decoded once more, which shows for a moment.
    pub fn decode_on_card_again(&self) {
        for hwdec in ["no", "auto-safe"] {
            self.mpv.set("hwdec", hwdec);
        }
    }

    pub fn set_look(&self, look: &Look) {
        let see_through = look.behind.len() == 9 && look.behind.ends_with("00");
        let border = if see_through {
            "outline-and-shadow"
        } else {
            "background-box"
        };
        for (name, value) in [
            ("sub-scale", format!("{:.2}", look.size)),
            ("sub-pos", format!("{:.0}", 100.0 - look.up)),
            ("sub-color", alpha_first(&look.text)),
            ("sub-border-color", alpha_first(&look.outline)),
            ("sub-back-color", alpha_first(&look.behind)),
            ("sub-border-style", border.into()),
            ("sub-bold", if look.bold { "yes" } else { "no" }.into()),
            (
                "sub-ass-override",
                if look.over_theirs { "force" } else { "scale" }.into(),
            ),
        ] {
            self.mpv.set(name, &value);
        }
    }

    /// How much of the picture's height so many `lines` of text take, `size` times as large as they
    /// come, with the space under them.
    pub fn lines_take(&self, lines: u32, size: f64) -> f64 {
        // As they're told: in a picture this high.
        const HIGH: f64 = 720.0;
        // Not asked now: whoever asks a stuck mpv something waits with it.
        let told = self.shared.lock().expect("player").lines;
        (told.margin + f64::from(lines) * told.size * size * 1.05) / HIGH
    }

    pub fn set_scale(&self, scale: Scale) {
        let (keep, cut) = match scale {
            Scale::Fit => ("yes", "0"),
            Scale::Fill => ("yes", "1"),
            Scale::Stretch => ("no", "0"),
        };
        self.mpv.set("keepaspect", keep);
        self.mpv.set("panscan", cut);
    }

    /// Whether [`State::details`] is kept up.
    pub fn tell_details(&self, tell: bool) {
        let functions = &self.mpv.library.functions;
        // SAFETY: the handle lives as long as this, and mpv copies the names.
        unsafe {
            (functions.unobserve_property)(self.mpv.handle, DETAIL);
            for name in DETAILS.iter().filter(|_| tell) {
                (functions.observe_property)(
                    self.mpv.handle,
                    DETAIL,
                    c(name).as_ptr(),
                    Format::String as i32,
                );
            }
        }
        if !tell {
            self.shared.lock().expect("player").state.details = Arc::default();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // The events thread ends when mpv has shut down, and frees it.
        self.mpv.command(&["quit"]);
        if let Some(events) = self.events.take() {
            let _ = events.join();
        }
    }
}

/// As much louder as mpv would make it, with the peaks held under what the sound card can take:
/// mpv's own volume cuts them off, which is heard as crackling.
fn amplify(volume: f64) -> String {
    let gain = (volume / 100.0).powi(3);
    format!(
        "@louder:lavfi=[volume=volume={gain:.3}:precision=float,alimiter=limit=0.95:level=disabled]"
    )
}

/// `#RRGGBBAA`, as Stremio has it, to mpv's `#AARRGGBB`.
fn alpha_first(colour: &str) -> String {
    match (colour.get(1..7), colour.get(7..9)) {
        (Some(colour), Some(alpha)) => format!("#{alpha}{colour}"),
        _ => colour.to_owned(),
    }
}

fn id(track: Option<i64>) -> String {
    track.map_or_else(|| "no".into(), |id| id.to_string())
}

impl Mpv {
    fn option(&self, name: &str, value: &str) {
        // SAFETY: mpv copies both strings.
        let code = unsafe {
            (self.library.functions.set_option_string)(
                self.handle,
                c(name).as_ptr(),
                c(value).as_ptr(),
            )
        };
        if code < 0 {
            // An older or a leaner mpv: it does without.
            tracing::warn!(
                "mpv doesn't take {name}={value}: {}",
                self.library.error(code)
            );
        }
    }

    fn set(&self, name: &str, value: &str) {
        self.command(&["set", name, value]);
    }

    /// Beside whatever shaders somebody has in their own options.
    fn take_glass(&self, path: &Path) {
        let shader = glass::shader();
        let there = std::fs::read(path).is_ok_and(|there| there == shader.as_bytes());
        if !there && let Err(error) = std::fs::write(path, shader) {
            tracing::warn!("no glass over the picture: {error}");
            return;
        }
        if let Some(path) = path.to_str() {
            self.command(&["change-list", "glsl-shaders", "append", path]);
        }
    }

    fn tell_glass(&self, numbers: &str) {
        self.ask(GLASS, &["set", "glsl-shader-opts", numbers]);
    }

    /// Queued: they run in this order, and none is waited for.
    fn command(&self, args: &[&str]) {
        self.ask(0, args);
    }

    /// The same, with a number that its answer comes back with.
    fn ask(&self, number: u64, args: &[&str]) {
        let strings: Vec<_> = args.iter().map(|arg| c(arg)).collect();
        let mut pointers: Vec<*const c_char> = strings.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        // SAFETY: a list of strings that ends with null; mpv copies it.
        let code = unsafe {
            (self.library.functions.command_async)(self.handle, number, pointers.as_mut_ptr())
        };
        if code < 0 {
            // Its name alone: the rest may be a link.
            tracing::warn!("mpv: {}: {}", args[0], self.library.error(code));
        }
    }

    /// What it's now. None if there's none.
    fn number(&self, name: &str) -> Option<f64> {
        let name = c(name);
        let mut value = 0.0_f64;
        // SAFETY: with this format mpv writes a double, and only during the call.
        let code = unsafe {
            (self.library.functions.get_property)(
                self.handle,
                name.as_ptr(),
                Format::Double as i32,
                (&raw mut value).cast(),
            )
        };
        (code >= 0).then_some(value)
    }

    fn listen(&self, shared: &Mutex<Shared>, changed: impl Fn()) {
        loop {
            // SAFETY: only this thread waits, and the event is read before the next wait.
            let event = unsafe { &*(self.library.functions.wait_event)(self.handle, -1.0) };
            if event.id == event::SHUTDOWN {
                break;
            }
            // Asked before anything is locked: a stuck mpv doesn't answer, and the app's own thread
            // mustn't come to wait for that.
            let loading = shared.lock().expect("player").state.phase == Phase::Loading;
            let may_begin = matches!(event.id, event::PLAYBACK_RESTART | event::PROPERTY_CHANGE);
            let file = if loading && may_begin {
                File {
                    bytes: self.number("file-size"),
                    seconds: self.number("duration"),
                }
            } else {
                File::default()
            };
            let new = {
                let mut shared = shared.lock().expect("player");
                let before = shared.state.clone();
                self.apply(event, &mut shared, &file);
                shared.state != before
            };
            if new {
                changed();
            }
        }
        // SAFETY: mpv has quit, and `Player` waits for this thread before the handle is gone.
        unsafe { (self.library.functions.terminate_destroy)(self.handle) };
    }

    /// Shows what was loaded once it has begun, if that's what was asked for.
    fn show(&self, shared: &mut Shared, file: &File) {
        if !shared.has_begun() {
            return;
        }
        let notice = shared.size.is_some_and(|size| {
            file.bytes
                .zip(file.seconds)
                .is_some_and(|(bytes, seconds)| is_a_notice(size, bytes, seconds))
        });
        if notice {
            shared.state.phase = Phase::Failed(Failure::Notice);
            self.command(&["stop"]);
            return;
        }
        shared.state.phase = Phase::Showing;
        let asked = shared.asked_at.take();
        shared.state.first_frame_ms = asked.map(|asked| asked.elapsed().as_millis() as u64);
    }

    /// Once it's known how long the file is, goes to where it should have started. `timed` when
    /// mpv has just said where it is.
    fn start_right(&self, shared: &mut Shared, timed: bool, file: &File) {
        if !shared.begun {
            return;
        }
        // The time can come first of the two, though mpv knows both by then. Without asking, a film
        // left near its end would be taken for watched in a shorter file.
        let now = shared.state.duration;
        let asks = timed && now.is_none() && shared.start.is_some();
        let now = now.or(file.seconds.filter(|_| asks));
        if let Some(now) = now
            && let Some((start, was)) = shared.start.take()
            && let Some(to) = start_in(start, was, now)
        {
            shared.going = Some(to);
            self.command(&["seek", &format!("{to:.3}"), "absolute"]);
            // It may have paused itself at the end.
            self.set("pause", "no");
        }
        if timed {
            // Nobody knows how long it is.
            shared.start = None;
            shared.going = shared
                .going
                .filter(|to| (shared.state.time - to).abs() > 3.0);
        }
        self.show(shared, file);
    }

    fn apply(&self, event: &RawEvent, shared: &mut Shared, file: &File) {
        let state = &mut shared.state;
        match event.id {
            event::START_FILE => {
                state.phase = Phase::Loading;
                shared.begun = true;
                state.duration = None;
            }
            // Comes after each seek too.
            event::PLAYBACK_RESTART if shared.begun => {
                shared.restarted = true;
                self.show(shared, file);
            }
            event::END_FILE => {
                // SAFETY: this event's data is an `mpv_event_end_file`, which starts so.
                let ended = unsafe { &*event.data.cast::<RawEndFile>() };
                match ended.reason {
                    end::FAILED => {
                        let text = self.library.error(ended.error);
                        state.phase = Phase::Failed(Failure::from_code(ended.error, text));
                    }
                    // Stopped by a load, the next one is on its way already.
                    end::STOPPED if !matches!(state.phase, Phase::Loading | Phase::Failed(_)) => {
                        state.phase = Phase::Idle;
                    }
                    _ => {}
                }
            }
            event::COMMAND_REPLY if event.reply == PING => shared.pinged = false,
            event::COMMAND_REPLY if event.reply == GLASS => {
                let glass = &mut shared.glass;
                glass.took = glass
                    .since
                    .take()
                    .map_or(glass.took, |since| since.elapsed());
                if let Some(newer) = glass.next.take() {
                    glass.since = Some(Instant::now());
                    self.tell_glass(&newer);
                }
            }
            event::COMMAND_REPLY if event.error < 0 && event.reply == LOUDER => {
                // Without its limiter, then.
                if let Some(volume) = shared.louder.take() {
                    self.set("volume", &volume.to_string());
                }
            }
            event::COMMAND_REPLY if event.error < 0 => {
                tracing::debug!("mpv refused a command: {}", self.library.error(event.error));
            }
            event::LOG_MESSAGE => {
                // SAFETY: this event's data is an `mpv_event_log_message`, and its parts are strings.
                let (from, text) = unsafe {
                    let log = &*event.data.cast::<RawLog>();
                    (CStr::from_ptr(log.prefix), CStr::from_ptr(log.text))
                };
                let text = without_links(text.to_string_lossy().trim_end());
                // A shader that this graphics card doesn't take. Nothing is held back under the
                // panes then, so they have to be dark.
                if text.starts_with("Failed executing hook") {
                    state.has_glass = false;
                }
                shared.card_lost |= text.starts_with("Device lost");
                tracing::info!("mpv {}: {text}", from.to_string_lossy());
            }
            event::PROPERTY_CHANGE => {
                // SAFETY: this event's data is an `mpv_event_property`.
                let property = unsafe { &*event.data.cast::<RawProperty>() };
                // SAFETY: its name is a string.
                let name = unsafe { CStr::from_ptr(property.name) }.to_str();
                // SAFETY: the data is of the format it says.
                let value = unsafe { Value::read(property) };
                // At first there's none of most, and mpv says that too.
                let timed = name == Ok("time-pos") && !matches!(value, Value::None);
                match name.unwrap_or_default() {
                    // Its part of a volume that's above what it's told of.
                    "volume" if shared.louder.is_some() => {}
                    "sub-font-size" => {
                        shared.lines.size = value.double().unwrap_or(shared.lines.size)
                    }
                    "sub-margin-y" => {
                        shared.lines.margin = value.double().unwrap_or(shared.lines.margin)
                    }
                    name if event.reply == DETAIL => state.detail(name, value),
                    name => state.set(name, value),
                }
                self.start_right(shared, timed, file);
            }
            _ => {}
        }
    }
}

/// Where in a file of `now` seconds is what was at `start` in one of `was`. None where it is.
fn start_in(start: f64, was: Option<f64>, now: f64) -> Option<f64> {
    /// A film's 24 pictures a second shown as television's 25, which some releases are.
    const FASTER: f64 = 24_000.0 / 1001.0 / 25.0;
    let ratio = was.map(|was| now / was);
    let sped_up = ratio.is_some_and(|ratio| {
        (ratio / FASTER - 1.0).abs() < 0.002 || (ratio * FASTER - 1.0).abs() < 0.002
    });
    // Another cut mostly differs by its credits, so the second is the same. Past its end there's
    // only the share of it to go by.
    if !sped_up && start < now - 1.0 || ratio.is_some_and(|ratio| (ratio - 1.0).abs() < 0.002) {
        return None;
    }
    Some(ratio.map_or(0.0, |ratio| start * ratio).clamp(0.0, now))
}

/// `text` with its web addresses taken out: a stream's is a credential, and logs get passed on.
fn without_links(text: &str) -> String {
    text.split(' ')
        .map(|word| match word.find("://") {
            Some(_) => "<link>",
            None => word,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A property's value; None when it has none just now.
enum Value {
    None,
    Flag(bool),
    Int(i64),
    Double(f64),
    Text(String),
}

impl Value {
    /// # Safety
    /// `property` is as mpv gave it.
    unsafe fn read(property: &RawProperty) -> Self {
        if property.data.is_null() {
            return Self::None;
        }
        // SAFETY: the caller's.
        unsafe {
            match property.format {
                f if f == Format::Flag as i32 => Self::Flag(*property.data.cast::<i32>() != 0),
                f if f == Format::Int as i32 => Self::Int(*property.data.cast()),
                f if f == Format::Double as i32 => Self::Double(*property.data.cast()),
                f if f == Format::String as i32 => Self::Text(
                    CStr::from_ptr(*property.data.cast::<*const c_char>())
                        .to_string_lossy()
                        .into_owned(),
                ),
                _ => Self::None,
            }
        }
    }

    fn double(&self) -> Option<f64> {
        match self {
            Self::Double(value) => Some(*value),
            _ => None,
        }
    }

    fn list<T: DeserializeOwned>(self) -> Vec<T> {
        let Self::Text(json) = self else {
            return vec![];
        };
        serde_json::from_str(&json)
            .inspect_err(|error| tracing::warn!("one of mpv's lists: {error}"))
            .unwrap_or_default()
    }

    fn int(&self) -> i64 {
        match self {
            Self::Int(value) => *value,
            _ => 0,
        }
    }

    fn flag(&self) -> bool {
        matches!(self, Self::Flag(true))
    }
}

impl State {
    /// Whether what's shown is about the last there is. Some files are a little shorter than they
    /// say.
    fn is_at_the_end(&self) -> bool {
        let whole = self.duration.filter(|whole| *whole > 0.0);
        whole.is_none_or(|whole| whole - self.time <= (whole * 0.03).max(10.0))
    }

    fn detail(&mut self, name: &str, value: Value) {
        match value {
            Value::Text(value) => Arc::make_mut(&mut self.details).insert(name.to_owned(), value),
            _ => Arc::make_mut(&mut self.details).remove(name),
        };
    }

    fn set(&mut self, name: &str, value: Value) {
        match name {
            "pause" => self.paused = value.flag(),
            "paused-for-cache" => self.buffering = value.flag(),
            "seeking" => self.seeking = value.flag(),
            "eof-reached" => match (&self.phase, value.flag()) {
                (Phase::Showing, true) if self.is_at_the_end() => self.phase = Phase::Ended,
                // To mpv a server that hangs up is the end of the file too.
                (Phase::Showing, true) => self.phase = Phase::Failed(Failure::Broke),
                (Phase::Ended, false) => self.phase = Phase::Showing,
                _ => {}
            },
            // Frame by frame is more than anyone draws. A tenth of a second is plenty.
            "time-pos" => {
                if let Some(time) = value.double()
                    && ((time - self.time).abs() >= 0.1 || time == 0.0)
                {
                    self.time = time;
                }
            }
            "duration" => self.duration = value.double(),
            "demuxer-cache-time" => {
                let buffered = value.double().unwrap_or(0.0);
                if (buffered - self.buffered).abs() >= 0.5 {
                    self.buffered = buffered;
                }
            }
            "volume" => self.volume = value.double().unwrap_or(self.volume),
            "mute" => self.muted = value.flag(),
            "speed" => self.speed = value.double().unwrap_or(1.0),
            "track-list" => self.tracks = Arc::new(value.list()),
            "chapter-list" => self.chapters = Arc::new(value.list()),
            "dwidth" | "dheight" => {
                let (mut width, mut height) = self.size.unwrap_or_default();
                let side = if name == "dwidth" {
                    &mut width
                } else {
                    &mut height
                };
                *side = value.int() as u32;
                self.size = (width > 0 || height > 0).then_some((width, height));
            }
            "hwdec-current" => {
                self.hardware = match value {
                    Value::Text(name) if name != "no" && !name.is_empty() => Some(name),
                    _ => None,
                }
            }
            "current-vo" => {
                let now = match value {
                    Value::Text(name) if !name.is_empty() => Some(name),
                    _ => None,
                };
                if let Some(now) = &now {
                    tracing::info!("mpv draws with {now}");
                }
                self.has_glass = now.is_some_and(|name| name == "gpu-next");
            }
            "frame-drop-count" => self.dropped_frames = value.int(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn starts_at_the_same_place_in_another_cut() {
        use super::start_in;
        let hour = 3600.0;
        // The same file, one with longer credits, and nothing known.
        assert_eq!(start_in(hour, Some(6000.0), 6001.0), None);
        assert_eq!(start_in(hour, Some(6000.0), 6400.0), None);
        assert_eq!(start_in(hour, None, 6000.0), None);
        // From television, and back.
        let to = start_in(hour, Some(6000.0), 6000.0 * 0.95904).unwrap();
        assert!((to - 3452.5).abs() < 1.0, "{to}");
        let to = start_in(hour, Some(6000.0), 6000.0 / 0.95904).unwrap();
        assert!((to - 3753.7).abs() < 1.0, "{to}");
        // Past its end.
        assert_eq!(start_in(hour, Some(6000.0), 3000.0), Some(1800.0));
        assert_eq!(start_in(hour, None, 3000.0), Some(0.0));
        // Its very end is its end.
        assert_eq!(start_in(5999.9, Some(6000.0), 6000.0), None);
    }

    #[test]
    fn tells_a_notice_from_a_film() {
        use super::is_a_notice;
        let film = 4 << 30;
        assert!(is_a_notice(film, 900_000.0, 10.0));
        // A small copy of a film, a short film as small as it should be, and nothing known.
        assert!(!is_a_notice(film, 90_000_000.0, 5400.0));
        assert!(!is_a_notice(40 << 20, 30_000_000.0, 120.0));
        assert!(!is_a_notice(film, 0.0, 10.0));
    }

    #[test]
    fn turns_colours_round() {
        assert_eq!(super::alpha_first("#FFFF0080"), "#80FFFF00");
        assert_eq!(super::alpha_first("#000000"), "#000000");
    }

    #[test]
    fn logs_no_links() {
        let text = "Failed to open 'https://a.example/key/film.mkv?t=1'. Trying again";
        assert_eq!(
            super::without_links(text),
            "Failed to open <link> Trying again"
        );
    }
}
