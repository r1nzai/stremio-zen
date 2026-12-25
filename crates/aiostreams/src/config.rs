//! The user's own configuration at AIOStreams: which sources and debrids it uses and what it
//! leaves out. Only a few switches of it are ours to turn. The rest goes back as it came.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use url::Url;

/// As AIOStreams calls them, best first.
pub const RESOLUTIONS: [&str; 8] = [
    "2160p", "1440p", "1080p", "720p", "576p", "480p", "360p", "Unknown",
];

/// All of it, with what the user has at their debrids. Not to be kept, nor shown.
#[derive(Clone, PartialEq)]
pub struct Config(Map<String, Value>);

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config").finish_non_exhaustive()
    }
}

/// An addon or a debrid that AIOStreams asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Its own among the sources, or among the debrids.
    pub id: String,
    pub name: String,
    pub on: bool,
}

/// What can be changed from here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub sources: Vec<Source>,
    pub debrids: Vec<Source>,
    /// Leaves out what a debrid hasn't cached.
    pub cached_only: bool,
    /// The resolutions left out, of [`RESOLUTIONS`].
    pub without: Vec<String>,
}

/// Who puts ratings on posters for the user, and with which key.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Posters {
    server: Url,
    service: String,
    /// By the names the server has for them, the key among them.
    asks: Vec<(String, String)>,
}

impl fmt::Debug for Posters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Posters")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

impl Config {
    pub(crate) fn from_value(value: Value) -> Option<Self> {
        match value {
            // Every configuration has its sources. What has none isn't one, and mustn't be saved.
            Value::Object(all) if all.get("presets").is_some_and(Value::is_array) => {
                Some(Self(all))
            }
            _ => None,
        }
    }

    pub(crate) fn into_value(self) -> Value {
        Value::Object(self.0)
    }

    fn text(&self, field: &str) -> Option<&str> {
        self.0
            .get(field)?
            .as_str()
            .filter(|text| !text.trim().is_empty())
    }

    fn list(&self, field: &str) -> &[Value] {
        self.0
            .get(field)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    /// Some of it is taken from another configuration, which this one doesn't show.
    pub fn has_a_parent(&self) -> bool {
        self.0.get("parentConfig").is_some_and(Value::is_object)
    }

    pub fn switches(&self) -> Switches {
        let sources = self.list("presets").iter().filter_map(|source| {
            let kind = source.get("type")?.as_str()?;
            let name = source.pointer("/options/name").and_then(Value::as_str);
            Some(Source {
                id: source.get("instanceId")?.as_str()?.to_owned(),
                name: name
                    .filter(|name| !name.trim().is_empty())
                    .map_or_else(|| spelt(kind), str::to_owned),
                on: source.get("enabled")?.as_bool()?,
            })
        });
        // Every debrid it knows is in the list. Those without a key can't be turned on.
        let debrids = self.list("services").iter().filter_map(|debrid| {
            let id = debrid.get("id")?.as_str()?;
            let on = debrid.get("enabled").and_then(Value::as_bool);
            let on = on.unwrap_or(false);
            let keys = debrid.get("credentials").and_then(Value::as_object);
            let has_key = keys.is_some_and(|keys| {
                let said = |key: &Value| key.as_str().is_some_and(|key| !key.is_empty());
                keys.values().any(said)
            });
            (on || has_key).then(|| Source {
                id: id.to_owned(),
                name: spelt(id),
                on,
            })
        });
        let without = self.list("excludedResolutions").iter();
        Switches {
            sources: sources.collect(),
            debrids: debrids.collect(),
            cached_only: self.0.get("excludeUncached") == Some(&Value::Bool(true)),
            without: without
                .filter_map(|one| one.as_str())
                .map(str::to_owned)
                .collect(),
        }
    }

    /// Turns what differs between the two, and nothing else: what was changed somewhere else in
    /// the meantime stays.
    pub fn change(&mut self, from: &Switches, to: &Switches) {
        for (field, key, from, to) in [
            ("presets", "instanceId", &from.sources, &to.sources),
            ("services", "id", &from.debrids, &to.debrids),
        ] {
            let Some(all) = self.0.get_mut(field).and_then(Value::as_array_mut) else {
                continue;
            };
            for one in to.iter().filter(|one| !from.contains(one)) {
                let same = |had: &&mut Value| had.get(key) == Some(&json!(one.id));
                if let Some(Value::Object(had)) = all.iter_mut().find(same) {
                    had.insert("enabled".into(), one.on.into());
                }
            }
        }
        if from.cached_only != to.cached_only {
            self.0
                .insert("excludeUncached".into(), to.cached_only.into());
        }
        if from.without != to.without {
            let mut without = self.switches().without;
            without.retain(|one| !from.without.contains(one) || to.without.contains(one));
            for one in &to.without {
                if !without.contains(one) {
                    without.push(one.clone());
                }
            }
            self.0.insert("excludedResolutions".into(), without.into());
        }
    }

    /// None if the user has no such service there.
    pub(crate) fn posters(&self, server: &Url) -> Option<Posters> {
        let service = self.text("posterService").unwrap_or("rpdb");
        let (key, more): (_, &[_]) = match service {
            "rpdb" => ("rpdbApiKey", &[]),
            "top-poster" => ("topPosterApiKey", &[]),
            "aioratings" => ("aioratingsApiKey", &[("profileId", "aioratingsProfileId")]),
            "openposterdb" => (
                "openposterdbApiKey",
                &[
                    ("baseUrl", "openposterdbUrl"),
                    ("parameters", "openposterdbParameters"),
                ],
            ),
            "custom" => ("customPosterUrl", &[]),
            _ => return None,
        };
        let mut asks = vec![("apiKey".to_owned(), self.text(key)?.to_owned())];
        for (ask, field) in more {
            let said = self.text(field);
            asks.extend(said.map(|said| ((*ask).to_owned(), said.to_owned())));
        }
        Some(Posters {
            server: server.clone(),
            service: service.to_owned(),
            asks,
        })
    }
}

impl Posters {
    /// `instead` is what's shown for a title they have none of.
    pub fn poster(&self, kind: &str, imdb: &str, instead: Option<&Url>) -> Url {
        let path = format!("api/v1/posters/{}", self.service);
        let mut link = self.server.join(&path).unwrap_or(self.server.clone());
        let mut query = link.query_pairs_mut();
        query.append_pair("type", kind).append_pair("id", imdb);
        for (ask, said) in &self.asks {
            query.append_pair(ask, said);
        }
        if let Some(instead) = instead {
            query.append_pair("fallback", instead.as_str());
        }
        drop(query);
        link
    }

    pub fn by(&self) -> &str {
        match &*self.service {
            "rpdb" => "RPDB",
            "top-poster" => "Top Posters",
            "aioratings" => "AIOratings",
            "openposterdb" => "OpenPosterDB",
            _ => "your own service",
        }
    }
}

/// A name for what AIOStreams only has an id for.
pub fn spelt(id: &str) -> String {
    match id {
        "realdebrid" => "Real-Debrid".into(),
        "alldebrid" => "AllDebrid".into(),
        "debridlink" => "Debrid-Link".into(),
        "torbox" => "TorBox".into(),
        "easydebrid" => "EasyDebrid".into(),
        "easynews" => "Easynews".into(),
        "offcloud" => "Offcloud".into(),
        "pikpak" => "PikPak".into(),
        "putio" => "put.io".into(),
        "stremthru_newz" => "StremThru Newz".into(),
        "nntp" => "NNTP".into(),
        "qbittorrent" => "qBittorrent".into(),
        "aiostreams" => "AIOStreams".into(),
        "nzbdav" => "NzbDAV".into(),
        id => {
            let mut words = id.split(['-', '_']).map(|word| {
                let mut letters = word.chars();
                let first = letters.next().into_iter().flat_map(char::to_uppercase);
                first.chain(letters).collect::<String>()
            });
            let first = words.next().unwrap_or_default();
            words.fold(first, |all, word| all + " " + &word)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::from_value(json!({
            "uuid": "u",
            "presets": [
                {"type": "torrentio", "instanceId": "a1", "enabled": true, "options": {"name": "Torrentio", "timeout": 6500}},
                {"type": "stremthru-torz", "instanceId": "b2", "enabled": false, "options": {}},
            ],
            "services": [
                {"id": "torbox", "enabled": true, "credentials": {"apiKey": "k"}},
                {"id": "realdebrid", "enabled": false, "credentials": {"apiKey": "k"}},
                {"id": "premiumize", "enabled": false, "credentials": {}},
            ],
            "excludedResolutions": ["240p", "480p"],
            "rpdbApiKey": "t0-free",
            "formatter": {"id": "gdrive"},
        }))
        .unwrap()
    }

    #[test]
    fn reads_what_can_be_switched() {
        let had = config().switches();
        let short = |all: &[Source]| {
            all.iter()
                .map(|one| (one.name.clone(), one.on))
                .collect::<Vec<_>>()
        };
        let named = |name: &str, on| (name.to_owned(), on);
        assert_eq!(
            short(&had.sources),
            [named("Torrentio", true), named("Stremthru Torz", false)]
        );
        // Premiumize has no key.
        assert_eq!(
            short(&had.debrids),
            [named("TorBox", true), named("Real-Debrid", false)]
        );
        assert!(!had.cached_only);
        assert_eq!(had.without, ["240p", "480p"]);
        assert!(Config::from_value(json!({"uuid": "u"})).is_none());
        assert!(Config::from_value(json!([])).is_none());
    }

    #[test]
    fn changes_only_what_was_switched() {
        let from = config().switches();
        let mut to = from.clone();
        to.sources[1].on = true;
        to.cached_only = true;
        to.without = vec!["480p".into(), "720p".into()];
        // Meanwhile, in the browser.
        let mut now = config();
        now.0.insert("addonName".into(), "Mine".into());
        now.0["services"][0]["enabled"] = false.into();
        now.0["excludedResolutions"] = json!(["144p", "240p", "480p"]);
        let mut wanted = now.clone();
        now.change(&from, &to);
        wanted.0["presets"][1]["enabled"] = true.into();
        wanted.0.insert("excludeUncached".into(), true.into());
        wanted.0["excludedResolutions"] = json!(["144p", "480p", "720p"]);
        assert_eq!(now, wanted);
        let mut same = wanted.clone();
        same.change(&to, &to);
        assert_eq!(same, wanted);
    }

    #[test]
    fn asks_for_posters_with_the_users_own_key() {
        let server = Url::parse("https://a.example/aio/").unwrap();
        let posters = config().posters(&server).unwrap();
        let instead = Url::parse("https://b.example/p.jpg?x=1").unwrap();
        assert_eq!(
            posters.poster("movie", "tt1", Some(&instead)).as_str(),
            "https://a.example/aio/api/v1/posters/rpdb?type=movie&id=tt1&apiKey=t0-free\
             &fallback=https%3A%2F%2Fb.example%2Fp.jpg%3Fx%3D1"
        );
        assert!(!format!("{posters:?} {:?}", config()).contains("t0-free"));
        let mut none = config();
        none.0.insert("posterService".into(), "none".into());
        assert!(none.posters(&server).is_none());
    }
}
