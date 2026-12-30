//! Which sound and which subtitles, and when the subtitles show: what there is, what's chosen by
//! itself, and what's chosen by hand. How it looks is in `side.rs`.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use bridge::{
    Bridge, ForRelease, ForTitle, Offered, Picked, StremioSays, Subtitles, Tastes, Timing,
};
use gpui::{Context, Task};
use player::{Ear, Library, Phase, Track, TrackKind};
use subtitles::{Cue, Levels, language};
use url::Url;
use zen::{Icon, IconName};

use super::Watch;

/// Larger than any text, and than nearly all subtitles made of pictures.
const LARGEST_FILE: u64 = 50 << 20;
/// Addons get this long before one in a language that's wanted less is taken.
const PATIENCE: Duration = Duration::from_secs(10);
/// Stremio gets this long to say how they fit, before they're listened for.
const ASKING: Duration = Duration::from_secs(6);
/// How often what was heard is looked at.
const LISTENS: Duration = Duration::from_millis(400);
/// As much of the film as is listened to at most, in seconds.
const HEARS: f64 = 480.0;
/// And at least, before it's looked at the first time and between two times.
const ENOUGH: f64 = 40.0;
const MORE: f64 = 12.0;
/// Moved by less than this it's as it was, in seconds.
const SAME: f64 = 0.15;
/// From hearing a line begin to pressing it.
const REACTION: f64 = 0.3;

/// Which subtitles: of the film's own file, or of another.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    InFile(i64),
    /// By its link, or its path.
    File(String),
}

impl Key {
    /// For keeping its timing by, on disk. A link can hold a password, so it isn't written there.
    fn stored(&self) -> String {
        match self {
            Self::InFile(id) => format!("track {id}"),
            Self::File(link) => {
                let start = 0xcbf2_9ce4_8422_2325_u64;
                let add =
                    |sum: u64, byte: u8| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
                format!("file {:016x}", link.bytes().fold(start, add))
            }
        }
    }
}

/// Subtitles there are.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub key: Key,
    /// As `language::code` has it.
    pub lang: String,
    /// What it's called, if anything.
    pub title: String,
    /// The addon's name. Empty for the film's own.
    pub from: String,
    /// `SRT`, `PGS`.
    pub kind: String,
    /// Only what's said in another language than the film's.
    pub forced: bool,
    /// For those who don't hear: with sounds and who speaks.
    pub sdh: bool,
    /// Stremio knows it's for this very file, and how much later it has to show.
    pub fits: Option<f64>,
}

impl Variant {
    fn picked(&self) -> Picked {
        Picked {
            lang: self.lang.clone(),
            title: self.title.clone(),
            from: self.from.clone(),
        }
    }
}

/// A subtitle file that's been fetched or opened.
struct File {
    key: Key,
    path: PathBuf,
    cues: Arc<Vec<Cue>>,
    /// Ours to remove.
    ours: bool,
}

/// Finding where they belong.
pub enum Fitting {
    No,
    /// Stremio is asked first, which takes a moment and hears the whole film.
    Asking(Instant),
    Listening {
        ear: Box<Ear>,
        from: f64,
        /// Seconds.
        heard: f64,
        looked_at: f64,
        /// What the last look said: two in a row have to agree.
        last: Option<subtitles::Fit>,
    },
}

/// What came of something that was asked for.
pub struct Said {
    pub text: String,
    pub undo: Option<Timing>,
}

pub struct Tracks {
    pub title: ForTitle,
    release: ForRelease,
    release_key: String,
    pub tastes: Tastes,
    offered: Vec<Offered>,
    /// Some addons haven't answered yet.
    pub waiting: bool,
    since: Instant,
    pub shown: Option<Key>,
    /// Shown last, for turning them on again.
    was_shown: Option<Key>,
    /// Chosen for this film, by itself or by hand.
    settled: bool,
    audio_settled: bool,
    /// What another mpv has to be told once it has the film: the sound, by its number.
    again: Option<Option<i64>>,
    /// Opened by hand.
    own: Vec<Variant>,
    files: Vec<File>,
    pub fetching: Option<(Key, Task<()>)>,
    /// Why the last one asked for doesn't show.
    pub trouble: Option<String>,
    pub timing: Timing,
    pub audio_delay: f64,
    /// What it was before it was reset, until it's moved again.
    pub audio_was: Option<f64>,
    pub fitting: Fitting,
    _fitting: Option<Task<()>>,
    pub said: Option<Said>,
    /// The lines around this time are listed, for pressing the one that's heard. They stay put
    /// while the film goes on, or the wrong one would be under the pointer.
    pub by_ear: Option<f64>,
    /// The language whose variants show in the menu.
    pub open: Option<String>,
    /// All of them, not only the first few.
    pub all: bool,
}

impl Tracks {
    pub fn new(bridge: &Bridge, title: &str, release: String) -> Self {
        let kept = bridge.set_for(&release);
        Self {
            title: bridge.chosen_for(title),
            audio_delay: kept.audio_delay,
            audio_was: None,
            release: kept,
            release_key: release,
            tastes: bridge.read(|model| model.tastes()),
            offered: vec![],
            waiting: true,
            since: Instant::now(),
            shown: None,
            was_shown: None,
            settled: false,
            audio_settled: false,
            again: None,
            own: vec![],
            files: vec![],
            fetching: None,
            trouble: None,
            timing: Timing::default(),
            fitting: Fitting::No,
            _fitting: None,
            said: None,
            by_ear: None,
            open: None,
            all: false,
        }
    }

    /// The lines of what's shown, when they're known: those in the film's own file aren't.
    pub fn cues(&self) -> Option<Arc<Vec<Cue>>> {
        let shown = self.shown.as_ref()?;
        let file = self.files.iter().find(|file| &file.key == shown)?;
        Some(file.cues.clone())
    }
}

/// Languages for mpv to begin a title in, so that it doesn't start in the wrong one.
pub fn audio_languages(bridge: &Bridge, title: &str) -> Vec<String> {
    let picked = bridge.chosen_for(title).audio.map(|picked| picked.lang);
    let tastes = bridge.read(|model| model.tastes());
    let mut all: Vec<String> = picked
        .into_iter()
        .chain(tastes.audio.into_iter().flatten())
        .filter(|lang| !lang.is_empty())
        .flat_map(|lang| language::codes(&lang))
        .collect();
    all.dedup();
    all
}

impl Drop for Tracks {
    fn drop(&mut self) {
        for file in self.files.iter().filter(|file| file.ours) {
            let _ = std::fs::remove_file(&file.path);
        }
    }
}

/// One of the film's own subtitle tracks.
fn in_file(track: &Track) -> Variant {
    let title = track.title.clone().unwrap_or_default();
    let words = title.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|word| words.contains(word));
    Variant {
        key: Key::InFile(track.id),
        lang: language::code(track.lang.as_deref().unwrap_or_default()),
        from: String::new(),
        kind: match track.codec.as_deref().unwrap_or_default() {
            "subrip" => "SRT".into(),
            "hdmv_pgs_subtitle" => "PGS".into(),
            "dvd_subtitle" => "VobSub".into(),
            "webvtt" => "VTT".into(),
            "mov_text" => "Text".into(),
            other => other.to_uppercase(),
        },
        forced: track.forced || has(&["forced", "signs"]),
        sdh: track.hearing_impaired || has(&["sdh", "hearing", "[cc]", "(cc)"]),
        fits: None,
        title,
    }
}

/// The one to show by itself, of what there is by now. `all` says nothing more is to come.
fn choose(variants: &[Variant], title: &ForTitle, tastes: &Tastes, all: bool) -> Option<Key> {
    let picked = match &title.subtitles {
        Some(Subtitles::Off) => return None,
        Some(Subtitles::On(picked)) => Some(picked),
        None if !tastes.show_subtitles => return None,
        None => None,
    };
    let best = |lang: &str| {
        variants
            .iter()
            .enumerate()
            .filter(|(_, variant)| variant.lang == lang)
            // Few lines in all, so only for whoever picked one before.
            .filter(|(_, variant)| {
                !variant.forced || picked.is_some_and(|picked| picked.title == variant.title)
            })
            .min_by_key(|(order, variant)| {
                let like = picked
                    .map(|picked| (picked.from != variant.from, picked.title != variant.title));
                let source = match (variant.from.is_empty(), variant.fits) {
                    (true, _) => 0,
                    (_, Some(_)) => 1,
                    _ => 2,
                };
                (like, source, variant.sdh, *order)
            })
            .map(|(_, variant)| variant.key.clone())
    };
    let wanted = picked
        .map(|picked| picked.lang.as_str())
        .into_iter()
        .map(str::to_owned);
    let wanted = wanted.chain(
        tastes
            .subtitles
            .iter()
            .flatten()
            .map(|lang| language::code(lang)),
    );
    for lang in wanted {
        let best = best(&lang);
        // An addon that was picked may still answer.
        let came = |picked: &Picked| variants.iter().any(|variant| variant.from == picked.from);
        if best.is_some() && (all || picked.is_none_or(came)) {
            return best;
        }
        // The next language is only for when this one can't be had.
        if !all {
            return None;
        }
    }
    None
}

/// The sound to play, if it should be another than the file's own choice.
fn choose_audio(tracks: &[&Track], title: &ForTitle, tastes: &Tastes) -> Option<i64> {
    let named = |track: &Track| track.title.clone().unwrap_or_default();
    let beside = |track: &Track| {
        let title = named(track).to_lowercase();
        track.visual_impaired
            || ["comment", "descri", "narrat"]
                .iter()
                .any(|word| title.contains(word))
    };
    let of = |lang: &str| {
        tracks
            .iter()
            .filter(|track| language::code(track.lang.as_deref().unwrap_or_default()) == lang)
            .copied()
            .collect::<Vec<_>>()
    };
    if let Some(picked) = &title.audio {
        let same = of(&picked.lang);
        let found = same.iter().find(|track| named(track) == picked.title);
        let found = found
            .or_else(|| same.iter().find(|track| !beside(track)))
            .or(same.first());
        if let Some(track) = found {
            return Some(track.id);
        }
    }
    for lang in tastes.audio.iter().flatten() {
        let same = of(&language::code(lang));
        let own = same.iter().find(|track| track.default && !beside(track));
        if let Some(track) = own.or_else(|| same.iter().find(|track| !beside(track))) {
            return Some(track.id);
        }
    }
    None
}

impl Watch {
    /// All the subtitles there are, the film's own first.
    pub(super) fn variants(&self) -> Vec<Variant> {
        let own = self
            .state
            .tracks
            .iter()
            .filter(|track| track.kind == TrackKind::Subtitle && !track.external)
            .map(in_file);
        let came = self.asked.release.subtitles.iter().map(|file| Variant {
            key: Key::File(file.url.clone()),
            lang: language::code(&file.lang),
            title: String::new(),
            from: self
                .asked
                .release
                .addon
                .clone()
                .unwrap_or_else(|| "AIOStreams".into()),
            kind: String::new(),
            forced: false,
            sdh: false,
            fits: None,
        });
        let offered = self.tracks.offered.iter().map(|file| {
            let title = file.label.clone().unwrap_or_default();
            let words = format!("{} {}", file.lang, title).to_lowercase();
            Variant {
                key: Key::File(file.link.to_string()),
                lang: language::code(&file.lang),
                from: file.from.clone(),
                kind: String::new(),
                forced: words.contains("forced"),
                sdh: words.contains("sdh") || words.contains("hearing"),
                fits: file.fits,
                title,
            }
        });
        let mut all: Vec<Variant> = vec![];
        for variant in own
            .chain(self.tracks.own.iter().cloned())
            .chain(came)
            .chain(offered)
        {
            if all.iter().all(|other| other.key != variant.key) {
                all.push(variant);
            }
        }
        all
    }

    pub(super) fn shown(&self) -> Option<Variant> {
        let shown = self.tracks.shown.as_ref()?;
        self.variants()
            .into_iter()
            .find(|variant| &variant.key == shown)
    }

    /// The file of those that show. The film's own have none.
    pub(super) fn file_shown(&self) -> Option<&Path> {
        let shown = self.tracks.shown.as_ref()?;
        let file = self.tracks.files.iter().find(|file| &file.key == shown)?;
        Some(&file.path)
    }

    pub(super) fn sounds(&self) -> impl Iterator<Item = &Track> {
        let tracks = self.state.tracks.iter();
        tracks.filter(|track| track.kind == TrackKind::Audio)
    }

    /// Chooses what nobody has chosen, once there's enough to choose from. Called whenever there's
    /// more.
    pub(super) fn settle(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state.phase, Phase::Showing) {
            return;
        }
        if let Some(sound) = self.tracks.again.take() {
            self.play_sound(sound, cx);
            if let Some(player) = &self.player {
                player.set_audio_delay(self.tracks.audio_delay);
            }
            self.show(self.tracks.shown.clone(), cx);
        }
        if !self.tracks.audio_settled {
            self.tracks.audio_settled = true;
            let sounds: Vec<&Track> = self.sounds().collect();
            let best = choose_audio(&sounds, &self.tracks.title, &self.tracks.tastes);
            let playing = sounds
                .iter()
                .find(|track| track.selected)
                .map(|track| track.id);
            if best.is_some() && best != playing {
                self.play_sound(best, cx);
            }
            if let Some(player) = &self.player
                && self.tracks.audio_delay != 0.0
            {
                player.set_audio_delay(self.tracks.audio_delay);
            }
        }
        if self.tracks.settled {
            return;
        }
        let all = !self.tracks.waiting || self.tracks.since.elapsed() > PATIENCE;
        let best = choose(
            &self.variants(),
            &self.tracks.title,
            &self.tracks.tastes,
            all,
        );
        if best.is_some() || all {
            self.tracks.settled = true;
            if best.is_some() {
                self.show(best, cx);
            }
        }
    }

    /// Another mpv plays the same film from here on, with the sound and the subtitles there are.
    pub(super) fn choose_again(&mut self) {
        // Unless the one before never got to hear of it.
        if self.tracks.audio_settled && self.tracks.again.is_none() {
            let playing = self.sounds().find(|track| track.selected);
            self.tracks.again = Some(playing.map(|track| track.id));
        }
        self.stop_fitting();
    }

    /// Reads what core has of subtitles.
    pub(super) fn read_tracks(&mut self, cx: &mut Context<Self>) {
        let (tastes, (offered, waiting)) =
            self.bridge.read(|model| (model.tastes(), model.offered()));
        if tastes != self.tracks.tastes {
            self.tracks.tastes = tastes;
            self.look();
            cx.notify();
        }
        if offered != self.tracks.offered || waiting != self.tracks.waiting {
            (self.tracks.offered, self.tracks.waiting) = (offered, waiting);
            cx.notify();
        }
        self.settle(cx);
    }

    /// Plays this sound, and tells mpv alone.
    fn play_sound(&mut self, id: Option<i64>, cx: &mut Context<Self>) {
        if let Some(player) = &self.player {
            player.set_audio(id);
        }
        let sounds = Arc::make_mut(&mut self.state.tracks).iter_mut();
        for track in sounds.filter(|track| track.kind == TrackKind::Audio) {
            track.selected = Some(track.id) == id;
        }
        cx.notify();
    }

    /// Chosen by hand: for the rest of the series too.
    pub(super) fn pick_sound(&mut self, id: i64, cx: &mut Context<Self>) {
        self.play_sound(Some(id), cx);
        let picked = self
            .sounds()
            .find(|track| track.id == id)
            .map(|track| Picked {
                lang: language::code(track.lang.as_deref().unwrap_or_default()),
                title: track.title.clone().unwrap_or_default(),
                from: String::new(),
            });
        self.tracks.title.audio = picked;
        self.keep_choice();
        self.wake(cx);
    }

    pub(super) fn keep_choice(&self) {
        let title = self.asked.keep.title.as_str();
        self.bridge.choose_for(title, self.tracks.title.clone());
    }

    /// Chosen by hand: for the rest of the series too. None turns them off.
    pub(super) fn pick(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        let picked = key.as_ref().and_then(|key| {
            let mut variants = self.variants().into_iter();
            Some(variants.find(|variant| &variant.key == key)?.picked())
        });
        self.tracks.title.subtitles = Some(picked.map_or(Subtitles::Off, Subtitles::On));
        self.tracks.settled = true;
        self.keep_choice();
        self.show(key, cx);
        self.wake(cx);
    }

    /// Off, or on again as they were.
    pub(super) fn toggle_subtitles(&mut self, cx: &mut Context<Self>) {
        let key = if self.tracks.shown.is_some() {
            None
        } else {
            let variants = self.variants();
            let there = |key: &Key| variants.iter().any(|variant| &variant.key == key);
            let as_if_new = ForTitle::default();
            let mut tastes = self.tracks.tastes.clone();
            tastes.show_subtitles = true;
            let was = self.tracks.was_shown.clone().filter(there);
            was.or_else(|| choose(&variants, &as_if_new, &tastes, true))
                .or_else(|| variants.first().map(|variant| variant.key.clone()))
        };
        let on = key.is_some();
        self.pick(key, cx);
        let text = match (on, self.shown()) {
            (true, Some(shown)) => format!("Subtitles: {}", language::name(&shown.lang)),
            (true, None) => "There are no subtitles".into(),
            _ => "Subtitles off".into(),
        };
        self.tell(text, Icon::path("subtitles.svg"), 0.0, cx);
    }

    /// Shows these, fetching them first if they're elsewhere.
    fn show(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        self.tracks.trouble = None;
        self.tracks.said = None;
        self.tracks.by_ear = None;
        self.stop_fitting();
        if key != self.tracks.shown {
            self.tracks.was_shown = self.tracks.shown.take().or(self.tracks.was_shown.take());
        }
        self.tracks.fetching = None;
        self.tracks.timing = key
            .as_ref()
            .map(|key| self.timing_of(key))
            .unwrap_or_default();
        cx.notify();
        let Some(player) = &self.player else {
            return;
        };
        let Some(key) = key else {
            player.set_subtitle(None);
            return;
        };
        player.set_subtitle_timing(self.tracks.timing.delay, self.tracks.timing.speed);
        match &key {
            Key::InFile(id) => player.set_subtitle(Some(*id)),
            Key::File(link) => {
                if let Some(file) = self.tracks.files.iter().find(|file| file.key == key) {
                    let path = file.path.to_string_lossy().into_owned();
                    match self.loaded(&path) {
                        Some(id) => player.set_subtitle(Some(id)),
                        None => player.show_subtitle_file(&path, "", ""),
                    }
                } else {
                    // The ones before mustn't stay under this one's name.
                    player.set_subtitle(None);
                    self.fetch(key.clone(), link.clone(), cx);
                    return;
                }
            }
        }
        self.tracks.shown = Some(key);
        self.make_room();
    }

    /// The track mpv made of a file it was given.
    fn loaded(&self, path: &str) -> Option<i64> {
        // mpv may write the way there differently.
        let name = |path: &str| path.rsplit(['/', '\\']).next().map(str::to_owned);
        let mut tracks = self.state.tracks.iter();
        let track = tracks.find(|track| {
            let from = track.external_filename.as_deref();
            from.is_some_and(|from| name(from) == name(path))
        })?;
        Some(track.id)
    }

    fn timing_of(&self, key: &Key) -> Timing {
        let stored = key.stored();
        let mut set = self.tracks.release.timings.iter();
        if let Some((_, timing)) = set.find(|(known, _)| *known == stored) {
            return *timing;
        }
        let known = self
            .variants()
            .into_iter()
            .find(|variant| &variant.key == key);
        Timing {
            delay: known.and_then(|variant| variant.fits).unwrap_or(0.0),
            speed: 1.0,
        }
    }

    fn fetch(&mut self, key: Key, link: String, cx: &mut Context<Self>) {
        let Ok(link) = Url::parse(&link) else {
            self.tracks.trouble = Some("That one has no address.".into());
            return;
        };
        let job = self.bridge.tokio().spawn(Bridge::fetch(link));
        let task = cx.spawn({
            let key = key.clone();
            async move |this, cx| {
                let came = job.await.unwrap_or_else(|_| Err("It stopped".into()));
                let _ = this.update(cx, |this, cx| {
                    this.tracks.fetching = None;
                    if let Err(why) = came.and_then(|bytes| this.open_fetched(key, &bytes, cx)) {
                        this.tracks.trouble = Some(format!("That one can't be shown. {why}."));
                    }
                    cx.notify();
                });
            }
        });
        self.tracks.fetching = Some((key, task));
    }

    fn open_fetched(
        &mut self,
        key: Key,
        bytes: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let cues = subtitles::read(bytes);
        if cues.is_empty() {
            return Err("There are no subtitles in what its server sent".into());
        }
        let start = String::from_utf8_lossy(&bytes[..bytes.len().min(400)]).into_owned();
        let kind = if start.contains("WEBVTT") {
            "vtt"
        } else if start.contains("[Script Info]") {
            "ass"
        } else {
            "srt"
        };
        let name = format!(
            "stremio-zen-{}-{}.{kind}",
            std::process::id(),
            key.stored().replace(' ', "-")
        );
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).map_err(|error| format!("It can't be written: {error}"))?;
        self.tracks.files.push(File {
            key: key.clone(),
            path,
            cues: Arc::new(cues),
            ours: true,
        });
        self.show(Some(key), cx);
        Ok(())
    }

    /// Shows a file of their own.
    pub(super) fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let key = Key::File(path.to_string_lossy().into_owned());
        let small = std::fs::metadata(&path).map(|file| file.len() <= LARGEST_FILE);
        let read = small.and_then(|small| {
            // A film dropped by mistake isn't read to its end.
            small.then(|| std::fs::read(&path)).transpose()
        });
        let cues = read
            .map(|bytes| subtitles::read(&bytes.unwrap_or_default()))
            .map_err(|error| error.to_string());
        // Kinds that aren't read here (pictures) are still mpv's to show.
        let known = ["sub", "sup", "idx", "smi"];
        let kind = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        match cues {
            Ok(cues) if !cues.is_empty() || known.contains(&kind.as_str()) => {
                // `Film.2020.en.srt`
                let said = name.rsplit(['.', '_', '-', ' ']).next().unwrap_or_default();
                let lang = language::code(said);
                let lang = if language::is_known(&lang) {
                    lang
                } else {
                    String::new()
                };
                self.tracks.own.retain(|own| own.key != key);
                self.tracks.own.push(Variant {
                    key: key.clone(),
                    lang: lang.clone(),
                    title: name,
                    from: "Your file".into(),
                    kind: kind.to_uppercase(),
                    forced: false,
                    sdh: false,
                    fits: None,
                });
                self.tracks.files.retain(|file| file.key != key);
                self.tracks.files.push(File {
                    key: key.clone(),
                    path,
                    cues: Arc::new(cues),
                    ours: false,
                });
                self.tracks.open = Some(lang);
                self.tracks.settled = true;
                self.show(Some(key), cx);
            }
            Ok(_) => self.tracks.trouble = Some(format!("There are no subtitles in {name}.")),
            Err(why) => self.tracks.trouble = Some(format!("{name} can't be opened: {why}.")),
        }
        self.wake(cx);
    }

    /// When they show, from now on and the next time this release is watched.
    pub(super) fn set_timing(&mut self, timing: Timing, cx: &mut Context<Self>) {
        let Some(key) = &self.tracks.shown else {
            return;
        };
        let timing = Timing {
            delay: (timing.delay * 1000.0).round() / 1000.0,
            ..timing
        };
        let stored = key.stored();
        self.tracks.timing = timing;
        self.tracks
            .release
            .timings
            .retain(|(known, _)| *known != stored);
        // As it comes, unless that isn't how it would come up the next time.
        if self.timing_of(&key.clone()) != timing {
            self.tracks.release.timings.push((stored, timing));
        }
        let release = self.tracks.release.clone();
        self.bridge.set_release(&self.tracks.release_key, release);
        if let Some(player) = &self.player {
            player.set_subtitle_timing(timing.delay, timing.speed);
        }
        self.wake(cx);
    }

    /// By keys or buttons, so many seconds later.
    pub(super) fn move_subtitles(&mut self, by: f64, cx: &mut Context<Self>) {
        if self.tracks.shown.is_none() {
            return;
        }
        self.stop_fitting();
        self.tracks.said = None;
        let mut timing = self.tracks.timing;
        timing.delay = ((timing.delay + by) * 100.0).round() / 100.0;
        self.set_timing(timing, cx);
        if self.side.is_none() {
            let text = format!("Subtitles {}", in_words(timing.delay));
            self.tell(text, Icon::path("subtitles.svg"), 0.0, cx);
        }
    }

    pub(super) fn move_sound(&mut self, to: f64, cx: &mut Context<Self>) {
        let to = (to * 100.0).round() / 100.0;
        self.tracks.audio_was = None;
        self.tracks.audio_delay = to;
        self.tracks.release.audio_delay = to;
        let release = self.tracks.release.clone();
        self.bridge.set_release(&self.tracks.release_key, release);
        if let Some(player) = &self.player {
            player.set_audio_delay(to);
        }
        self.wake(cx);
    }

    pub(super) fn reset_sound(&mut self, cx: &mut Context<Self>) {
        let was = self.tracks.audio_delay;
        self.move_sound(0.0, cx);
        self.tracks.audio_was = Some(was);
    }

    /// The line that begins at `start` in the file is heard now.
    pub(super) fn heard_line(&mut self, start: f64, cx: &mut Context<Self>) {
        let was = self.tracks.timing;
        let now = self.state.time - if self.state.paused { 0.0 } else { REACTION };
        let timing = Timing {
            delay: now - start * was.speed,
            ..was
        };
        self.set_timing(timing, cx);
        self.tracks.said = Some(Said {
            text: format!("Now they show {}.", in_words(self.tracks.timing.delay)),
            undo: Some(was),
        });
        self.tracks.by_ear = None;
        cx.notify();
    }

    pub(super) fn stop_fitting(&mut self) {
        self.tracks._fitting = None;
        // Letting go of an ear waits for its mpv.
        if let Fitting::Listening { ear, .. } =
            std::mem::replace(&mut self.tracks.fitting, Fitting::No)
        {
            std::thread::spawn(move || drop(ear));
        }
    }

    /// Finds where what's shown belongs, by itself.
    pub(super) fn fit(&mut self, cx: &mut Context<Self>) {
        self.stop_fitting();
        self.tracks.said = None;
        self.tracks.by_ear = None;
        cx.notify();
        let Some(key) = self.tracks.shown.clone() else {
            return;
        };
        if self.tracks.cues().is_none_or(|cues| cues.is_empty()) {
            let text = match key {
                Key::InFile(_) => {
                    "These come with the film's own file, so they should fit as they are. If they \
                     don't, move them with the buttons."
                }
                Key::File(_) => "Its lines can't be read here. Move them with the buttons.",
            };
            self.said(text, None);
            return;
        }
        let link = Key::File;
        let offered = self.tracks.offered.iter();
        let known = offered
            .clone()
            .find(|file| link(file.link.to_string()) == key)
            .cloned();
        let premium = self.bridge.read(|model| model.has_premium());
        match known.filter(|file| file.known_to_stremio && premium) {
            Some(file) => {
                self.tracks.fitting = Fitting::Asking(Instant::now());
                self.bridge.ask_how_it_fits(&file);
            }
            None => self.listen_in(),
        }
        self.tracks._fitting = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LISTENS).await;
                let goes_on = this.update(cx, |this, cx| this.fitting_goes_on(cx));
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn said(&mut self, text: impl Into<String>, undo: Option<Timing>) {
        self.tracks.said = Some(Said {
            text: text.into(),
            undo,
        });
    }

    /// Opens an ear, a little before where it is: that's what whoever asked is looking at.
    fn listen_in(&mut self) {
        let whole = self.state.duration.unwrap_or(f64::MAX);
        let from = (self.state.time - 30.0).min(whole - HEARS).max(0.0);
        let sound = self.sounds().find(|track| track.selected).cloned();
        let ear = Library::load()
            .map_err(|missing| missing.to_string())
            .and_then(|library| {
                Ear::listen(&library, &self.asked.media, sound.as_ref(), from, HEARS)
                    .map_err(|failure| failure.reason())
            });
        match ear {
            Ok(ear) => {
                self.tracks.fitting = Fitting::Listening {
                    ear: Box::new(ear),
                    from,
                    heard: 0.0,
                    looked_at: 0.0,
                    last: None,
                }
            }
            Err(why) => {
                self.tracks.fitting = Fitting::No;
                self.said(format!("The film can't be listened to. {why}"), None);
            }
        }
    }

    /// Whether there's more to do.
    fn fitting_goes_on(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(cues) = self.tracks.cues() else {
            return false;
        };
        cx.notify();
        match &mut self.tracks.fitting {
            Fitting::No => false,
            Fitting::Asking(since) => {
                let late = since.elapsed() > ASKING;
                let says = self.bridge.read(|model| model.stremio_says());
                if says == StremioSays::Waiting && !late {
                    return true;
                }
                let shown = self.shown();
                let fits = shown.and_then(|variant| variant.fits);
                if let Some(delay) = fits.filter(|_| says == StremioSays::Known) {
                    tracing::info!("subtitles fitted by Stremio");
                    self.fitted(Timing { delay, speed: 1.0 }, cx);
                    return false;
                }
                self.listen_in();
                true
            }
            Fitting::Listening {
                ear,
                from,
                heard,
                looked_at,
                last,
            } => {
                let from = *from;
                let (db, more) = ear.heard();
                *heard = db.len() as f64 * player::LEVEL_EACH;
                let due = *heard >= ENOUGH && (*heard >= *looked_at + MORE || !more);
                if due {
                    *looked_at = *heard;
                    let levels = Levels {
                        from,
                        db: db.to_vec(),
                    };
                    let fit = subtitles::fit(&levels, &cues);
                    let same = |a: subtitles::Fit, b: subtitles::Fit| {
                        a.speed == b.speed && (a.delay - b.delay).abs() < 0.3
                    };
                    let agree = match (fit, *last) {
                        (Some(now), Some(before)) => same(now, before),
                        // Nothing more will come to compare it with.
                        (Some(_), None) => !more,
                        _ => false,
                    };
                    *last = fit;
                    if let Some(fit) = fit.filter(|_| agree) {
                        tracing::info!("subtitles fitted after hearing {:.0} s", *heard);
                        let timing = Timing {
                            delay: fit.delay,
                            speed: fit.speed,
                        };
                        self.fitted(timing, cx);
                        return false;
                    }
                }
                if more {
                    return true;
                }
                tracing::info!("subtitles not fitted after hearing {:.0} s", *heard);
                let text = if *heard < ENOUGH {
                    "Not enough of the film could be listened to. Match a line by ear instead."
                } else {
                    "It isn't clear where these belong, so nothing was moved. They may be for \
                     another cut: try others, or match a line by ear."
                };
                self.stop_fitting();
                self.said(text, None);
                false
            }
        }
    }

    fn fitted(&mut self, timing: Timing, cx: &mut Context<Self>) {
        self.stop_fitting();
        let was = self.tracks.timing;
        let stays = was.speed == timing.speed && (was.delay - timing.delay).abs() < SAME;
        if stays {
            self.said("They fit as they are.", None);
            return;
        }
        self.set_timing(timing, cx);
        let text = if timing.speed == 1.0 {
            format!("They fit now: {}.", in_words(timing.delay))
        } else {
            "They fit now. They were made for a film that runs at another speed.".into()
        };
        self.said(text, Some(was));
        if self.side.is_none() {
            self.tell(
                "Subtitles fit now".into(),
                Icon::new(IconName::CheckMicro),
                0.0,
                cx,
            );
        }
    }

    /// It may have been found by ear, line by line.
    pub(super) fn reset_timing(&mut self, cx: &mut Context<Self>) {
        self.stop_fitting();
        let was = self.tracks.timing;
        self.set_timing(Timing::default(), cx);
        self.said("They're timed as they came.", Some(was));
    }

    pub(super) fn undo_timing(&mut self, cx: &mut Context<Self>) {
        if let Some(was) = self.tracks.said.take().and_then(|said| said.undo) {
            self.set_timing(was, cx);
        }
    }
}

/// `1.2 s later`, `on time`.
pub fn in_words(delay: f64) -> String {
    let text = format!("{:.2}", delay.abs());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "0" => "on time".into(),
        text if delay > 0.0 => format!("{text} s later"),
        text => format!("{text} s earlier"),
    }
}

/// `English 5.1`, for the bar.
pub fn sound_in_short(track: &Track) -> String {
    let lang = language::code(track.lang.as_deref().unwrap_or_default());
    let mut parts = vec![];
    if !lang.is_empty() {
        parts.push(language::name(&lang));
    }
    parts.extend(channels(track));
    if parts.is_empty() {
        return "Sound".into();
    }
    parts.join(" ")
}

/// Its language, or what it's called when nothing says which.
pub fn sound_name(track: &Track) -> String {
    let lang = language::code(track.lang.as_deref().unwrap_or_default());
    match (&track.title, lang.is_empty()) {
        (Some(title), true) => title.clone(),
        (None, true) => format!("Track {}", track.id),
        _ => language::name(&lang),
    }
}

/// `Dolby TrueHD Atmos · 7.1 · Commentary`.
pub fn sound_details(track: &Track) -> String {
    let named = sound_name(track);
    let mut parts = vec![];
    parts.extend(codec(track));
    parts.extend(channels(track));
    let title = track
        .title
        .clone()
        .filter(|title| !title.eq_ignore_ascii_case(&named));
    parts.extend(title);
    parts.join(" · ")
}

fn channels(track: &Track) -> Option<String> {
    Some(match track.channels? {
        0 => return None,
        1 => "Mono".into(),
        2 => "Stereo".into(),
        6 => "5.1".into(),
        8 => "7.1".into(),
        other => format!("{other} channels"),
    })
}

fn codec(track: &Track) -> Option<String> {
    let profile = track.codec_profile.as_deref().unwrap_or_default();
    // The title often says what mpv's version doesn't.
    let title = track.title.as_deref().unwrap_or_default().to_lowercase();
    let atmos = profile.contains("Atmos") || title.contains("atmos");
    let name = match track.codec.as_deref()? {
        "truehd" => "Dolby TrueHD",
        "eac3" => "Dolby Digital Plus",
        "ac3" => "Dolby Digital",
        "dts" if profile.contains("MA") || title.contains("dts-hd ma") => "DTS-HD MA",
        "dts" if profile.contains("DTS-HD") => "DTS-HD",
        "dts" => "DTS",
        "aac" => "AAC",
        "flac" => "FLAC",
        "opus" => "Opus",
        "vorbis" => "Vorbis",
        "mp3" => "MP3",
        codec if codec.starts_with("pcm") => "PCM",
        other => return Some(other.to_uppercase()),
    };
    Some(if atmos {
        format!("{name} Atmos")
    } else {
        name.to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(json: serde_json::Value) -> Track {
        serde_json::from_value(json).unwrap()
    }

    fn tastes(subtitles: [Option<&str>; 2], audio: [Option<&str>; 2]) -> Tastes {
        Tastes {
            audio: audio.map(|lang| lang.map(str::to_owned)),
            subtitles: subtitles.map(|lang| lang.map(str::to_owned)),
            show_subtitles: true,
            size: 100,
            up: 5,
            text: String::new(),
            outline: String::new(),
            behind: String::new(),
            bold: false,
            over_theirs: false,
            only_wanted: false,
        }
    }

    fn variant(key: &str, lang: &str, from: &str) -> Variant {
        Variant {
            key: Key::File(key.into()),
            lang: lang.into(),
            title: String::new(),
            from: from.into(),
            kind: String::new(),
            forced: false,
            sdh: false,
            fits: None,
        }
    }

    fn chosen(key: &str) -> Option<Key> {
        Some(Key::File(key.into()))
    }

    #[test]
    fn shows_the_best_there_is_in_a_wanted_language() {
        let tastes = tastes([Some("eng"), Some("hin")], [None, None]);
        let nobody = ForTitle::default();
        let hindi = variant("hindi", "hin", "");
        // English may still come.
        assert_eq!(
            choose(std::slice::from_ref(&hindi), &nobody, &tastes, false),
            None
        );
        assert_eq!(
            choose(std::slice::from_ref(&hindi), &nobody, &tastes, true),
            chosen("hindi")
        );
        let forced = Variant {
            forced: true,
            ..variant("forced", "eng", "")
        };
        let sdh = Variant {
            sdh: true,
            ..variant("sdh", "eng", "")
        };
        let addon = variant("addon", "eng", "OpenSubtitles");
        let fits = Variant {
            fits: Some(0.0),
            ..variant("fits", "eng", "OpenSubtitles")
        };
        let mut all = vec![hindi, forced, addon];
        assert_eq!(choose(&all, &nobody, &tastes, false), chosen("addon"));
        all.push(fits);
        assert_eq!(choose(&all, &nobody, &tastes, false), chosen("fits"));
        all.push(sdh);
        assert_eq!(choose(&all, &nobody, &tastes, false), chosen("sdh"));
        all.push(variant("own", "eng", ""));
        assert_eq!(choose(&all, &nobody, &tastes, false), chosen("own"));
    }

    #[test]
    fn follows_what_was_picked_for_the_series() {
        let tastes = tastes([Some("eng"), None], [None, None]);
        let on = |from: &str, lang: &str| ForTitle {
            subtitles: Some(Subtitles::On(Picked {
                lang: lang.into(),
                title: String::new(),
                from: from.into(),
            })),
            ..ForTitle::default()
        };
        let all = [
            variant("own", "eng", ""),
            variant("addon", "eng", "OpenSubtitles"),
            variant("tamil", "tam", "OpenSubtitles"),
        ];
        assert_eq!(
            choose(&all, &on("OpenSubtitles", "eng"), &tastes, true),
            chosen("addon")
        );
        assert_eq!(choose(&all, &on("", "tam"), &tastes, true), chosen("tamil"));
        // It hasn't answered yet, and then it has nothing.
        let own = &all[..1];
        assert_eq!(
            choose(own, &on("OpenSubtitles", "eng"), &tastes, false),
            None
        );
        assert_eq!(
            choose(own, &on("OpenSubtitles", "eng"), &tastes, true),
            chosen("own")
        );
        // Not to be had this time.
        assert_eq!(choose(&all, &on("", "fre"), &tastes, true), chosen("own"));
        let off = ForTitle {
            subtitles: Some(Subtitles::Off),
            ..ForTitle::default()
        };
        assert_eq!(choose(&all, &off, &tastes, true), None);
    }

    #[test]
    fn plays_the_film_and_not_the_commentary() {
        let tracks = [
            track(
                serde_json::json!({"id": 1, "type": "audio", "lang": "eng", "title": "Commentary with the director"}),
            ),
            track(serde_json::json!({"id": 2, "type": "audio", "lang": "hin", "default": true})),
            track(
                serde_json::json!({"id": 3, "type": "audio", "lang": "en", "title": "Surround 5.1"}),
            ),
        ];
        let tracks: Vec<&Track> = tracks.iter().collect();
        let english = tastes([None, None], [Some("eng"), None]);
        let nobody = ForTitle::default();
        assert_eq!(choose_audio(&tracks, &nobody, &english), Some(3));
        assert_eq!(
            choose_audio(&tracks, &nobody, &tastes([None, None], [Some("jpn"), None])),
            None
        );
        let picked = |lang: &str, title: &str| ForTitle {
            audio: Some(Picked {
                lang: lang.into(),
                title: title.into(),
                from: String::new(),
            }),
            ..ForTitle::default()
        };
        assert_eq!(choose_audio(&tracks, &picked("hin", ""), &english), Some(2));
        let comments = picked("eng", "Commentary with the director");
        assert_eq!(choose_audio(&tracks, &comments, &english), Some(1));
        assert_eq!(
            choose_audio(&tracks, &picked("eng", "Another"), &english),
            Some(3)
        );
    }

    #[test]
    fn says_what_a_sound_is() {
        let atmos = track(
            serde_json::json!({"id": 1, "type": "audio", "lang": "eng", "codec": "truehd",
            "demux-channel-count": 8, "title": "TrueHD Atmos 7.1"}),
        );
        assert_eq!(sound_in_short(&atmos), "English 7.1");
        assert_eq!(sound_name(&atmos), "English");
        assert_eq!(
            sound_details(&atmos),
            "Dolby TrueHD Atmos · 7.1 · TrueHD Atmos 7.1"
        );
        let bare = track(serde_json::json!({"id": 4, "type": "audio"}));
        assert_eq!(
            (sound_name(&bare), sound_in_short(&bare)),
            ("Track 4".into(), "Sound".into())
        );
    }

    #[test]
    fn says_how_late_in_words() {
        assert_eq!(in_words(0.0), "on time");
        assert_eq!(in_words(1.25), "1.25 s later");
        assert_eq!(in_words(-0.5), "0.5 s earlier");
        assert_eq!(in_words(10.0), "10 s later");
    }
}
