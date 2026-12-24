//! What addons are asked about a file, and what they offer. On a made-up account that's signed
//! out, with an addon and a file this test serves itself.

use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
    thread::sleep,
    time::{Duration, Instant},
};

use bridge::{Bridge, ForTitle, Moment, Picked, Subtitles, ToWatch};
use serde_json::json;

const SIZE: usize = 300_000;

/// The address, and the paths asked for.
fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let (heard, own) = (asked.clone(), base.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
            heard.lock().unwrap().push(path.clone());
            let (first, body) = if path == "/film.mkv" {
                let range = head.lines().find_map(|line| {
                    let (name, value) = line.split_once(": bytes=")?;
                    name.eq_ignore_ascii_case("range").then(|| value.to_owned())
                });
                let (from, to) = range.as_deref().unwrap().split_once('-').unwrap();
                let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
                (
                    format!("206 Partial Content\r\ncontent-range: bytes {from}-{to}/{SIZE}"),
                    vec![1; to - from + 1],
                )
            } else if path.starts_with("/subtitles/") {
                let file = |id: &str, lang: &str| json!({ "id": id, "lang": lang, "url": format!("{own}/{id}.srt") });
                let files = json!({ "subtitles": [file("one", "eng"), file("two", "hin"), file("one", "eng")] });
                ("200 OK".into(), files.to_string().into_bytes())
            } else if path == "/meta/movie/tt0000001.json" {
                let meta = json!({ "meta": { "id": "tt0000001", "type": "movie", "name": "One" } });
                ("200 OK".into(), meta.to_string().into_bytes())
            } else {
                ("404 Not Found".into(), vec![])
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {first}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
    (base, asked)
}

fn account(folder: &Path, base: &str) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!([{
        "transportUrl": format!("{base}/manifest.json"),
        "manifest": {
            "id": "made.up", "version": "1.0.0", "name": "Made up", "catalogs": [],
            "types": ["movie"], "resources": ["meta", "subtitles"], "idPrefixes": ["tt"],
        },
        "flags": {},
    }]);
    let schema = stremio_core::constants::SCHEMA_VERSION.to_string();
    for (name, text) in [("profile", profile.to_string()), ("schema_version", schema)] {
        fs::write(core.join(format!("{name}.json")), text).unwrap();
    }
}

#[test]
fn asks_once_with_all_there_is_to_know() {
    let (base, asked) = server();
    let folder = tempfile::tempdir().unwrap();
    account(folder.path(), &base);
    let (bridge, _changes) = Bridge::start(folder.path()).unwrap();
    let mut watching = bridge.watching(ToWatch {
        kind: "movie".into(),
        title: "tt0000001".into(),
        video: "tt0000001".into(),
        addon: format!("{base}/manifest.json").parse().unwrap(),
        link: format!("{base}/film.mkv").parse().unwrap(),
        headers: Default::default(),
        hash: None,
        filename: Some("Film.2020.mkv".into()),
        size: Some(SIZE as u64),
        binge_group: None,
    });
    watching.follow(Moment {
        time: 0.0,
        duration: Some(6000.0),
        speed: 1.0,
        paused: false,
        ended: false,
    });
    assert!(bridge.read(|model| model.offered().1), "still asking");
    let started = Instant::now();
    let offered = loop {
        assert!(started.elapsed() < Duration::from_secs(5));
        let (offered, waiting) = bridge.read(|model| model.offered());
        if !waiting {
            break offered;
        }
        sleep(Duration::from_millis(10));
    };
    let told: Vec<_> = offered
        .iter()
        .map(|file| (file.from.as_str(), file.lang.as_str(), file.fits))
        .collect();
    // The one it has twice, once.
    assert_eq!(told, [("Made up", "eng", None), ("Made up", "hin", None)]);
    sleep(Duration::from_millis(200));
    let asked = asked.lock().unwrap();
    let subtitles: Vec<_> = asked
        .iter()
        .filter(|path| path.starts_with("/subtitles/"))
        .collect();
    // 16384 eights of ones and the size, added up.
    let eight = u64::from_le_bytes([1; 8]);
    let hash = eight.wrapping_mul(16384).wrapping_add(SIZE as u64);
    let extra = format!("filename=Film.2020.mkv&videoSize={SIZE}&videoHash={hash:016x}");
    assert_eq!(
        subtitles,
        [&format!("/subtitles/movie/tt0000001/{extra}.json")]
    );

    // What's chosen is there the next time.
    let choice = ForTitle {
        subtitles: Some(Subtitles::On(Picked {
            lang: "hin".into(),
            ..Picked::default()
        })),
        ..ForTitle::default()
    };
    bridge.choose_for("tt0000001", choice.clone());
    assert_eq!(bridge.chosen_for("tt0000001"), choice);
    assert_eq!(bridge.chosen_for("tt0000002"), ForTitle::default());
    bridge.finish();
    let written = fs::read_to_string(folder.path().join("core/stremio_zen_choices.json")).unwrap();
    assert!(written.contains("tt0000001"));
}
