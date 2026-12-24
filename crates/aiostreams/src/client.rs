use std::{fmt, time::Duration};

use reqwest::{StatusCode, header};
use serde::Deserialize;
use url::Url;

use crate::SearchData;

/// AIOStreams waits for its slowest source, up to its own limit of 50 s, so this is above it.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(60);
const HEALTH_TIMEOUT: Duration = Duration::from_secs(5);

/// Where AIOStreams is and who is asking.
#[derive(Clone, PartialEq)]
pub struct Account {
    base: Url,
    uuid: String,
    password: String,
}

impl Account {
    /// `base` is the server's address, with or without a path under which it's served.
    pub fn new(
        base: &str,
        uuid: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, Error> {
        let mut base = Url::parse(base.trim()).map_err(|_| Error::Address)?;
        if !matches!(base.scheme(), "http" | "https") || base.host_str().is_none() {
            return Err(Error::Address);
        }
        base.set_query(None);
        base.set_fragment(None);
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        Ok(Self {
            base,
            uuid: uuid.into(),
            password: password.into(),
        })
    }

    /// From the addon's own link, `…/stremio/{uuid}/{password}/manifest.json`. The password in it
    /// is encrypted, and the search API takes it like that: an installed AIOStreams addon is all
    /// the setup there is. None if it isn't such a link.
    pub fn from_manifest(link: &Url) -> Option<Self> {
        let parts: Vec<&str> = link.path_segments()?.collect();
        let at = parts.iter().rposition(|part| *part == "stremio")?;
        let [uuid, password, .., "manifest.json"] = parts[at + 1..] else {
            return None;
        };
        // An alias link, /stremio/u/{alias}, names a configuration without its password.
        if uuid.len() != 36 || password.is_empty() {
            return None;
        }
        let mut base = link.clone();
        base.set_path(&parts[..at].join("/"));
        Self::new(base.as_str(), uuid, password).ok()
    }

    pub fn server(&self) -> &Url {
        &self.base
    }
}

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account").finish_non_exhaustive()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("That isn't a web address")]
    Address,
    #[error("AIOStreams can't be reached")]
    Unreachable,
    #[error("AIOStreams took too long to answer")]
    Timeout,
    #[error("AIOStreams doesn't accept this user id and password")]
    Credentials,
    #[error("AIOStreams is getting too many requests; try again in a minute")]
    TooMany,
    #[error("AIOStreams says: {0}")]
    Refused(String),
    #[error("AIOStreams answered with something unexpected ({0})")]
    Unexpected(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Up,
    /// It answers, but its database doesn't.
    Unwell,
    Down,
}

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    account: Account,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    success: bool,
    data: Option<SearchData>,
    error: Option<ApiError>,
}

#[derive(Deserialize)]
struct ApiError {
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
}

impl Client {
    pub fn new(account: Account) -> Result<Self, Error> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("stremio-zen/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .build()
            .map_err(|error| Error::Unexpected(error.without_url().to_string()))?;
        Ok(Self { http, account })
    }

    pub fn account(&self) -> &Account {
        &self.account
    }

    /// Streams for a film (`tt0111161`) or an episode (`tt0903747:1:1`).
    pub async fn search(&self, kind: &str, id: &str) -> Result<SearchData, Error> {
        // Neither `requiredFields` nor `format`: the first drops results that lack a field, and
        // the second reads any text, "false" too, as true.
        let response = self
            .http
            .get(self.url("api/v1/search"))
            .query(&[("type", kind), ("id", id)])
            .basic_auth(&self.account.uuid, Some(&self.account.password))
            .header(header::ACCEPT, "application/json")
            .timeout(SEARCH_TIMEOUT)
            .send()
            .await
            .map_err(transport)?;
        let status = response.status();
        let body = response.bytes().await.map_err(transport)?;
        read(status, &body)
    }

    /// Whether it's there, without signing in.
    pub async fn health(&self) -> Health {
        let sent = self
            .http
            .get(self.url("api/v1/health"))
            .timeout(HEALTH_TIMEOUT)
            .send()
            .await;
        match sent {
            Ok(response) if response.status().is_success() => Health::Up,
            // What stands in front of it answers these when it's gone.
            Ok(response) if matches!(response.status().as_u16(), 502..=504 | 520..=530) => {
                Health::Down
            }
            Ok(_) => Health::Unwell,
            Err(_) => Health::Down,
        }
    }

    fn url(&self, path: &str) -> Url {
        self.account
            .base
            .join(path)
            .expect("a relative path joins any base")
    }
}

/// Without the address, which may be private.
fn transport(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else if error.is_connect() || error.is_request() {
        Error::Unreachable
    } else {
        Error::Unexpected(error.without_url().to_string())
    }
}

fn read(status: StatusCode, body: &[u8]) -> Result<SearchData, Error> {
    let envelope = serde_json::from_slice::<Envelope>(body);
    if let Ok(Envelope {
        error: Some(error), ..
    }) = &envelope
    {
        return Err(match error.code.as_str() {
            "USER_INVALID_DETAILS" | "UNAUTHORIZED" | "ENCRYPTION_ERROR" => Error::Credentials,
            _ if status == StatusCode::TOO_MANY_REQUESTS => Error::TooMany,
            _ if error.message.is_empty() => Error::Refused(error.code.clone()),
            _ => Error::Refused(error.message.clone()),
        });
    }
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(Error::Credentials),
        StatusCode::TOO_MANY_REQUESTS => return Err(Error::TooMany),
        status if matches!(status.as_u16(), 502..=504 | 520..=530) => {
            return Err(Error::Unreachable);
        }
        status if !status.is_success() => return Err(Error::Unexpected(status.to_string())),
        _ => {}
    }
    match envelope {
        Ok(Envelope {
            success: true,
            data,
            ..
        }) => Ok(data.unwrap_or_default()),
        Ok(_) => Err(Error::Unexpected("no result and no error".into())),
        Err(error) => Err(Error::Unexpected(error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "11111111-2222-4333-8444-555555555555";

    #[test]
    fn reads_the_account_from_the_addon_link() {
        let link = |s: &str| Account::from_manifest(&Url::parse(s).unwrap());
        let account = link(&format!(
            "https://a.example/stremio/{UUID}/eyJhIjoiYiJ9/manifest.json"
        ))
        .unwrap();
        assert_eq!(account.server().as_str(), "https://a.example/");
        assert_eq!((&*account.uuid, &*account.password), (UUID, "eyJhIjoiYiJ9"));
        // Served under a path, and with a variant after the password.
        let account = link(&format!(
            "https://a.example/aio/stremio/{UUID}/eyJ/v/tv/manifest.json"
        ))
        .unwrap();
        assert_eq!(account.server().as_str(), "https://a.example/aio/");
        assert!(link("https://a.example/stremio/u/me/manifest.json").is_none());
        assert!(link("https://v3-cinemeta.strem.io/manifest.json").is_none());
        assert!(link("https://a.example/stremio/manifest.json").is_none());
    }

    #[test]
    fn never_shows_the_account() {
        let account = Account::new("https://a.example", UUID, "secret").unwrap();
        let shown = format!("{account:?}");
        assert!(!shown.contains("secret") && !shown.contains(UUID) && !shown.contains("example"));
    }

    #[test]
    fn says_what_went_wrong() {
        let refused = |status: u16, body: &str| {
            read(StatusCode::from_u16(status).unwrap(), body.as_bytes()).unwrap_err()
        };
        let api = |code: &str| {
            format!(
                r#"{{"success":false,"detail":null,"data":null,"error":{{"code":"{code}","message":"m"}}}}"#
            )
        };
        assert!(matches!(
            refused(400, &api("USER_INVALID_DETAILS")),
            Error::Credentials
        ));
        assert!(matches!(refused(500, &api("OTHER")), Error::Refused(m) if m == "m"));
        assert!(matches!(refused(502, "<html>"), Error::Unreachable));
        assert!(matches!(refused(429, "slow down"), Error::TooMany));
        assert!(matches!(refused(200, "<html>"), Error::Unexpected(_)));
    }
}
