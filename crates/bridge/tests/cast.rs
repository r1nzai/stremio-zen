//! Who is in a title when several addons describe it, on addons of this test's own: the one that
//! stands first leaves it out, another has it, one sends nothing that can be read and one is broken.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    time::Duration,
};

use bridge::{Bridge, Cast, Change, Details};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use serde_json::{Value, json};

/// Films 1 and up. Nobody says who's in film 2.
fn answer(path: &str) -> (&'static str, Value) {
    let parts: Vec<_> = path.trim_matches('/').split('/').collect();
    let id = parts[3].trim_end_matches(".json");
    let mut meta = json!({ "id": id, "type": "movie", "name": format!("Film of {}", parts[0]) });
    match (parts[0], id) {
        ("silent", _) => {
            meta["cast"] = Value::Null;
            meta["director"] = json!(["A One"]);
            meta["links"] = json!([]);
        }
        ("full", "tt0000002") => {}
        ("full", _) => {
            meta["director"] = json!(["Somebody Else"]);
            meta["app_extras"] = json!({ "cast": [{ "name": "D Four", "character": "The baker",
                "photo": "https://a.example/4.jpg" }] });
        }
        ("strange", _) => return ("200 OK", json!({ "meta": null })),
        _ => return ("502 Bad Gateway", json!({})),
    }
    ("200 OK", json!({ "meta": meta }))
}

fn addons() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            std::thread::spawn(move || {
                let mut lines = BufReader::new(socket.try_clone().unwrap()).lines();
                let request = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let (status, body) = answer(request.split(' ').nth(1).unwrap());
                let body = body.to_string();
                write!(
                    socket,
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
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
    let addons = ["silent", "strange", "full", "broken"].map(|id| {
        json!({
            "transportUrl": format!("{base}/{id}/manifest.json"),
            "flags": {},
            "manifest": { "id": id, "name": id, "version": "1.0.0", "types": ["movie"],
                "resources": ["meta"], "catalogs": [] },
        })
    });
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!(addons);
    fs::write(core.join("profile.json"), profile.to_string()).unwrap();
    let schema = stremio_core::constants::SCHEMA_VERSION;
    fs::write(core.join("schema_version.json"), schema.to_string()).unwrap();
}

/// What's known of it once everybody has answered.
fn opened(bridge: &Bridge, changes: &mut UnboundedReceiver<Change>, id: &str) -> Details {
    bridge.open_title("movie", id);
    let wait = async {
        loop {
            let details = bridge.read(|model| model.details());
            if let Some(Ok(details)) = details
                && details.title.id == id
                && details.tellers.iter().all(|one| one.cast != Cast::Waiting)
            {
                return details;
            }
            changes.next().await;
        }
    };
    let whole = async { tokio::time::timeout(Duration::from_secs(10), wait).await };
    bridge.tokio().block_on(whole).expect("it's still waiting")
}

#[test]
fn has_the_cast_from_whichever_addon_sent_one() {
    let folder = tempfile::tempdir().unwrap();
    installed(folder.path(), &addons());
    let (bridge, mut changes) = Bridge::start(folder.path()).unwrap();

    let film = opened(&bridge, &mut changes, "tt0000001");
    assert_eq!(film.title.name, "Film of silent");
    let baker = &film.credits.cast[0];
    assert_eq!(baker.name, "D Four");
    assert!(baker.role.is_some() && baker.photo.is_some());
    // What the first did say is its own.
    assert_eq!(film.credits.directors[0].name, "A One");
    let told = |film: &Details| -> Vec<(String, Cast)> {
        let tellers = film.tellers.iter();
        tellers
            .map(|one| (one.addon.clone(), one.cast.clone()))
            .collect()
    };
    let by = |film: &Details, full: Cast| {
        let told = told(film);
        let [silent, strange, second, broken] = &told[..] else {
            panic!("{told:?}");
        };
        assert_eq!(*silent, ("silent".to_owned(), Cast::None));
        assert_eq!(*second, ("full".to_owned(), full));
        let says = |one: &(String, Cast), why: &str| match one {
            (_, Cast::Failed(says)) => assert!(says.starts_with(why), "{says}"),
            _ => panic!("{one:?}"),
        };
        says(strange, "Its answer couldn't be read");
        says(broken, "It answered with error 502");
    };
    by(&film, Cast::Sent);

    // Nobody knows, and it can be said who was asked.
    let film = opened(&bridge, &mut changes, "tt0000002");
    assert!(film.credits.cast.is_empty());
    by(&film, Cast::None);
    bridge.finish();
}
