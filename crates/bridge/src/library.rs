//! What the account keeps of a title: whether it's in the library, watched, or left halfway.
//! These go to the user's Stremio account and from there to their other devices.

use stremio_core::{
    models::{catalogs_with_extra::CatalogsWithExtra, common::Loadable},
    runtime::msg::{Action, ActionCtx, ActionMetaDetails},
    types::{library::LibraryItem, resource::MetaItemPreview},
};

use crate::{
    AppModel, Bridge, Field, Title,
    watching::{Left, left},
};

/// How a title stands in the account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub in_library: bool,
    pub watched: bool,
    /// It's in Continue Watching.
    pub resuming: bool,
}

impl AppModel {
    /// How many titles are in it.
    pub fn library_size(&self) -> usize {
        let items = self.ctx.library.items.values();
        items.filter(|item| !item.removed && !item.temp).count()
    }

    pub fn standing(&self, title: &Title) -> Standing {
        let Some(item) = self.kept(title) else {
            return Standing::default();
        };
        Standing {
            in_library: !item.removed && !item.temp,
            watched: item.watched(),
            resuming: self
                .continue_watching
                .items
                .iter()
                .any(|resuming| resuming.library_item.id == item.id),
        }
    }

    /// Where it was left, or what's next: nothing for a title nobody has begun.
    pub fn left(&self, title: &Title) -> Option<Left> {
        self.kept(title)
            .filter(|item| item.state.last_watched.is_some() || item.state.time_offset > 0)
            .map(left)
    }

    /// The account's own record of it, under the id it's opened with or the addon's own.
    pub(crate) fn kept(&self, title: &Title) -> Option<&LibraryItem> {
        let items = &self.ctx.library.items;
        let item = items.get(title.key()).or_else(|| items.get(&title.id))?;
        Some(self.live(item))
    }

    /// The title as its addon described it, which is what core wants to keep.
    fn preview(&self, title: &Title) -> Option<MetaItemPreview> {
        let same = |preview: &&MetaItemPreview| preview.id == title.id;
        let in_rows = |rows: &'_ CatalogsWithExtra| {
            rows.catalogs
                .iter()
                .flatten()
                .filter_map(|page| match &page.content {
                    Some(Loadable::Ready(titles)) => titles.iter().find(same).cloned(),
                    _ => None,
                })
                .next()
        };
        let opened = || {
            let answers = self.meta_details.meta_items.iter();
            answers
                .filter_map(|answer| match &answer.content {
                    Some(Loadable::Ready(item)) => Some(&item.preview),
                    _ => None,
                })
                .find(same)
                .cloned()
        };
        let explored = || {
            let pages = self.discover.catalog.iter();
            pages
                .filter_map(|page| page.content.as_ref()?.ready())
                .find_map(|titles| titles.iter().find(same).cloned())
        };
        in_rows(&self.board)
            .or_else(|| in_rows(&self.search))
            .or_else(explored)
            .or_else(opened)
            .or_else(|| described(title))
    }
}

/// From what we know of it, for a title whose row has gone.
fn described(title: &Title) -> Option<MetaItemPreview> {
    serde_json::from_value(serde_json::json!({
        "id": title.id, "type": title.kind, "name": title.name, "poster": title.poster,
    }))
    .ok()
}

impl Bridge {
    /// Takes it out of Continue Watching, as the official apps do: it's as if it hadn't been
    /// begun, and its news of new episodes is read. It stays in the library, no addon is told,
    /// and playing it again brings it back.
    pub fn stop_resuming(&self, title: &Title) {
        if let Some(id) = self.kept_id(title) {
            self.act(ActionCtx::RewindLibraryItem(id.clone()));
            self.act(ActionCtx::DismissNotificationItem(id));
        }
    }

    /// Adds it or takes it out. Addons that keep a library, such as Trakt's, are told.
    pub fn set_in_library(&self, title: &Title, keep: bool) {
        if keep {
            if let Some(preview) = self.read(|model| model.preview(title)) {
                self.act(ActionCtx::AddToLibrary(preview));
            }
        } else if let Some(id) = self.kept_id(title) {
            self.act(ActionCtx::RemoveFromLibrary(id));
        }
    }

    /// Addons that keep a history, such as Trakt's, are told.
    pub fn set_watched(&self, title: &Title, watched: bool) {
        if let Some(id) = self.kept_id(title) {
            self.act(ActionCtx::LibraryItemMarkAsWatched {
                id,
                is_watched: watched,
            });
        } else if let Some(preview) = self.read(|model| model.preview(title)) {
            self.act(ActionCtx::MetaItemMarkAsWatched {
                meta_item: preview,
                is_watched: watched,
            });
        }
    }

    /// One episode of the title that was opened last.
    pub fn set_episode_watched(&self, episode: &str, watched: bool) {
        let video = self.read(|model| {
            let answers = model.meta_details.meta_items.iter();
            answers
                .filter_map(|answer| match &answer.content {
                    Some(Loadable::Ready(item)) => Some(&item.videos),
                    _ => None,
                })
                .flatten()
                .find(|video| video.id == episode)
                .cloned()
        });
        if let Some(video) = video {
            self.dispatch(
                Some(Field::MetaDetails),
                Action::MetaDetails(ActionMetaDetails::MarkVideoAsWatched(video, watched)),
            );
        }
    }

    fn kept_id(&self, title: &Title) -> Option<String> {
        self.read(|model| model.kept(title).map(|item| item.id.clone()))
    }
}
