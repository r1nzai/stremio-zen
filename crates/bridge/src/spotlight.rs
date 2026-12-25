//! The spotlight over Board's rows: a few titles from some of its catalogs, with large pictures.
//! Core picks them, and keeps for each profile whether there is one and where it's from.

use stremio_core::{
    models::common::{board_plan, spotlight_items, spotlight_page_answered},
    types::addon::ResourceRequest,
};
use url::Url;

use crate::{
    AppModel, Bridge, Named, Title,
    credits::Links,
    kind_name,
    views::{self, row_key},
};

/// As many catalogs as core takes titles from.
pub const FROM: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub title: Title,
    pub backdrop: Url,
    /// Its name, as a picture.
    pub logo: Option<Url>,
    pub runtime: Option<String>,
    pub genres: Vec<Named>,
    /// On YouTube.
    pub trailer: Option<Url>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Highlights {
    #[default]
    Off,
    /// The first addon hasn't answered yet.
    Waiting,
    /// None if no addon has any with a large picture.
    Ready(Vec<Highlight>),
}

/// A catalog that the spotlight can be from.
#[derive(Clone, PartialEq)]
pub struct Source {
    /// It has the addon's address in it: neither for the log nor for a control's id.
    key: String,
    request: ResourceRequest,
    pub name: String,
    pub addon: String,
}

impl AppModel {
    pub fn has_spotlight(&self) -> bool {
        self.ctx.profile.settings.board_spotlight.enabled
    }

    /// Whether the catalogs it's from have their row too.
    pub fn repeats_spotlight(&self) -> bool {
        self.ctx.profile.settings.board_spotlight.show_catalog_rows
    }

    pub fn highlights(&self) -> Highlights {
        let pages = &self.board.spotlight;
        if !self.has_spotlight() {
            return Highlights::Off;
        }
        if pages
            .first()
            .is_some_and(|page| !spotlight_page_answered(page))
        {
            return Highlights::Waiting;
        }
        let addons = &self.ctx.profile.addons;
        let items = spotlight_items(pages.iter()).into_iter();
        let items = items.filter_map(|(_, item)| {
            Some(Highlight {
                title: views::title(item),
                backdrop: item.background.clone()?,
                logo: item.logo.clone(),
                runtime: item.runtime.clone().filter(|text| !text.is_empty()),
                genres: Links::read(&item.links, addons).genres,
                trailer: item.trailer_streams.iter().find_map(views::trailer),
            })
        });
        Highlights::Ready(items.collect())
    }

    /// Board's catalogs, and the places among them of those that were chosen for the spotlight.
    /// None are while core takes the first with films and the first with series.
    pub fn spotlight_sources(&self) -> (Vec<Source>, Vec<usize>) {
        let plan = board_plan(&self.ctx.profile, &self.ctx.content_settings);
        let all: Vec<_> = plan
            .into_iter()
            .map(|(addon, catalog, request)| {
                let name = catalog.name.clone().unwrap_or_else(|| catalog.id.clone());
                Source {
                    key: row_key(&request),
                    name: format!("{name} · {}", kind_name(&catalog.r#type)),
                    addon: addon.manifest.name.clone(),
                    request,
                }
            })
            .collect();
        let chosen = self.ctx.profile.settings.board_spotlight.catalogs.iter();
        let place = |request| all.iter().position(|source| source.key == row_key(request));
        let chosen = chosen.filter_map(place).take(FROM).collect();
        (all, chosen)
    }
}

impl Bridge {
    pub fn show_spotlight(&self, show: bool) {
        self.change_settings(|settings| settings.board_spotlight.enabled = show);
    }

    pub fn repeat_spotlight(&self, repeat: bool) {
        self.change_settings(|settings| settings.board_spotlight.show_catalog_rows = repeat);
    }

    pub fn take_spotlight_from(&self, sources: &[&Source]) {
        let catalogs = sources.iter().map(|source| source.request.clone());
        let catalogs = catalogs.collect();
        self.change_settings(|settings| settings.board_spotlight.catalogs = catalogs);
    }
}
