use std::{
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use reqwest::{Method, StatusCode, header};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use url::Url;

use crate::{
    About, Act, Listed, Paused, REDIRECT, Rated, SignIn, Tokens, UpNext, What,
    sign_in::Granted,
    types::listed_together,
    types::{Entry, Progressed},
};

const AUTH: &str = "https://auth.trakt.tv/";
const API: &str = "https://api.trakt.tv/";
/// Theirs: one change a second.
const BETWEEN_WRITES: Duration = Duration::from_millis(1100);
/// Tokens last a week. One is changed for a new one this long before.
const EARLY: TimeDelta = TimeDelta::days(1);
/// Told to wait longer than this, it's given up for now.
const PATIENCE: Duration = Duration::from_secs(30);
/// The most they give at once.
const PAGE: usize = 250;
/// Of lists that are read whole.
const PAGES: usize = 12;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Trakt can't be reached")]
    Unreachable,
    #[error("Trakt doesn't know this PC any more. Connect it again.")]
    SignedOut,
    #[error("You didn't allow it on Trakt's page")]
    Declined,
    #[error("Trakt doesn't accept this client ID")]
    App,
    #[error("Something else on this PC uses port {0}, which signing in needs")]
    Port(u16),
    #[error("Trakt is getting too many requests. It works again in a few minutes.")]
    TooMany,
    #[error("The list is as long as your Trakt account allows")]
    Full,
    #[error("Trakt has locked this account. Its support can say why.")]
    Locked,
    #[error("Trakt doesn't know this title")]
    Unknown,
    #[error("Trakt answered with something unexpected ({0})")]
    Unexpected(String),
}

impl Error {
    /// Whether it may work later, with nothing changed.
    pub fn passes(&self) -> bool {
        matches!(self, Self::Unreachable | Self::TooMany | Self::SignedOut)
    }
}

/// Keeps the tokens, which change every few days. None once they don't work any more.
pub trait Kept: Send + Sync {
    fn keep(&self, tokens: Option<&Tokens>);
}

/// Trakt, for one app of theirs and one account.
#[derive(Clone)]
pub struct Client(Arc<Inner>);

struct Inner {
    http: reqwest::Client,
    auth: Url,
    api: Url,
    /// The app's client ID.
    app: String,
    tokens: Mutex<Option<Tokens>>,
    kept: Box<dyn Kept>,
    /// When something was last changed there. Held while it is, so that changes go one by one.
    wrote: Mutex<Option<Instant>>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("trakt::Client").finish_non_exhaustive()
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Settings {
    user: User,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct User {
    username: String,
    name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Seen {
    seasons: Vec<SeenSeason>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SeenSeason {
    number: u32,
    episodes: Vec<SeenEpisode>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SeenEpisode {
    number: u32,
    completed: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Trending {
    movie: Option<About>,
    show: Option<About>,
}

impl Client {
    pub fn new(app: &str, tokens: Option<Tokens>, kept: Box<dyn Kept>) -> Result<Self, Error> {
        Self::at(AUTH, API, app, tokens, kept)
    }

    /// With Trakt somewhere else, for testing.
    pub fn at(
        auth: &str,
        api: &str,
        app: &str,
        tokens: Option<Tokens>,
        kept: Box<dyn Kept>,
    ) -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("StremioZen/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(25))
            .build()
            .map_err(|error| Error::Unexpected(error.without_url().to_string()))?;
        let address = |text| Url::parse(text).map_err(|_| Error::Unexpected("its address".into()));
        Ok(Self(Arc::new(Inner {
            http,
            auth: address(auth)?,
            api: address(api)?,
            app: app.trim().to_owned(),
            tokens: Mutex::new(tokens),
            kept,
            wrote: Mutex::default(),
        })))
    }

    pub fn app(&self) -> &str {
        &self.0.app
    }

    /// Begins signing in. Open its page, then [`Client::finish_sign_in`].
    pub async fn sign_in(&self) -> Result<SignIn, Error> {
        SignIn::begin(&self.0.auth, &self.0.app).await
    }

    /// Waits until the user has said yes in the browser, for as long as that takes.
    pub async fn finish_sign_in(&self, attempt: SignIn) -> Result<(), Error> {
        let (code, verifier) = attempt.code().await?;
        let tokens = self
            .grant(json!({
                "grant_type": "authorization_code",
                "code": code,
                "code_verifier": verifier,
            }))
            .await?;
        self.0.kept.keep(Some(&tokens));
        *self.0.tokens.lock().await = Some(tokens);
        Ok(())
    }

    /// Forgets the account, here at once and there if it can be told.
    pub async fn sign_out(&self) {
        let tokens = self.0.tokens.lock().await.take();
        self.0.kept.keep(None);
        let Some(tokens) = tokens else { return };
        let sent = self
            .0
            .http
            .post(self.0.auth.join("oauth/revoke").expect("it joins"))
            .json(&json!({ "token": tokens.access, "client_id": self.0.app }))
            .send();
        let _ = sent.await;
    }

    async fn grant(&self, mut asks: Value) -> Result<Tokens, Error> {
        asks["client_id"] = json!(self.0.app);
        asks["redirect_uri"] = json!(REDIRECT);
        let answer = self
            .0
            .http
            .post(self.0.auth.join("oauth/token").expect("it joins"))
            .header("trakt-api-key", &self.0.app)
            .header("trakt-api-version", "2")
            .json(&asks)
            .send()
            .await
            .map_err(transport)?;
        let status = answer.status();
        let body = answer.bytes().await.map_err(transport)?;
        if status.is_success() {
            return parse::<Granted>(&body).map(Granted::tokens);
        }
        let why = serde_json::from_slice::<Value>(&body).unwrap_or_default();
        Err(match why["error"].as_str() {
            Some("invalid_grant") => Error::SignedOut,
            Some("invalid_client" | "unauthorized_client") => Error::App,
            _ => wrong(status),
        })
    }

    /// One that works, or that did a moment ago: not `refused`.
    async fn access(&self, refused: Option<&str>) -> Result<String, Error> {
        // Held while it's changed for a new one: the old one works for that only once.
        let mut held = self.0.tokens.lock().await;
        let tokens = held.as_ref().ok_or(Error::SignedOut)?;
        let was_refused = refused == Some(&*tokens.access);
        let left = tokens.until - Utc::now();
        if !was_refused && left > EARLY {
            return Ok(tokens.access.clone());
        }
        let asks = json!({ "grant_type": "refresh_token", "refresh_token": tokens.refresh });
        match self.grant(asks).await {
            Ok(new) => {
                self.0.kept.keep(Some(&new));
                let access = new.access.clone();
                *held = Some(new);
                Ok(access)
            }
            Err(Error::SignedOut) => {
                self.0.kept.keep(None);
                *held = None;
                Err(Error::SignedOut)
            }
            // It still works for a while.
            Err(_) if !was_refused && left > TimeDelta::zero() => Ok(tokens.access.clone()),
            Err(error) => Err(error),
        }
    }

    async fn ask(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Vec<u8>, Error> {
        let url = self.0.api.join(path).expect("a relative path joins");
        let writes = method != Method::GET;
        let mut wrote = None;
        if writes {
            let held = self.0.wrote.lock().await;
            if let Some(rest) = held.and_then(|at| BETWEEN_WRITES.checked_sub(at.elapsed())) {
                tokio::time::sleep(rest).await;
            }
            wrote = Some(held);
        }
        let mut refused: Option<String> = None;
        let mut waited = false;
        loop {
            let access = self.access(refused.as_deref()).await?;
            let mut request = self
                .0
                .http
                .request(method.clone(), url.clone())
                .query(query)
                .bearer_auth(&access)
                .header("trakt-api-key", &self.0.app)
                .header("trakt-api-version", "2")
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(body) = body {
                request = request.body(body.to_string());
            }
            let answer = request.send().await.map_err(transport);
            if let Some(wrote) = &mut wrote {
                **wrote = Some(Instant::now());
            }
            let answer = answer?;
            let status = answer.status();
            if status == StatusCode::UNAUTHORIZED && refused.is_none() {
                refused = Some(access);
                continue;
            }
            if status == StatusCode::TOO_MANY_REQUESTS && !waited {
                let wait = answer
                    .headers()
                    .get(header::RETRY_AFTER)
                    .and_then(|seconds| seconds.to_str().ok()?.parse().ok())
                    .map_or(Duration::from_secs(5), Duration::from_secs);
                if wait > PATIENCE {
                    return Err(Error::TooMany);
                }
                waited = true;
                tokio::time::sleep(wait).await;
                continue;
            }
            if !status.is_success() {
                return Err(wrong(status));
            }
            return Ok(answer.bytes().await.map_err(transport)?.to_vec());
        }
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, Error> {
        parse(&self.ask(Method::GET, path, query, None).await?)
    }

    async fn post(&self, path: &str, body: Value) -> Result<Vec<u8>, Error> {
        self.ask(Method::POST, path, &[], Some(&body)).await
    }

    /// Posts a list of things, one long. If it's one that Trakt has never heard of, that's said.
    async fn change(&self, path: &str, body: Value) -> Result<(), Error> {
        let answer = self.post(path, body).await?;
        let answer: Value = serde_json::from_slice(&answer).unwrap_or_default();
        let unknown = answer["not_found"].as_object().is_some_and(|kinds| {
            let mut lists = kinds.values().filter_map(Value::as_array);
            lists.any(|list| !list.is_empty())
        });
        if unknown { Err(Error::Unknown) } else { Ok(()) }
    }

    /// Every page of a list there is.
    async fn all(&self, path: &str) -> Result<Vec<Entry>, Error> {
        let mut all = vec![];
        for page in 1..=PAGES {
            let (page, limit) = (page.to_string(), PAGE.to_string());
            let query = [("page", &*page), ("limit", &*limit), ("extended", "full")];
            let some: Vec<Entry> = self.get(path, &query).await?;
            // Some lists end only with an empty page, others give everything each time.
            let last = some.is_empty() || some.len() > PAGE;
            let short = some.len() < PAGE;
            all.extend(some);
            if last || short && all.len() < PAGE {
                break;
            }
        }
        Ok(all)
    }

    /// Whose account it is.
    pub async fn name(&self) -> Result<String, Error> {
        let Settings { user } = self.get("users/settings", &[]).await?;
        Ok(user
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(user.username))
    }

    /// Something that's another each time anything about the account has changed.
    pub async fn last_changes(&self) -> Result<String, Error> {
        let answer = self
            .ask(Method::GET, "sync/last_activities", &[], None)
            .await?;
        Ok(String::from_utf8_lossy(&answer).into_owned())
    }

    /// Tells that something plays, was paused or is over, `percent` of the way through.
    pub async fn scrobble(&self, act: Act, what: &What, percent: f64) -> Result<(), Error> {
        let mut body = what.scrobbled();
        body["progress"] = json!(percent);
        match self.post(act.path(), body).await {
            Ok(_) => Ok(()),
            // They have it already, or it's too little to be worth keeping.
            Err(Error::Unexpected(status)) if ["409", "422"].iter().any(|s| status == *s) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// As watched at `at`.
    pub async fn add_all_to_history(&self, all: &[What], at: DateTime<Utc>) -> Result<(), Error> {
        let body = listed_together(all, &json!({ "watched_at": written(at) }));
        self.change("sync/history", body).await
    }

    /// Takes every time they were watched out of the history. That's what "not watched" is there.
    pub async fn remove_from_history(&self, all: &[What]) -> Result<(), Error> {
        let body = listed_together(all, &json!({}));
        self.change("sync/history/remove", body).await
    }

    /// Whether the history has it as watched about `at`.
    pub async fn has_watched(&self, what: &What, at: DateTime<Utc>) -> Result<bool, Error> {
        let around = TimeDelta::minutes(15);
        let (from, to) = (written(at - around), written(at + around));
        let query = [("start_at", &*from), ("end_at", &*to), ("limit", "100")];
        let history: Vec<Entry> = self.get("sync/history", &query).await?;
        Ok(history
            .iter()
            .any(|entry| entry.watched().is_some_and(|watched| watched == *what)))
    }

    pub async fn set_in_watchlist(&self, what: &What, there: bool) -> Result<(), Error> {
        let path = if there {
            "sync/watchlist"
        } else {
            "sync/watchlist/remove"
        };
        self.change(path, what.listed(json!({}))).await
    }

    /// 1 to 10, or None to take it back.
    pub async fn rate(&self, what: &What, rating: Option<u8>) -> Result<(), Error> {
        match rating {
            Some(rating) => {
                let body = what.listed(json!({ "rating": rating.clamp(1, 10) }));
                self.change("sync/ratings", body).await
            }
            None => {
                self.change("sync/ratings/remove", what.listed(json!({})))
                    .await
            }
        }
    }

    /// What's halfway, the latest first.
    pub async fn paused(&self) -> Result<Vec<Paused>, Error> {
        let query = [("limit", "50"), ("extended", "full")];
        let entries: Vec<Entry> = self.get("sync/playback", &query).await?;
        let mut paused: Vec<_> = entries.into_iter().filter_map(Entry::paused).collect();
        paused.sort_by_key(|paused| std::cmp::Reverse(paused.at));
        Ok(paused)
    }

    /// The next episode of each series that was begun, the one watched last first.
    pub async fn up_next(&self) -> Result<Vec<UpNext>, Error> {
        let query = [("limit", "50"), ("page", "1"), ("extended", "full")];
        let shows: Vec<Progressed> = self.get("sync/progress/up_next", &query).await?;
        let mut next: Vec<_> = shows.into_iter().filter_map(Progressed::up_next).collect();
        next.sort_by_key(|next| std::cmp::Reverse(next.watched_at));
        Ok(next)
    }

    /// Season and number of every episode of a series that was watched.
    pub async fn episodes_watched(&self, show: &What) -> Result<Vec<(u32, u32)>, Error> {
        let path = format!("shows/{}/progress/watched", show.imdb());
        let seen: Seen = match self.get(&path, &[("specials", "true")]).await {
            Err(Error::Unknown) => return Ok(vec![]),
            answer => answer?,
        };
        let seasons = seen.seasons.into_iter().flat_map(|season| {
            let done = season.episodes.into_iter().filter(|one| one.completed);
            done.map(move |episode| (season.number, episode.number))
        });
        Ok(seasons.collect())
    }

    /// The last added first.
    pub async fn watchlist(&self) -> Result<Vec<Listed>, Error> {
        let mut entries = self.all("sync/watchlist").await?;
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.listed_at));
        Ok(entries.into_iter().filter_map(Entry::listed).collect())
    }

    /// Films and series, not single episodes.
    pub async fn ratings(&self) -> Result<Vec<Rated>, Error> {
        let mut entries = self.all("sync/ratings/movies").await?;
        entries.extend(self.all("sync/ratings/shows").await?);
        Ok(entries.into_iter().filter_map(Entry::rated).collect())
    }

    /// What they think the user would like, of films or of series.
    pub async fn recommended(&self, films: bool) -> Result<Vec<Listed>, Error> {
        let path = if films {
            "recommendations/movies"
        } else {
            "recommendations/shows"
        };
        let query = [
            ("limit", "40"),
            ("extended", "full"),
            ("ignore_watchlisted", "true"),
        ];
        let titles: Vec<About> = self.get(path, &query).await?;
        Ok(titles
            .into_iter()
            .filter_map(|about| of_kind(about, films))
            .collect())
    }

    /// What everyone watches now.
    pub async fn trending(&self, films: bool) -> Result<Vec<Listed>, Error> {
        let path = if films {
            "movies/trending"
        } else {
            "shows/trending"
        };
        let query = [("limit", "40"), ("extended", "full")];
        let titles: Vec<Trending> = self.get(path, &query).await?;
        Ok(titles
            .into_iter()
            .filter_map(|entry| of_kind(entry.movie.or(entry.show)?, films))
            .collect())
    }
}

fn of_kind(about: About, film: bool) -> Option<Listed> {
    let entry = if film {
        Entry {
            movie: Some(about),
            ..Entry::default()
        }
    } else {
        Entry {
            show: Some(about),
            ..Entry::default()
        }
    };
    entry.listed()
}

fn written(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Error> {
    // Not the error's own words: they can quote what was read.
    serde_json::from_slice(body)
        .map_err(|error| Error::Unexpected(format!("column {}", error.column())))
}

fn transport(error: reqwest::Error) -> Error {
    if error.is_timeout() || error.is_connect() || error.is_request() || error.is_body() {
        Error::Unreachable
    } else {
        Error::Unexpected(error.without_url().to_string())
    }
}

fn wrong(status: StatusCode) -> Error {
    match status.as_u16() {
        401 => Error::SignedOut,
        403 | 412 => Error::App,
        404 => Error::Unknown,
        420 => Error::Full,
        423 => Error::Locked,
        429 => Error::TooMany,
        500..=599 => Error::Unreachable,
        other => Error::Unexpected(other.to_string()),
    }
}
