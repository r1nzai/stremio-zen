//! Telling Trakt what's watched, from a task of its own: the player never waits for it, and the
//! app only for a moment as it closes.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
};

use bridge::{Bridge, Moment, Sending};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use trakt::{Act, Client, Follow, What};

const LATER: &str = "stremio_zen_trakt_later";
/// The oldest go first.
const MOST: usize = 500;

/// Watched, and not known to be in Trakt's history yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Watched {
    what: What,
    at: DateTime<Utc>,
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
    list: Mutex<Vec<Watched>>,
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
    pub fn new(client: Client, bridge: Bridge) -> Self {
        let (out, told) = unbounded_channel();
        let teller = Self {
            out,
            client,
            later: Arc::new(Later {
                list: Mutex::new(bridge.stored(LATER).unwrap_or_default()),
                busy: tokio::sync::Mutex::default(),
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

    /// Something was marked as watched just now.
    pub fn watched(&self, what: What) {
        self.later.add(
            &self.bridge,
            Watched {
                what,
                at: Utc::now(),
            },
        );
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
        for watched in list {
            // Its answer may have been lost, and not the question.
            let there = match self.client.has_watched(&watched.what, watched.at).await {
                Ok(there) => there,
                Err(error) => {
                    tracing::info!("Trakt's history can't be read: {error}");
                    return;
                }
            };
            let added = if there {
                Ok(())
            } else {
                self.client.add_to_history(&watched.what, watched.at).await
            };
            match added {
                Err(error) if error.passes() => return,
                Err(error) => tracing::warn!("Trakt doesn't take what was watched: {error}"),
                Ok(()) => {}
            }
            self.later.remove(&self.bridge, &watched);
        }
    }

    /// How much waits to be sent.
    pub fn waiting(&self) -> usize {
        self.later.list.lock().expect("later").len()
    }

    /// It was another account's.
    pub fn forget(bridge: &Bridge) {
        bridge.store(LATER, None::<&()>);
    }
}

impl Later {
    fn add(&self, bridge: &Bridge, watched: Watched) {
        self.change(bridge, |list| {
            list.push(watched);
            let too_many = list.len().saturating_sub(MOST);
            list.drain(..too_many);
        });
    }

    fn remove(&self, bridge: &Bridge, watched: &Watched) {
        self.change(bridge, |list| list.retain(|one| one != watched));
    }

    fn change(&self, bridge: &Bridge, change: impl FnOnce(&mut Vec<Watched>)) {
        let mut list = self.list.lock().expect("later");
        change(&mut list);
        bridge.store(LATER, Some(&*list).filter(|list| !list.is_empty()));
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
        };
        let _busy = if counts {
            // Before it's sent: the app, or the network, may be gone before the answer.
            later.add(&bridge, watched.clone());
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
            later.remove(&bridge, &watched);
        }
    }
}

/// Whether `newer` says all that `older` would: it's of the same film, and nothing's lost.
fn replaces(newer: &Told, older: &Told) -> bool {
    newer.what == older.what && !older.counts()
}
