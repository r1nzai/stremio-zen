//! Finding releases of a film or an episode, wherever they're wanted: what was found lately is kept,
//! and nobody is asked twice.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use aiostreams::{Known, Note, Said, SearchData, Stream, SubtitleFile};
use bridge::{Addon, Bridge, Leads, PlainStream, ToWatch};
use gpui::{Context, EventEmitter};
use player::Media;
use url::Url;

use crate::{
    caching::Cachings,
    now::{Now, Since, Wants},
    watch::{Asked, Asks, audio_languages},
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

/// Whoever wants releases asks it.
pub struct Finder {
    pub(crate) bridge: Bridge,
    pub(crate) now: Rc<Now>,
    /// By film or episode.
    pub(crate) found: HashMap<String, Found>,
    pub caching: Cachings,
}

/// What becomes of the asking.
pub enum Says {
    /// This is there of a film or an episode, or this much more of it. Never that it's waited for.
    Found(String, Streams),
    /// What was known of this film or episode by the first is cached now, and is the second.
    Cached(String, Box<(Known, Stream)>),
    /// So long AIOStreams took.
    Took(Duration),
    /// There's something to say of what's being cached.
    News,
}

impl EventEmitter<Says> for Finder {}
impl EventEmitter<Wants> for Finder {}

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

impl Finder {
    pub fn new(bridge: &Bridge, now: &Rc<Now>) -> Self {
        Self {
            bridge: bridge.clone(),
            now: now.clone(),
            found: HashMap::new(),
            caching: Cachings::default(),
        }
    }

    /// Somebody else is here, with addons and wishes of their own.
    pub fn begin_again(&mut self, cx: &mut Context<Self>) {
        self.found.clear();
        self.forget_caching();
        self.go_on_caching(cx);
    }

    /// Asks AIOStreams for `video` and every other addon that has streams, unless they were asked
    /// lately or are being asked. What isn't there at once is [`Streams::Waiting`], and said later.
    pub fn ask(&mut self, kind: &str, video: &str, cx: &mut Context<Self>) -> Streams {
        let lately = |found: &Found| found.waiting > 0 || found.at.elapsed() < FRESH;
        self.found.retain(|_, found| lately(found));
        if let Some(found) = self.found.get(video) {
            return found.streams();
        }
        let mut others = self.bridge.read(|model| model.have_streams(kind, video));
        others.retain(|addon| !is_aiostreams(addon));
        let client = self.now.aiostreams();
        if client.is_none() && others.is_empty() {
            return Streams::Nobody;
        }
        let found = Found {
            at: Instant::now(),
            data: Arc::default(),
            first: client.is_some(),
            waiting: others.len() + usize::from(client.is_some()),
            trouble: None,
        };
        self.found.insert(video.to_owned(), found);
        let tokio = self.bridge.tokio();
        let since = self.now.since();
        for addon in others {
            let (name, link) = (addon.name.clone(), addon.link.clone());
            let job = tokio.spawn(addon.streams(kind.to_owned(), video.to_owned()));
            let video = video.to_owned();
            cx.spawn(async move |this, cx| {
                let answer = job.await.unwrap_or(Err("Asking it stopped.".into()));
                let answer = answer.map(|streams| SearchData {
                    results: all_plain(streams, &name, &link),
                    ..SearchData::default()
                });
                let _ = this.update(cx, |this, cx| {
                    this.came(since, &video, |found| found.add(&name, answer), cx);
                });
            })
            .detach();
        }
        let Some(client) = client else {
            return Streams::Waiting;
        };
        let asked = Instant::now();
        let video = video.to_owned();
        let job = tokio.spawn({
            let (kind, video) = (kind.to_owned(), video.clone());
            async move { client.search(&kind, &video).await }
        });
        cx.spawn(async move |this, cx| {
            let answer = match job.await {
                Ok(answer) => answer.map_err(|error| error.to_string()),
                Err(_) => Err("The search stopped".into()),
            };
            let _ = this.update(cx, |this, cx| {
                if answer.is_ok() {
                    cx.emit(Says::Took(asked.elapsed()));
                }
                this.came(since, &video, |found| found.add_first(answer), cx);
            });
        })
        .detach();
        Streams::Waiting
    }

    /// An addon has answered about `video`.
    fn came(
        &mut self,
        since: Since,
        video: &str,
        add: impl FnOnce(&mut Found),
        cx: &mut Context<Self>,
    ) {
        let there = self.found.get_mut(video);
        let Some(found) = there.filter(|_| self.now.since() == since) else {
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
        if matches!(streams, Streams::Failed(_)) {
            // To be asked again the next time.
            self.found.remove(video);
        }
        cx.emit(Says::Found(video.to_owned(), streams.clone()));
        if self.caching.has(video)
            && let Streams::Ready(data) = streams
        {
            self.note_cached(video, &data.results, cx);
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
        let client = self.now.aiostreams().filter(|_| addon.is_none());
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
    pub fn made(&self, asks: Asks, stream: &Stream) -> Result<Asked, String> {
        let link = stream.playable().map_err(|why| why.reason().to_owned())?;
        let Asks {
            title,
            video,
            name,
            backdrop,
        } = asks;
        let from = stream.from.clone().or_else(|| {
            let account = self.now.account();
            let mut addons = account.addons.iter();
            Some(addons.find(|addon| is_aiostreams(addon))?.link.clone())
        });
        let keep = ToWatch {
            kind: title.kind.clone(),
            title: title.key().to_owned(),
            video,
            // The last only with the account that's for testing.
            addon: from.unwrap_or_else(|| link.clone()),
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
