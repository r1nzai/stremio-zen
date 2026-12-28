//! What the account says it thinks of a title: Stremio's own like and love, which the official
//! apps have on a title's page too.

use stremio_core::{
    models::common::Loadable,
    runtime::msg::{Action, ActionMetaDetails},
    types::rating::Rating,
};

use crate::{AppModel, Bridge, Field};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opinion {
    #[default]
    None,
    Liked,
    Loved,
}

impl AppModel {
    /// Whether Stremio was asked for it and hasn't said.
    pub fn is_asked_for_opinion(&self) -> bool {
        matches!(self.meta_details.rating_info, Some(Loadable::Loading))
    }

    /// Of the title that's open. None while Stremio hasn't said, or takes none for it.
    pub fn opinion(&self) -> Option<Opinion> {
        let Some(Loadable::Ready(info)) = &self.meta_details.rating_info else {
            return None;
        };
        // An answer that comes late is another title's.
        let open = self.meta_details.selected.as_ref()?;
        (info.meta_id == open.meta_path.id).then_some(match info.status {
            Some(Rating::Liked) => Opinion::Liked,
            Some(Rating::Loved) => Opinion::Loved,
            Some(Rating::Watched) | None => Opinion::None,
        })
    }
}

impl Bridge {
    /// Tells Stremio what's thought of the title that's open.
    pub fn set_opinion(&self, opinion: Opinion) {
        let rating = match opinion {
            Opinion::None => None,
            Opinion::Liked => Some(Rating::Liked),
            Opinion::Loved => Some(Rating::Loved),
        };
        self.dispatch(
            Some(Field::MetaDetails),
            Action::MetaDetails(ActionMetaDetails::Rate(rating)),
        );
    }
}
