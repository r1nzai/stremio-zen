//! Finding releases, and handing one to the player.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use aiostreams::{Known, SearchData, Stream};
use bridge::{Addon, Episode, Title, ToWatch};
use gpui::{AppContext, Context, Window};
use player::Media;
use url::Url;
use zen::{Toast, Tone};

use crate::{
    menus::What,
    root::Root,
    title::{Played, say_instead},
    watch::{Asked, Watch, WatchError, audio_languages},
};

/// Links from a debrid service last hours; what's cached there changes sooner.
const FRESH: Duration = Duration::from_secs(10 * 60);

#[derive(Clone)]
pub enum Streams {
    None,
    Waiting,
    Ready(Arc<SearchData>),
    Failed(String),
}

#[derive(Clone)]
pub struct Found {
    at: Instant,
    data: Arc<SearchData>,
}

/// What to do with what was found: [`Streams::Ready`] or [`Streams::Failed`].
pub type Then = Box<dyn FnOnce(&mut Root, Streams, &mut Window, &mut Context<Root>)>;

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
    format!("{} · S{season} E{number} · {name}", title.name)
}

fn is_aiostreams(addon: &Addon) -> bool {
    aiostreams::Account::from_manifest(&addon.link).is_some()
}

impl Root {
    /// Finds releases of `video` for the title's page, which shows them as they come.
    pub fn find_streams(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &mut self.title else {
            return;
        };
        page.streams = Streams::Waiting;
        let kind = page.title.kind.clone();
        let for_it = video.clone();
        let then: Then = Box::new(move |this, streams, window, cx| {
            // They may be on another episode by now.
            let Some(page) = &mut this.title else {
                return;
            };
            if page.video() != Some(&for_it) {
                return;
            }
            page.streams = streams;
            if std::mem::take(&mut page.play_soon) {
                this.play(None, window, cx);
            }
            cx.notify();
        });
        self.streams_for(&kind, video, then, window, cx);
    }

    /// Asks AIOStreams for `video`, unless it was asked lately or is being asked.
    pub fn streams_for(
        &mut self,
        kind: &str,
        video: String,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.found.retain(|_, found| found.at.elapsed() < FRESH);
        if let Some(found) = self.found.get(&video) {
            let found = Streams::Ready(found.data.clone());
            return then(self, found, window, cx);
        }
        let Some(client) = self.aiostreams.clone() else {
            let why = "Install the AIOStreams addon in your Stremio account to find streams.";
            return then(self, Streams::Failed(why.into()), window, cx);
        };
        if let Some(waiting) = self.asking.get_mut(&video) {
            waiting.push(then);
            return;
        }
        self.asking.insert(video.clone(), vec![then]);
        let asked = Instant::now();
        let job = self.bridge.tokio().spawn({
            let (kind, video) = (kind.to_owned(), video.clone());
            async move { client.search(&kind, &video).await }
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let streams = match answer {
                    Ok(Ok(data)) => {
                        this.speed.searched(asked.elapsed());
                        let found = Found {
                            at: Instant::now(),
                            data: Arc::new(data),
                        };
                        this.found.insert(video.clone(), found.clone());
                        Streams::Ready(found.data)
                    }
                    Ok(Err(error)) => Streams::Failed(error.to_string()),
                    Err(_) => Streams::Failed("The search stopped".into()),
                };
                for then in this.asking.remove(&video).unwrap_or_default() {
                    then(this, streams.clone(), window, cx);
                }
            });
        })
        .detach();
    }

    /// `asks` as `stream` has it, from its beginning. Or why it doesn't play.
    pub fn ask(&self, asks: Asks, stream: &Stream) -> Result<Asked, String> {
        let link = stream.playable().map_err(|why| why.reason().to_owned())?;
        let Asks {
            title,
            video,
            name,
            backdrop,
        } = asks;
        let keep = ToWatch {
            kind: title.kind.clone(),
            title: title.key().to_owned(),
            video,
            addon: match self.addons.iter().find(|addon| is_aiostreams(addon)) {
                Some(addon) => addon.link.clone(),
                // Only with the account that's for testing.
                None => link.clone(),
            },
            link: link.clone(),
            headers: stream.request_headers.clone(),
            hash: stream.video_hash.clone(),
            filename: stream.filename.clone(),
            size: stream.size.map(|size| size as u64),
            binge_group: stream.binge_group.clone(),
        };
        Ok(Asked {
            media: Media {
                url: link.into(),
                headers: stream.request_headers.clone(),
                audio: audio_languages(&self.bridge, title.key()),
                ..Media::default()
            },
            keep,
            title,
            release: stream.clone(),
            name,
            about: stream.summary(),
            backdrop,
        })
    }

    /// Plays it, in the player there is or in a new one.
    pub fn watch_this(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(watch) = self.watch.clone() {
            if watch.read(cx).is_closing() {
                self.next = Some(asked);
            } else {
                watch.update(cx, |watch, cx| {
                    watch.play_instead(asked, cx);
                    watch.grow(window, cx);
                });
            }
            return;
        }
        match Watch::start(&asked.media, window) {
            Ok(playing) => {
                let art = self.art.clone();
                let bridge = self.bridge.clone();
                let watch = cx.new(|cx| Watch::new(playing, asked, art, bridge, window, cx));
                self.start_watching(watch, window, cx);
            }
            Err(WatchError(why)) => {
                Toast::new("The player didn't start")
                    .description(why)
                    .tone(Tone::Negative)
                    .timeout(12_000)
                    .show(window, cx);
            }
        }
    }

    /// Finds the next episode's releases before they're needed.
    pub fn look_ahead(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        self.streams_for("series", video, Box::new(|_, _, _, _| {}), window, cx);
    }

    /// The player wants another episode of what it plays. What's on goes on until there's a
    /// release of it: the same one where there is, large or small as it is now.
    pub fn change_episode(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(watch) = &self.watch else {
            return;
        };
        let title = watch.read(cx).title().clone();
        // Its page keeps up, if that's what is behind.
        let behind = |page: &crate::title::TitlePage| page.title.key() == title.key();
        if self.title.as_ref().is_some_and(behind) {
            self.choose(video.clone(), window, cx);
        }
        let for_it = video.clone();
        let then: Then = Box::new(move |this, streams, window, cx| {
            let Some(watch) = this.watch.clone() else {
                return;
            };
            // They may want yet another by now.
            if watch.read(cx).wants() != Some(&for_it) {
                return;
            }
            let found = match streams {
                Streams::Ready(data) => {
                    // What was chosen for the series, or else what plays now.
                    let now = Known::from(watch.read(cx).release());
                    let key = watch.read(cx).title().key().to_owned();
                    let played = this.bridge.played_of(&key).filter(|p: &Played| p.chosen);
                    let played = played.unwrap_or(Played {
                        what: now.clone(),
                        chosen: false,
                    });
                    match Played::next(Some(&played), true, &data) {
                        Some((choice, takes)) => {
                            let stream = data.results[choice.index].clone();
                            // Once is enough: it's told when it changes.
                            if now.find(std::slice::from_ref(&stream)).is_none() {
                                say_instead(takes, &stream, window, cx);
                            }
                            Ok(stream)
                        }
                        None => Err("AIOStreams has no release of it that plays.".to_owned()),
                    }
                }
                Streams::Failed(why) => Err(why),
                Streams::None | Streams::Waiting => return,
            };
            let asks = watch.read(cx).asks(&for_it);
            let asked = found.and_then(|stream| {
                let asks = asks.ok_or("It isn't in the list of episodes any more.")?;
                this.ask(asks, &stream)
            });
            match asked {
                Ok(mut asked) => {
                    let left = this.bridge.read(|model| model.left(&asked.title));
                    if let Some(left) = left.filter(|left| left.video == for_it) {
                        asked.media.start = left.at;
                        asked.media.start_of = left.whole;
                    }
                    this.later.drop_for(What::StopResuming, &asked.title);
                    this.keep_played(&asked.keep.title, &asked.release, false);
                    watch.update(cx, |watch, cx| watch.play_instead(asked, cx));
                }
                Err(why) => watch.update(cx, |watch, cx| watch.found_nothing(why, cx)),
            }
        });
        self.streams_for(&title.kind, video, then, window, cx);
    }
}
