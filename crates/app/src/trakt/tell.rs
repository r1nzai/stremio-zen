//! Telling Trakt what's watched, from a task of its own: the player never waits for it, and the
//! app only for a moment as it closes.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use bridge::{Bridge, Moment, Sending};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use trakt::{Act, Client, Follow, What};

pub const LATER: &str = "stremio_zen_trakt_later";
/// The oldest go first.
const MOST: usize = 3000;

/// Watched, and not known to be in Trakt's history yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Watched {
    what: What,
    at: DateTime<Utc>,
    #[serde(default)]
    how: How,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum How {
    /// In the player: once more, if it was watched before.
    #[default]
    Played,
    /// By hand: nothing new if Trakt has it.
    Marked,
    /// Taken back.
    Unmarked,
}

struct Told {
    act: Act,
    what: What,
    percent: f64,
    at: DateTime<Utc>,
    _sending: Sending,
}

impl Told {
    fn counts(&self) -> bool {
        self.act.counts_at(self.percent)
    }
}

/// What's told goes in here, and is Trakt's as soon as it can be.
#[derive(Clone)]
pub struct Teller {
    out: UnboundedSender<Told>,
    client: Client,
    bridge: Bridge,
    later: Arc<Later>,
}

struct Later {
    /// What it's called where it's kept.
    name: String,
    list: Mutex<Vec<Watched>>,
    /// The account was left: nothing is kept for it any more.
    over: AtomicBool,
    /// Held while something that counts is sent, so that it isn't sent from two places.
    busy: tokio::sync::Mutex<()>,
}

/// One film or episode that plays. Letting go of it tells that it's over.
pub struct Following {
    follow: Follow,
    /// Of anime it has to be asked first.
    what: Arc<OnceLock<What>>,
    teller: Teller,
}

impl Teller {
    /// `later` is what holds what couldn't be sent yet.
    pub fn new(client: Client, bridge: Bridge, later: String) -> Self {
        let (out, told) = unbounded_channel();
        let teller = Self {
            out,
            client,
            later: Arc::new(Later {
                list: Mutex::new(bridge.stored(&later).unwrap_or_default()),
                over: AtomicBool::new(false),
                busy: tokio::sync::Mutex::default(),
                name: later,
            }),
            bridge,
        };
        // Without its own way in, or it would never end.
        let (client, bridge, later) = (
            teller.client.clone(),
            teller.bridge.clone(),
            teller.later.clone(),
        );
        teller
            .bridge
            .tokio()
            .spawn(tell(told, client, bridge, later));
        teller
    }

    /// What isn't known by an IMDb id is told only if `aiostreams` knows that.
    pub fn follow(
        &self,
        kind: &str,
        video: &str,
        aiostreams: Option<aiostreams::Client>,
    ) -> Following {
        let what = Arc::new(OnceLock::new());
        if let Some(known) = What::video(kind, video) {
            let _ = what.set(known);
        } else if let Some(aiostreams) = aiostreams {
            let (what, kind, video) = (what.clone(), kind.to_owned(), video.to_owned());
            self.bridge.tokio().spawn(async move {
                match aiostreams.on_imdb(&video).await {
                    Ok(Some(id)) => {
                        if let Some(known) = What::video(&kind, &id) {
                            let _ = what.set(known);
                        }
                    }
                    Ok(None) => tracing::info!("Trakt isn't told: what plays isn't on IMDb"),
                    Err(error) => tracing::info!("Trakt isn't told: {error}"),
                }
            });
        }
        Following {
            follow: Follow::default(),
            what,
            teller: self.clone(),
        }
    }

    fn tell(&self, what: &What, (act, percent): (Act, f64)) {
        let _ = self.out.send(Told {
            act,
            what: what.clone(),
            percent,
            at: Utc::now(),
            _sending: self.bridge.sending(),
        });
    }

    /// These were marked as watched just now, or as not watched.
    pub fn marked(&self, all: Vec<What>, watched: bool) {
        let how = if watched { How::Marked } else { How::Unmarked };
        let at = Utc::now();
        let all = all.into_iter().map(|what| Watched { what, at, how });
        self.later.add(&self.bridge, all);
        let (this, sending) = (self.clone(), self.bridge.sending());
        self.bridge.tokio().spawn(async move {
            this.catch_up().await;
            drop(sending);
        });
    }

    /// Sends what couldn't be sent before.
    pub async fn catch_up(&self) {
        let _busy = self.later.busy.lock().await;
        let list = self.later.list.lock().expect("later").clone();
        // What was marked in one go is sent in one.
        let together = |one: &Watched, next: &Watched| {
            one.how != How::Played && (one.how, one.at) == (next.how, next.at)
        };
        for some in list.chunk_by(together) {
            match self.send(some).await {
                Err(error) if error.passes() => {
                    tracing::info!("Trakt's history can't be changed: {error}");
                    return;
                }
                Err(error) => tracing::warn!("Trakt doesn't take what was watched: {error}"),
                Ok(()) => {}
            }
            self.later.remove(&self.bridge, some);
        }
    }

    async fn send(&self, some: &[Watched]) -> Result<(), trakt::Error> {
        let Some(first) = some.first() else {
            return Ok(());
        };
        let mut all: Vec<What> = some.iter().map(|one| one.what.clone()).collect();
        match (first.how, &first.what) {
            (How::Unmarked, _) => return self.client.remove_from_history(&all).await,
            (How::Marked, What::Episode { show, .. }) => {
                let show = show.clone();
                let had = self.client.episodes_watched(&What::Show(show)).await?;
                all.retain(|what| match what {
                    What::Episode { season, number, .. } => !had.contains(&(*season, *number)),
                    _ => true,
                });
            }
            // Its answer may have been lost, and not the question.
            (_, what) => {
                if self.client.has_watched(what, first.at).await? {
                    return Ok(());
                }
            }
        }
        if all.is_empty() {
            return Ok(());
        }
        self.client.add_all_to_history(&all, first.at).await
    }

    /// How much waits to be sent.
    pub fn waiting(&self) -> usize {
        self.later.list.lock().expect("later").len()
    }

    /// The account is left. Something of it may still be under way, or play: that's kept no more.
    pub fn end(&self) {
        let mut list = self.later.list.lock().expect("later");
        self.later.over.store(true, Ordering::Relaxed);
        list.clear();
        forget(&self.bridge, &self.later.name);
    }
}

/// What waited was another account's.
pub fn forget(bridge: &Bridge, later: &str) {
    bridge.store(later, None::<&()>);
}

impl Later {
    fn add(&self, bridge: &Bridge, watched: impl IntoIterator<Item = Watched>) {
        self.change(bridge, |list| {
            list.extend(watched);
            let too_many = list.len().saturating_sub(MOST);
            list.drain(..too_many);
        });
    }

    fn remove(&self, bridge: &Bridge, sent: &[Watched]) {
        self.change(bridge, |list| list.retain(|one| !sent.contains(one)));
    }

    fn change(&self, bridge: &Bridge, change: impl FnOnce(&mut Vec<Watched>)) {
        let mut list = self.list.lock().expect("later");
        if self.over.load(Ordering::Relaxed) {
            return;
        }
        change(&mut list);
        bridge.store(&self.name, Some(&*list).filter(|list| !list.is_empty()));
    }
}

impl Following {
    pub fn moment(&mut self, now: Moment) {
        let Some(what) = self.what.get() else {
            return;
        };
        let told = self
            .follow
            .moment(now.time, now.duration, now.paused, now.ended);
        if let Some(told) = told {
            self.teller.tell(what, told);
        }
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        if let (Some(told), Some(what)) = (self.follow.over(), self.what.get()) {
            self.teller.tell(what, told);
        }
    }
}

async fn tell(
    mut told: UnboundedReceiver<Told>,
    client: Client,
    bridge: Bridge,
    later: Arc<Later>,
) {
    let mut waiting = VecDeque::new();
    loop {
        if waiting.is_empty() {
            let Some(one) = told.recv().await else {
                return;
            };
            waiting.push_back(one);
        }
        while let Ok(more) = told.try_recv() {
            waiting.push_back(more);
        }
        let Some(one) = waiting.pop_front() else {
            continue;
        };
        if waiting.front().is_some_and(|next| replaces(next, &one)) {
            continue;
        }
        let counts = one.counts();
        let watched = Watched {
            what: one.what.clone(),
            at: one.at,
            how: How::Played,
        };
        let _busy = if counts {
            // Before it's sent: the app, or the network, may be gone before the answer.
            later.add(&bridge, [watched.clone()]);
            Some(later.busy.lock().await)
        } else {
            None
        };
        match client.scrobble(one.act, &one.what, one.percent).await {
            Ok(()) => tracing::info!("told Trakt: {:?} at {:.0}%", one.act, one.percent),
            Err(error) => {
                tracing::warn!("Trakt wasn't told of {:?}: {error}", one.act);
                if error.passes() {
                    continue;
                }
            }
        }
        if counts {
            later.remove(&bridge, std::slice::from_ref(&watched));
        }
    }
}

/// Whether `newer` says all that `older` would: it's of the same film, and nothing's lost.
fn replaces(newer: &Told, older: &Told) -> bool {
    newer.what == older.what && !older.counts()
}
