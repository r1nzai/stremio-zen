//! What the spotlight is from, on an addon of this test's own: catalogs that send no large
//! pictures, as Trakt's lists don't, beside one that does. Nothing else is asked.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    time::Duration,
};

use bridge::{Bridge, Change, Highlight, Highlights, Lacks};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use serde_json::{Value, json};

/// Films 1 to 3 have a large picture where they're described, 4 and up have none anywhere.
fn answer(path: &str) -> Value {
    let film = |n: u32, picture: bool| {
        let mut film = json!({ "id": format!("tt000000{n}"), "type": "movie", "name": format!("Film {n}"),
            "poster": "https://a.example/p.jpg" });
        if picture {
            film["background"] = json!(format!("https://a.example/{n}.jpg"));
        }
        film
    };
    let id = path.trim_end_matches(".json").rsplit('/').next().unwrap();
    if path.starts_with("/meta/") {
        let n = id.trim_start_matches("tt").parse().unwrap();
        let mut meta = film(n, n <= 3);
        meta["runtime"] = json!("99 min");
        return json!({ "meta": meta });
    }
    let films: Vec<Value> = match id {
        "plain" => [1, 1, 2, 4].map(|n| film(n, false)).into(),
        "bare" => [5, 6].map(|n| film(n, false)).into(),
        "whole" => [2, 3, 7].map(|n| film(n, true)).into(),
        _ => vec![],
    };
    json!({ "metas": films })
}

fn addon() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            std::thread::spawn(move || {
                let mut lines = BufReader::new(socket.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let body = answer(request.split(' ').nth(1).unwrap()).to_string();
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
        }
    });
    base
}

fn installed(folder: &Path, base: &str) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    let catalog = |id: &str, kind: &str| json!({ "id": id, "type": kind, "name": id });
    let addon = json!({
        "transportUrl": format!("{base}/manifest.json"),
        "flags": {},
        "manifest": {
            "id": "one", "name": "One", "version": "1.0.0", "types": ["movie", "series"],
            "resources": ["catalog", "meta"],
            "catalogs": [catalog("bare", "movie"), catalog("plain", "movie"),
                catalog("whole", "movie"), catalog("empty", "series")],
        },
    });
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!([addon]);
    fs::write(core.join("profile.json"), profile.to_string()).unwrap();
    let schema = stremio_core::constants::SCHEMA_VERSION;
    fs::write(core.join("schema_version.json"), schema.to_string()).unwrap();
}

async fn settled(bridge: &Bridge, changes: &mut UnboundedReceiver<Change>) -> Vec<Highlight> {
    let wait = async {
        loop {
            if let Highlights::Ready(all, _) = bridge.highlights(true) {
                return all;
            }
            changes.next().await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("it's still waiting")
}

#[test]
fn finds_the_pictures_that_catalogs_leave_out() {
    let folder = tempfile::tempdir().unwrap();
    installed(folder.path(), &addon());
    let (bridge, mut changes) = Bridge::start(folder.path()).unwrap();
    let tokio = bridge.tokio();
    let names = |all: &[Highlight]| -> Vec<String> {
        all.iter().map(|one| one.title.name.clone()).collect()
    };
    assert_eq!(bridge.highlights(true), Highlights::Off);
    bridge.show_spotlight(true);
    bridge.open_board();

    // Nothing was chosen, and the first catalog with films has no pictures at all. It makes way
    // for the next one, once that has been asked for.
    let all = tokio.block_on(settled(&bridge, &mut changes));
    assert!(all.is_empty(), "{all:?}");
    bridge.load_rows(bridge::Field::Board, 0..4);
    let all = tokio.block_on(async {
        loop {
            let all = settled(&bridge, &mut changes).await;
            if !all.is_empty() {
                return all;
            }
            changes.next().await;
        }
    });
    // Each once, without the one that nobody has a picture of.
    assert_eq!(names(&all), ["Film 1", "Film 2"]);
    assert_eq!(all[0].backdrop.as_str(), "https://a.example/1.jpg");
    assert_eq!(all[0].runtime.as_deref(), Some("99 min"));
    let rows = bridge.read(|model| model.board_rows());
    assert_eq!(all[0].row, rows[1].key);

    // Chosen, they're all that it's from, one of each in turn. What they lack is said.
    let choose = |ids: &[&str]| {
        let (sources, _) = bridge.spotlight_sources();
        let of = |id: &&str| {
            let named = sources.iter().find(|one| one.name.starts_with(*id));
            named.unwrap()
        };
        bridge.take_spotlight_from(&ids.iter().map(of).collect::<Vec<_>>());
    };
    choose(&["whole", "plain", "bare"]);
    let all = tokio.block_on(settled(&bridge, &mut changes));
    assert_eq!(names(&all), ["Film 2", "Film 1", "Film 3", "Film 7"]);
    let lacks = |bridge: &Bridge| -> Vec<Option<Lacks>> {
        let (_, chosen) = bridge.spotlight_sources();
        chosen.into_iter().map(|(_, lacks)| lacks).collect()
    };
    assert_eq!(lacks(&bridge), [None, None, Some(Lacks::Pictures)]);
    choose(&["empty"]);
    let all = tokio.block_on(settled(&bridge, &mut changes));
    assert!(all.is_empty());
    assert_eq!(lacks(&bridge), [Some(Lacks::Titles)]);
    bridge.finish();
}
