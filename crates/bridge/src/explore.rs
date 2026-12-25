//! Discover: one catalog of one addon, narrowed by what the addon lets it be narrowed by, page
//! after page.

use serde::{Deserialize, Serialize};
use stremio_core::{
    constants::CATALOG_RESOURCE_NAME,
    models::{
        catalog_with_filters::Selected,
        common::{Loadable, ResourceError},
    },
    runtime::msg::{Action, ActionCatalogWithFilters, ActionLoad},
    types::addon::{ExtraValue, ManifestCatalog, ResourcePath, ResourceRequest},
};

use crate::{
    AppModel, Bridge, Field, Title,
    views::{Once, capital, kind_name, title, wrong},
};

/// A catalog, and how it's narrowed. It can hold a password: not for the log.
#[derive(Clone, PartialEq, Eq)]
pub struct Place(pub(crate) ResourceRequest);

impl std::fmt::Debug for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = &self.0.path;
        write!(f, "Place({}/{})", path.r#type, path.id)
    }
}

/// Where a catalog is, fit to be kept: without its addon's address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    addon: String,
    kind: String,
    catalog: String,
}

/// One of several to choose from, and where that leads.
#[derive(Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    /// For a catalog, its addon.
    pub from: String,
    pub chosen: bool,
    pub place: Place,
}

/// A genre, a year, or whatever else an addon narrows a catalog by.
#[derive(Clone, PartialEq, Eq)]
pub struct Filter {
    pub name: String,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Filling {
    /// Nothing is there yet.
    #[default]
    Loading,
    /// There may be `more` after what's there.
    Ready {
        more: bool,
    },
    LoadingMore,
    /// Nothing came, or no more did.
    Failed(String),
}

#[derive(Clone, Default, PartialEq)]
pub struct Explore {
    /// Films, series and so on.
    pub kinds: Vec<Choice>,
    /// Of that kind, in the order of the addons.
    pub catalogs: Vec<Choice>,
    pub filters: Vec<Filter>,
    pub titles: Vec<Title>,
    pub filling: Filling,
}

/// So many pages after one another without anything new, and there's no more to come: some
/// addons answer every page with the first.
const NOTHING_NEW: usize = 3;

impl AppModel {
    pub fn explore(&self) -> Explore {
        let from = &self.discover.selectable;
        let addon = |request: &ResourceRequest| {
            let addons = &self.ctx.profile.addons;
            addons
                .iter()
                .find(|addon| addon.transport_url == request.base)
        };
        let kinds = from.types.iter().map(|kind| Choice {
            name: kind_name(&kind.r#type),
            from: String::new(),
            chosen: kind.selected,
            place: Place(self.same_in(&kind.r#type).unwrap_or(kind.request.clone())),
        });
        let catalogs = from.catalogs.iter().filter(|catalog| !catalog.is_epg_guide);
        let catalogs = catalogs.map(|catalog| Choice {
            name: catalog.catalog.clone(),
            from: addon(&catalog.request).map_or(String::new(), |a| a.manifest.name.clone()),
            chosen: catalog.selected,
            place: Place(catalog.request.clone()),
        });
        let filters = from.extra.iter().map(|extra| {
            let name = capital(&extra.name);
            let choices = extra.options.iter().map(|option| Choice {
                name: option
                    .value
                    .as_deref()
                    .map_or_else(|| format!("Any {}", extra.name.to_lowercase()), capital),
                from: String::new(),
                chosen: option.selected,
                place: Place(option.request.clone()),
            });
            Filter {
                choices: choices.collect(),
                name,
            }
        });
        let (titles, filling) = self.explored();
        Explore {
            kinds: kinds.collect(),
            catalogs: catalogs.collect(),
            filters: filters.collect(),
            titles,
            filling,
        }
    }

    fn explored(&self) -> (Vec<Title>, Filling) {
        let pages = &self.discover.catalog;
        let mut titles = Once::default();
        let (mut had, mut idle) = (0, 0);
        for page in pages
            .iter()
            .filter_map(|page| page.content.as_ref()?.ready())
        {
            titles.extend(page.iter().map(title));
            idle = if titles.kept.len() > had { 0 } else { idle + 1 };
            had = titles.kept.len();
        }
        let titles = titles.kept;
        let filling = match pages.last().map(|page| page.content.as_ref()) {
            // An empty page is the end of it.
            Some(Some(Loadable::Ready(_) | Loadable::Err(ResourceError::EmptyContent))) => {
                Filling::Ready {
                    more: self.discover.selectable.next_page.is_some() && idle < NOTHING_NEW,
                }
            }
            Some(Some(Loadable::Err(error))) => Filling::Failed(wrong(error)),
            _ if titles.is_empty() => Filling::Loading,
            _ => Filling::LoadingMore,
        };
        (titles, filling)
    }

    /// The chosen catalog for another kind, narrowed the same where it can be: from popular
    /// dramas among films to those among series. None where its addon has no such one.
    fn same_in(&self, kind: &str) -> Option<ResourceRequest> {
        let now = &self.discover.selected.as_ref()?.request;
        let addons = &self.ctx.profile.addons;
        let addon = addons.iter().find(|a| a.transport_url == now.base)?;
        let catalogs = addon.manifest.catalogs.iter();
        let other = catalogs
            .filter(|catalog| catalog.r#type == kind)
            .find(|catalog| catalog.id == now.path.id)?;
        let mut there = now.clone();
        there.path.r#type = kind.to_owned();
        there.path.extra = carried(&now.path.extra, other)?;
        Some(there)
    }

    /// Where Board's row `key` goes on.
    pub fn place_of_row(&self, key: &str) -> Option<Place> {
        let pages = self.board.catalogs.iter().find(|pages| {
            pages
                .first()
                .is_some_and(|page| crate::views::row_key(&page.request) == key)
        })?;
        Some(Place(pages.first()?.request.clone()))
    }

    /// Which catalog `place` is in, to find it again another day.
    pub fn spot(&self, Place(request): &Place) -> Option<Spot> {
        let addons = &self.ctx.profile.addons;
        let addon = addons.iter().find(|a| a.transport_url == request.base)?;
        Some(Spot {
            addon: addon.manifest.id.clone(),
            kind: request.path.r#type.clone(),
            catalog: request.path.id.clone(),
        })
    }

    /// The catalog from another day, not narrowed. None once it's gone.
    pub fn place_at(&self, spot: &Spot) -> Option<Place> {
        let addons = self.ctx.profile.addons.iter();
        let mut addons = addons.filter(|addon| addon.manifest.id == spot.addon);
        addons.find_map(|addon| {
            let mut catalogs = addon.manifest.catalogs.iter();
            let catalog = catalogs
                .find(|catalog| catalog.r#type == spot.kind && catalog.id == spot.catalog)?;
            Some(Place(ResourceRequest {
                base: addon.transport_url.clone(),
                path: ResourcePath {
                    resource: CATALOG_RESOURCE_NAME.to_owned(),
                    r#type: spot.kind.clone(),
                    id: spot.catalog.clone(),
                    extra: catalog.default_required_extra()?,
                },
            }))
        })
    }

    /// Whether there's something to show: a catalog was chosen, and its addon is still there.
    pub fn is_exploring(&self) -> bool {
        self.discover.selected.as_ref().is_some_and(|selected| {
            let addons = &self.ctx.profile.addons;
            addons
                .iter()
                .any(|addon| addon.transport_url == selected.request.base)
        })
    }
}

/// What of `extra` a catalog understands, with what it requires. None if that can't be had.
fn carried(extra: &[ExtraValue], catalog: &ManifestCatalog) -> Option<Vec<ExtraValue>> {
    let understood = |value: &&ExtraValue| {
        catalog
            .extra
            .iter()
            .any(|own| own.name == value.name && own.options.contains(&value.value))
    };
    let mut kept: Vec<_> = extra.iter().filter(understood).cloned().collect();
    for required in catalog.default_required_extra()? {
        if kept.iter().all(|value| value.name != required.name) {
            kept.push(required);
        }
    }
    Some(kept)
}

impl Bridge {
    /// Shows a catalog in Discover, from its first page; the first one there is, without one.
    pub fn explore(&self, place: Option<Place>) {
        let place = place.filter(|Place(at)| at.path.resource == CATALOG_RESOURCE_NAME);
        let selected = place.map(|Place(request)| Selected { request });
        self.dispatch(
            Some(Field::Discover),
            Action::Load(ActionLoad::CatalogWithFilters(selected)),
        );
    }

    /// Forgets where it was.
    pub fn leave_discover(&self) {
        self.dispatch(Some(Field::Discover), Action::Unload);
    }

    /// Asks for the page after the last. Nothing while one is on its way, or at the end.
    pub fn explore_further(&self) {
        self.dispatch(
            Some(Field::Discover),
            Action::CatalogWithFilters(ActionCatalogWithFilters::LoadNextPage),
        );
    }

    /// The same again, after it failed.
    pub fn explore_again(&self) {
        let selected = self.read(|model| model.discover.selected.clone());
        self.explore(selected.map(|selected| Place(selected.request)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_genre_is_carried_where_it_is_known() {
        let catalog = |genres: &[&str], required: bool| -> ManifestCatalog {
            serde_json::from_value(serde_json::json!({
                "id": "top", "type": "series",
                "extra": [{ "name": "genre", "options": genres, "isRequired": required }],
            }))
            .unwrap()
        };
        let genre = |value: &str| {
            vec![ExtraValue {
                name: "genre".into(),
                value: value.into(),
            }]
        };
        let to = |catalog: &ManifestCatalog| carried(&genre("Drama"), catalog);
        assert_eq!(
            to(&catalog(&["Crime", "Drama"], false)),
            Some(genre("Drama"))
        );
        assert_eq!(to(&catalog(&["Crime"], false)), Some(vec![]));
        assert_eq!(to(&catalog(&["Crime"], true)), Some(genre("Crime")));
        assert_eq!(to(&catalog(&[], true)), None);
    }
}
