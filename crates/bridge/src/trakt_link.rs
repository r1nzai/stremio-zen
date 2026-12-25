//! The Trakt account that's linked to the Stremio account. Stremio tells it what's watched, once
//! the app has told Stremio: the official apps do that with three of the events they send, and
//! those three are all that's sent from here. See `specs/trakt.md`.

use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use stremio_core::{
    runtime::msg::{ActionCtx, Event},
    types::{
        addon::Descriptor,
        api::{APIRequest, APIResult, SuccessResponse, fetch_api},
        profile::{AuthKey, Profile},
    },
};
use url::Url;

use crate::{AppModel, Bridge, DesktopEnv, env::Sending};

/// As long as the official apps wait before they send again.
const AGAIN: Duration = Duration::from_secs(30);
/// What's said together goes together.
const GATHER: Duration = Duration::from_millis(300);
/// The oldest go first, when Stremio can't be reached for long.
const MOST: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TraktLink {
    /// Nobody has signed in to Stremio.
    #[default]
    SignedOut,
    None,
    /// There was one, and Trakt has ended it since.
    Expired,
    On,
}

struct Told {
    to: AuthKey,
    event: Value,
    /// While it's held, the app waits a moment before it closes.
    _sending: Option<Sending>,
}

#[derive(Default)]
pub(crate) struct Teller {
    /// Whose Stremio account is told; None while nobody's is.
    to: Mutex<Option<AuthKey>>,
    waiting: Mutex<VecDeque<Told>>,
    number: AtomicU64,
    news: tokio::sync::Notify,
}

fn seconds_now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

fn link(profile: &Profile, now: u64) -> TraktLink {
    let Some(auth) = &profile.auth else {
        return TraktLink::SignedOut;
    };
    let Some(trakt) = &auth.user.trakt else {
        return TraktLink::None;
    };
    let from = u64::try_from(trakt.created_at.timestamp()).unwrap_or(0);
    let lasts = u64::try_from(trakt.expires_in.num_seconds()).unwrap_or(0);
    if now < from + lasts {
        TraktLink::On
    } else {
        TraktLink::Expired
    }
}

/// Whether it's the addon that Stremio itself has for the link: lists from Trakt, for Board.
fn is_stremios(addon: &Descriptor) -> bool {
    let link = &addon.transport_url;
    let host = link.host_str().unwrap_or_default();
    (host == "strem.io" || host.ends_with(".strem.io")) && link.path().starts_with("/trakt/")
}

/// What of core's news Stremio needs to keep Trakt up to date. Nothing else is for anyone.
fn event(event: &Event) -> Option<(&'static str, Value)> {
    match event {
        // How a film's start is told; the two after it are for what comes then.
        Event::PlayerPlaying { load_time, context } => Some((
            "playerPlaying",
            json!({ "loadTime": load_time, "player": context }),
        )),
        Event::TraktPlaying { context } => Some(("traktPlaying", json!({ "player": context }))),
        Event::TraktPaused { context } => Some(("traktPaused", json!({ "player": context }))),
        _ => None,
    }
}

impl Teller {
    /// Core has said something.
    pub(crate) fn hear(&self, heard: &Event) {
        // What's behind a pasted link has no title that could be told.
        let has_title = |(_, told): &(_, Value)| !told["player"]["libItemID"].is_null();
        let Some((name, mut told)) = event(heard).filter(has_title) else {
            return;
        };
        let Some(to) = self.to.lock().expect("told").clone() else {
            return;
        };
        let number = self.number.fetch_add(1, Ordering::Relaxed) + 1;
        let when = SystemTime::now().duration_since(UNIX_EPOCH);
        told["eventName"] = name.into();
        told["eventTime"] = json!(when.unwrap_or_default().as_millis() as u64);
        told["eventNumber"] = number.into();
        // Which app it is, and nothing of whose it is or what it runs on.
        told["app"] = json!({ "appType": "stremio-zen", "appVersion": env!("CARGO_PKG_VERSION") });
        let mut waiting = self.waiting.lock().expect("waiting");
        waiting.push_back(Told {
            to,
            event: told,
            _sending: Some(DesktopEnv::shared().sending()),
        });
        while waiting.len() > MOST {
            waiting.pop_front();
        }
        drop(waiting);
        self.news.notify_one();
    }

    /// Sends what waits, for as long as the app runs.
    pub(crate) async fn work(&self) {
        loop {
            self.news.notified().await;
            tokio::time::sleep(GATHER).await;
            while let Some(some) = self.next() {
                let request = APIRequest::Events {
                    auth_key: some[0].to.clone(),
                    events: some.iter().map(|told| told.event.clone()).collect(),
                };
                let answer = fetch_api::<DesktopEnv, _, _, SuccessResponse>(&request).await;
                match answer {
                    Ok(APIResult::Ok(_)) => {
                        tracing::info!("told Stremio what plays, for Trakt: {}", some.len());
                    }
                    // Signed out meanwhile: it's no use to say it again.
                    Ok(APIResult::Err(error)) => {
                        tracing::warn!("Stremio doesn't take what's for Trakt: {}", error.message);
                    }
                    Err(error) => {
                        tracing::info!("Stremio wasn't told what plays: {}", error.message());
                        self.put_back(some);
                        tokio::time::sleep(AGAIN).await;
                    }
                }
            }
        }
    }

    fn put_back(&self, some: Vec<Told>) {
        let mut waiting = self.waiting.lock().expect("waiting");
        for told in some.into_iter().rev() {
            // Nor does the app wait for it any more.
            waiting.push_front(Told {
                _sending: None,
                ..told
            });
        }
    }

    /// The first that wait, all of one account.
    fn next(&self) -> Option<Vec<Told>> {
        let mut waiting = self.waiting.lock().expect("waiting");
        let to = waiting.front()?.to.clone();
        let same = waiting.iter().take_while(|told| told.to == to).count();
        Some(waiting.drain(..same).collect())
    }
}

impl AppModel {
    pub fn trakt_link(&self) -> TraktLink {
        link(&self.ctx.profile, seconds_now())
    }

    /// Whether Stremio's own lists from Trakt are there: history, watchlist, recommendations.
    pub fn has_trakts_lists(&self) -> bool {
        self.ctx.profile.addons.iter().any(is_stremios)
    }

    /// Stremio's page that links the account to Trakt, for a browser.
    pub fn trakts_page(&self) -> Option<Url> {
        let user = self.ctx.profile.auth.as_ref()?.user.id.to_string();
        let mut page = Url::parse("https://www.strem.io/trakt/auth").ok()?;
        page.path_segments_mut().ok()?.push(&user);
        Some(page)
    }
}

impl Bridge {
    /// Whether Stremio hears what plays, so that Trakt does. It mustn't while the app tells Trakt
    /// itself: it would be there twice. Says whether it does now.
    pub fn tell_trakt_through_stremio(&self, tell: bool) -> bool {
        let to = self.read(|model| {
            let on = tell && model.trakt_link() == TraktLink::On;
            model.ctx.profile.auth_key().filter(|_| on).cloned()
        });
        let told = to.is_some();
        *DesktopEnv::shared().trakt.to.lock().expect("told") = to;
        told
    }

    /// Asks Stremio who the account is again: it may have been linked in a browser meanwhile.
    pub fn read_account(&self) {
        if self.read(|model| model.ctx.profile.auth.is_some()) {
            self.act(ActionCtx::PullUserFromAPI { token: None });
        }
    }

    pub fn add_trakts_lists(&self) {
        self.act(ActionCtx::InstallTraktAddon);
    }

    /// Ends the link, for the whole account.
    pub fn unlink_trakt(&self) {
        self.act(ActionCtx::LogoutTrakt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(trakt: Value) -> Profile {
        let auth = serde_json::from_value(json!({
            "key": "k",
            "user": {
                "_id": "someone", "email": "somebody@example.com",
                "lastModified": "2026-01-01T00:00:00Z", "dateRegistered": "2026-01-01T00:00:00Z",
                "trakt": trakt,
                "gdpr_consent": { "tos": true, "privacy": true, "marketing": false },
            },
        }))
        .expect("an account");
        Profile {
            auth,
            ..Profile::default()
        }
    }

    #[test]
    fn a_link_lasts_as_long_as_trakt_said() {
        assert_eq!(link(&Profile::default(), 0), TraktLink::SignedOut);
        assert_eq!(link(&profile(Value::Null), 0), TraktLink::None);
        let linked = profile(json!({
            "created_at": 1_000, "expires_in": 500, "access_token": "t"
        }));
        assert_eq!(link(&linked, 1_499), TraktLink::On);
        assert_eq!(link(&linked, 1_500), TraktLink::Expired);
    }

    #[test]
    fn stremio_hears_of_nothing_else() {
        let playing = Event::TraktPlaying {
            context: Default::default(),
        };
        let (name, told) = event(&playing).unwrap();
        assert_eq!(name, "traktPlaying");
        assert!(told["player"].is_object());
        let stopped = Event::PlayerStopped {
            context: Default::default(),
        };
        assert!(event(&stopped).is_none());
        assert!(event(&Event::UserPulledFromAPI { uid: None }).is_none());
    }
}
