//! The order of Board's rows and of what's searched, and which of them are left out. The account
//! keeps it, for all its apps, if it has Stremio premium: core changes nothing otherwise.

use std::hash::{DefaultHasher, Hash, Hasher};

use stremio_core::{
    runtime::msg::ActionCtx,
    types::content_settings::{ContentSettings, ContentSettingsGroup, ContentSettingsKey},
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
    pub name: String,
    pub addon: String,
    pub hidden: bool,
}

impl Arranged {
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
        all.into_iter()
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
                    name: format!("{name} · {}", kind_name(kind)),
                    addon: addon.manifest.name.clone(),
                    hidden: item.hidden,
                })
            })
            .collect()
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
