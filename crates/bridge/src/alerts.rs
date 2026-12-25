//! New episodes of what's in the library, for telling of them while no window shows them.

use std::collections::BTreeSet;

use stremio_core::{
    runtime::msg::ActionCtx,
    types::{notifications::NotificationItem, resource::SeriesInfo},
};

use crate::{AppModel, Bridge, Lead};

/// Whoever is here has seen, or was told, that these are out: episodes' ids.
const TOLD: &str = "stremio_zen_told";

/// A series with episodes that came out.
#[derive(Clone, Debug, PartialEq)]
pub struct Fresh {
    pub name: String,
    /// `S2 E3`, or None if there are more or it isn't known.
    pub episode: Option<String>,
    pub count: usize,
    pub to: Lead,
}

impl AppModel {
    fn fresh(&self, told: &BTreeSet<String>) -> Vec<Fresh> {
        let ctx = &self.ctx;
        let mut all: Vec<_> = ctx
            .notifications
            .items
            .iter()
            .filter_map(|(id, new)| {
                let new = new.values().filter(|one| !told.contains(&one.video_id));
                let new: Vec<_> = new.collect();
                let item = ctx.library.items.get(id)?;
                let latest = new.iter().map(|one| one.video_released).max()?;
                let episode = match new[..] {
                    [one] => self.number(one).map(|info| {
                        let SeriesInfo { season, episode } = info;
                        format!("S{season} E{episode}")
                    }),
                    _ => None,
                };
                let fresh = Fresh {
                    name: item.name.clone(),
                    episode,
                    count: new.len(),
                    to: Lead::Title(item.r#type.clone(), id.clone()),
                };
                Some((latest, fresh))
            })
            .collect();
        all.sort_by(|(one, a), (other, b)| other.cmp(one).then_with(|| a.name.cmp(&b.name)));
        all.into_iter().map(|(_, fresh)| fresh).collect()
    }

    fn number(&self, one: &NotificationItem) -> Option<SeriesInfo> {
        let answers = self.ctx.notification_catalogs.iter();
        let items = answers.filter_map(|answer| answer.content.as_ref()?.ready());
        let item = items
            .flatten()
            .find(|item| item.preview.id == one.meta_id)?;
        let video = item.videos.iter().find(|video| video.id == one.video_id)?;
        video.series_info.clone()
    }

    fn out_now(&self) -> BTreeSet<String> {
        let new = self.ctx.notifications.items.values();
        new.flat_map(|new| new.keys().cloned()).collect()
    }
}

impl Bridge {
    /// Asks what's out. Core itself asks the addons no more than every six hours.
    pub fn look_for_episodes(&self) {
        self.act(ActionCtx::PullNotifications);
    }

    /// What has come out since the last time this was asked, the latest first.
    pub fn fresh_episodes(&self) -> Vec<Fresh> {
        let told = self.stored(&self.own_name(TOLD)).unwrap_or_default();
        let fresh = self.read(|model| model.fresh(&told));
        self.told_of_episodes();
        fresh
    }

    /// What's out by now is no news any more: a window has shown it.
    pub fn told_of_episodes(&self) {
        let name = self.own_name(TOLD);
        let now = self.read(AppModel::out_now);
        if self.stored::<BTreeSet<String>>(&name).as_ref() != Some(&now) {
            self.store(&name, Some(&now));
        }
    }
}
