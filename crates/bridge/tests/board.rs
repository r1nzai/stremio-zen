//! Core running on [`DesktopEnv`] against an addon on this machine: rows fill, answers are kept,
//! an old one is shown at once and replaced behind. One test, since core starts once a process.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use bridge::{Bridge, Change, Field, Row, RowState, merge};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use serde_json::json;

/// An addon with a catalog that can be searched; `name` is its only film's.
fn addon(name: Arc<Mutex<String>>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let log = asked.clone();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            let mut lines = BufReader::new(socket.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let path = request.split(' ').nth(1).unwrap().to_owned();
            log.lock().unwrap().push(path);
            let film = json!({ "metas": [{
                "id": "tt0111161", "type": "movie", "name": *name.lock().unwrap(),
                "releaseInfo": "1994", "imdbRating": "9.3", "poster": "https://a.example/p.jpg",
            }] });
            let body = film.to_string();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    (base, asked)
}

fn installed(folder: &Path, base: &str) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    let addons = ["one", "two"].map(|id| {
        json!({
            "transportUrl": format!("{base}/{id}/manifest.json"),
            "flags": {},
            "manifest": {
                "id": id, "name": id, "version": "1.0.0", "types": ["movie"], "resources": ["catalog"],
                "catalogs": [{ "id": "top", "type": "movie", "name": "Top",
                    "extra": [{ "name": "search" }] }],
            },
        })
    });
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!(addons);
    fs::write(core.join("profile.json"), profile.to_string()).unwrap();
    let schema = stremio_core::constants::SCHEMA_VERSION;
    fs::write(core.join("schema_version.json"), schema.to_string()).unwrap();
}

fn first_name(row: &Row) -> Option<&str> {
    match &row.state {
        RowState::Ready(titles) => titles.first().map(|title| &*title.name),
        _ => None,
    }
}

async fn until(
    bridge: &Bridge,
    changes: &mut UnboundedReceiver<Change>,
    rows: impl Fn(&bridge::AppModel) -> Vec<Row>,
    done: impl Fn(&[Row]) -> bool,
) -> Vec<Row> {
    let wait = async {
        loop {
            let now = bridge.read(&rows);
            if done(&now) {
                return now;
            }
            changes.next().await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("core didn't get there")
}

#[test]
fn runs_core_and_shows_what_it_kept() {
    let folder = tempfile::tempdir().unwrap();
    let film = Arc::new(Mutex::new("The Film".to_owned()));
    let (base, asked) = addon(film.clone());
    installed(folder.path(), &base);

    let (bridge, mut changes) = Bridge::start(folder.path()).unwrap();
    let tokio = bridge.tokio();
    let all_ready = |rows: &[Row]| rows.len() == 2 && rows.iter().all(|r| first_name(r).is_some());

    // Rows are there at once, and nothing is asked of an addon until a row is wanted.
    bridge.open_board();
    let rows = bridge.read(|model| model.board_rows());
    assert_eq!(rows.len(), 2);
    assert_eq!((&*rows[0].name, &*rows[0].addon), ("Top · Films", "one"));
    bridge.load_rows(Field::Board, 0..2);
    let rows = tokio.block_on(until(&bridge, &mut changes, |m| m.board_rows(), all_ready));
    assert_eq!(first_name(&rows[0]), Some("The Film"));
    let RowState::Ready(titles) = &rows[0].state else {
        unreachable!()
    };
    assert_eq!(
        (titles[0].year, titles[0].rating.as_deref()),
        (Some(1994), Some("9.3"))
    );

    // Again: from disk, without a request.
    asked.lock().unwrap().clear();
    bridge.reload_board(0..2);
    tokio.block_on(until(&bridge, &mut changes, |m| m.board_rows(), all_ready));
    assert_eq!(asked.lock().unwrap().len(), 0);

    // Old by now, and the addon has something else: the old is shown, the new comes behind it.
    *film.lock().unwrap() = "Another Film".into();
    for file in fs::read_dir(folder.path().join("addons")).unwrap() {
        let file = fs::File::options()
            .write(true)
            .open(file.unwrap().path())
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
    }
    bridge.reload_board(0..2);
    let rows = tokio.block_on(until(&bridge, &mut changes, |m| m.board_rows(), all_ready));
    assert_eq!(first_name(&rows[0]), Some("The Film"));
    tokio.block_on(async {
        let mut news = 0;
        while news < 2 {
            let change = tokio::time::timeout(Duration::from_secs(10), changes.next()).await;
            news += usize::from(matches!(change.unwrap(), Some(Change::Refreshed)));
        }
    });
    bridge.reload_board(0..2);
    let rows = tokio.block_on(until(&bridge, &mut changes, |m| m.board_rows(), all_ready));
    assert_eq!(first_name(&rows[1]), Some("Another Film"));

    // Both addons find the same film: two rows from core, one result.
    bridge.search("film");
    bridge.load_rows(Field::Search, 0..2);
    let rows = tokio.block_on(until(&bridge, &mut changes, |m| m.search_rows(), all_ready));
    let titles: Vec<_> = rows
        .into_iter()
        .filter_map(|row| match row.state {
            RowState::Ready(titles) => Some(titles),
            _ => None,
        })
        .collect();
    let merged = merge("film", &titles);
    assert_eq!((merged.len(), merged[0].found_in), (1, 2));

    // Every request was timed, and what core wrote is on disk.
    let timing = &bridge.timings()[0];
    assert!(timing.requests >= 6 && timing.failed == 0 && timing.from_disk >= 4);

    // What was searched for can be cleared and brought back, until the app closes.
    assert_eq!(bridge.searched(), ["film"]);
    bridge.hide_searches(true);
    assert!(bridge.searched().is_empty());
    bridge.hide_searches(false);
    assert_eq!(bridge.searched(), ["film"]);
    bridge.hide_searches(true);
    bridge.finish();
    let kept = fs::read(folder.path().join("core/search_history.json")).unwrap();
    let kept: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(kept["items"], json!({}));
}
