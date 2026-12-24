//! The client against a small server that answers as AIOStreams 2.39 does (field names and nulls
//! from its `transformers/api.ts`). The titles and links are made up.

use aiostreams::{Account, Client, Error, Health, Unplayable, play_best};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const BODY: &str = include_str!("search.json");
const UUID: &str = "11111111-2222-4333-8444-555555555555";

/// Answers every request on one port with `status` and `body`; the returned future is what the
/// first request said.
async fn serve(
    status: &'static str,
    body: &'static str,
) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let served = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let read = socket.read(&mut buffer).await.unwrap();
            request.extend_from_slice(&buffer[..read]);
        }
        let head = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        socket.write_all(head.as_bytes()).await.unwrap();
        socket.write_all(body.as_bytes()).await.unwrap();
        String::from_utf8(request).unwrap()
    });
    (base, served)
}

fn client(base: &str) -> Client {
    Client::new(Account::new(base, UUID, "pass").unwrap()).unwrap()
}

#[tokio::test]
async fn searches_and_reads_everything_it_parsed() {
    let (base, served) = serve("200 OK", BODY).await;
    let found = client(&base)
        .search("series", "tt0000001:1:2")
        .await
        .unwrap();

    let request = served.await.unwrap().to_lowercase();
    assert!(request.starts_with("get /api/v1/search?type=series&id=tt0000001%3a1%3a2 "));
    assert!(request.contains("authorization: basic "));
    assert!(!request.contains("requiredfields") && !request.contains("format="));

    assert_eq!(found.results.len(), 4);
    let first = &found.results[0];
    assert_eq!(first.parsed_file.resolution.as_deref(), Some("2160p"));
    assert_eq!(first.parsed_file.visual_tags, ["DV", "HDR10+"]);
    assert_eq!(
        first.parsed_file.audio_tracks[1].lang.as_deref(),
        Some("hin")
    );
    assert!(first.parsed_file.audio_tracks[2].commentary);
    assert_eq!(first.request_headers["Referer"], "https://ref.example/");
    assert_eq!(
        first.summary(),
        "2160p · BluRay REMUX · DV · HDR10+ · Atmos 7.1 · 18.2 GB · cached"
    );
    // The third has every field null and no parsedFile: it still reads, and says why it can't play.
    assert_eq!(found.results[2].playable(), Err(Unplayable::Torrent));
    assert_eq!(found.results[3].playable(), Err(Unplayable::External));
    assert_eq!(play_best(&found.results).unwrap().index, 0);
    assert_eq!(found.errors[0].title, "Some Addon");
    // A link is a credential.
    assert!(!format!("{found:?}").contains("token"));
}

#[tokio::test]
async fn explains_a_wrong_password_and_a_missing_server() {
    let (base, _served) = serve(
        "400 Bad Request",
        r#"{"success":false,"detail":null,"data":null,"error":{"code":"USER_INVALID_DETAILS","message":"Invalid details"}}"#,
    )
    .await;
    let error = client(&base).search("movie", "tt1").await.unwrap_err();
    assert!(matches!(error, Error::Credentials));

    let gone = client("http://127.0.0.1:9");
    let error = gone.search("movie", "tt1").await.unwrap_err();
    assert!(matches!(error, Error::Unreachable), "{error:?}");
    assert!(!error.to_string().contains("127.0.0.1"));
    assert_eq!(gone.health().await, Health::Down);
}

/// Answers one request after another, and returns all that was said.
async fn serve_each(bodies: Vec<String>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let served = tokio::spawn(async move {
        let mut said = vec![];
        for body in bodies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request).to_lowercase();
                let Some((head, sent)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length = head.split_once("content-length: ").map_or(0, |(_, rest)| {
                    rest.lines().next().unwrap().trim().parse().unwrap()
                });
                if sent.len() >= length {
                    break;
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(body.as_bytes()).await.unwrap();
            said.push(String::from_utf8(request).unwrap());
        }
        said
    });
    (base, served)
}

#[tokio::test]
async fn changes_one_switch_of_the_configuration_as_it_is_now() {
    let config = |name: &str, on: bool| {
        serde_json::json!({
            "uuid": UUID, "addonName": name, "sortCriteria": {"global": [{"key": "cached", "direction": "desc"}]},
            "presets": [{"type": "comet", "instanceId": "c", "enabled": on, "options": {"name": "Comet"}}],
        })
    };
    let answer = |config| {
        serde_json::json!({"success": true, "data": {"userData": config, "encryptedPassword": "e"}})
            .to_string()
    };
    let (base, served) = serve_each(vec![
        answer(config("Before", true)),
        answer(config("Renamed meanwhile", true)),
        // `updateUser` returns nothing, so there's no userData in the answer.
        serde_json::json!({"success": true, "data": {"uuid": UUID}}).to_string(),
    ])
    .await;
    let client = client(&base);
    let from = client.configuration("mine").await.unwrap().switches();
    let mut to = from.clone();
    to.sources[0].on = false;
    let saved = client.change("mine", &from, &to).await.unwrap();
    assert_eq!(saved.switches(), to);
    let said = served.await.unwrap();
    assert!(said[0].starts_with("GET /api/v1/user?raw=true "));
    assert!(said[2].starts_with("PUT /api/v1/user "));
    let (_, sent) = said[2].split_once("\r\n\r\n").unwrap();
    let sent: serde_json::Value = serde_json::from_str(sent).unwrap();
    assert_eq!(sent["config"], config("Renamed meanwhile", false));
}
