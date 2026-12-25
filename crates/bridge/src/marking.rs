//! Marking episodes as watched or not: one, a season, or all of a series.
//!
//! Core has an action for a season, but it takes the episodes that aren't out yet too, and it only
//! knows the series whose page is open. So the record is changed here, with core's own means, and
//! handed to core whole: it writes it, sends it to the account and tells the addons, once.

use std::{
    marker::PhantomData,
    sync::{Arc, Mutex},
};

use chrono::{DateTime, Utc};
use stremio_core::{
    constants::META_RESOURCE_NAME,
    models::{
        common::{Loadable, addon_events_effects, videos_watched_event_paths},
        ctx::Ctx,
    },
    runtime::{
        Effects, Env, UpdateWithCtx,
        msg::{Action, ActionCtx, Internal, Msg},
    },
    types::{
        addon::{ResourcePath, ResourceResponse},
        library::LibraryItem,
        resource::{MetaItem, Video},
    },
};
use url::Url;

use crate::{Bridge, DesktopEnv, Field, Title, marks::all_seen};

/// Which episodes are meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Season(u32),
    Episode(String),
}

impl Scope {
    /// Whether an episode is one of them. What isn't out yet can't have been watched, and the
    /// specials aren't what's meant by having seen a series; taking marks off goes for everything.
    fn takes(&self, id: &str, season: u32, is_out: bool, watched: bool) -> bool {
        match self {
            Self::All => !watched || is_out && season != 0,
            Self::Season(which) => season == *which && (is_out || !watched),
            Self::Episode(which) => id == which,
        }
    }

    /// The same, of one on a page.
    pub fn takes_episode(&self, episode: &crate::Episode, watched: bool) -> bool {
        let is_out = episode
            .released
            .is_none_or(|released| released <= Utc::now());
        self.takes(&episode.id, episode.season, is_out, watched)
    }
}

/// A series with its episodes, as an addon described it.
#[derive(Clone)]
pub struct Show(Arc<MetaItem>);

impl Show {
    /// The ids of the episodes that marking `scope` is about, whether they're so already or not.
    pub fn videos(&self, scope: &Scope, watched: bool) -> Vec<String> {
        let now = Utc::now();
        let meant = self.0.videos.iter().filter(|video| {
            let is_out = video.released.is_none_or(|released| released <= now);
            scope.takes(&video.id, season(video), is_out, watched)
        });
        meant.map(|video| video.id.clone()).collect()
    }
}

fn season(video: &Video) -> u32 {
    video.series_info.as_ref().map_or(0, |info| info.season)
}

/// Hands a changed record to core, which only listens to actions of its own.
#[derive(Clone, Default)]
pub struct Marking(Arc<Mutex<Option<Changed>>>);

struct Changed {
    item: LibraryItem,
    /// What addons that keep a history are told.
    paths: Vec<ResourcePath>,
}

impl UpdateWithCtx<DesktopEnv> for Marking {
    fn update(&mut self, msg: &Msg, ctx: &Ctx) -> Effects {
        // Sent to this one alone, by `Bridge::hand_over`.
        if !matches!(msg, Msg::Action(Action::Unload)) {
            return Effects::none().unchanged();
        }
        let Some(changed) = self.0.lock().expect("marking").take() else {
            return Effects::none().unchanged();
        };
        let told = addon_events_effects::<DesktopEnv>(&ctx.profile.addons, changed.paths);
        Effects::msg(Msg::Internal(Internal::UpdateLibraryItem(changed.item)))
            .unchanged()
            .join(told)
    }
}

/// Changes `item`, and gives the episodes that weren't so before.
fn mark<'a>(
    item: &mut LibraryItem,
    show: &'a MetaItem,
    scope: &Scope,
    watched: bool,
    now: DateTime<Utc>,
) -> (Vec<&'a Video>, Vec<ResourcePath>) {
    let was = item.state.watched_bitfield(&show.videos);
    let changed: Vec<&Video> = show
        .videos
        .iter()
        .filter(|video| was.get_video(&video.id) != watched)
        .filter(|video| {
            let is_out = video.released.is_none_or(|released| released <= now);
            scope.takes(&video.id, season(video), is_out, watched)
        })
        .collect();
    let paths = videos_watched_event_paths(item, &was, &changed, watched);
    let is = item.mark_videos_as_watched::<DesktopEnv>(&was, changed.clone(), watched);
    let at = item.state.video_id.clone();
    let at = changed.iter().find(|video| at.as_ref() == Some(&video.id));
    if watched {
        // On to the first that's left, if it stood at one of these.
        if let Some(at) = at {
            item.reconcile_series_resume_after_watched_change(season(at), &is, show, &now);
        }
        if *scope == Scope::All {
            item.state.times_watched = item.state.times_watched.saturating_add(1);
            item.state.time_offset = 0;
        }
    } else if *scope == Scope::All {
        // As if it had never been begun.
        item.state.times_watched = 0;
        item.state.time_offset = 0;
        item.state.video_id = None;
    }
    (changed, paths)
}

impl Bridge {
    /// A series with its episodes: the one that's open, or asked of the addons that would describe
    /// it, the first that does. Await it in [`Bridge::tokio`].
    pub fn show(
        &self,
        title: &Title,
    ) -> impl Future<Output = Result<Show, String>> + Send + 'static {
        let path = ResourcePath::without_extra(META_RESOURCE_NAME, &title.kind, title.key());
        let (open, addons) = self.read(|model| {
            let mut answers = model.meta_details.meta_items.iter();
            let open = answers.find_map(|answer| match &answer.content {
                Some(Loadable::Ready(item)) if answer.request.path.id == path.id => {
                    Some(Show(Arc::new(item.clone())))
                }
                _ => None,
            });
            let addons: Vec<Url> = model
                .there()
                .filter(|addon| addon.manifest.is_resource_supported(&path))
                .map(|addon| addon.transport_url.clone())
                .collect();
            (open, addons)
        });
        async move {
            if let Some(open) = open {
                return Ok(open);
            }
            for addon in addons {
                let answer = DesktopEnv::addon_transport(&addon).resource(&path);
                if let Ok(ResourceResponse::Meta { meta }) = answer.await {
                    return Ok(Show(Arc::new(meta)));
                }
            }
            Err("None of your addons says which episodes it has.".into())
        }
    }

    /// The series that's playing.
    pub(crate) fn show_playing(&self) -> Option<Show> {
        self.read(|model| {
            let item = model.player.meta_item.as_ref()?.content.as_ref()?.ready()?;
            Some(Show(Arc::new(item.clone())))
        })
    }

    /// Marks those of `show`'s episodes that aren't so yet, and gives their ids.
    pub fn mark(&self, title: &Title, show: &Show, scope: &Scope, watched: bool) -> Vec<String> {
        let kept = self.read(|model| {
            let kept = model.kept(title);
            kept.map(|item| LibraryItem::from((&show.0.preview, item)))
        });
        let mut item =
            kept.unwrap_or_else(|| LibraryItem::from((&show.0.preview, PhantomData::<DesktopEnv>)));
        let now = Utc::now();
        let (changed, paths) = mark(&mut item, &show.0, scope, watched, now);
        let ids: Vec<String> = changed.into_iter().map(|video| video.id.clone()).collect();
        let id = item.id.clone();
        let field = item.state.watched_bitfield(&show.0.videos);
        let all = all_seen(&show.0, &field).unwrap_or(false);
        self.keep_finished(&item, all);
        self.hand_over(Changed { item, paths });
        if all {
            // The news of its new episodes is no news any more.
            self.act(ActionCtx::DismissNotificationItem(id));
        }
        ids
    }

    fn hand_over(&self, changed: Changed) {
        let marking = self.read(|model| model.marking.clone());
        *marking.0.lock().expect("marking") = Some(changed);
        self.dispatch(Some(Field::Marking), Action::Unload);
    }
}
