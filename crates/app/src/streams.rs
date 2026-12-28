//! Finding releases, and handing one to the player.

use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use aiostreams::{Known, Note, Said, SearchData, Stream, SubtitleFile};
use bridge::{Addon, Episode, Leads, PlainStream, Title, ToWatch};
use gpui::{AppContext, Context, Window};
use player::Media;
use url::Url;
use zen::{Toast, Tone};

use crate::{
    menus::What,
    root::Root,
    title::{Played, say_instead},
    trakt::Following,
    watch::{Asked, Watch, WatchError, audio_languages},
    who::Since,
};

/// Links from a debrid service last hours; what's cached there changes sooner.
const FRESH: Duration = Duration::from_secs(10 * 60);

#[derive(Clone)]
pub enum Streams {
    None,
    Waiting,
    Ready(Arc<SearchData>),
    /// None of the addons has any, of anything.
    Nobody,
    Failed(String),
}

/// What the addons have of one film or episode, as far as they've answered.
pub struct Found {
    at: Instant,
    /// AIOStreams' own first, then the others' as they come: nothing that's there moves.
    data: Arc<SearchData>,
    /// AIOStreams is still to answer.
    first: bool,
    /// How many are, with it.
    waiting: usize,
    /// Why AIOStreams has nothing.
    trouble: Option<String>,
    thens: Vec<Then>,
}

impl Found {
    /// What there is to show. AIOStreams' answer is waited for, and all of them if none plays.
    fn streams(&self) -> Streams {
        let plays = self.data.results.iter().any(|one| one.playable().is_ok());
        if self.waiting > 0 && (self.first || !plays) {
            return Streams::Waiting;
        }
        match &self.trouble {
            Some(why) if self.data.results.is_empty() => Streams::Failed(why.clone()),
            _ => Streams::Ready(self.data.clone()),
        }
    }

    pub fn take_over(&mut self, known: &Known, new: &Stream) {
        take_over(&mut self.data, known, new);
    }

    /// AIOStreams' own. What others said already goes after it.
    fn add_first(&mut self, answer: Result<SearchData, String>) {
        self.first = false;
        self.at = Instant::now();
        self.trouble = answer.as_ref().err().cloned();
        let others = std::mem::take(&mut self.data);
        self.add("AIOStreams", answer);
        self.add("", Ok(Arc::unwrap_or_clone(others)));
    }

    fn add(&mut self, addon: &str, answer: Result<SearchData, String>) {
        let data = Arc::make_mut(&mut self.data);
        match answer {
            Ok(new) => {
                // Some pass on what another has.
                let had: HashSet<_> = data
                    .results
                    .iter()
                    .filter_map(|one| one.url.clone())
                    .collect();
                let is_new = |one: &Stream| one.url.as_ref().is_none_or(|url| !had.contains(url));
                data.results.extend(new.results.into_iter().filter(is_new));
                data.errors.extend(new.errors);
            }
            Err(why) => data.errors.push(Note {
                title: addon.to_owned(),
                description: why,
            }),
        }
    }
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
    if *number == 0 {
        return format!("{} · {name}", title.name);
    }
    format!("{} · S{season} E{number} · {name}", title.name)
}

/// Puts `new` in the place of what `known` is in `data`, once it's cached. What came with it is
/// too.
pub fn take_over(data: &mut Arc<SearchData>, known: &Known, new: &Stream) {
    let old = |one: &Stream| one.is_to_be_cached() && known.comes_with(one);
    change_those(data, old, |one| {
        if known.is(one) {
            one.clone_from(new);
        } else {
            one.cached = Some(true);
        }
    });
}

/// Changes those of the results that are `meant`. They're copied only if there are any.
fn change_those(
    data: &mut Arc<SearchData>,
    meant: impl Fn(&Stream) -> bool,
    change: impl Fn(&mut Stream),
) {
    if data.results.iter().any(&meant) {
        let all = Arc::make_mut(data).results.iter_mut();
        all.filter(|one| meant(one)).for_each(change);
    }
}

fn is_aiostreams(addon: &Addon) -> bool {
    aiostreams::Account::from_manifest(&addon.link).is_some()
}

/// Another addon's stream, in the way AIOStreams has them.
fn plain(stream: PlainStream, addon: &str, link: &Url) -> Stream {
    let mut made = Stream {
        addon: Some(addon.to_owned()),
        from: Some(link.clone()),
        filename: stream.filename.clone(),
        video_hash: stream.video_hash,
        size: stream.size.map(|size| size as f64),
        binge_group: stream.binge_group,
        request_headers: stream.headers,
        subtitles: stream
            .subtitles
            .into_iter()
            .map(|(url, lang)| SubtitleFile { url, lang })
            .collect(),
        ..Stream::default()
    };
    match stream.leads {
        Leads::Video(url) => made.url = Some(url.into()),
        Leads::Page(url) => made.external_url = Some(url.into()),
        Leads::Torrent(hash) => made.info_hash = Some(hash),
        Leads::Usenet => made.nzb_url = Some(String::new()),
        Leads::Nowhere => {}
    }
    let said = Said {
        name: &stream.name,
        about: &stream.about,
        filename: stream.filename.as_deref(),
    };
    said.tell(&mut made);
    made
}

fn all_plain(streams: Vec<PlainStream>, addon: &str, link: &Url) -> Vec<Stream> {
    let streams = streams.into_iter();
    streams.map(|stream| plain(stream, addon, link)).collect()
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

    /// Asks AIOStreams for `video` and every other addon that has streams, unless they were asked
    /// lately or are being asked.
    pub fn streams_for(
        &mut self,
        kind: &str,
        video: String,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lately = |found: &Found| found.waiting > 0 || found.at.elapsed() < FRESH;
        self.found.retain(|_, found| lately(found));
        if let Some(found) = self.found.get_mut(&video) {
            match found.streams() {
                Streams::Waiting => found.thens.push(then),
                streams => then(self, streams, window, cx),
            }
            return;
        }
        let mut others = self.bridge.read(|model| model.have_streams(kind, &video));
        others.retain(|addon| !is_aiostreams(addon));
        let client = self.aiostreams.clone();
        if client.is_none() && others.is_empty() {
            return then(self, Streams::Nobody, window, cx);
        }
        let found = Found {
            at: Instant::now(),
            data: Arc::default(),
            first: client.is_some(),
            waiting: others.len() + usize::from(client.is_some()),
            trouble: None,
            thens: vec![then],
        };
        self.found.insert(video.clone(), found);
        let tokio = self.bridge.tokio();
        for addon in others {
            let (name, link) = (addon.name.clone(), addon.link.clone());
            let job = tokio.spawn(addon.streams(kind.to_owned(), video.clone()));
            let video = video.clone();
            let since = self.who.since();
            cx.spawn_in(window, async move |this, cx| {
                let answer = job.await.unwrap_or(Err("Asking it stopped.".into()));
                let answer = answer.map(|streams| SearchData {
                    results: all_plain(streams, &name, &link),
                    ..SearchData::default()
                });
                let _ = this.update_in(cx, |this, window, cx| {
                    this.came(since, &video, |found| found.add(&name, answer), window, cx);
                });
            })
            .detach();
        }
        let Some(client) = client else { return };
        let since = self.who.since();
        let asked = Instant::now();
        let job = tokio.spawn({
            let (kind, video) = (kind.to_owned(), video.clone());
            async move { client.search(&kind, &video).await }
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = match job.await {
                Ok(answer) => answer.map_err(|error| error.to_string()),
                Err(_) => Err("The search stopped".into()),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if answer.is_ok() {
                    this.speed.searched(asked.elapsed());
                }
                this.came(since, &video, |found| found.add_first(answer), window, cx);
            });
        })
        .detach();
    }

    /// An addon has answered about `video`.
    fn came(
        &mut self,
        since: Since,
        video: &str,
        add: impl FnOnce(&mut Found),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let there = self.found.get_mut(video);
        let Some(found) = there.filter(|_| self.who.since() == since) else {
            return;
        };
        add(found);
        found.waiting -= 1;
        let is_there = |one: &Stream| self.caching.is_there(video, one);
        change_those(&mut found.data, is_there, |one| one.cached = Some(true));
        let streams = found.streams();
        if matches!(streams, Streams::Waiting) {
            return;
        }
        let thens = std::mem::take(&mut found.thens);
        if matches!(streams, Streams::Failed(_)) {
            // To be asked again the next time.
            self.found.remove(video);
        }
        if thens.is_empty()
            && let Some(page) = &mut self.title
            && page.video().is_some_and(|own| own == video)
        {
            page.streams = streams.clone();
        }
        for then in thens {
            then(self, streams.clone(), window, cx);
        }
        if self.caching.has(video)
            && let Streams::Ready(data) = streams
        {
            self.note_cached(video, &data.results, window, cx);
        }
        cx.notify();
    }

    /// The links of the addons beside AIOStreams that have streams of `video`.
    pub fn others_for(&self, kind: &str, video: &str) -> Vec<Url> {
        let all = self.bridge.read(|model| model.have_streams(kind, video));
        let others = all.into_iter().filter(|addon| !is_aiostreams(addon));
        others.map(|addon| addon.link).collect()
    }

    /// What one addon has of `video` now, AIOStreams if none is named, whatever it said before.
    /// None if it doesn't answer.
    pub fn streams_from(
        &self,
        addon: Option<&Url>,
        kind: &str,
        video: &str,
    ) -> impl Future<Output = Option<Vec<Stream>>> + Send + use<> {
        let (kind, video) = (kind.to_owned(), video.to_owned());
        let others = |link: &Url| {
            let all = self.bridge.read(|model| model.have_streams(&kind, &video));
            all.into_iter().find(|addon| &addon.link == link)
        };
        let other = addon.and_then(others);
        let client = self.aiostreams.clone().filter(|_| addon.is_none());
        async move {
            if let Some(client) = client {
                return Some(client.search(&kind, &video).await.ok()?.results);
            }
            let other = other?;
            let (name, link) = (other.name.clone(), other.link.clone());
            let streams = other.streams(kind, video).await.ok()?;
            Some(all_plain(streams, &name, &link))
        }
    }

    /// How many addons are still being asked about `video`.
    pub fn still_asked(&self, video: Option<&String>) -> usize {
        let found = video.and_then(|video| self.found.get(video));
        found.map_or(0, |found| found.waiting)
    }

    /// What's found now may be of addons that have gone, or lack those that came.
    pub fn forget_found(&mut self) {
        self.found.retain(|_, found| found.waiting > 0);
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
            addon: match (
                &stream.from,
                self.addons.iter().find(|addon| is_aiostreams(addon)),
            ) {
                (Some(link), _) => link.clone(),
                (None, Some(addon)) => addon.link.clone(),
                // Only with the account that's for testing.
                (None, None) => link.clone(),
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
                size: stream.size.map(|size| size as u64),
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

    /// Plays what's behind a link that somebody pasted. It's in no library and has no page.
    pub fn play_link(&mut self, link: Url, window: &mut Window, cx: &mut Context<Self>) {
        let title = Title::pasted(&link);
        let stream = Stream {
            url: Some(link.into()),
            ..Stream::default()
        };
        let asks = Asks {
            video: title.id.clone(),
            name: title.name.clone(),
            title,
            backdrop: None,
        };
        match self.ask(asks, &stream) {
            Ok(asked) => self.watch_this(asked, window, cx),
            Err(why) => {
                Toast::new("This link can't be played")
                    .description(why)
                    .tone(Tone::Negative)
                    .show(window, cx);
            }
        }
    }

    fn told_of(&self, asked: &Asked) -> Option<Following> {
        let (keep, aiostreams) = (&asked.keep, self.aiostreams.as_ref());
        self.trakt.follow(&keep.kind, &keep.video, aiostreams)
    }

    /// Plays it, in the player there is or in a new one.
    pub fn watch_this(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        let told = self.told_of(&asked);
        if let Some(watch) = self.watch.clone() {
            if watch.read(cx).is_closing() {
                self.next = Some(asked);
            } else {
                watch.update(cx, |watch, cx| {
                    watch.play_instead(asked, told, cx);
                    watch.grow(window, cx);
                });
            }
            return;
        }
        match Watch::start(&asked.media, self.settings.folder(), window) {
            Ok(playing) => {
                let art = self.art.clone();
                let bridge = self.bridge.clone();
                let watch = cx.new(|cx| Watch::new(playing, asked, told, art, bridge, window, cx));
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
                        Some((at, takes)) => {
                            let stream = data.results[at].clone();
                            // Once is enough: it's told when it changes.
                            if now.find(std::slice::from_ref(&stream)).is_none() {
                                say_instead(takes, &stream, window, cx);
                            }
                            Ok(stream)
                        }
                        None if data.results.iter().any(Stream::is_to_be_cached) => {
                            Err("No release of it is cached yet.".to_owned())
                        }
                        None => Err("There's no release of it that plays.".to_owned()),
                    }
                }
                Streams::Nobody => Err("None of your addons has releases.".into()),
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
                    let left = this.left_of(&asked.title);
                    if let Some(left) = left.filter(|left| left.video == for_it) {
                        asked.media.start = left.at;
                        asked.media.start_of = left.whole;
                        asked.media.start_rough = left.rough;
                    }
                    this.later.drop_for(What::StopResuming, &asked.title);
                    this.keep_played(&asked.keep.title, &asked.release, false);
                    let told = this.told_of(&asked);
                    watch.update(cx, |watch, cx| watch.play_instead(asked, told, cx));
                }
                Err(why) => {
                    // In its corner it closes at its end, and this is all there is to tell it.
                    if watch.read(cx).is_small()
                        && let Some(asks) = watch.read(cx).asks(&for_it)
                    {
                        Toast::new(format!("{} can't be played", asks.name))
                            .description(why.clone())
                            .show(window, cx);
                    }
                    watch.update(cx, |watch, cx| watch.found_nothing(why, window, cx));
                }
            }
        });
        self.streams_for(&title.kind, video, then, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(links: &[&str]) -> Result<SearchData, String> {
        let results = links.iter().map(|link| Stream {
            url: link.starts_with("http").then(|| (*link).to_owned()),
            info_hash: Some((*link).to_owned()),
            ..Stream::default()
        });
        Ok(SearchData {
            results: results.collect(),
            ..SearchData::default()
        })
    }

    fn asked(first: bool, waiting: usize) -> Found {
        Found {
            at: Instant::now(),
            data: Arc::default(),
            first,
            waiting,
            trouble: None,
            thens: vec![],
        }
    }

    fn shown(found: &Found) -> Option<Vec<String>> {
        match found.streams() {
            Streams::Ready(data) => {
                let hashes = data.results.iter().filter_map(|one| one.info_hash.clone());
                Some(hashes.collect())
            }
            _ => None,
        }
    }

    #[test]
    fn aiostreams_comes_first_and_nothing_moves_after_it() {
        let mut found = asked(true, 3);
        found.add("One", some(&["http://one/1"]));
        found.waiting = 2;
        assert_eq!(shown(&found), None);
        found.add_first(some(&["http://aio/1", "http://aio/2"]));
        found.waiting = 1;
        let now = ["http://aio/1", "http://aio/2", "http://one/1"];
        assert_eq!(shown(&found).unwrap(), now);
        // What's there already isn't listed twice.
        found.add("Two", some(&["http://aio/2", "http://two/1"]));
        found.waiting = 0;
        assert_eq!(shown(&found).unwrap()[..3], now);
        assert_eq!(shown(&found).unwrap()[3..], ["http://two/1"]);
    }

    #[test]
    fn waits_for_all_while_nothing_plays() {
        let mut found = asked(true, 2);
        found.add_first(some(&["a torrent"]));
        found.waiting = 1;
        assert_eq!(shown(&found), None);
        found.add("One", Err("It took too long to answer.".into()));
        found.waiting = 0;
        assert_eq!(shown(&found).unwrap(), ["a torrent"]);
    }

    #[test]
    fn says_why_only_when_theres_nothing() {
        let mut found = asked(true, 2);
        found.add_first(Err("It can't be reached".into()));
        found.waiting = 1;
        assert!(matches!(found.streams(), Streams::Waiting));
        let mut none = asked(true, 1);
        none.add_first(Err("It can't be reached".into()));
        none.waiting = 0;
        assert!(matches!(none.streams(), Streams::Failed(_)));
        found.add("One", some(&["http://one/1"]));
        found.waiting = 0;
        let Streams::Ready(data) = found.streams() else {
            panic!("there's one that plays");
        };
        assert_eq!(data.errors[0].title, "AIOStreams");
    }
}
