//! What the menus do to an account, on a made-up one: signed out, so nothing leaves the machine.

use std::{fs, path::Path};

use bridge::{Bridge, Title};
use serde_json::json;

fn kept(id: &str, kind: &str, name: &str, day: u32) -> serde_json::Value {
    let at = format!("2026-12-{day}T20:00:00Z");
    json!({
        "_id": id, "name": name, "type": kind, "poster": null, "posterShape": "poster",
        "removed": false, "temp": false, "_ctime": at, "_mtime": at,
        "state": {
            "lastWatched": at, "timeWatched": 1, "timeOffset": 900_000, "overallTimeWatched": 1,
            "timesWatched": 0, "flaggedWatched": 0, "duration": 6_000_000, "video_id": id,
            "watched": null, "noNotif": false,
        },
        "behaviorHints": {},
    })
}

fn account(folder: &Path) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!([]);
    let library = json!({ "uid": null, "items": {
        "tt0000001": kept("tt0000001", "movie", "One", 20),
        "tt0000002": kept("tt0000002", "series", "Two", 19),
        "tt0000003": kept("tt0000003", "movie", "Three", 18),
    } });
    let schema = stremio_core::constants::SCHEMA_VERSION;
    for (name, text) in [
        ("profile", profile.to_string()),
        ("library_recent", library.to_string()),
        ("schema_version", schema.to_string()),
    ] {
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

#[test]
fn changes_one_title_and_leaves_the_rest() {
    let folder = tempfile::tempdir().unwrap();
    account(folder.path());
    let (bridge, _changes) = Bridge::start(folder.path()).unwrap();
    let resuming = || -> Vec<(String, f64)> {
        let resumes = bridge.read(|model| model.resumes());
        resumes.into_iter().map(|r| (r.title.id, r.at)).collect()
    };
    let at = |id: &str| (id.to_owned(), 900.0);
    let stands = |title: &Title| bridge.read(|model| model.standing(title));
    assert_eq!(
        resuming(),
        [at("tt0000001"), at("tt0000002"), at("tt0000003")]
    );

    // Out of Continue Watching, still in the library, and the others are where they were.
    let two = title("tt0000002", "series");
    bridge.stop_resuming(&two);
    assert_eq!(resuming(), [at("tt0000001"), at("tt0000003")]);
    assert!(stands(&two).in_library && !stands(&two).resuming);

    // An addon's own id finds the record kept under the IMDb one.
    let one = Title {
        imdb: Some("tt0000001".into()),
        ..title("tmdb:1", "movie")
    };
    assert!(stands(&one).in_library && !stands(&one).watched);
    bridge.set_watched(&one, true);
    assert!(stands(&one).watched && !stands(&one).resuming);
    bridge.set_watched(&one, false);
    assert!(!stands(&one).watched);

    // One that was never seen before.
    let new = title("tt0000009", "movie");
    bridge.set_in_library(&new, true);
    assert!(stands(&new).in_library && !stands(&new).resuming);
    bridge.set_in_library(&new, false);
    assert!(!stands(&new).in_library);

    // It's on disk before the app has gone.
    bridge.finish();
    let read = fs::read(folder.path().join("core/library_recent.json")).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&read).unwrap();
    let left = |id: &str| written["items"][id]["state"]["timeOffset"].clone();
    assert_eq!(
        (left("tt0000002"), left("tt0000003")),
        (json!(0), json!(900_000))
    );
    assert_eq!(written["items"]["tt0000009"]["removed"], json!(true));
}
