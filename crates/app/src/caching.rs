//! Releases that a debrid service was asked to get, without anything playing, and what became of
//! them. Nothing of it reaches the library, Trakt or what's remembered of a title.
//!
//! An addon that takes the asking isn't proof that the service has it: AIOStreams says
//! "downloading" of what was queued, failed or never added too. So a release is [`State::Asked`]
//! for until the service's own list has it, which AIOStreams tells for some of its addons.

use std::time::Duration;

use aiostreams::{Caching, Known, Stream, is_its_own, spelt, start_caching};
use bridge::Title;
use chrono::{DateTime, Utc};
use gpui::{Context, Window};
use serde::{Deserialize, Serialize};
use zen::{Toast, Tone};

use crate::{
    root::{Page, Root},
    streams::{Streams, take_over},
    title::TitlePage,
};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// How long after the asking it's looked whether it's there: many are within a minute. Then each
/// hour. The two in the middle are for AIOStreams' copy of the service's list, which it renews
/// after ten minutes, but only for the next one who asks.
const LOOKS: [u64; 8] = [
    MINUTE,
    3 * MINUTE,
    7 * MINUTE,
    13 * MINUTE,
    15 * MINUTE,
    30 * MINUTE,
    HOUR,
    2 * HOUR,
];
/// Without a sign of it by then, that's said.
const NO_SIGN: u64 = 5 * MINUTE;
/// Not looked for any longer, unless no addon could be reached all that time.
const ENDS: u64 = DAY;
const ENDS_UNREACHED: u64 = 7 * DAY;
/// So many refusals in a row, and it isn't coming. One can be a server that's busy.
const PATIENCE: usize = 3;
/// After a start, when the page that opens has asked what it needs itself.
const SETTLED: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Asking,
    /// Its addon took it. Whether the service did isn't known yet.
    Asked,
    /// Nor after a while, and it can be asked for again.
    NoSign,
    /// The service has it in its list.
    Coming,
}

/// What's kept of one from one start to the next. No link: those are credentials, and it's found
/// again by a search.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Wish {
    title: Named,
    /// The film's or the episode's id.
    video: String,
    name: String,
    what: Known,
    asked: DateTime<Utc>,
    coming: bool,
    no_sign: bool,
}

/// As much of a [`Title`] as opens its page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Named {
    kind: String,
    id: String,
    imdb: Option<String>,
    name: String,
}

struct Wanted {
    id: u64,
    wish: Wish,
    /// None after a start, until it's found again.
    stream: Option<Stream>,
    asking: bool,
    /// In a row.
    refused: usize,
}

/// One that came. Its addon's search may not know it yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct There {
    video: String,
    what: Known,
    when: DateTime<Utc>,
}

/// As [`Cachings`] is written down.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    wanted: Vec<Wish>,
    there: Vec<There>,
}

/// What came of a look.
struct Seen {
    /// Its link was opened again.
    link: Option<Result<Caching, String>>,
    /// All that the addons have of the title now. None if none answered.
    results: Option<Vec<Stream>>,
}

/// What there's to say, once no film is in the way.
enum News {
    Ready {
        title: Box<Title>,
        video: String,
        name: String,
        what: String,
    },
    Refused {
        name: String,
        why: String,
    },
    NoSign {
        name: String,
        service: String,
    },
    GivenUp {
        name: String,
    },
}

#[derive(Default)]
pub struct Cachings {
    wanted: Vec<Wanted>,
    there: Vec<There>,
    news: Vec<News>,
    last: u64,
}

fn since(when: DateTime<Utc>) -> u64 {
    (Utc::now() - when).num_seconds().try_into().unwrap_or(0)
}

/// How long until the next look at what was asked for `age` seconds ago.
fn next_look(age: u64) -> Duration {
    let next = LOOKS.into_iter().find(|at| *at > age);
    Duration::from_secs(next.map_or(HOUR, |at| at - age))
}

impl Cachings {
    fn of(&self, video: &str, stream: &Stream) -> Option<&Wanted> {
        let mut wanted = self.wanted.iter();
        wanted.find(|one| one.wish.video == video && one.wish.what.comes_with(stream))
    }

    pub fn state(&self, video: &str, stream: &Stream) -> Option<State> {
        let one = self.of(video, stream)?;
        Some(match &one.wish {
            _ if one.asking => State::Asking,
            wish if wish.coming => State::Coming,
            wish if wish.no_sign => State::NoSign,
            _ => State::Asked,
        })
    }

    /// Whether anything of this film or episode is on its way, as far as is known.
    pub fn has(&self, video: &str) -> bool {
        self.wanted.iter().any(|one| one.wish.video == video)
    }

    /// Whether the service has something of it in its list.
    pub fn is_coming(&self, video: &str) -> bool {
        let mut wanted = self.wanted.iter();
        wanted.any(|one| one.wish.video == video && one.wish.coming)
    }

    fn add(&mut self, wish: Wish, stream: Option<Stream>) -> u64 {
        self.last += 1;
        self.wanted.push(Wanted {
            id: self.last,
            wish,
            asking: stream.is_some(),
            stream,
            refused: 0,
        });
        self.last
    }

    fn get(&mut self, id: u64) -> Option<&mut Wanted> {
        self.wanted.iter_mut().find(|one| one.id == id)
    }

    fn take(&mut self, id: u64) -> Option<Wanted> {
        let at = self.wanted.iter().position(|one| one.id == id)?;
        Some(self.wanted.remove(at))
    }

    /// Whether an addon says of one that came that it isn't there.
    pub fn is_there(&self, video: &str, stream: &Stream) -> bool {
        let mut there = self.there.iter();
        stream.is_to_be_cached()
            && there.any(|one| one.video == video && one.what.comes_with(stream))
    }

    /// Those that `results`, for this film or episode, have as cached by now.
    fn ready(&self, video: &str, results: &[Stream]) -> Vec<(u64, Stream)> {
        let of_it = self.wanted.iter().filter(|one| one.wish.video == video);
        of_it
            .filter_map(|one| {
                let what = &one.wish.what;
                let there = |stream: &&Stream| stream.cached == Some(true) && what.is(stream);
                // Of a torrent, the file that was asked for goes first.
                let near =
                    |stream: &&Stream| stream.cached == Some(true) && what.comes_with(stream);
                let found = results.iter().find(there);
                Some((one.id, found.or_else(|| results.iter().find(near))?.clone()))
            })
            .collect()
    }

    /// Learns from what was found of `video`: which the service has in its list, and the links of
    /// those that were asked for before the app was started. Whether anything is new.
    fn learn(&mut self, video: &str, results: &[Stream]) -> bool {
        let mut new = false;
        for one in &mut self.wanted {
            if one.wish.video != video {
                continue;
            }
            let of_it = |stream: &&Stream| one.wish.what.comes_with(stream);
            if !one.wish.coming && results.iter().filter(of_it).any(|stream| stream.library) {
                tracing::info!("caching {}: it's in the service's list", one.id);
                one.wish.coming = true;
                one.wish.no_sign = false;
                new = true;
            }
            if one.stream.is_none() {
                let mut likely = results.iter().filter(of_it);
                let again = likely.clone().find(|stream| one.wish.what.is(stream));
                if let Some(stream) = again.or_else(|| likely.next()) {
                    one.wish.what = stream.into();
                    one.stream = Some(stream.clone());
                    new = true;
                }
            }
        }
        new
    }

    fn kept(&self) -> Kept {
        Kept {
            wanted: self.wanted.iter().map(|one| one.wish.clone()).collect(),
            there: self.there.clone(),
        }
    }
}

impl Root {
    fn keep_caching(&self) {
        self.bridge.keep_caching(&self.caching.kept());
    }

    /// Goes on with what was asked for before the app was closed.
    pub fn go_on_caching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Kept { wanted, mut there } = self.bridge.caching().unwrap_or_default();
        // No search is behind by more.
        there.retain(|one| since(one.when) < DAY);
        self.caching.there = there;
        for (at, wish) in (0..).zip(wanted) {
            if since(wish.asked) > ENDS_UNREACHED {
                continue;
            }
            let id = self.caching.add(wish, None);
            tracing::info!("caching {id}: goes on from before");
            // One after another, as each is a search.
            self.look_until_cached(id, SETTLED + SETTLED / 2 * at, window, cx);
        }
    }

    /// It was all asked for with another account.
    pub fn forget_caching(&mut self) {
        if !self.caching.wanted.is_empty() || !self.caching.there.is_empty() {
            self.caching = Cachings {
                last: self.caching.last,
                ..Cachings::default()
            };
            self.keep_caching();
        }
    }

    /// Has the debrid service get the release at `at` in the title page's list, also when it was
    /// asked before without a sign of it.
    pub fn start_caching(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.title else { return };
        let Streams::Ready(data) = &page.streams else {
            return;
        };
        let Some(stream) = data.results.get(at).filter(|one| one.is_to_be_cached()) else {
            return;
        };
        let (asks, stream) = (page.asks(), stream.clone());
        let Ok(link) = stream.playable() else { return };
        match self.caching.state(&asks.video, &stream) {
            None => {}
            Some(State::NoSign) => {
                let before = self.caching.of(&asks.video, &stream).map(|one| one.id);
                before.and_then(|id| self.caching.take(id));
            }
            Some(_) => return,
        }
        let Title {
            kind,
            id,
            imdb,
            name,
            ..
        } = asks.title;
        let wish = Wish {
            title: Named {
                kind,
                id,
                imdb,
                name,
            },
            name: asks.name,
            what: (&stream).into(),
            asked: Utc::now(),
            coming: false,
            no_sign: false,
            video: asks.video.clone(),
        };
        let id = self.caching.add(wish, Some(stream.clone()));
        tracing::info!(
            "caching {id}: asking {:?} for a release of {}, from {:?}, {}by torrent, by {} link",
            stream.service.as_deref().unwrap_or("a service"),
            asks.video,
            stream.addon.as_deref().unwrap_or("AIOStreams"),
            if stream.info_hash.is_some() {
                ""
            } else {
                "not "
            },
            if is_its_own(&link) {
                "AIOStreams' own"
            } else {
                "the addon's own"
            },
        );
        // The service may have it in its list already, waiting or stuck there.
        let all = data_of(&self.title);
        self.caching.learn(&asks.video, &all);
        self.keep_caching();
        cx.notify();
        let headers = stream.request_headers.clone();
        let job = self
            .bridge
            .tokio()
            .spawn(async move { start_caching(link, &headers).await });
        cx.spawn_in(window, async move |this, cx| {
            let (answer, steps) = job
                .await
                .unwrap_or((Err("Asking for it stopped.".into()), String::new()));
            tracing::info!("caching {id}: {}. Answer: {steps}", heard(&answer));
            let _ = this.update_in(cx, |this, window, cx| {
                this.asked_to_cache(id, stream, answer, window, cx);
            });
        })
        .detach();
    }

    fn asked_to_cache(
        &mut self,
        id: u64,
        mut stream: Stream,
        answer: Result<Caching, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        match answer {
            Ok(Caching::Ready) => {
                stream.cached = Some(true);
                self.is_cached(id, &stream, window, cx);
            }
            Ok(_) => {
                if let Some(wanted) = self.caching.get(id) {
                    wanted.asking = false;
                    let first = next_look(since(wanted.wish.asked));
                    self.look_until_cached(id, first, window, cx);
                }
            }
            Err(why) => self.refused(id, why, window, cx),
        }
    }

    /// Looks from time to time whether it's there by now.
    fn look_until_cached(&self, id: u64, first: Duration, window: &Window, cx: &Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut wait = first;
            loop {
                cx.background_executor().timer(wait).await;
                let Ok(Some(look)) = this.update(cx, |this, _| this.look(id)) else {
                    return;
                };
                let seen = look.await.unwrap_or(Seen {
                    link: None,
                    results: None,
                });
                let next = this.update_in(cx, |this, window, cx| this.looked(id, seen, window, cx));
                let Ok(Some(next)) = next else { return };
                wait = next;
            }
        })
        .detach();
    }

    /// None once it isn't waited for any more.
    fn look(&mut self, id: u64) -> Option<tokio::task::JoinHandle<Seen>> {
        let Wanted { wish, stream, .. } = self.caching.get(id)?;
        let (kind, video, coming) = (wish.title.kind.clone(), wish.video.clone(), wish.coming);
        let stream = stream.clone();
        // A torrent that's there already isn't added twice, and the service itself answers.
        // AIOStreams' own search can say for half an hour what it was told before.
        let link = stream.as_ref().filter(|stream| {
            stream.kind.as_deref() == Some("debrid") && stream.info_hash.is_some()
        });
        let link = link.and_then(|stream| {
            let headers = stream.request_headers.clone();
            Some((stream.playable().ok()?, headers))
        });
        // The search is what has the service's list, and what finds a release again.
        let search = (link.is_none() || !coming).then(|| match stream {
            Some(stream) => vec![self.streams_from(stream.from.as_ref(), &kind, &video)],
            None => {
                let others = self.others_for(&kind, &video);
                let all = others.iter().map(Some).chain([None]);
                all.map(|from| self.streams_from(from, &kind, &video))
                    .collect()
            }
        });
        let look = async move {
            let link = async {
                let (link, headers) = link?;
                let (answer, steps) = start_caching(link, &headers).await;
                tracing::info!("caching {id}: {}. Answer: {steps}", heard(&answer));
                Some(answer)
            };
            let results = async {
                let all = futures::future::join_all(search?).await;
                let answered: Vec<_> = all.into_iter().flatten().collect();
                (!answered.is_empty()).then(|| answered.concat())
            };
            let (link, results) = futures::join!(link, results);
            Seen { link, results }
        };
        Some(self.bridge.tokio().spawn(look))
    }

    /// Takes in what a look has shown. How long until the next, or None if there's none.
    fn looked(
        &mut self,
        id: u64,
        seen: Seen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let one = self.caching.get(id)?;
        let video = one.wish.video.clone();
        let was_lost = one.stream.is_none();
        let reached = seen.results.is_some() || matches!(seen.link, Some(Ok(_)));
        match seen.link {
            Some(Ok(Caching::Ready)) => {
                let there = Stream {
                    cached: Some(true),
                    ..one.stream.clone()?
                };
                self.is_cached(id, &there, window, cx);
                return None;
            }
            Some(Err(why)) => {
                one.refused += 1;
                if one.refused == PATIENCE {
                    self.refused(id, why, window, cx);
                    return None;
                }
            }
            _ => one.refused = 0,
        }
        if let Some(results) = &seen.results {
            self.note_cached(&video, results, window, cx);
        }
        // It may be that very one that came.
        let one = self.caching.get(id)?;
        if was_lost && one.stream.is_some() {
            // Its link knows more than the search that brought it.
            return Some(Duration::ZERO);
        }
        let age = since(one.wish.asked);
        if age >= if reached { ENDS } else { ENDS_UNREACHED } {
            tracing::info!("caching {id}: given up");
            let name = one.wish.name.clone();
            self.caching.take(id);
            self.caching.news.push(News::GivenUp { name });
            self.caching_changed(window, cx);
            return None;
        }
        if age >= NO_SIGN && !one.wish.coming && !one.wish.no_sign {
            tracing::info!("caching {id}: no sign of it in the service's list");
            one.wish.no_sign = true;
            let service = one.stream.as_ref().and_then(|s| s.service.as_deref());
            let service = service.map_or("your debrid service".into(), spelt);
            let name = one.wish.name.clone();
            self.caching.news.push(News::NoSign { name, service });
            self.caching_changed(window, cx);
        }
        Some(next_look(age))
    }

    fn caching_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_caching();
        self.tell_of_caching(window, cx);
        cx.notify();
    }

    /// It isn't coming.
    fn refused(&mut self, id: u64, why: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Wanted { wish, .. }) = self.caching.take(id) {
            let name = wish.name;
            self.caching.news.push(News::Refused { name, why });
            self.caching_changed(window, cx);
        }
    }

    /// Whatever has just been found of `video` may have what's waited for, or say more of it.
    pub fn note_cached(
        &mut self,
        video: &str,
        results: &[Stream],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.caching.learn(video, results) {
            self.keep_caching();
            cx.notify();
        }
        for (id, stream) in self.caching.ready(video, results) {
            self.is_cached(id, &stream, window, cx);
        }
    }

    /// It's there: `stream` takes its place in the lists that have it, and nothing in them moves.
    fn is_cached(&mut self, id: u64, stream: &Stream, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wanted) = self.caching.take(id) else {
            return;
        };
        tracing::info!("caching {id}: it's cached");
        let Wish {
            title,
            video,
            name,
            what,
            ..
        } = wanted.wish;
        if let Some(found) = self.found.get_mut(&video) {
            found.take_over(&what, stream);
        }
        if let Some(page) = &mut self.title
            && page.video() == Some(&video)
            && let Streams::Ready(data) = &mut page.streams
        {
            take_over(data, &what, stream);
        }
        self.caching.there.push(There {
            video: video.clone(),
            what,
            when: Utc::now(),
        });
        let title = Title {
            kind: title.kind,
            id: title.id,
            imdb: title.imdb,
            name: title.name,
            ..Title::default()
        };
        self.caching.news.push(News::Ready {
            title: Box::new(title),
            video,
            name,
            what: stream.summary(),
        });
        self.caching_changed(window, cx);
    }

    /// Says what's new of them, unless a film is on: then it's said when that's left.
    pub fn tell_of_caching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.watch.as_ref().is_some_and(|w| !w.read(cx).is_small()) {
            return;
        }
        for news in std::mem::take(&mut self.caching.news) {
            match news {
                News::Ready {
                    title,
                    video,
                    name,
                    what,
                } => {
                    let toast = Toast::new(format!("{name} is ready to play"))
                        .description(what)
                        .timeout(12_000);
                    let on_it = self.page == Page::Title
                        && self
                            .title
                            .as_ref()
                            .is_some_and(|p| p.video() == Some(&video));
                    let root = cx.entity();
                    let toast = if on_it {
                        toast
                    } else {
                        toast.action("Show", move |window, cx| {
                            root.update(cx, |this, cx| {
                                this.open((*title).clone(), Some(video.clone()), window, cx);
                            });
                        })
                    };
                    toast.show(window, cx);
                }
                News::Refused { name, why } => {
                    Toast::new(format!("A release of {name} isn't being cached"))
                        .description(why)
                        .tone(Tone::Negative)
                        .timeout(12_000)
                        .show(window, cx);
                }
                News::NoSign { name, service } => {
                    Toast::new(format!("No sign of {name} yet"))
                        .description(format!(
                            "Its addon took it, but it isn't known whether {service} did. \
                             Look there, where it may be named by its hash only, or ask again."
                        ))
                        .timeout(15_000)
                        .show(window, cx);
                }
                News::GivenUp { name } => {
                    Toast::new(format!("{name} still isn't cached"))
                        .description(
                            "It was asked for a day ago or more. It may have no seeds: \
                             another release may be faster.",
                        )
                        .timeout(12_000)
                        .show(window, cx);
                }
            }
        }
    }
}

/// What the title page's list has.
fn data_of(page: &Option<TitlePage>) -> Vec<Stream> {
    match page.as_ref().map(|page| &page.streams) {
        Some(Streams::Ready(data)) => data.results.clone(),
        _ => vec![],
    }
}

/// An answer in words, for the log.
fn heard(answer: &Result<Caching, String>) -> &str {
    match answer {
        Ok(Caching::Started) => "the addon says it's on its way",
        Ok(Caching::Ready) => "it's there",
        Ok(Caching::Unsaid) => "the addon said nothing that's understood",
        Err(why) => why.trim_end_matches('.'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(name: &str, cached: Option<bool>) -> Stream {
        Stream {
            url: Some(format!("https://x.example/{name}")),
            filename: Some(name.to_owned()),
            service: Some("torbox".into()),
            cached,
            ..Stream::default()
        }
    }

    fn torrent(name: &str, hash: &str, cached: Option<bool>) -> Stream {
        Stream {
            info_hash: Some(hash.to_owned()),
            ..stream(name, cached)
        }
    }

    fn wish(video: &str, stream: &Stream) -> Wish {
        Wish {
            title: Named {
                kind: "series".into(),
                id: "tt1".into(),
                imdb: None,
                name: "A series".into(),
            },
            video: video.into(),
            name: "A series · S1 E2".into(),
            what: stream.into(),
            asked: Utc::now(),
            coming: false,
            no_sign: false,
        }
    }

    #[test]
    fn waits_for_that_release_of_that_episode() {
        let mut all = Cachings::default();
        let mine = stream("a.mkv", Some(false));
        let id = all.add(wish("tt1:1:2", &mine), Some(mine.clone()));
        assert_eq!(all.state("tt1:1:2", &mine), Some(State::Asking));
        assert_eq!(all.state("tt1:1:3", &mine), None);
        assert_eq!(all.state("tt1:1:2", &stream("b.mkv", Some(false))), None);
        assert!(all.has("tt1:1:2") && !all.has("tt1:1:3"));

        let now = [stream("b.mkv", Some(true)), mine.clone()];
        assert!(all.ready("tt1:1:2", &now).is_empty());
        let now = [stream("b.mkv", Some(true)), stream("a.mkv", Some(true))];
        assert!(all.ready("tt1:1:3", &now).is_empty());
        let ready = all.ready("tt1:1:2", &now);
        assert_eq!(ready, [(id, now[1].clone())]);
        all.take(id);
        assert!(!all.has("tt1:1:2"));

        // Its addon goes by what it was told before.
        all.there.push(There {
            video: "tt1:1:2".into(),
            what: Known::from(&mine),
            when: Utc::now(),
        });
        assert!(all.is_there("tt1:1:2", &mine) && !all.is_there("tt1:1:3", &mine));
        assert!(!all.is_there("tt1:1:2", &now[1]));
    }

    #[test]
    fn only_the_services_list_says_its_coming() {
        let mut all = Cachings::default();
        let mine = torrent("A.Series.S01", "AB", Some(false));
        let id = all.add(wish("tt1:1:2", &mine), Some(mine.clone()));
        all.get(id).unwrap().asking = false;
        assert!(!all.learn("tt1:1:2", std::slice::from_ref(&mine)));
        assert_eq!(all.state("tt1:1:2", &mine), Some(State::Asked));
        assert!(!all.is_coming("tt1:1:2"));

        // Another addon's words for the same torrent.
        let listed = Stream {
            library: true,
            ..torrent("A.Series.S01E02.mkv", "ab", Some(false))
        };
        assert!(!all.learn("tt1:1:3", std::slice::from_ref(&listed)));
        assert!(all.learn("tt1:1:2", std::slice::from_ref(&listed)));
        assert_eq!(all.state("tt1:1:2", &mine), Some(State::Coming));
        assert_eq!(all.state("tt1:1:2", &listed), Some(State::Coming));
        let other = Stream {
            service: Some("realdebrid".into()),
            ..listed
        };
        assert_eq!(all.state("tt1:1:2", &other), None);
    }

    #[test]
    fn is_kept_without_a_link_and_found_again() {
        let mut all = Cachings::default();
        let mine = torrent("A.Series.S01", "ab", Some(false));
        all.add(wish("tt1:1:2", &mine), Some(mine));
        let kept = serde_json::to_string(&all.kept()).unwrap();
        assert!(!kept.contains("x.example"), "{kept}");

        let kept: Kept = serde_json::from_str(&kept).unwrap();
        let mut all = Cachings::default();
        let id = all.add(kept.wanted[0].clone(), None);
        let now = [
            torrent("A.Series.S01E01.mkv", "cd", Some(false)),
            torrent("A.Series.S01E02.mkv", "ab", Some(false)),
        ];
        assert_eq!(all.state("tt1:1:2", &now[1]), Some(State::Asked));
        assert!(all.learn("tt1:1:2", &now));
        assert_eq!(all.get(id).unwrap().stream, Some(now[1].clone()));
        assert!(all.ready("tt1:1:2", &now).is_empty());
        let now = torrent("A.Series.S01E02.mkv", "ab", Some(true));
        assert_eq!(all.ready("tt1:1:2", std::slice::from_ref(&now)).len(), 1);
    }

    #[test]
    fn looks_less_and_less_often() {
        assert_eq!(next_look(0).as_secs(), MINUTE);
        assert_eq!(next_look(MINUTE).as_secs(), 2 * MINUTE);
        assert_eq!(next_look(65).as_secs(), 3 * MINUTE - 65);
        assert_eq!(next_look(2 * HOUR).as_secs(), HOUR);
        assert_eq!(next_look(DAY).as_secs(), HOUR);
    }
}
