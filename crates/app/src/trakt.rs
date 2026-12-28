//! Trakt: what's watched goes there, and what was watched elsewhere comes back. See
//! `specs/trakt.md`.

mod page;
mod places;
mod tell;

use std::{collections::HashSet, path::PathBuf, rc::Rc, time::Duration};

use bridge::{Bridge, Left, Resume, Row, RowState, Title, TraktLink};
use chrono::{DateTime, TimeDelta, Utc};
use gpui::{Context, Entity, EventEmitter, ScrollHandle, Task, Window};
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;
use trakt::{Client, Error, Kept, Listed, Rated, Tokens, What};
use zen::{Toast, Tone};

pub use self::tell::Following;
use self::{
    places::{Lists, Picks, Place},
    tell::Teller,
};
use crate::{
    now::{Now, Wants},
    secrets,
    watch::Watch,
};

const KEPT: &str = "stremio_zen_trakt";
/// So much of a film is all of it, but for the credits.
const SEEN: f64 = 0.85;
/// Asked again when the window is looked at after this long.
const OLD: TimeDelta = TimeDelta::minutes(5);
/// Recommendations change slowly, and are the most to ask for.
const PICKED: TimeDelta = TimeDelta::hours(6);
/// How long after something was told its lists have it.
pub const SETTLES: Duration = Duration::from_secs(4);

/// Kept on disk, beside the lists.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Own {
    /// The client ID of the user's own app at Trakt.
    app: String,
    /// Whose account it is.
    name: String,
    /// Taken out of Continue watching, by IMDb id, and when. Trakt isn't told.
    gone: Vec<(String, DateTime<Utc>)>,
    resumes: bool,
    watchlist: bool,
    picks: bool,
    lists: Lists,
}

impl Default for Own {
    fn default() -> Self {
        Self {
            app: String::new(),
            name: String::new(),
            gone: vec![],
            resumes: true,
            watchlist: true,
            picks: true,
            lists: Lists::default(),
        }
    }
}

enum State {
    Off,
    /// Until the user has said yes in the browser.
    Asking(AbortHandle),
    On(Teller),
    /// It was, and Trakt doesn't know this PC any more.
    Lost,
}

pub struct Trakt {
    bridge: Bridge,
    now: Rc<Now>,
    /// Of its settings.
    pub scroll: ScrollHandle,
    own: Own,
    state: State,
    client: Option<Client>,
    /// Where the tokens of whoever is here are.
    file: PathBuf,
    /// What the rest of it is called where it's kept, and what waits to be sent.
    kept: String,
    later: String,
    places: Vec<Place>,
    /// Rows for Board.
    pub rows: Vec<Row>,
    typed: String,
    wrong: Option<String>,
    asked_at: Option<DateTime<Utc>>,
    asking: Option<Task<()>>,
    /// Of the series whose page is open: its IMDb id, and its episodes watched.
    episodes: (String, HashSet<(u32, u32)>),
    /// What's being rated. It stays while its dialog closes.
    rating: Option<Title>,
    rates: bool,
    /// The one that the Stremio account has, which needs no app of the user's own.
    link: TraktLink,
    /// Whether Stremio's own lists from Trakt are among the addons.
    lists_there: bool,
    /// The browser was sent to make the link, or to make it again.
    linking: bool,
    /// The dialog that connects an app of the user's own is open.
    sets_up: bool,
    /// The question before the link is ended.
    unlinks: bool,
}

/// The tokens' own file, which only this Windows account can read.
struct File(PathBuf);

impl Kept for File {
    fn keep(&self, tokens: Option<&Tokens>) {
        let bytes = tokens.map(|tokens| serde_json::to_vec(tokens).expect("it's plain"));
        if let Err(error) = secrets::keep(&self.0, bytes.as_deref()) {
            tracing::error!("Trakt's tokens couldn't be kept: {error}");
        }
    }
}

impl Trakt {
    pub fn new(bridge: &Bridge, now: &Rc<Now>) -> Self {
        let kept = bridge.own_name(KEPT);
        let later = bridge.own_name(tell::LATER);
        let own: Own = bridge.stored(&kept).unwrap_or_default();
        let file = secrets::file(now.folder(), "trakt", &bridge.whose());
        let tokens =
            secrets::read(&file).and_then(|bytes| serde_json::from_slice::<Tokens>(&bytes).ok());
        let client = tokens.and_then(|tokens| {
            Client::new(&own.app, Some(tokens), Box::new(File(file.clone()))).ok()
        });
        let state = match &client {
            Some(client) => State::On(Teller::new(client.clone(), bridge.clone(), later.clone())),
            None if own.name.is_empty() => State::Off,
            None => State::Lost,
        };
        let mut this = Self {
            bridge: bridge.clone(),
            now: now.clone(),
            scroll: ScrollHandle::new(),
            typed: own.app.clone(),
            own,
            state,
            client,
            file,
            kept,
            later,
            places: vec![],
            rows: vec![],
            wrong: None,
            asked_at: None,
            asking: None,
            episodes: Default::default(),
            rating: None,
            rates: false,
            link: TraktLink::default(),
            lists_there: false,
            linking: false,
            sets_up: false,
            unlinks: false,
        };
        this.work_out();
        this
    }

    /// Somebody else is here. What still waits for the browser isn't theirs.
    pub fn begin_again(&mut self) {
        if let State::Asking(job) = &self.state {
            job.abort();
        }
        *self = Self::new(&self.bridge, &self.now);
    }

    fn teller(&self) -> Option<&Teller> {
        match &self.state {
            State::On(teller) => Some(teller),
            _ => None,
        }
    }

    pub fn is_on(&self) -> bool {
        self.teller().is_some()
    }

    /// Tells it of this film or episode for as long as what's given is held.
    pub fn follow(
        &self,
        kind: &str,
        video: &str,
        aiostreams: Option<&aiostreams::Client>,
    ) -> Option<Following> {
        Some(self.teller()?.follow(kind, video, aiostreams.cloned()))
    }

    /// What the lists come to.
    fn work_out(&mut self) {
        let Own {
            lists,
            resumes,
            watchlist,
            picks,
            ..
        } = &self.own;
        let on = self.is_on();
        self.places = if on && *resumes {
            places::places(lists)
        } else {
            vec![]
        };
        let row = |shows: bool, key: &str, name: &str, titles: &[Listed]| {
            let titles: Vec<_> = titles
                .iter()
                .map(|listed| places::title(&listed.what, &listed.about))
                .collect();
            (on && shows && !titles.is_empty()).then(|| Row {
                key: format!("trakt {key}"),
                name: name.into(),
                addon: "Trakt".into(),
                state: RowState::Ready(titles),
                short: false,
                more: false,
            })
        };
        let picked = |picks: &Picks| {
            if picks.trending {
                "Trending"
            } else {
                "Recommended"
            }
        };
        let films = format!("{} · Films", picked(&lists.films));
        let shows = format!("{} · Series", picked(&lists.shows));
        self.rows = [
            row(*watchlist, "watchlist", "Watchlist", &lists.watchlist),
            row(*picks, "films", &films, &lists.films.titles),
            row(*picks, "shows", &shows, &lists.shows.titles),
        ]
        .into_iter()
        .flatten()
        .collect();
    }

    fn place(&self, title: &Title) -> Option<&Place> {
        let id = title.imdb.as_ref()?;
        self.places.iter().find(|place| &place.title.id == id)
    }

    pub fn left(&self, title: &Title, ours: Option<Left>) -> Option<Left> {
        places::newer(ours, self.place(title))
    }

    pub fn resumes(
        &self,
        ours: Vec<Resume>,
        seen: impl Fn(&Title) -> Option<DateTime<Utc>>,
    ) -> Vec<Resume> {
        let gone = |title: &Title| {
            let gone = self.own.gone.iter().find(|(id, _)| *id == title.id);
            gone.map(|(_, when)| *when)
        };
        places::merged(ours, &self.places, |title| seen(title).max(gone(title)))
    }

    pub fn in_watchlist(&self, title: &Title) -> bool {
        what(title).is_some_and(|what| {
            let mut list = self.own.lists.watchlist.iter();
            list.any(|listed| listed.what == what)
        })
    }

    pub fn rating(&self, title: &Title) -> Option<u8> {
        let what = what(title)?;
        let rated = self.own.lists.ratings.iter().find(|r| r.what == what)?;
        Some(rated.rating)
    }

    /// Whether Trakt has an episode of the series that's open as watched.
    pub fn has_seen(&self, title: &Title, season: u32, number: u32) -> bool {
        self.is_on()
            && title.key() == self.episodes.0
            && self.episodes.1.contains(&(season, number))
    }
}

/// None for a title that Trakt can't be told of.
fn what(title: &Title) -> Option<What> {
    What::title(&title.kind, title.key())
}

/// What there's to ask for, together. What fails stays as it was.
async fn ask(client: Client, had: Lists) -> Result<Option<Lists>, Error> {
    let changes = client.last_changes().await?;
    let now = Utc::now();
    let picks = had.picked_at.is_none_or(|at| now - at > PICKED);
    if changes == had.changes && !picks {
        return Ok(None);
    }
    let mut lists = had;
    fn take<T>(to: &mut T, what: &str, from: Result<T, Error>) {
        match from {
            Ok(new) => *to = new,
            Err(error) => tracing::warn!("Trakt's {what} can't be read: {error}"),
        }
    }
    let (paused, next, watchlist, ratings) = tokio::join!(
        client.paused(),
        client.up_next(),
        client.watchlist(),
        client.ratings(),
    );
    take(&mut lists.paused, "places", paused);
    take(&mut lists.next, "next episodes", next);
    take(&mut lists.watchlist, "watchlist", watchlist);
    take(&mut lists.ratings, "ratings", ratings);
    lists.changes = changes;
    if picks {
        let (films, shows) = tokio::join!(pick(&client, true), pick(&client, false));
        take(&mut lists.films, "recommended films", films);
        take(&mut lists.shows, "recommended series", shows);
        lists.picked_at = Some(now);
    }
    Ok(Some(lists))
}

async fn pick(client: &Client, films: bool) -> Result<Picks, Error> {
    let titles = client.recommended(films).await?;
    let trending = titles.is_empty();
    let titles = if trending {
        client.trending(films).await?
    } else {
        titles
    };
    Ok(Picks { titles, trending })
}

impl EventEmitter<Wants> for Trakt {}

impl Trakt {
    /// Who tells Trakt what's watched, once: the app itself where the user has connected it, or
    /// else Stremio, if the account is linked. An addon that does the same is told only when
    /// neither does.
    pub fn tell(&mut self) {
        let own = self.is_on();
        let linked = self.bridge.tell_trakt_through_stremio(!own);
        self.bridge.tell_trakt_addons(!own && !linked);
        let (link, lists_there) = self
            .bridge
            .read(|model| (model.trakt_link(), model.has_trakts_lists()));
        self.linking &= link != TraktLink::On;
        (self.link, self.lists_there) = (link, lists_there);
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        self.work_out();
        self.bridge.store(&self.kept, Some(&self.own));
        cx.emit(Wants::Read);
        cx.notify();
    }

    /// Reads Trakt's lists again after `rest`, and sends what still waits to be sent.
    pub fn refresh(&mut self, rest: Duration, cx: &mut Context<Self>) {
        let (Some(teller), Some(client)) = (self.teller().cloned(), &self.client) else {
            return;
        };
        let (client, tokio) = (client.clone(), self.bridge.tokio());
        self.asked_at = Some(Utc::now());
        self.asking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(rest).await;
            let Ok(had) = this.read_with(cx, |this, _| this.own.lists.clone()) else {
                return;
            };
            let job = tokio.spawn(async move {
                teller.catch_up().await;
                ask(client, had).await
            });
            let Ok(answer) = job.await else { return };
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(None) => return,
                    Ok(Some(lists)) => this.own.lists = lists,
                    Err(Error::SignedOut) => {
                        this.state = State::Lost;
                        this.tell();
                    }
                    Err(error) => return tracing::warn!("Trakt can't be asked: {error}"),
                }
                this.keep(cx);
            });
        }));
    }

    /// The window is being looked at again.
    pub fn may_be_old(&mut self, cx: &mut Context<Self>) {
        if self.linking {
            // Back from the browser, perhaps with a link.
            self.bridge.read_account();
        }
        let old = |at: DateTime<Utc>| Utc::now() - at > OLD;
        if self.asked_at.is_none_or(old) {
            self.refresh(Duration::ZERO, cx);
        }
    }

    /// Taken out of Continue watching: Trakt's place in it is forgotten here, and not there.
    pub fn leave_place(&mut self, title: &Title) {
        if self.place(title).is_none() {
            return;
        }
        let id = title.key().to_owned();
        let gone = &mut self.own.gone;
        gone.retain(|(had, _)| *had != id);
        gone.push((id, Utc::now()));
        let too_many = gone.len().saturating_sub(200);
        gone.drain(..too_many);
        self.bridge.store(&self.kept, Some(&self.own));
    }

    /// A film or episodes were marked as watched here, or as not watched.
    pub fn tell_marked(&mut self, kind: &str, videos: &[String], watched: bool) {
        let all: Vec<What> = videos
            .iter()
            .filter_map(|video| What::video(kind, video))
            .collect();
        if all.is_empty() || self.teller().is_none() {
            return;
        }
        // What it says of the page that's open is changed at once.
        let (open, seen) = &mut self.episodes;
        for what in &all {
            if let What::Episode {
                show,
                season,
                number,
            } = what
                && show == open
            {
                if watched {
                    seen.insert((*season, *number));
                } else {
                    seen.remove(&(*season, *number));
                }
            }
        }
        if watched {
            // What's watched isn't left halfway any more.
            let places = &mut self.places;
            places.retain(|place| !videos.contains(&place.video));
        }
        if let Some(teller) = self.teller() {
            teller.marked(all, watched);
        }
    }

    /// Which episodes of a series Trakt has as watched, for its page.
    pub fn read_episodes(&mut self, title: &Title, cx: &mut Context<Self>) {
        let (Some(client), true) = (self.client.clone(), self.is_on()) else {
            return;
        };
        let Some(show @ What::Show(_)) = what(title) else {
            return;
        };
        let id = title.key().to_owned();
        if self.episodes.0 != id {
            self.episodes = (id.clone(), HashSet::new());
        }
        let since = self.now.since();
        let job = self
            .bridge
            .tokio()
            .spawn(async move { client.episodes_watched(&show).await });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(watched)) = job.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.episodes.0 == id && this.now.since() == since {
                    this.episodes.1 = watched.into_iter().collect();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Shows a change to `what` at once, and takes it back if Trakt doesn't take it.
    fn change(
        &mut self,
        what: &What,
        change: impl FnOnce(&mut Lists),
        send: impl Future<Output = Result<(), Error>> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was = self.own.lists.entry(what);
        let since = self.now.since();
        change(&mut self.own.lists);
        self.keep(cx);
        let sending = self.bridge.sending();
        let job = self.bridge.tokio().spawn(async move {
            let sent = send.await;
            drop(sending);
            sent
        });
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update_in(cx, |this, window, cx| match answer {
                // Somebody else is here by now, with lists of their own.
                _ if this.now.since() != since => {}
                Ok(Ok(())) => this.refresh(SETTLES, cx),
                Ok(Err(error)) => {
                    this.own.lists.put_back(was);
                    this.keep(cx);
                    Toast::new("Trakt didn't take that")
                        .description(error.to_string())
                        .tone(Tone::Negative)
                        .show(window, cx);
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    pub fn set_in_watchlist(
        &mut self,
        title: Title,
        there: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(client), Some(what)) = (self.client.clone(), what(&title)) else {
            return;
        };
        let listed = Listed {
            what: what.clone(),
            about: trakt::About {
                title: title.name.clone(),
                year: title.year,
                overview: title.about.clone(),
                ..Default::default()
            },
        };
        self.change(
            &what.clone(),
            |lists| {
                lists.watchlist.retain(|had| had.what != listed.what);
                if there {
                    lists.watchlist.insert(0, listed);
                }
            },
            async move { client.set_in_watchlist(&what, there).await },
            window,
            cx,
        );
        Toast::new(if there {
            "Added to your Trakt watchlist"
        } else {
            "Removed from your Trakt watchlist"
        })
        .description(title.name)
        .show(window, cx);
    }

    /// A film was just watched to its end: asks what they think of it, once.
    pub fn may_rate(&self, watch: &Entity<Watch>, window: &mut Window, cx: &mut Context<Self>) {
        let watch = watch.read(cx);
        let title = watch.title().clone();
        let film = matches!(what(&title), Some(What::Film(_)));
        if !film || !self.is_on() || watch.share() < SEEN || self.rating(&title).is_some() {
            return;
        }
        let this = cx.weak_entity();
        Toast::new(format!("How was {}?", title.name))
            .action("Rate it", move |_, cx| {
                let _ = this.update(cx, |this, cx| this.ask_for_rating(title.clone(), cx));
            })
            .show(window, cx);
    }

    fn rate(
        &mut self,
        title: &Title,
        rating: Option<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(client), Some(what)) = (self.client.clone(), what(title)) else {
            return;
        };
        let of = what.clone();
        self.change(
            &what.clone(),
            |lists| {
                lists.ratings.retain(|had| had.what != of);
                lists
                    .ratings
                    .extend(rating.map(|rating| Rated { what: of, rating }));
            },
            async move { client.rate(&what, rating).await },
            window,
            cx,
        );
    }

    /// Opens Trakt's page in the browser, and waits for the answer.
    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self.typed.trim().to_owned();
        if app.is_empty() || matches!(self.state, State::Asking(_)) {
            return;
        }
        let kept = Box::new(File(self.file.clone()));
        let Ok(client) = Client::new(&app, None, kept) else {
            return;
        };
        self.wrong = None;
        let (opens, open) = tokio::sync::oneshot::channel();
        let asks = client.clone();
        let job = self.bridge.tokio().spawn(async move {
            let attempt = asks.sign_in().await?;
            let _ = opens.send(attempt.page().to_string());
            asks.finish_sign_in(attempt).await?;
            asks.name().await
        });
        self.state = State::Asking(job.abort_handle());
        let since = self.now.since();
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(page) = open.await {
                let _ = cx.update(|_, cx| cx.open_url(&page));
            }
            let answer = job.await;
            let _ = this.update_in(cx, |this, window, cx| {
                // Given up, or asked again since.
                let Some(answer) = answer.ok().filter(|_| this.now.since() == since) else {
                    return;
                };
                window.activate_window();
                match answer {
                    Ok(name) => this.connected(app, name, client, window, cx),
                    Err(error) => {
                        tracing::warn!("Trakt wasn't connected: {error}");
                        this.state = State::Off;
                        this.wrong = Some(error.to_string());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn connected(
        &mut self,
        app: String,
        name: String,
        client: Client,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let own = &mut self.own;
        if own.name != name {
            // Another's lists, and what was to go into their history.
            own.lists = Lists::default();
            own.gone = vec![];
            tell::forget(&self.bridge, &self.later);
        }
        (own.app, own.name) = (app, name);
        let (bridge, later) = (self.bridge.clone(), self.later.clone());
        self.state = State::On(Teller::new(client.clone(), bridge, later));
        self.client = Some(client);
        self.sets_up = false;
        self.tell();
        self.keep(cx);
        self.refresh(Duration::ZERO, cx);
        Toast::new("Trakt is connected")
            .description("What you watch goes there from now on.")
            .show(window, cx);
    }

    fn stop_asking(&mut self, cx: &mut Context<Self>) {
        if let State::Asking(job) = &self.state {
            job.abort();
            self.state = State::Off;
            cx.notify();
        }
    }

    /// Forgets the account and all that came from it.
    fn sign_out(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client.take() else {
            return;
        };
        // What plays now isn't told to the end.
        if let Some(watch) = self.now.watch() {
            watch.update(cx, |watch, _| watch.untell());
        }
        let sending = self.bridge.sending();
        self.bridge.tokio().spawn(async move {
            client.sign_out().await;
            drop(sending);
        });
        match self.teller() {
            Some(teller) => teller.end(),
            None => tell::forget(&self.bridge, &self.later),
        }
        let app = std::mem::take(&mut self.own.app);
        self.own = Own {
            app,
            ..Own::default()
        };
        self.state = State::Off;
        self.asking = None;
        self.tell();
        self.keep(cx);
    }
}
