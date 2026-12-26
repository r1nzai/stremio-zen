//! Where something was left, on a made-up account: signed out, so nothing leaves the machine but
//! what's asked of an addon that this test serves itself.

use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
    thread::sleep,
    time::{Duration, Instant},
};

use bridge::{Bridge, Left, Moment, Scope, Seen, Title, ToWatch, Watching};
use serde_json::{Value, json};

const FILM: f64 = 6000.0;

/// An addon with one film and one series, which also takes a player's events. Gives its address,
/// and what it's been asked.
fn addon() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(vec![]));
    let heard = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..read]).into_owned();
            let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
            let videos: Vec<Value> = (1..=3)
                .map(|n| {
                    json!({ "id": format!("tt0000002:1:{n}"), "title": format!("Part {n}"),
                        "season": 1, "episode": n, "released": format!("2020-01-0{n}T00:00:00Z") })
                })
                .collect();
            let body = match path.as_str() {
                "/meta/movie/tt0000001.json" => {
                    json!({ "meta": { "id": "tt0000001", "type": "movie", "name": "One" } })
                }
                "/meta/series/tt0000002.json" => json!({ "meta": {
                    "id": "tt0000002", "type": "series", "name": "Two", "videos": videos } }),
                _ => json!({ "streams": [] }),
            }
            .to_string();
            heard.lock().unwrap().push(path);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                 connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (base, asked)
}

fn account(folder: &Path, base: &str, left: Option<Value>) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!([{
        "transportUrl": format!("{base}/manifest.json"),
        "manifest": {
            "id": "made.up", "version": "1.0.0", "name": "Made up", "catalogs": [],
            "types": ["movie", "series"], "resources": ["meta", "stream", "player"],
            "idPrefixes": ["tt"],
        },
        "flags": {},
    }]);
    let schema = stremio_core::constants::SCHEMA_VERSION;
    let mut files = vec![
        ("profile", profile.to_string()),
        ("schema_version", schema.to_string()),
    ];
    files.extend(left.map(|left| ("stremio_zen_left", left.to_string())));
    for (name, text) in files {
        fs::write(core.join(format!("{name}.json")), text).unwrap();
    }
}

fn title(id: &str, kind: &str) -> Title {
    Title {
        id: id.into(),
        kind: kind.into(),
        name: "Some title".into(),
        ..Title::default()
    }
}

struct Playback {
    watching: Watching,
}

impl Playback {
    fn new(bridge: &Bridge, base: &str, title: &Title, video: &str) -> Self {
        let watching = bridge.watching(ToWatch {
            kind: title.kind.clone(),
            title: title.id.clone(),
            video: video.into(),
            addon: format!("{base}/manifest.json").parse().unwrap(),
            link: format!("{base}/film.mkv").parse().unwrap(),
            headers: Default::default(),
            hash: None,
            filename: Some("film.mkv".into()),
            size: None,
            binge_group: None,
        });
        Self { watching }
    }

    /// From its first picture until its addon has described it.
    fn begin(bridge: &Bridge, base: &str, title: &Title, video: &str) -> Self {
        let mut play = Self::new(bridge, base, title, video);
        wait_for("it's described", || {
            play.at(0.0, false, false);
            bridge.read(|model| model.player.library_item.is_some())
        });
        play
    }

    /// Played on to `time`, faster than any film.
    fn at(&mut self, time: f64, paused: bool, ended: bool) {
        self.watching.follow(Moment {
            time,
            duration: Some(FILM),
            speed: 1e12,
            paused,
            ended,
        });
    }
}

fn wait_for(what: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < Duration::from_secs(5), "{what}");
        sleep(Duration::from_millis(10));
    }
}

#[test]
fn saves_where_it_was_left_and_what_was_watched() {
    let (base, asked) = addon();
    let folder = tempfile::tempdir().unwrap();
    // The app was killed 25 minutes into another film.
    let at = "2026-12-20T20:00:00Z";
    let crashed = json!({ "uid": null, "item": {
        "_id": "tt0000003", "name": "Three", "type": "movie", "poster": null,
        "posterShape": "poster", "removed": true, "temp": true, "_ctime": at, "_mtime": at,
        "state": {
            "lastWatched": at, "timeWatched": 1, "timeOffset": 1_500_000, "overallTimeWatched": 1,
            "timesWatched": 0, "flaggedWatched": 0, "duration": 6_000_000,
            "video_id": "tt0000003", "watched": null, "noNotif": false,
        },
        "behaviorHints": {},
    } });
    account(folder.path(), &base, Some(crashed));
    let on_disk = |name: &str| -> Option<Value> {
        let read = fs::read(folder.path().join(format!("core/{name}.json"))).ok()?;
        serde_json::from_slice(&read).ok()
    };
    let (bridge, _changes) = Bridge::start(folder.path()).unwrap();
    let resuming = || -> Vec<(String, String, f64)> {
        let resumes = bridge.read(|model| model.resumes());
        resumes
            .into_iter()
            .map(|r| (r.title.id, r.video, r.at))
            .collect()
    };
    let left = |title: &Title| bridge.read(|model| model.left(title));
    let stands = |title: &Title| bridge.read(|model| model.standing(title));
    // As the app does after core's news, and before it draws a poster.
    let marks = |title: &Title| {
        bridge.note_finished();
        bridge.marks(title, false)
    };
    let film_entry = |at: f64| ("tt0000001".to_owned(), "tt0000001".to_owned(), at);
    let crashed = ("tt0000003".to_owned(), "tt0000003".to_owned(), 1500.0);
    assert_eq!(resuming(), std::slice::from_ref(&crashed));
    wait_for("the recovered position is written", || {
        on_disk("library_recent").is_some_and(|library| {
            library["items"]["tt0000003"]["state"]["timeOffset"] == 1_500_000
        })
    });

    // Asked for and never begun, as when the link has expired: nothing changes.
    let film = title("tt0000001", "movie");
    bridge.open_title("movie", "tt0000001");
    drop(Playback::new(&bridge, &base, &film, "tt0000001"));
    assert_eq!(left(&film), None);

    // Played a while, and the app shows it before core has saved it.
    let mut play = Playback::begin(&bridge, &base, &film, "tt0000001");
    play.at(1.0, true, false);
    play.at(900.0, false, false);
    assert_eq!(resuming()[0], film_entry(900.0));
    // It's on disk before the film is let go of, should the app not get to it.
    wait_for("the position is on disk", || {
        on_disk("stremio_zen_left").is_some_and(|on| on["item"]["state"]["timeOffset"] == 900_000)
    });
    // Back, and on by a jump: neither counts as watched.
    play.at(300.0, true, false);
    assert_eq!(left(&film).unwrap().at, 300.0);
    for time in [300.0, 5000.0] {
        play.watching.follow(Moment {
            time,
            duration: Some(FILM),
            speed: 1.0,
            paused: true,
            ended: false,
        });
    }
    assert_eq!(left(&film).unwrap().at, 5000.0);
    drop(play);
    assert_eq!(resuming(), [film_entry(5000.0), crashed.clone()]);
    assert!(!stands(&film).watched && !stands(&film).in_library);

    // Watched to the end: watched, and nothing to resume.
    let mut play = Playback::begin(&bridge, &base, &film, "tt0000001");
    for time in 1..=60 {
        play.at(f64::from(time) * 100.0, time % 2 == 0, time == 60);
    }
    drop(play);
    assert!(stands(&film).watched);
    assert_eq!(marks(&film).seen, Seen::All);
    assert_eq!(left(&film).unwrap().at, 0.0);
    assert_eq!(resuming(), std::slice::from_ref(&crashed));

    // An episode to the end: it's ticked, and the next is what there is to resume.
    let series = title("tt0000002", "series");
    bridge.open_title("series", "tt0000002");
    let watched = || -> Vec<bool> {
        let details = bridge.read(|model| model.details());
        let Some(Ok(details)) = details else {
            return vec![];
        };
        details.episodes.iter().map(|e| e.watched).collect()
    };
    wait_for("the series is described", || watched().len() == 3);
    let mut play = Playback::begin(&bridge, &base, &series, "tt0000002:1:1");
    for time in 0..=58 {
        play.at(f64::from(time) * 100.0, time % 2 == 0, false);
    }
    drop(play);
    assert_eq!(watched(), [true, false, false]);
    let next = left(&series).unwrap();
    assert_eq!(next.video, "tt0000002:1:2");
    // At its beginning, and with nothing of the last one's.
    let fresh = |next: &Left| next.at == 0.0 && next.progress == 0.0 && next.minutes().is_none();
    assert!(fresh(&next), "{next:?}");
    assert_eq!(resuming()[0].1, "tt0000002:1:2");
    let at = |seen: Seen| match seen {
        Seen::Begun { episode, .. } => episode,
        _ => None,
    };
    assert_eq!(at(marks(&series).seen).as_deref(), Some("tt0000002:1:2"));

    // Another episode, straight after: the first keeps its tick, and this one is where it was left.
    let mut play = Playback::begin(&bridge, &base, &series, "tt0000002:1:3");
    play.at(0.0, false, false);
    play.at(700.0, true, false);
    drop(play);
    assert_eq!(watched(), [true, false, false]);
    let left_at = left(&series).unwrap();
    assert_eq!(
        (left_at.video.as_str(), left_at.at),
        ("tt0000002:1:3", 700.0)
    );

    // Written before the app has gone, and what was for a crash is gone.
    bridge.finish();
    let library = on_disk("library_recent").unwrap();
    let state = &library["items"]["tt0000002"]["state"];
    assert_eq!(state["timeOffset"], json!(700_000));
    assert_eq!(on_disk("stremio_zen_left"), None);

    // Ticking another one leaves it where it is.
    let show = bridge.tokio().block_on(bridge.show(&series)).unwrap();
    let mark = |scope: Scope, watched| bridge.mark(&series, &show, &scope, watched);
    let one = |n: u32| format!("tt0000002:1:{n}");
    mark(Scope::Episode(one(2)), true);
    assert_eq!(left(&series).unwrap(), left_at);
    mark(Scope::Episode(one(2)), false);
    // The one it's halfway through ticked by hand: on to the next, from its start.
    let mut play = Playback::begin(&bridge, &base, &series, &one(2));
    play.at(0.0, false, false);
    play.at(700.0, true, false);
    drop(play);
    assert_eq!(left(&series).unwrap().minutes(), Some(89));
    assert_eq!(mark(Scope::Episode(one(2)), true), [one(2)]);
    let next = left(&series).unwrap();
    assert_eq!(next.video, one(3));
    assert!(fresh(&next), "{next:?}");
    assert_eq!(resuming()[0].1, one(3));
    // The last one too: nothing is left of it, until one is unticked.
    assert!(matches!(marks(&series).seen, Seen::Begun { .. }));
    assert_eq!(mark(Scope::Episode(one(3)), true), [one(3)]);
    assert_eq!(watched(), [true; 3]);
    assert_eq!(marks(&series).seen, Seen::All);
    // There's nothing to change any more.
    assert!(mark(Scope::Season(1), true).is_empty());
    assert_eq!(mark(Scope::Episode(one(2)), false), [one(2)]);
    assert_eq!(watched(), [true, false, true]);
    assert!(matches!(marks(&series).seen, Seen::Begun { .. }));

    // All of it at once: only what wasn't so yet is changed. Taken off again, it was never begun.
    assert_eq!(mark(Scope::All, true), [one(2)]);
    assert_eq!(marks(&series).seen, Seen::All);
    let resumes = || resuming().iter().any(|(id, ..)| id == "tt0000002");
    assert!(!resumes());
    assert_eq!(mark(Scope::All, false).len(), 3);
    assert_eq!(watched(), [false; 3]);
    assert_eq!(marks(&series).seen, Seen::Not);
    assert!(!resumes());

    // None of that puts it in the library.
    bridge.finish();
    let library = on_disk("library_recent").unwrap();
    assert_eq!(library["items"]["tt0000002"]["removed"], json!(true));

    let asked = asked.lock().unwrap();
    let heard = |event: &str| asked.iter().any(|path| path.contains(event));
    assert!(heard("/player/movie/tt0000001/action=start"), "{asked:?}");
    assert!(heard("/player/movie/tt0000001/action=pause"));
    assert!(heard("/player/series/tt0000002%3A1%3A1/action=stop"));
}
