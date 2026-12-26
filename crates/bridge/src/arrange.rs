//! The order of Board's rows and of what's searched, and which of them are left out. The account
//! keeps it, for all its apps, if it has Stremio premium: core changes nothing otherwise.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

use stremio_core::{
    runtime::msg::ActionCtx,
    types::{
        addon::{Descriptor, ManifestCatalog},
        content_settings::{ContentSettings, ContentSettingsGroup, ContentSettingsKey},
    },
};

use crate::{AppModel, Bridge, DesktopEnv, kind_name};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    Board,
    Search,
}

impl From<Rows> for ContentSettingsGroup {
    fn from(rows: Rows) -> Self {
        match rows {
            Rows::Board => Self::Board,
            Rows::Search => Self::Search,
        }
    }
}

/// One catalog of an addon, where it's shown.
#[derive(Clone, PartialEq, Eq)]
pub struct Arranged {
    /// It has the addon's address in it, which can hold a password: not for the log.
    key: ContentSettingsKey,
    /// Its place among all that core knows, those of addons that have gone too.
    place: usize,
    entry: Entry,
    pub hidden: bool,
}

/// A catalog as a list names it.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub name: String,
    pub addon: String,
    /// The catalog's id. With the addon's address it's one catalog's alone.
    id: String,
    host: Option<String>,
}

impl Entry {
    pub fn new(name: String, addon: &Descriptor, catalog: &ManifestCatalog) -> Self {
        Self {
            name: format!("{name} · {}", kind_name(&catalog.r#type)),
            addon: addon.manifest.name.clone(),
            id: catalog.id.clone(),
            host: addon.transport_url.host_str().map(str::to_owned),
        }
    }
}

/// What an addon calls one of its catalogs, as words. AIOStreams puts what it has of other addons
/// behind a number of theirs: that part is nothing to read.
fn words(id: &str) -> String {
    let id = id.split_once('.').map_or(id, |(_, id)| id);
    let words: Vec<_> = id.split(['.', '_', '-', '/', ':', ' ']).collect();
    words.join(" ").trim().to_lowercase()
}

/// The addon of each, with something more where several read the same: what their addon calls
/// them itself, or where it is. As they are if that's the same for all of them.
pub(crate) fn tell_apart(all: &[Entry]) -> Vec<String> {
    let differ = |same: &[&Entry], how: &dyn Fn(&Entry) -> Option<String>| {
        let ways: Vec<_> = same.iter().filter_map(|one| how(one)).collect();
        let different: HashSet<_> = ways.iter().collect();
        ways.len() == same.len() && different.len() > 1
    };
    let by_words = |one: &Entry| Some(words(&one.id)).filter(|words| !words.is_empty());
    let by_host = |one: &Entry| one.host.clone();
    all.iter()
        .map(|entry| {
            let same = all.iter();
            let same = same.filter(|one| one.name == entry.name && one.addon == entry.addon);
            let same: Vec<_> = same.collect();
            let more = match same.len() {
                1 => None,
                _ if differ(&same, &by_words) => by_words(entry),
                _ if differ(&same, &by_host) => by_host(entry),
                _ => None,
            };
            match more {
                Some(more) => format!("{} · {more}", entry.addon),
                None => entry.addon.clone(),
            }
        })
        .collect()
}

impl Arranged {
    pub fn name(&self) -> &str {
        &self.entry.name
    }

    pub fn addon(&self) -> &str {
        &self.entry.addon
    }

    /// The same for the same row, and nothing of its address to be read in it.
    pub fn id(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.key.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }
}

impl AppModel {
    pub fn can_arrange(&self) -> bool {
        let profile = &self.ctx.profile;
        profile.has_feature::<DesktopEnv>(|features| features.catalog_weights)
    }

    /// In the order they have.
    pub fn arranged(&self, rows: Rows) -> Vec<Arranged> {
        let group = ContentSettingsGroup::from(rows);
        let all = self.ctx.content_settings.items.iter();
        let mut all: Vec<(&ContentSettingsKey, &ContentSettings)> =
            all.filter(|(_, item)| item.group == group).collect();
        all.sort_by_key(|(_, item)| item.position);
        let mut all: Vec<_> = all
            .into_iter()
            .enumerate()
            .filter_map(|(place, (key, item))| {
                let mut addons = self.there();
                let addon = addons.find(|addon| addon.transport_url == key.transport_url)?;
                let (kind, id) = (key.r#type.as_ref()?, key.id.as_ref()?);
                let mut catalogs = addon.manifest.catalogs.iter();
                let catalog = catalogs.find(|own| own.r#type == *kind && own.id == *id)?;
                let own = || catalog.name.clone().unwrap_or_else(|| id.clone());
                let name = item.title.clone().unwrap_or_else(own);
                Some(Arranged {
                    key: key.clone(),
                    place,
                    entry: Entry::new(name, addon, catalog),
                    hidden: item.hidden,
                })
            })
            .collect();
        let entries: Vec<_> = all.iter().map(|row| row.entry.clone()).collect();
        for (row, addon) in all.iter_mut().zip(tell_apart(&entries)) {
            row.entry.addon = addon;
        }
        all
    }
}

impl Bridge {
    /// Puts `row` where `other` is now.
    pub fn put_row(&self, row: &Arranged, other: &Arranged) {
        self.act(ActionCtx::UpdateContentPosition {
            key: row.key.clone(),
            position: other.place,
        });
    }

    pub fn show_row(&self, row: &Arranged, show: bool) {
        self.act(ActionCtx::UpdateContentVisibility {
            key: row.key.clone(),
            state: show,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_that_read_the_same_say_what_else_they_are() {
        let entry = |name: &str, id: &str, host: &str| Entry {
            name: name.into(),
            addon: "Streams".into(),
            id: id.into(),
            host: Some(host.into()),
        };
        let all = [
            entry("Popular · Films", "a1b.top", "one"),
            entry("Popular · Films", "c2d.tmdb.top", "one"),
            entry("Year · Films", "c2d.tmdb.year", "one"),
            entry("New · Films", "new", "one"),
            entry("New · Films", "new", "two"),
            entry("Best · Films", "a1b.best", "one"),
            entry("Best · Films", "c2d.best", "one"),
        ];
        let expected = [
            "Streams · top",
            "Streams · tmdb top",
            "Streams",
            "Streams · one",
            "Streams · two",
            "Streams",
            "Streams",
        ];
        assert_eq!(tell_apart(&all), expected);
    }
}
