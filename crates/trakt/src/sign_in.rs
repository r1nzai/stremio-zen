//! Signing in, in the user's own browser: "authorization code with PKCE". Apps made since the
//! autumn of 2026 have no secret, and need none for it.

use std::{fmt, time::Duration};

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use url::Url;

use crate::Error;

/// Where Trakt sends the browser back to. The app at Trakt has to have it word for word.
pub const REDIRECT: &str = "http://localhost:47831/trakt";
const PORT: u16 = 47831;
/// A browser opens connections it says nothing on.
const SILENCE: Duration = Duration::from_secs(5);

/// What lets the app act for the user. Each refresh token works once, so the newest has to be kept.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Tokens {
    pub(crate) access: String,
    pub(crate) refresh: String,
    pub(crate) until: DateTime<Utc>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
pub(crate) struct Granted {
    access_token: String,
    refresh_token: String,
    expires_in: i64,
}

impl Granted {
    pub fn tokens(self) -> Tokens {
        Tokens {
            access: self.access_token,
            refresh: self.refresh_token,
            // By this machine's clock: theirs may be set to another time.
            until: Utc::now() + TimeDelta::seconds(self.expires_in.clamp(0, 10 * 365 * 86_400)),
        }
    }
}

/// One attempt at signing in.
pub struct SignIn {
    listeners: Vec<TcpListener>,
    state: String,
    verifier: String,
    page: Url,
}

impl SignIn {
    /// Waits where the browser will come back to. `auth` is where Trakt signs people in.
    pub(crate) async fn begin(auth: &Url, app: &str) -> Result<Self, Error> {
        // `localhost` is either of these, and which is up to the browser.
        let mut listeners = vec![];
        for host in ["127.0.0.1", "::1"] {
            listeners.extend(TcpListener::bind((host, PORT)).await.ok());
        }
        if listeners.is_empty() {
            return Err(Error::Port(PORT));
        }
        let (state, verifier) = (random()?, random()?);
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let mut page = auth.join("oauth/authorize").expect("a relative path joins");
        page.query_pairs_mut().extend_pairs([
            ("response_type", "code"),
            ("client_id", app),
            ("redirect_uri", REDIRECT),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        Ok(Self {
            listeners,
            state,
            verifier,
            page,
        })
    }

    /// To open in the browser.
    pub fn page(&self) -> &Url {
        &self.page
    }

    /// Waits for the browser to come back. With the code Trakt gave it, and what proves it's ours.
    pub(crate) async fn code(self) -> Result<(String, String), Error> {
        loop {
            let mut socket = match &self.listeners[..] {
                [one] => one.accept().await,
                [one, other, ..] => tokio::select! {
                    came = one.accept() => came,
                    came = other.accept() => came,
                },
                [] => unreachable!("`begin` has at least one"),
            }
            .map_err(|_| Error::Port(PORT))?
            .0;
            let Ok(Some(asked)) = tokio::time::timeout(SILENCE, first_line(&mut socket)).await
            else {
                continue;
            };
            let Some(answer) = self.read(&asked) else {
                // A browser asks for an icon too.
                say(&mut socket, "404 Not Found", "").await;
                continue;
            };
            let words = match &answer {
                Ok(_) => "Stremio Zen is connected to Trakt. You can close this page.",
                Err(_) => "Trakt wasn't connected. You can close this page and try again.",
            };
            say(&mut socket, "200 OK", words).await;
            return answer.map(|code| (code, self.verifier));
        }
    }

    /// What `asked`, the first line of a request, brings. None if it isn't Trakt's answer to this
    /// attempt: any page could send the browser here.
    fn read(&self, asked: &str) -> Option<Result<String, Error>> {
        let path = asked.strip_prefix("GET ")?.split(' ').next()?;
        let url = Url::parse("http://localhost").ok()?.join(path).ok()?;
        if url.path() != "/trakt" {
            return None;
        }
        let find = |name| {
            let mut pairs = url.query_pairs();
            Some(pairs.find(|(key, _)| key == name)?.1.into_owned())
        };
        if find("state")? != self.state {
            return None;
        }
        Some(find("code").ok_or(Error::Declined))
    }
}

/// 43 characters that nobody can guess.
fn random() -> Result<String, Error> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| Error::Unexpected(error.to_string()))?;
    Ok(BASE64_URL_SAFE_NO_PAD.encode(bytes))
}

async fn first_line(socket: &mut TcpStream) -> Option<String> {
    let mut asked = vec![];
    let mut some = [0; 2048];
    while !asked.windows(4).any(|end| end == b"\r\n\r\n") && asked.len() < 16_384 {
        match socket.read(&mut some).await {
            Ok(0) | Err(_) => break,
            Ok(read) => asked.extend_from_slice(&some[..read]),
        }
    }
    Some(
        String::from_utf8_lossy(&asked)
            .lines()
            .next()
            .filter(|line| !line.is_empty())?
            .to_owned(),
    )
}

async fn say(socket: &mut TcpStream, status: &str, words: &str) {
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>Stremio Zen</title>\
         <body style=\"background:#0c0b12;color:#eee;font:16px system-ui;display:grid;place-items:center;height:90vh\">{words}"
    );
    let answer = format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = socket.write_all(answer.as_bytes()).await;
    let _ = socket.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_answer_to_its_own_question() {
        let attempt = SignIn {
            listeners: vec![],
            state: "ours".into(),
            verifier: String::new(),
            page: Url::parse("https://auth.example").unwrap(),
        };
        let read = |line: &str| attempt.read(line);
        let code = read("GET /trakt?code=abc%2F1&state=ours HTTP/1.1").unwrap();
        assert_eq!(code.unwrap(), "abc/1");
        assert!(matches!(
            read("GET /trakt?error=access_denied&state=ours HTTP/1.1"),
            Some(Err(Error::Declined))
        ));
        assert!(read("GET /trakt?code=abc&state=theirs HTTP/1.1").is_none());
        assert!(read("GET /trakt?code=abc HTTP/1.1").is_none());
        assert!(read("GET /favicon.ico HTTP/1.1").is_none());
        assert!(read("POST /trakt?code=abc&state=ours HTTP/1.1").is_none());
    }

    #[test]
    fn never_shows_the_tokens() {
        let tokens = Tokens {
            access: "secret".into(),
            refresh: "secret".into(),
            until: Utc::now(),
        };
        assert!(!format!("{tokens:?}").contains("secret"));
    }
}
