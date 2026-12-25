//! The parts of core this app uses. Not among them: the streaming server (there is none), casting,
//! downloads, live TV and profiles.

use stremio_core::{
    Model,
    models::{
        calendar::Calendar, catalog_with_filters::CatalogWithFilters,
        catalogs_with_extra::CatalogsWithExtra, continue_watching_preview::ContinueWatchingPreview,
        ctx::Ctx, installed_addons_with_filters::InstalledAddonsWithFilters,
        meta_details::MetaDetails, player::Player,
    },
    runtime::Effects,
    types::resource::MetaItemPreview,
};

use crate::{DesktopEnv, marking::Marking};

#[derive(Model, Clone)]
#[model(DesktopEnv)]
pub struct AppModel {
    pub ctx: Ctx,
    pub continue_watching: ContinueWatchingPreview,
    pub board: CatalogsWithExtra,
    pub search: CatalogsWithExtra,
    pub discover: CatalogWithFilters<MetaItemPreview>,
    pub calendar: Calendar,
    pub meta_details: MetaDetails,
    pub player: Player,
    pub installed_addons: InstalledAddonsWithFilters,
    pub marking: Marking,
}

impl AppModel {
    pub fn new(ctx: Ctx) -> (Self, Effects) {
        let (continue_watching, one) =
            ContinueWatchingPreview::new(&ctx.library, &ctx.notifications);
        let (discover, two) = CatalogWithFilters::new(&ctx.profile);
        let (installed_addons, three) = InstalledAddonsWithFilters::new(&ctx.profile);
        let model = Self {
            ctx,
            continue_watching,
            board: Default::default(),
            search: Default::default(),
            discover,
            calendar: Default::default(),
            meta_details: Default::default(),
            player: Default::default(),
            installed_addons,
            marking: Default::default(),
        };
        (model, one.join(two).join(three))
    }
}
