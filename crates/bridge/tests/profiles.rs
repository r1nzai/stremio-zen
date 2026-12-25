//! What was chosen by one person isn't there for another. On a made-up account that's only read:
//! nothing is asked of Stremio here.

use std::{fs, path::Path};

use bridge::{Bridge, ForTitle, Subtitles};
use serde_json::{Value, json};

fn user(id: &str) -> Value {
    json!({
        "_id": id, "email": "somebody@example.com",
        "lastModified": "2026-01-01T00:00:00Z", "dateRegistered": "2026-01-01T00:00:00Z",
        "premium_expire": "2099-01-01T00:00:00Z", "parent_id": "main",
        "premiumPrefs": { "userProfiles": {
            "a": { "name": "Bo", "hasPin": true, "canManageAddons": false, "avatar": 3 },
            "main": { "name": "Ada" },
        } },
        "gdpr_consent": { "tos": true, "privacy": true, "marketing": false },
    })
}

fn write(folder: &Path, name: &str, content: &Value) {
    let core = folder.join("core");
    fs::create_dir_all(&core).unwrap();
    fs::write(core.join(format!("{name}.json")), content.to_string()).unwrap();
}

fn read(folder: &Path, name: &str) -> Value {
    let bytes = fs::read(folder.join(format!("core/{name}.json"))).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn whoever_is_here_finds_their_own() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let mut profile =
        serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
    profile["auth"] = json!({ "key": "k", "user": user("a") });
    profile["addons"] = json!([]);
    write(folder, "profile", &profile);
    let schema = json!(stremio_core::constants::SCHEMA_VERSION);
    write(folder, "schema_version", &schema);
    // The app went before it could write down whose they are now.
    let mains = json!({
        "whose": "main", "titles": [["tt1", { "subtitles": "Off" }]],
        "habits": "main's", "looks": "the PC's",
    });
    write(folder, "stremio_zen_choices", &mains);
    let others = json!({ "titles": [["tt2", { "speed": 1.5 }]], "habits": "a's" });
    write(folder, "stremio_zen_choices_of_a", &others);

    let (bridge, _changes) = Bridge::start(folder).unwrap();
    assert_eq!(bridge.chosen_for("tt1"), ForTitle::default());
    assert_eq!(bridge.chosen_for("tt2").speed, Some(1.5));
    assert_eq!(bridge.habits::<String>().unwrap(), "a's");
    assert_eq!(bridge.looks::<String>().unwrap(), "the PC's");

    let all = bridge.read(|model| model.members());
    let told: Vec<_> = all
        .iter()
        .map(|one| (one.name.as_str(), one.is_main))
        .collect();
    assert_eq!(told, [("Ada", true), ("Bo", false)]);
    assert!(all[1].is_here && all[1].has_pin && !all[1].may_change_addons);
    assert!(all[1].face().unwrap().path().ends_with("avatar-3.png"));
    // It's for whose account it is to see to them.
    assert!(!bridge.read(|model| model.sees_to_profiles()));

    let choice = ForTitle {
        subtitles: Some(Subtitles::Off),
        ..ForTitle::default()
    };
    bridge.choose_for("tt3", choice);
    bridge.finish();
    let now = read(folder, "stremio_zen_choices");
    assert_eq!(now["whose"], "a");
    assert_eq!(now["titles"][1][0], "tt3");
    let kept = read(folder, "stremio_zen_choices_of_main");
    assert_eq!(kept["titles"][0][1]["subtitles"], "Off");
    assert_eq!(kept["habits"], "main's");
}
