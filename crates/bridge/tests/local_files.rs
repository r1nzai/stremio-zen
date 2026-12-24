//! Stremio's Local Files is in every account, and only the official app's own server answers for
//! it. Here with the description it really has, as core brings it: one of our own, that asked for
//! less, once hid that titles still asked it.

use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
    thread::sleep,
    time::Duration,
};

use bridge::{Bridge, ToWatch};
use serde_json::{Value, json};
use stremio_core::{constants::OFFICIAL_ADDONS, types::profile::Profile};

const LOCAL_FILES: &str = "org.stremio.local";

/// Keeps what it was asked. Says "nothing" to it, or hangs up.
fn listen(address: &str, answers: bool) -> Option<(String, Arc<Mutex<Vec<String>>>)> {
    let listener = TcpListener::bind(address).ok()?;
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let heard = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..read]).into_owned();
            heard
                .lock()
                .unwrap()
                .push(head.split(' ').nth(1).unwrap_or_default().to_owned());
            if !answers {
                continue;
            }
            let body = r#"{"streams":[]}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Some((base, asked))
}

fn made_up(name: &str, base: &str) -> Value {
    json!({
        "transportUrl": format!("{base}/manifest.json"),
        "manifest": {
            "id": name, "version": "1.0.0", "name": name, "catalogs": [], "types": ["movie", "series"],
            "resources": ["meta", "stream"], "idPrefixes": ["tt"],
        },
        "flags": {},
    })
}

fn account(folder: &Path, addons: Value) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    let mut profile = serde_json::to_value(Profile::default()).unwrap();
    profile["addons"] = addons;
    let schema = stremio_core::constants::SCHEMA_VERSION;
    fs::write(core.join("profile.json"), profile.to_string()).unwrap();
    fs::write(core.join("schema_version.json"), schema.to_string()).unwrap();
}

#[test]
fn local_files_is_never_asked_nor_named() {
    let theirs = OFFICIAL_ADDONS
        .iter()
        .find(|addon| addon.manifest.id == LOCAL_FILES)
        .expect("core brings it");
    let (base, _) = listen("127.0.0.1:0", true).unwrap();
    // Nobody is there: a real failure.
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
    let gone = format!("http://{}", gone.unwrap());
    // Where it would be answered. The official app has it while it runs on the same machine.
    let at = theirs.transport_url.socket_addrs(|| None).unwrap()[0].to_string();
    let server = listen(&at, false).map(|(_, asked)| asked);

    let folder = tempfile::tempdir().unwrap();
    let addons = json!([theirs, made_up("Works", &base), made_up("Broken", &gone)]);
    account(folder.path(), addons);
    let (bridge, _changes) = Bridge::start(folder.path()).unwrap();

    let shown = bridge.read(|model| model.addons());
    assert!(shown.iter().all(|addon| addon.id != LOCAL_FILES));
    let titles = [
        ("movie", "tt0000001", "tt0000001"),
        ("series", "tt0000002", "tt0000002:1:9"),
        ("other", "local:a", "local:a"),
    ];
    for (kind, title, video) in titles {
        // A title's page: what it is, and its releases.
        bridge.open_title(kind, title);
        let troubles: Vec<String> = bridge
            .read(|model| model.have_streams(kind, video))
            .into_iter()
            .filter_map(|addon| {
                let name = addon.name.clone();
                let answer = addon.streams(kind.to_owned(), video.to_owned());
                bridge.tokio().block_on(answer).err().map(|_| name)
            })
            .collect();
        let real: &[&str] = if kind == "other" { &[] } else { &["Broken"] };
        assert_eq!(
            troubles, real,
            "what's said to have had trouble with {video}"
        );

        // And playing it, whoever described it.
        let _watching = bridge.watching(ToWatch {
            kind: kind.into(),
            title: title.into(),
            video: video.into(),
            addon: format!("{base}/manifest.json").parse().unwrap(),
            link: format!("{base}/film.mkv").parse().unwrap(),
            headers: Default::default(),
            hash: None,
            filename: None,
            size: None,
            binge_group: None,
        });
        sleep(Duration::from_millis(400));
    }
    if let Some(asked) = server {
        assert_eq!(*asked.lock().unwrap(), Vec::<String>::new(), "it was asked");
    }
}
