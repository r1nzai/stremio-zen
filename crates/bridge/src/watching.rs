//! Keeping where a film or episode is left, in core's library and from there in the account.
//!
//! Core's own player model does the counting, as in the official apps: what's watched, what comes
//! next and what to resume. See `specs/player.md`, "Where it was left".

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use stremio_core::{
    constants::{META_RESOURCE_NAME, STREAM_RESOURCE_NAME, SUBTITLES_RESOURCE_NAME},
    models::{common::Loadable, player::Selected},
    runtime::{
        Env, EnvFutureExt,
        msg::{Action, ActionLoad, ActionPlayer},
    },
    types::{
        addon::{ResourcePath, ResourceRequest},
        library::{LibraryBucket, LibraryItem},
        player::VideoParams,
        profile::UID,
        resource::{Stream, StreamSource},
    },
};
use url::Url;

use crate::{AppModel, Bridge, DesktopEnv, Field, Scope, Title};

/// How often core hears the time while it plays on. After a crash this much is lost.
const EACH: Duration = Duration::from_secs(5);
/// More than it can have played since it was last looked at: somebody moved it.
const JUMP: f64 = 3.0;
/// Subtitles are asked for without the file's hash if it takes longer than this.
const PATIENCE: Duration = Duration::from_secs(4);
/// Our own file beside core's.
pub(crate) const LEFT: &str = "stremio_zen_left";

/// What's played, as core wants to know it.
#[derive(Clone, Debug, PartialEq)]
pub struct ToWatch {
    /// `movie` or `series`.
    pub kind: String,
    /// The id its page was opened with: [`crate::Title::key`].
    pub title: String,
    /// The film's or the episode's id.
    pub video: String,
    /// The addon the stream came from. It can hold a password: not for the log.
    pub addon: Url,
    pub link: Url,
    /// What its server wants to be asked with.
    pub headers: HashMap<String, String>,
    /// What OpenSubtitles knows the file by. Worked out from the file when nobody said.
    pub hash: Option<String>,
    pub filename: Option<String>,
    pub size: Option<u64>,
    /// Releases with the same one follow each other from episode to episode.
    pub binge_group: Option<String>,
}

/// How far it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub time: f64,
    pub duration: Option<f64>,
    pub speed: f64,
    pub paused: bool,
    pub ended: bool,
}

/// Something being watched. Tell it the time as often as you like; letting go of it saves it. One
/// at a time: let go of the last before the next plays.
pub struct Watching {
    bridge: Bridge,
    what: ToWatch,
    /// Core knows of it: from its first picture on. A link that doesn't open changes nothing.
    begun: bool,
    /// The last moment there was, and when.
    last: Option<(Moment, Instant)>,
    told: Option<Instant>,
    paused: Option<bool>,
    ended: bool,
}

/// Where a title was left.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    /// The episode, or the film.
    pub video: String,
    /// Seconds in. 0 when there's nothing to resume.
    pub at: f64,
    /// 0 to 1.
    pub progress: f32,
    /// How long the file was, in seconds. Another release of it may not be.
    pub whole: Option<f64>,
    /// `at` was worked out from `progress` alone, which is all that whoever told it knew.
    pub rough: bool,
    /// When it was last watched.
    pub when: Option<DateTime<Utc>>,
}

/// The last position, on disk for when the app doesn't get to say it's done.
#[derive(Serialize, Deserialize)]
pub(crate) struct OnDisk {
    uid: UID,
    item: LibraryItem,
}

impl Left {
    /// How long there's still to go, if it's known how long it is.
    pub fn minutes(&self) -> Option<u32> {
        let left = (self.whole? - self.at) / 60.0;
        (left > 0.0).then_some(left.ceil() as u32)
    }
}

impl Bridge {
    pub fn watching(&self, what: ToWatch) -> Watching {
        Watching {
            bridge: self.clone(),
            what,
            begun: false,
            last: None,
            told: None,
            paused: None,
            ended: false,
        }
    }

    pub(crate) fn tell(&self, action: ActionPlayer) {
        self.dispatch(Some(Field::Player), Action::Player(action));
    }

    /// Writes the position to disk alone. Core sends it to the account every three minutes, on
    /// pausing and at the end; more would be a request to Stremio each time.
    fn keep_on_disk(&self) {
        let left = self.read(|model| {
            Some(OnDisk {
                uid: model.ctx.profile.uid(),
                item: model.player.library_item.clone()?,
            })
        });
        if let Some(mut left) = left {
            left.item.mtime = DesktopEnv::now();
            write(Some(&left));
        }
    }
}

fn write(left: Option<&OnDisk>) {
    let writes = DesktopEnv::set_storage(LEFT, left);
    DesktopEnv::exec_sequential(
        async move {
            if let Err(error) = writes.await {
                tracing::warn!("the position couldn't be written: {error}");
            }
        }
        .boxed_env(),
    );
}

/// Puts a position that a crash left behind where it belongs, unless there's a newer one. Says
/// whether it did.
pub(crate) fn recover(library: &mut LibraryBucket, left: Option<OnDisk>) -> bool {
    let Some(left) = left.filter(|left| left.uid == library.uid) else {
        return false;
    };
    let newer = |kept: &LibraryItem| kept.mtime >= left.item.mtime;
    if library.items.get(&left.item.id).is_some_and(newer) {
        return false;
    }
    library.merge_items(vec![left.item]);
    true
}

impl Watching {
    /// Core knows what's being watched.
    pub fn has_begun(&self) -> bool {
        self.begun
    }

    pub fn follow(&mut self, now: Moment) {
        if !self.begun {
            self.begin();
        }
        // Core knows the title once its addon has described it, which takes a moment at most.
        let kept = self.bridge.read(|model| {
            let state = &model.player.library_item.as_ref()?.state;
            let same = state.video_id.as_ref() == Some(&self.what.video);
            Some(if same {
                state.time_offset as f64 / 1000.0
            } else {
                0.0
            })
        });
        let Some(kept) = kept else {
            return;
        };
        let at = Instant::now();
        let moved = match &self.last {
            Some((last, when)) => {
                let played = when.elapsed().as_secs_f64() * last.speed.max(now.speed);
                now.time < last.time - 1.0 || now.time > last.time + played + JUMP
            }
            None => now.time > kept + JUMP,
        };
        let stopped = self.paused != Some(now.paused);
        let ended = now.ended && !self.ended;
        let due = self.told.is_none_or(|told| told.elapsed() >= EACH);
        if moved && let Some((last, _)) = self.last {
            // What was seen before the jump counts, and what was jumped over doesn't.
            self.time(last);
        }
        self.last = Some((now, at));
        // Core only ever takes a time as going on. Back is a seek, also when a change to the
        // library has given it an older position to go by.
        if moved || kept > now.time + 1.0 {
            let (time, duration) = in_ms(now);
            self.bridge.tell(ActionPlayer::Seek {
                time,
                duration,
                device: String::new(),
            });
        }
        if moved || stopped || ended || due {
            self.time(now);
            self.told = Some(at);
        }
        if stopped {
            self.paused = Some(now.paused);
            self.bridge
                .tell(ActionPlayer::PausedChanged { paused: now.paused });
        }
        if ended {
            self.bridge.tell(ActionPlayer::Ended);
        }
        self.ended = now.ended;
        if moved || stopped || ended || due {
            self.bridge.keep_on_disk();
        }
    }

    /// It stopped by itself, before the end.
    pub fn broke(&mut self) {
        if self.begun {
            self.bridge.tell(ActionPlayer::PlaybackFailed);
        }
    }

    fn time(&self, at: Moment) {
        let (time, duration) = in_ms(at);
        self.bridge.tell(ActionPlayer::TimeChanged {
            time,
            duration,
            device: String::new(),
        });
    }

    fn begin(&mut self) {
        let what = &self.what;
        let Some(stream) = stream(what) else {
            return;
        };
        self.begun = true;
        let described_by = self.bridge.read(|model| model.describes(what));
        let path = ResourcePath::without_extra(STREAM_RESOURCE_NAME, &what.kind, &what.video);
        let selected = Selected {
            stream,
            stream_request: Some(ResourceRequest::new(what.addon.clone(), path)),
            meta_request: described_by,
            subtitles_path: Some(ResourcePath::without_extra(
                SUBTITLES_RESOURCE_NAME,
                &what.kind,
                &what.video,
            )),
        };
        self.bridge.dispatch(
            Some(Field::Player),
            Action::Load(ActionLoad::Player(Box::new(selected))),
        );
        self.describe_file();
    }

    /// Tells core which file it is. With that it asks the addons for subtitles, once, so they're
    /// asked with all there is to know. And it asks Stremio when the opening titles are, for an
    /// account with premium.
    fn describe_file(&self) {
        let (bridge, what) = (self.bridge.clone(), self.what.clone());
        DesktopEnv::shared().tokio.spawn(async move {
            let hash = match what.hash.clone() {
                Some(hash) => Some(hash),
                None => tokio::time::timeout(PATIENCE, crate::offered::hash_of(&what))
                    .await
                    .unwrap_or_default(),
            };
            // Something else may play by now.
            if !bridge.read(|model| model.plays(&what)) {
                return;
            }
            tracing::info!(
                "the file's hash is {}known",
                if hash.is_some() { "" } else { "not " }
            );
            bridge.tell(ActionPlayer::VideoParamsChanged {
                video_params: Some(VideoParams {
                    hash,
                    size: what.size,
                    filename: what.filename.clone(),
                    fps_milli: None,
                    embedded_subtitle_signature: None,
                }),
            });
        });
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        if !self.begun {
            return;
        }
        if let Some((last, _)) = self.last {
            self.time(last);
        }
        // Core counts what was played. Whoever skipped about in it and saw the end has seen it.
        let uncounted = self.ended
            && self.bridge.read(|model| {
                let item = model.player.library_item.as_ref();
                item.is_some_and(|item| !item.is_live() && item.state.flagged_watched == 0)
            });
        let show = self.bridge.show_playing().filter(|_| uncounted);
        // What core says of it comes a moment later, and the app may be closing.
        let sending = self.bridge.sending();
        DesktopEnv::shared().tokio.spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            drop(sending);
        });
        self.bridge.dispatch(Some(Field::Player), Action::Unload);
        if uncounted {
            let title = Title {
                id: self.what.title.clone(),
                kind: self.what.kind.clone(),
                ..Title::default()
            };
            if title.kind == "movie" {
                self.bridge.set_watched(&title, true);
            } else if let Some(show) = show {
                let this = Scope::Episode(self.what.video.clone());
                self.bridge.mark(&title, &show, &this, true);
            }
        }
        // The library has it now.
        write(None);
    }
}

impl AppModel {
    /// Whether that's what core has as playing.
    fn plays(&self, what: &ToWatch) -> bool {
        self.player.selected.as_ref().is_some_and(|selected| {
            let video = selected.stream_request.as_ref().map(|asked| &asked.path.id);
            video == Some(&what.video)
                && matches!(&selected.stream.source, StreamSource::Url { url } if url == &what.link)
        })
    }

    /// The addon that describes it: the one whose words are on its page.
    fn describes(&self, what: &ToWatch) -> Option<ResourceRequest> {
        let answers = || {
            let answers = self.meta_details.meta_items.iter();
            answers.filter(|answer| answer.request.path.id == what.title)
        };
        let ready = |content: &Option<Loadable<_, _>>| matches!(content, Some(Loadable::Ready(_)));
        let path = ResourcePath::without_extra(META_RESOURCE_NAME, &what.kind, &what.title);
        let could = || {
            let addon = self
                .there()
                .find(|addon| addon.manifest.is_resource_supported(&path))?;
            Some(ResourceRequest::new(addon.transport_url.clone(), path))
        };
        answers()
            .find(|answer| ready(&answer.content))
            .or_else(|| answers().next())
            .map(|answer| answer.request.clone())
            .or_else(could)
    }

    /// The library's record of it, with what's playing now up to the second.
    pub(crate) fn live<'a>(&'a self, item: &'a LibraryItem) -> &'a LibraryItem {
        let playing = self.player.library_item.as_ref();
        playing
            .filter(|playing| playing.id == item.id)
            .unwrap_or(item)
    }
}

/// Milliseconds in, or 0 if it hasn't been begun. Core has a series stand at 1 when it goes on to
/// an episode, as what's at 0 isn't in Continue watching. That's no place that anybody left it at,
/// and the length beside it is still the last episode's.
pub(crate) fn place(item: &LibraryItem) -> u64 {
    Some(item.state.time_offset)
        .filter(|at| *at > 1)
        .unwrap_or_default()
}

pub(crate) fn left(item: &LibraryItem) -> Left {
    let (at, whole) = (place(item), item.state.duration);
    let begun = at > 0 && whole > 0;
    Left {
        video: item
            .state
            .video_id
            .clone()
            .unwrap_or_else(|| item.id.clone()),
        at: at as f64 / 1000.0,
        progress: if begun {
            (at as f64 / whole as f64) as f32
        } else {
            0.0
        },
        whole: begun.then_some(whole as f64 / 1000.0),
        rough: false,
        when: item.state.last_watched,
    }
}

fn in_ms(at: Moment) -> (u64, u64) {
    let ms = |seconds: f64| (seconds.max(0.0) * 1000.0) as u64;
    (ms(at.time), ms(at.duration.unwrap_or_default()))
}

/// Without the file's name and size: core would ask for subtitles with those alone, and then again.
fn stream(what: &ToWatch) -> Option<Stream> {
    serde_json::from_value(serde_json::json!({
        "url": what.link,
        "behaviorHints": { "bingeGroup": what.binge_group },
    }))
    .inspect_err(|error| tracing::warn!("core doesn't take this stream: {error}"))
    .ok()
}
