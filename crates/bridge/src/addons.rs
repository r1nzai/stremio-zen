//! The account's addons, and those that could be: what each is and brings, installing and
//! removing. Core does it, and tells the account.

use http::Request;
use stremio_core::{
    runtime::{Env, msg::ActionCtx},
    types::addon::{Descriptor, Manifest, ResourcePath, ResourceRequest, ResourceResponse},
};
use url::Url;

use crate::{
    AppModel, Bridge, DesktopEnv,
    views::{kind_name, said},
};

/// An addon, installed or not. Its link can hold a password: it isn't for the log or the screen.
#[derive(Clone, PartialEq)]
pub struct Plugin(pub(crate) Descriptor);

/// A list of addons that one of the installed ones has.
#[derive(Clone, PartialEq)]
pub struct PluginList {
    pub name: String,
    request: ResourceRequest,
}

/// What an addon brings, in the order it's told.
const BRINGS: [(&str, &str); 4] = [
    ("catalog", "Catalogs"),
    ("meta", "Details"),
    ("stream", "Streams"),
    ("subtitles", "Subtitles"),
];

impl Plugin {
    pub fn id(&self) -> &str {
        &self.0.manifest.id
    }

    pub fn name(&self) -> &str {
        &self.0.manifest.name
    }

    pub fn version(&self) -> String {
        self.0.manifest.version.to_string()
    }

    pub fn about(&self) -> &str {
        self.0.manifest.description.as_deref().unwrap_or_default()
    }

    /// Where it is. It may have a password in it.
    pub fn link(&self) -> &Url {
        &self.0.transport_url
    }

    pub fn logo(&self) -> Option<&Url> {
        self.0.manifest.logo.as_ref()
    }

    /// Who answers for it.
    pub fn host(&self) -> &str {
        self.0.transport_url.host_str().unwrap_or_default()
    }

    pub fn is_at(&self, server: &Url) -> bool {
        self.0.transport_url.origin() == server.origin()
    }

    pub fn brings(&self) -> Vec<&'static str> {
        let manifest = &self.0.manifest;
        let has = |name: &str| {
            manifest.resources.iter().any(|own| own.name() == name)
                || name == "catalog" && !manifest.catalogs.is_empty()
        };
        let brought = BRINGS.into_iter().filter(|(name, _)| has(name));
        brought.map(|(_, says)| says).collect()
    }

    /// Films, series and so on.
    pub fn kinds(&self) -> Vec<String> {
        let kinds = self.0.manifest.types.iter();
        kinds.map(|kind| kind_name(kind)).collect()
    }

    /// Its own page to set it up on, for a browser.
    pub fn setup(&self) -> Option<Url> {
        let hints = &self.0.manifest.behavior_hints;
        if !hints.configurable && !hints.configuration_required {
            return None;
        }
        let mut page = self.0.transport_url.clone();
        let path = page.path().strip_suffix("manifest.json")?.to_owned() + "configure";
        page.set_path(&path);
        Some(page)
    }

    /// It's nothing until it has been set up there, which gives a link of its own.
    pub fn wants_setup(&self) -> bool {
        self.0.manifest.behavior_hints.configuration_required
    }

    pub fn is_official(&self) -> bool {
        self.0.flags.official
    }

    /// Stremio doesn't work without it.
    pub fn stays(&self) -> bool {
        self.0.flags.protected
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.0.transport_url == other.0.transport_url
    }

    /// The same addon, set up in another way perhaps.
    pub fn is_like(&self, other: &Self) -> bool {
        self.0.manifest.id == other.0.manifest.id
    }

    /// Whether the addon has said something else of itself since `other` was installed.
    pub fn is_news_to(&self, other: &Self) -> bool {
        self.0.manifest != other.0.manifest
    }
}

/// The manifest that something pasted is about: a link to it or to its setup page, with
/// `stremio://` or without any scheme. None for what's no address.
pub fn addon_link(text: &str) -> Option<Url> {
    let text = text.trim();
    let whole = match text.split_once("://") {
        Some(("stremio", rest)) => format!("https://{rest}"),
        Some(("http" | "https", _)) => text.to_owned(),
        Some(_) => return None,
        None if text.contains('.') && !text.contains(char::is_whitespace) => {
            format!("https://{text}")
        }
        None => return None,
    };
    let mut link = Url::parse(&whole).ok()?;
    link.host_str().filter(|host| !host.is_empty())?;
    link.set_fragment(None);
    let path = link.path().trim_end_matches('/').to_owned();
    if !path.ends_with("/manifest.json") {
        let path = path.strip_suffix("/configure").unwrap_or(&path);
        link.set_path(&format!("{path}/manifest.json"));
    }
    Some(link)
}

impl AppModel {
    pub fn plugins(&self) -> Vec<Plugin> {
        self.there().cloned().map(Plugin).collect()
    }

    /// The lists of addons there are, each for all kinds where it can be.
    pub fn plugin_lists(&self) -> Vec<PluginList> {
        plugin_lists(&self.ctx.profile.addons)
    }
}

/// Each once: an addon like AIOStreams passes on the lists of others, under the same names. The
/// first one's are the list's own.
fn plugin_lists(addons: &[Descriptor]) -> Vec<PluginList> {
    let mut lists: Vec<PluginList> = vec![];
    for addon in addons {
        let catalogs = &addon.manifest.addon_catalogs;
        for catalog in catalogs {
            let first = catalogs.iter().filter(|other| other.id == catalog.id);
            let whole = first.clone().find(|other| other.r#type == "all");
            if whole.or(first.clone().next()) != Some(catalog) {
                continue;
            }
            let name = catalog.name.clone().unwrap_or(catalog.id.clone());
            if lists
                .iter()
                .any(|list| list.name.eq_ignore_ascii_case(&name))
            {
                continue;
            }
            lists.push(PluginList {
                name,
                request: ResourceRequest {
                    base: addon.transport_url.clone(),
                    path: ResourcePath::without_extra(
                        "addon_catalog",
                        &catalog.r#type,
                        &catalog.id,
                    ),
                },
            });
        }
    }
    lists
}

/// Asks an addon what it is, now: not what it said the last time.
pub async fn look_at(link: Url) -> Result<Plugin, String> {
    let request = Request::get(link.as_str()).body(());
    let request = request.map_err(|_| "That isn't a web address.".to_owned())?;
    let answer = DesktopEnv::fetch_text(request).await;
    let answer = answer.map_err(|error| said(&error))?;
    let manifest: Manifest = serde_json::from_str(&answer)
        .map_err(|_| "There's no addon at that address.".to_owned())?;
    let official = stremio_core::constants::OFFICIAL_ADDONS.iter();
    let flags = official
        .filter(|addon| addon.transport_url == link)
        .map(|addon| addon.flags.clone())
        .next();
    Ok(Plugin(Descriptor {
        manifest,
        transport_url: link,
        flags: flags.unwrap_or_default(),
    }))
}

impl PluginList {
    pub async fn read(self) -> Result<Vec<Plugin>, String> {
        let answer = DesktopEnv::addon_transport(&self.request.base).resource(&self.request.path);
        match answer.await {
            Ok(ResourceResponse::Addons { addons }) => Ok(addons.into_iter().map(Plugin).collect()),
            Ok(_) => Err("It answered with something else.".to_owned()),
            Err(error) => Err(said(&error)),
        }
    }
}

impl Bridge {
    pub fn install(&self, Plugin(addon): Plugin) {
        self.act(ActionCtx::InstallAddon(addon));
    }

    /// Takes what the addon says of itself now in place of what it said then.
    pub fn renew(&self, Plugin(addon): Plugin) {
        self.act(ActionCtx::UpgradeAddon(addon));
    }

    pub fn uninstall(&self, Plugin(addon): Plugin) {
        self.act(ActionCtx::UninstallAddon(addon));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_manifest_in_what_was_pasted() {
        let link = |text| addon_link(text).map(String::from);
        let there = Some("https://x.example/a%3Db/manifest.json".to_owned());
        for text in [
            "https://x.example/a%3Db/manifest.json",
            "stremio://x.example/a%3Db/manifest.json ",
            "https://x.example/a%3Db/configure",
            "x.example/a%3Db/",
            "https://x.example/a%3Db/manifest.json#top",
        ] {
            assert_eq!(link(text), there, "{text}");
        }
        let local = Some("http://127.0.0.1:7000/manifest.json".to_owned());
        assert_eq!(link("http://127.0.0.1:7000"), local);
        for text in [
            "",
            "stremio://",
            "torrentio",
            "file:///etc/passwd",
            "two words.x",
        ] {
            assert_eq!(link(text), None, "{text}");
        }
    }

    #[test]
    fn a_list_that_two_addons_have_is_there_once() {
        let addon = |link: &str, lists: serde_json::Value| -> Descriptor {
            serde_json::from_value(serde_json::json!({
                "transportUrl": link,
                "manifest": {
                    "id": link, "version": "1.0.0", "name": "A", "types": ["movie"],
                    "resources": [], "addonCatalogs": lists,
                },
            }))
            .unwrap()
        };
        let own = serde_json::json!([
            { "type": "all", "id": "official", "name": "Official" },
            { "type": "movie", "id": "official", "name": "Official" },
            { "type": "all", "id": "community", "name": "Community" },
        ]);
        let passed_on = serde_json::json!([
            { "type": "all", "id": "x1.official", "name": "Official" },
            { "type": "all", "id": "x1.community", "name": "Community" },
            { "type": "all", "id": "more", "name": "More" },
        ]);
        let lists = plugin_lists(&[
            addon("https://one.example/manifest.json", own),
            addon("https://two.example/manifest.json", passed_on),
        ]);
        let there: Vec<_> = lists
            .iter()
            .map(|list| (list.name.as_str(), list.request.base.host_str().unwrap()))
            .collect();
        assert_eq!(
            there,
            [
                ("Official", "one.example"),
                ("Community", "one.example"),
                ("More", "two.example"),
            ]
        );
    }

    #[test]
    fn says_what_an_addon_brings() {
        let plugin = |hints: serde_json::Value| {
            Plugin(
                serde_json::from_value(serde_json::json!({
                    "transportUrl": "https://x.example/key=1/manifest.json",
                    "manifest": {
                        "id": "a", "version": "1.2.0", "name": "A", "types": ["movie"],
                        "resources": ["subtitles", { "name": "stream", "types": ["movie"] }],
                        "catalogs": [{ "id": "top", "type": "movie" }],
                        "behaviorHints": hints,
                    },
                }))
                .unwrap(),
            )
        };
        let plain = plugin(serde_json::json!({}));
        assert_eq!(plain.brings(), ["Catalogs", "Streams", "Subtitles"]);
        assert_eq!((plain.host(), plain.setup()), ("x.example", None));
        let made = plugin(serde_json::json!({ "configurable": true }));
        let page = made.setup().unwrap();
        assert_eq!(page.as_str(), "https://x.example/key=1/configure");
    }
}
