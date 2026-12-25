//! A new episode is told of once. On made-up files alone: nobody is signed in, so nothing is asked
//! of Stremio, and there are no addons to ask.

use std::{fs, path::Path};

use bridge::{Bridge, Lead};
use serde_json::{Value, json};

fn write(folder: &Path, name: &str, content: &Value) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    fs::write(core.join(format!("{name}.json")), content.to_string()).unwrap();
}

fn series(id: &str, name: &str) -> Value {
    json!({
        "_id": id, "name": name, "type": "series", "removed": false, "temp": false,
        "_ctime": "2026-01-01T00:00:00Z", "_mtime": "2026-01-01T00:00:00Z",
        "state": {
            "lastWatched": "2026-01-01T00:00:00Z", "timeWatched": 0, "timeOffset": 0,
            "overallTimeWatched": 0, "timesWatched": 1, "flaggedWatched": 0, "duration": 0,
            "video_id": null, "watched": null, "noNotif": false,
        },
    })
}

fn out(id: &str, episode: u32) -> Value {
    json!({
        "metaId": id, "videoId": format!("{id}:1:{episode}"),
        "videoReleased": format!("2026-02-0{episode}T00:00:00Z"),
    })
}

#[test]
fn a_new_episode_is_told_of_once() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["addons"] = json!([]);
    write(folder, "profile", &profile);
    let schema = json!(stremio_core::constants::SCHEMA_VERSION);
    write(folder, "schema_version", &schema);
    let library = json!({ "uid": null, "items": {
        "tt1": series("tt1", "First River"), "tt2": series("tt2", "Second River"),
    } });
    write(folder, "library_recent", &library);
    let new = json!({
        "uid": null, "created": "2026-01-01T00:00:00Z", "lastUpdated": null, "items": {
            "tt1": { "tt1:1:1": out("tt1", 1) },
            "tt2": { "tt2:1:2": out("tt2", 2), "tt2:1:3": out("tt2", 3) },
        },
    });
    write(folder, "notifications", &new);
    // The app showed one of them before it was closed.
    write(folder, "stremio_zen_told", &json!(["tt2:1:2", "gone:1:1"]));

    let (bridge, _changes) = Bridge::start(folder).unwrap();
    let fresh = bridge.fresh_episodes();
    let names: Vec<_> = fresh.iter().map(|one| (&*one.name, one.count)).collect();
    assert_eq!(names, [("Second River", 1), ("First River", 1)]);
    assert_eq!(fresh[0].to, Lead::Title("series".into(), "tt2".into()));
    assert_eq!(bridge.fresh_episodes(), []);
}
