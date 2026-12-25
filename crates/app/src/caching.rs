//! Releases that a debrid service was asked to get, without anything playing, and what became of
//! them. Nothing of it reaches the library, Trakt or what's remembered of a title.

use std::{iter, time::Duration};

use aiostreams::{Caching, Known, Stream, start_caching};
use bridge::Title;
use gpui::{Context, Window};
use zen::{Toast, Tone};

use crate::{
    root::{Page, Root},
    streams::{Asks, Streams, take_over},
};

/// Minutes from one look to the next whether it's there. Many are within the first; the last
/// goes on for a day.
const LOOKS: [u64; 7] = [1, 2, 4, 8, 15, 30, 60];
const MORE_LOOKS: usize = 22;
/// So many refusals in a row, and it isn't coming. One can be a server that's busy.
const PATIENCE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Asking,
    /// The service is at it, as far as is known.
    Asked,
}

struct Wanted {
    id: u64,
    title: Title,
    /// The film's or the episode's id.
    video: String,
    name: String,
    what: Known,
    stream: Stream,
    state: State,
}

/// What came of a look.
enum Seen {
    /// Its link was opened again.
    Link(Result<Caching, String>),
    /// All that its addon has of the title now.
    Results(Option<Vec<Stream>>),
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
    Unsaid {
        name: String,
    },
}

#[derive(Default)]
pub struct Cachings {
    wanted: Vec<Wanted>,
    /// Those that came, by film or episode. An addon's search may not know it yet.
    there: Vec<(String, Known)>,
    news: Vec<News>,
    last: u64,
}

impl Cachings {
    pub fn state(&self, video: &str, stream: &Stream) -> Option<State> {
        let wanted = |one: &&Wanted| one.video == video && one.what.is(stream);
        self.wanted.iter().find(wanted).map(|one| one.state)
    }

    /// Whether anything of this film or episode is on its way.
    pub fn has(&self, video: &str) -> bool {
        self.wanted.iter().any(|one| one.video == video)
    }

    fn add(&mut self, asks: Asks, stream: &Stream) -> u64 {
        self.last += 1;
        self.wanted.push(Wanted {
            id: self.last,
            title: asks.title,
            video: asks.video,
            name: asks.name,
            what: stream.into(),
            stream: stream.clone(),
            state: State::Asking,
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
        stream.is_to_be_cached() && there.any(|(of, what)| of == video && what.is(stream))
    }

    /// Those that `results`, for this film or episode, have as cached by now.
    fn ready(&self, video: &str, results: &[Stream]) -> Vec<(u64, Stream)> {
        let of_it = self.wanted.iter().filter(|one| one.video == video);
        of_it
            .filter_map(|one| {
                let there = |stream: &&Stream| stream.cached == Some(true) && one.what.is(stream);
                Some((one.id, results.iter().find(there)?.clone()))
            })
            .collect()
    }
}

impl Root {
    /// Has the debrid service get the release at `at` in the title page's list.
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
        if self.caching.state(&asks.video, &stream).is_some() {
            return;
        }
        let id = self.caching.add(asks, &stream);
        cx.notify();
        let headers = stream.request_headers.clone();
        let job = self
            .bridge
            .tokio()
            .spawn(async move { start_caching(link, &headers).await });
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await.unwrap_or(Err("Asking for it stopped.".into()));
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
            Ok(started) => {
                let Some(wanted) = self.caching.get(id) else {
                    return;
                };
                wanted.state = State::Asked;
                if started == Caching::Unsaid {
                    let name = wanted.name.clone();
                    self.caching.news.push(News::Unsaid { name });
                    self.tell_of_caching(window, cx);
                }
                self.look_until_cached(id, window, cx);
            }
            Err(why) => self.refused(id, why, window, cx),
        }
    }

    /// Looks from time to time whether it's there by now.
    fn look_until_cached(&self, id: u64, window: &Window, cx: &Context<Self>) {
        let last = LOOKS[LOOKS.len() - 1];
        let waits = LOOKS.into_iter().chain(iter::repeat_n(last, MORE_LOOKS));
        cx.spawn_in(window, async move |this, cx| {
            let mut refused = 0;
            for minutes in waits {
                let wait = Duration::from_secs(minutes * 60);
                cx.background_executor().timer(wait).await;
                let Ok(Some(look)) = this.update(cx, |this, _| this.look(id)) else {
                    return;
                };
                let Ok(seen) = look.await else { continue };
                refused = match &seen {
                    Seen::Link(Err(_)) => refused + 1,
                    _ => 0,
                };
                let ends = refused == PATIENCE;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.looked(id, seen, ends, window, cx);
                });
            }
            // It can be asked for again.
            let _ = this.update(cx, |this, cx| {
                this.caching.take(id);
                cx.notify();
            });
        })
        .detach();
    }

    /// None once it isn't waited for any more.
    fn look(&mut self, id: u64) -> Option<tokio::task::JoinHandle<Seen>> {
        let Wanted {
            title,
            video,
            stream,
            ..
        } = self.caching.get(id)?;
        let tokio = self.bridge.tokio();
        // A torrent that's there already isn't added twice, and the service itself answers.
        // AIOStreams' own search can say for half an hour what it was told before.
        if stream.kind.as_deref() == Some("debrid")
            && stream.info_hash.is_some()
            && let Ok(link) = stream.playable()
        {
            let headers = stream.request_headers.clone();
            let look = async move { Seen::Link(start_caching(link, &headers).await) };
            return Some(tokio.spawn(look));
        }
        let (kind, video, from) = (title.kind.clone(), video.clone(), stream.from.clone());
        let results = self.streams_from(from.as_ref(), &kind, &video);
        Some(tokio.spawn(async move { Seen::Results(results.await) }))
    }

    fn looked(
        &mut self,
        id: u64,
        seen: Seen,
        ends: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Wanted { video, stream, .. }) = self.caching.get(id) else {
            return;
        };
        match seen {
            Seen::Results(None) => {}
            Seen::Results(Some(results)) => {
                let video = video.clone();
                self.note_cached(&video, &results, window, cx);
            }
            Seen::Link(Ok(Caching::Ready)) => {
                let there = Stream {
                    cached: Some(true),
                    ..stream.clone()
                };
                self.is_cached(id, &there, window, cx);
            }
            Seen::Link(Err(why)) if ends => self.refused(id, why, window, cx),
            Seen::Link(_) => {}
        }
    }

    /// It isn't coming.
    fn refused(&mut self, id: u64, why: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Wanted { name, .. }) = self.caching.take(id) {
            self.caching.news.push(News::Refused { name, why });
            self.tell_of_caching(window, cx);
            cx.notify();
        }
    }

    /// Whatever has just been found of `video` may have what's waited for.
    pub fn note_cached(
        &mut self,
        video: &str,
        results: &[Stream],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (id, stream) in self.caching.ready(video, results) {
            self.is_cached(id, &stream, window, cx);
        }
    }

    /// It's there: `stream` takes its place in the lists that have it, and nothing in them moves.
    fn is_cached(&mut self, id: u64, stream: &Stream, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wanted) = self.caching.take(id) else {
            return;
        };
        let Wanted {
            title,
            video,
            name,
            what,
            ..
        } = wanted;
        if let Some(found) = self.found.get_mut(&video) {
            found.take_over(&what, stream);
        }
        if let Some(page) = &mut self.title
            && page.video() == Some(&video)
            && let Streams::Ready(data) = &mut page.streams
        {
            take_over(data, &what, stream);
        }
        self.caching.there.push((video.clone(), what));
        self.caching.news.push(News::Ready {
            title: Box::new(title),
            video,
            name,
            what: stream.summary(),
        });
        self.tell_of_caching(window, cx);
        cx.notify();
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
                News::Unsaid { name } => {
                    Toast::new(format!("Asked for {name}"))
                        .description("Its addon didn't say whether the caching has started.")
                        .show(window, cx);
                }
            }
        }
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

    fn asks(video: &str) -> Asks {
        Asks {
            title: Title {
                kind: "series".into(),
                id: "tt1".into(),
                ..Title::default()
            },
            video: video.into(),
            name: "A series · S1 E2".into(),
            backdrop: None,
        }
    }

    #[test]
    fn waits_for_that_release_of_that_episode() {
        let mut all = Cachings::default();
        let mine = stream("a.mkv", Some(false));
        let id = all.add(asks("tt1:1:2"), &mine);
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
        all.there.push(("tt1:1:2".into(), Known::from(&mine)));
        assert!(all.is_there("tt1:1:2", &mine) && !all.is_there("tt1:1:3", &mine));
        assert!(!all.is_there("tt1:1:2", &now[1]));
    }
}
