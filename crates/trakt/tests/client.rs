//! The client against a small server of our own. Its answers are written from Trakt's
//! documentation and not taken from Trakt; the titles are made up.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use trakt::{Act, Client, Error, Kept, Tokens, What};

struct Asked {
    /// "GET /path?query".
    what: String,
    head: String,
    body: Value,
    at: Instant,
}

type All = Arc<Mutex<Vec<Asked>>>;
type Answer = (u16, &'static str, Value);

/// Answers with what `answer` says to each request's first line, body and number.
async fn serve(
    answer: impl Fn(&str, &Value, usize) -> Answer + Send + Sync + 'static,
) -> (String, All) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let all = All::default();
    let (kept, answer) = (all.clone(), Arc::new(answer));
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let (all, answer) = (kept.clone(), answer.clone());
            tokio::spawn(async move {
                let (head, body) = read(&mut socket).await;
                let what = head.lines().next().unwrap().replace(" HTTP/1.1", "");
                let (status, header, body) = {
                    let mut all = all.lock().unwrap();
                    let answer = answer(&what, &body, all.len());
                    all.push(Asked {
                        what,
                        head: head.to_lowercase(),
                        body,
                        at: Instant::now(),
                    });
                    answer
                };
                let body = body.to_string();
                let answer = format!(
                    "HTTP/1.1 {status} X\r\n{header}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(answer.as_bytes()).await.unwrap();
            });
        }
    });
    (base, all)
}

async fn read(socket: &mut TcpStream) -> (String, Value) {
    let mut got = vec![];
    let mut some = [0; 4096];
    loop {
        let read = socket.read(&mut some).await.unwrap();
        got.extend_from_slice(&some[..read]);
        let text = String::from_utf8_lossy(&got).into_owned();
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .to_lowercase()
            .lines()
            .find_map(|line| line.strip_prefix("content-length: ")?.parse().ok())
            .unwrap_or(0);
        if body.len() >= length || read == 0 {
            return (
                head.to_owned(),
                serde_json::from_str(body).unwrap_or_default(),
            );
        }
    }
}

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Vec<Option<Tokens>>>>);

impl Kept for Memory {
    fn keep(&self, tokens: Option<&Tokens>) {
        self.0.lock().unwrap().push(tokens.cloned());
    }
}

fn tokens(days: i64) -> Tokens {
    let until = Utc::now() + chrono::TimeDelta::days(days);
    serde_json::from_value(json!({ "access": "a1", "refresh": "r1", "until": until })).unwrap()
}

fn granted(n: usize) -> Value {
    json!({
        "access_token": format!("new{n}"), "refresh_token": format!("next{n}"),
        "expires_in": 604_800, "created_at": 1, "scope": "public", "token_type": "bearer",
    })
}

fn client(base: &str, tokens: Option<Tokens>) -> (Client, Memory) {
    let memory = Memory::default();
    let client = Client::at(base, base, "the-app", tokens, Box::new(memory.clone())).unwrap();
    (client, memory)
}

fn film() -> What {
    What::Film("tt0000001".into())
}

#[tokio::test(flavor = "multi_thread")]
async fn signs_in_with_the_browser() {
    let (base, asked) = serve(|what, _, n| match what {
        "POST /oauth/token" => (200, "", granted(n)),
        _ => (
            200,
            "",
            json!({ "user": { "username": "somebody", "name": "" } }),
        ),
    })
    .await;
    let (client, memory) = client(&base, None);
    assert!(matches!(client.name().await, Err(Error::SignedOut)));

    let attempt = client.sign_in().await.unwrap();
    let page = attempt.page().clone();
    let of = |name: &str| {
        let mut pairs = page.query_pairs();
        pairs.find(|(key, _)| key == name).unwrap().1.into_owned()
    };
    assert_eq!(
        (page.path(), &*of("client_id")),
        ("/oauth/authorize", "the-app")
    );
    assert_eq!(of("code_challenge_method"), "S256");
    let signing_in = tokio::spawn({
        let client = client.clone();
        async move { client.finish_sign_in(attempt).await }
    });
    // Another page tries to slip its own code in, and then Trakt's answer comes.
    for (state, status) in [("theirs", "404"), (&*of("state"), "200")] {
        let mut browser = TcpStream::connect(("127.0.0.1", 47831)).await.unwrap();
        let line = format!("GET /trakt?code=the-code&state={state} HTTP/1.1\r\n\r\n");
        browser.write_all(line.as_bytes()).await.unwrap();
        let mut said = String::new();
        browser.read_to_string(&mut said).await.unwrap();
        assert!(said.starts_with(&format!("HTTP/1.1 {status}")), "{said}");
    }
    signing_in.await.unwrap().unwrap();
    assert_eq!(client.name().await.unwrap(), "somebody");
    assert_eq!(memory.0.lock().unwrap().len(), 1);

    let asked = asked.lock().unwrap();
    let token = &asked[0].body;
    assert_eq!(
        (&token["code"], &token["redirect_uri"]),
        (&json!("the-code"), &json!(trakt::REDIRECT))
    );
    // It proves that whoever asked is who gets it, and there's no secret.
    use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    let verifier = token["code_verifier"].as_str().unwrap();
    assert_eq!(
        BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)),
        of("code_challenge")
    );
    assert!(token.get("client_secret").is_none());
    let head = &asked[1].head;
    for header in [
        "authorization: bearer new0",
        "trakt-api-key: the-app",
        "trakt-api-version: 2",
        "user-agent: stremiozen/",
    ] {
        assert!(head.contains(header), "{header}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_old_tokens_for_new_ones_once() {
    let (base, asked) = serve(|what, body, n| match what {
        "POST /oauth/token" if body["refresh_token"] == "r1" => (200, "", granted(n)),
        "POST /oauth/token" => (400, "", json!({ "error": "invalid_grant" })),
        _ => (200, "", json!([])),
    })
    .await;
    let (client, memory) = client(&base, Some(tokens(0)));
    // All at once, as when the app starts.
    let (one, other, third) = tokio::join!(client.paused(), client.up_next(), client.watchlist());
    assert!(one.is_ok() && other.is_ok() && third.is_ok());
    let count = |what: &str| {
        let asked = asked.lock().unwrap();
        asked.iter().filter(|asked| asked.what == what).count()
    };
    assert_eq!(count("POST /oauth/token"), 1);
    assert_eq!(memory.0.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn says_when_it_has_to_be_connected_again() {
    let (base, _) = serve(|what, _, _| match what {
        "POST /oauth/token" => (
            400,
            "",
            json!({ "error": "invalid_grant", "error_description": "session not found" }),
        ),
        _ => (401, "", json!({})),
    })
    .await;
    let (client, memory) = client(&base, Some(tokens(5)));
    assert!(matches!(client.paused().await, Err(Error::SignedOut)));
    assert_eq!(*memory.0.lock().unwrap(), [None]);
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_to_their_limits() {
    let (base, asked) = serve(|_, _, n| match n {
        0 => (429, "retry-after: 1\r\n", json!({})),
        _ => (201, "", json!({ "action": "start" })),
    })
    .await;
    let (client, _) = client(&base, Some(tokens(5)));
    client.scrobble(Act::Start, &film(), 1.5).await.unwrap();
    let (one, other) = (film(), film());
    let (one, other) = tokio::join!(
        client.scrobble(Act::Pause, &one, 2.0),
        client.scrobble(Act::Stop, &other, 90.0)
    );
    assert!(one.is_ok() && other.is_ok());
    let asked = asked.lock().unwrap();
    assert_eq!(asked[0].what, "POST /scrobble/start");
    assert_eq!(
        asked[0].body,
        json!({ "movie": { "ids": { "imdb": "tt0000001" } }, "progress": 1.5 })
    );
    let gaps = asked.windows(2).map(|two| two[1].at - two[0].at);
    for gap in gaps {
        assert!(gap > Duration::from_millis(950), "{gap:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_what_is_there_and_leaves_out_the_rest() {
    let show = json!({ "title": "A Show", "year": 2020, "ids": { "imdb": "tt0000002", "trakt": 2 }, "runtime": 45 });
    let movie = json!({ "title": "A Film", "year": null, "ids": { "imdb": "tt0000001" }, "runtime": 100, "rating": 7.61 });
    let nameless =
        json!({ "title": "Not on IMDb", "ids": { "imdb": null, "tmdb": 5 }, "year": 2026 });
    let (base, asked) = serve(move |what, _, _| {
        let path = what.trim_start_matches("GET /").split('?').next().unwrap();
        let answer = match path {
            "sync/playback" => json!([
                { "id": 1, "type": "movie", "progress": 25.5, "paused_at": "2026-12-01T10:00:00.000Z", "movie": movie },
                { "id": 2, "type": "episode", "progress": 60, "paused_at": "2026-12-02T10:00:00.000Z", "show": show,
                  "episode": { "season": 2, "number": 3, "title": "x", "runtime": 50 } },
                { "id": 3, "type": "movie", "progress": 1, "paused_at": "2026-12-02T10:00:00.000Z", "movie": nameless },
            ]),
            "sync/progress/up_next" => json!([
                { "show": show, "progress": { "aired": 20, "completed": 12, "last_watched_at": "2026-12-03T10:00:00.000Z",
                  "next_episode": { "season": 2, "number": 3, "title": "x", "ids": {} } } },
                { "show": show, "progress": { "aired": 20, "completed": 20, "next_episode": null } },
            ]),
            "sync/watchlist" if what.contains("page=1") => json!([
                { "rank": 1, "listed_at": "2026-11-01T10:00:00.000Z", "type": "movie", "movie": movie },
                { "rank": 2, "listed_at": "2026-12-01T10:00:00.000Z", "type": "show", "show": show },
                { "rank": 3, "listed_at": "2026-12-01T10:00:00.000Z", "type": "episode", "show": show, "episode": { "season": 1, "number": 1 } },
            ]),
            "sync/ratings/movies" if what.contains("page=1") => json!([
                { "rated_at": "2026-11-01T10:00:00.000Z", "rating": 9, "type": "movie", "movie": movie },
            ]),
            "sync/history" => json!([
                { "id": 1, "watched_at": "2026-12-02T10:00:00.000Z", "action": "scrobble", "type": "episode", "show": show,
                  "episode": { "season": 2, "number": 3 } },
            ]),
            "shows/tt0000002/progress/watched" => json!({ "aired": 3, "completed": 2, "seasons": [
                { "number": 1, "episodes": [{ "number": 1, "completed": true }, { "number": 2, "completed": true }] },
                { "number": 2, "episodes": [{ "number": 1, "completed": false, "last_watched_at": null }] },
            ] }),
            "movies/trending" => json!([{ "watchers": 5, "movie": movie }]),
            "recommendations/shows" => json!([show, nameless]),
            _ => json!([]),
        };
        (200, "", answer)
    })
    .await;
    let (client, _) = client(&base, Some(tokens(5)));

    let paused = client.paused().await.unwrap();
    assert_eq!(paused.len(), 2);
    let episode = What::video("series", "tt0000002:2:3").unwrap();
    assert_eq!(
        (&paused[0].what, paused[0].share, paused[0].runtime),
        (&episode, 0.6, Some(50))
    );
    assert_eq!((&paused[1].what, paused[1].share), (&film(), 0.255));

    let next = client.up_next().await.unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(
        (&next[0].what, next[0].about.title.as_str()),
        (&episode, "A Show")
    );

    let list = client.watchlist().await.unwrap();
    let whats: Vec<_> = list.iter().map(|listed| listed.what.clone()).collect();
    assert_eq!(whats, [What::Show("tt0000002".into()), film()]);
    assert_eq!(client.ratings().await.unwrap()[0].rating, 9);
    assert_eq!(client.trending(true).await.unwrap()[0].what, film());
    assert_eq!(client.recommended(false).await.unwrap().len(), 1);
    let show = What::Show("tt0000002".into());
    let seen = client.episodes_watched(&show);
    assert_eq!(seen.await.unwrap(), [(1, 1), (1, 2)]);
    let at = "2026-12-02T10:05:00Z".parse().unwrap();
    assert!(client.has_watched(&episode, at).await.unwrap());
    assert!(!client.has_watched(&film(), at).await.unwrap());
    let asked = asked.lock().unwrap();
    let history = asked.iter().find(|a| a.what.contains("sync/history"));
    assert!(
        history
            .unwrap()
            .what
            .contains("start_at=2026-12-02T09%3A50%3A00.000Z")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn says_what_went_wrong() {
    for (status, is) in [
        (403, "App"),
        (420, "Full"),
        (503, "Unreachable"),
        (418, "Unexpected"),
    ] {
        let (base, _) = serve(move |_, _, _| (status, "", json!({}))).await;
        let (client, _) = client(&base, Some(tokens(5)));
        let error = client.set_in_watchlist(&film(), true).await.unwrap_err();
        assert!(format!("{error:?}").starts_with(is), "{status}: {error:?}");
    }
    // It took it, and says that it hasn't got such a thing.
    let (base, _) = serve(|_, _, _| {
        let missing = json!({ "movies": [{ "ids": { "imdb": "tt0000001" } }], "shows": [] });
        (
            201,
            "",
            json!({ "added": { "movies": 0 }, "not_found": missing }),
        )
    })
    .await;
    let (client, _) = client(&base, Some(tokens(5)));
    assert!(matches!(
        client.rate(&film(), Some(8)).await,
        Err(Error::Unknown)
    ));
    let gone = Client::at(
        "http://127.0.0.1:9/",
        "http://127.0.0.1:9/",
        "x",
        Some(tokens(5)),
        Box::new(Memory::default()),
    );
    let error = gone.unwrap().paused().await.unwrap_err();
    assert!(matches!(error, Error::Unreachable) && error.passes());
}
