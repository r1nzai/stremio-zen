//! From a release to the player, and from one episode to the next. The player is the window's: it
//! stays, large or in its corner, whichever page is behind it.

use aiostreams::{Known, Stream};
use bridge::Title;
use gpui::{App, AppContext, Context, Entity, Window, WindowBackgroundAppearance};
use url::Url;
use zen::{Toast, Tone};

use crate::{
    menus::What,
    others::{self, Others},
    root::{Root, heard},
    streams::Streams,
    title::{Played, say_instead},
    trakt::{Following, SETTLES},
    watch::{Asked, Asks, Happened, Watch, WatchError},
};

impl Root {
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
        match self.shared.finder.read(cx).made(asks, &stream) {
            Ok(asked) => self.watch_this(asked, window, cx),
            Err(why) => {
                Toast::new("This link can't be played")
                    .description(why)
                    .tone(Tone::Negative)
                    .show(window, cx);
            }
        }
    }

    fn told_of(&self, asked: &Asked, cx: &App) -> Option<Following> {
        let (keep, aiostreams) = (&asked.keep, self.shared.now.aiostreams());
        let trakt = self.shared.trakt.read(cx);
        trakt.follow(&keep.kind, &keep.video, aiostreams.as_ref())
    }

    /// Plays it, in the player there is or in a new one.
    pub fn watch_this(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        let told = self.told_of(&asked, cx);
        if let Some(watch) = self.shared.now.watch() {
            if watch.read(cx).is_closing() {
                self.shared.now.play_next(asked);
            } else {
                watch.update(cx, |watch, cx| {
                    watch.play_instead(asked, told, window, cx);
                    watch.grow(window, cx);
                });
            }
            return;
        }
        match Watch::start(&asked.media, self.shared.now.folder(), window) {
            Ok(playing) => {
                let art = self.shared.art.clone();
                let bridge = self.shared.bridge.clone();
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

    /// Shows `watch` in place of the pages, which wait behind it.
    pub fn start_watching(
        &mut self,
        watch: Entity<Watch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            &watch,
            window,
            |this, watch, what: &Happened, window, cx| {
                match what {
                    Happened::Shrunk => {
                        if watch.read(cx).is_outside() {
                            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        }
                        this.focus.focus(window, cx);
                        // With how far it is by now.
                        this.refresh_trakt(SETTLES, cx);
                        this.read_titles(window, cx);
                    }
                    Happened::Grown => {}
                    Happened::Releases => {
                        let plays = watch.read(cx).asked().clone();
                        let others = cx.new(|cx| Others::new(&this.shared, plays, cx));
                        let others = heard(others, window, cx);
                        watch.update(cx, |watch, cx| {
                            watch.show_releases(others.into(), others::WIDE, cx);
                        });
                    }
                    Happened::Leads(lead) => this.follow(lead.clone(), window, cx),
                    Happened::Episode(video) => this.change_episode(video.clone(), window, cx),
                    Happened::Again => {
                        let asked = watch.read(cx).once_more();
                        this.watch_this(asked, window, cx);
                    }
                    Happened::Nearly(next) => this.look_ahead(next, cx),
                    Happened::Closed => {
                        this.refresh_trakt(SETTLES, cx);
                        this.shared
                            .trakt
                            .update(cx, |trakt, cx| trakt.may_rate(watch, window, cx));
                        let watch = watch.read(cx);
                        let shows = watch.shows().filter(|_| !watch.is_small());
                        let shows = shows.filter(|_| !watch.title().is_pasted());
                        let shows = shows.map(|video| (watch.title().clone(), video.to_owned()));
                        let started = watch.started_in();
                        let small = watch.is_small();
                        this.speed
                            .update(cx, |speed, _| speed.speed.played(started));
                        // Closed from its corner, it leaves whoever is typing alone.
                        if !small {
                            this.focus.focus(window, cx);
                        }
                        this.shared.now.set_watch(None);
                        this.updates.update(cx, |updates, cx| {
                            updates.updated_while_watching(window, cx);
                        });
                        this.tell_of_caching(window, cx);
                        if let Some((title, video)) = shows {
                            this.back_to_title(title, video, window, cx);
                        }
                        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        if let Some(next) = this.shared.now.take_next() {
                            this.watch_this(next, window, cx);
                        }
                    }
                }
                cx.notify();
            },
        )
        .detach();
        self.shared.now.set_watch(Some(watch));
        cx.notify();
    }

    /// Finds the next episode's releases before they're needed.
    fn look_ahead(&mut self, video: &str, cx: &mut Context<Self>) {
        let finder = &self.shared.finder;
        finder.update(cx, |finder, cx| finder.ask("series", video, cx));
    }

    /// The player wants another episode of what it plays. What's on goes on until there's a
    /// release of it: the same one where there is, large or small as it is now.
    fn change_episode(&mut self, video: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(watch) = self.shared.now.watch() else {
            return;
        };
        let title = watch.read(cx).title().clone();
        // Its page keeps up, if that's what is behind.
        if let Some(page) = &self.title
            && page.read(cx).title().key() == title.key()
        {
            page.update(cx, |page, cx| page.choose(video.clone(), window, cx));
        }
        let finder = &self.shared.finder;
        let streams = finder.update(cx, |finder, cx| finder.ask(&title.kind, &video, cx));
        self.awaits = Some(video.clone());
        self.found_episode(&video, streams, window, cx);
    }

    /// This is there of `video`, which the player may be waiting for.
    pub fn found_episode(
        &mut self,
        video: &str,
        streams: Streams,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(streams, Streams::None | Streams::Waiting)
            || self.awaits.as_deref() != Some(video)
        {
            return;
        }
        self.awaits = None;
        let Some(watch) = self.shared.now.watch() else {
            return;
        };
        // They may want yet another by now.
        if watch.read(cx).wants().map(String::as_str) != Some(video) {
            return;
        }
        let found = self.next_release(&watch, streams, window, cx);
        let asks = watch.read(cx).asks(video);
        let asked = found.and_then(|stream| {
            let asks = asks.ok_or("It isn't in the list of episodes any more.")?;
            self.shared.finder.read(cx).made(asks, &stream)
        });
        match asked {
            Ok(mut asked) => {
                let titles = self.shared.titles.clone();
                let left = titles.read(cx).left_of(&asked.title, cx);
                if let Some(left) = left.filter(|left| left.video == video) {
                    asked.media.start = left.at;
                    asked.media.start_of = left.whole;
                    asked.media.start_rough = left.rough;
                }
                titles.update(cx, |titles, _| {
                    titles.later.drop_for(What::StopResuming, &asked.title);
                });
                Played::keep(
                    &self.shared.bridge,
                    &asked.keep.title,
                    &asked.release,
                    false,
                );
                if let Some(page) = &self.title {
                    page.update(cx, |page, _| page.read_played());
                }
                let told = self.told_of(&asked, cx);
                watch.update(cx, |watch, cx| {
                    watch.play_instead(asked, told, window, cx);
                });
            }
            Err(why) => {
                // In its corner it closes at its end, and this is all there is to tell it.
                if watch.read(cx).is_small()
                    && let Some(asks) = watch.read(cx).asks(video)
                {
                    Toast::new(format!("{} can't be played", asks.name))
                        .description(why.clone())
                        .show(window, cx);
                }
                watch.update(cx, |watch, cx| watch.found_nothing(why, window, cx));
            }
        }
    }

    /// Of what was found for the next episode, what was chosen for the series, or else what's
    /// nearest to what plays now. Or why there's none.
    fn next_release(
        &self,
        watch: &Entity<Watch>,
        streams: Streams,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Stream, String> {
        let data = match streams {
            Streams::Ready(data) => data,
            Streams::Nobody => return Err("None of your addons has releases.".into()),
            Streams::Failed(why) => return Err(why),
            Streams::None | Streams::Waiting => return Err("Nothing was found.".into()),
        };
        let now = Known::from(watch.read(cx).release());
        let key = watch.read(cx).title().key().to_owned();
        let played = self.shared.bridge.played_of(&key);
        let played = played.filter(|p: &Played| p.chosen).unwrap_or(Played {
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
}
