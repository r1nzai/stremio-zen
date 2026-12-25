//! When the episodes of the series in the library come out: from Cinemeta, or whichever addon has
//! that catalog. Core asks for up to 100 of them, the ones changed last first.

use std::collections::HashSet;

use chrono::{DateTime, Local, NaiveDate, NaiveTime, TimeZone, Utc};
use stremio_core::{
    models::common::Loadable,
    runtime::msg::{Action, ActionLoad},
    types::resource::{MetaItem, Video},
};
use url::Url;

use crate::{AppModel, Bridge, Field, Title, views};

/// An episode on its day.
#[derive(Clone, Debug, PartialEq)]
pub struct Coming {
    pub title: Title,
    /// What the stream addons know it by.
    pub video: String,
    pub name: String,
    pub season: u32,
    pub number: u32,
    pub still: Option<Url>,
    pub day: NaiveDate,
    /// The time of day here, where one is known.
    pub time: Option<NaiveTime>,
    pub out: bool,
    pub watched: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calendar {
    /// By day, and in a day by time and title.
    pub coming: Vec<Coming>,
    pub loading: bool,
    /// Why there's nothing, if that isn't because nothing comes.
    pub trouble: Option<String>,
}

/// The day of a release where the user is. A release at midnight sharp, in UTC, is a day without
/// a time, and stays that day everywhere.
fn day<Z: TimeZone>(released: DateTime<Utc>, zone: &Z) -> (NaiveDate, Option<NaiveTime>) {
    if released.time() == NaiveTime::MIN {
        return (released.date_naive(), None);
    }
    let here = released.with_timezone(zone).naive_local();
    (here.date(), Some(here.time()))
}

impl AppModel {
    /// What comes out from the first day to the last, both among them.
    pub fn coming(&self, first: NaiveDate, last: NaiveDate) -> Calendar {
        let now = Utc::now();
        let answers = self.calendar.meta_items.iter();
        let answers: Vec<_> = answers
            .filter_map(|answer| answer.content.as_ref())
            .collect();
        let mut had = HashSet::new();
        let mut coming = vec![];
        for item in answers.iter().filter_map(|answer| answer.ready()).flatten() {
            let mut watched = None;
            for video in &item.videos {
                let Some(found) = coming_out(item, video, first, last, now) else {
                    continue;
                };
                // Two addons may have the same.
                if !had.insert(found.video.clone()) {
                    continue;
                }
                let watched = watched.get_or_insert_with(|| {
                    let kept = self.ctx.library.items.get(&item.preview.id)?;
                    Some(kept.state.watched_bitfield(&item.videos))
                });
                coming.push(Coming {
                    watched: watched
                        .as_ref()
                        .is_some_and(|watched| watched.get_video(&found.video)),
                    ..found
                });
            }
        }
        coming.sort_by(|a, b| {
            let key = |one: &Coming| (one.day, one.time);
            key(a)
                .cmp(&key(b))
                .then_with(|| a.title.name.cmp(&b.title.name))
                .then_with(|| (a.season, a.number).cmp(&(b.season, b.number)))
        });
        let loading = answers
            .iter()
            .any(|answer| matches!(answer, Loadable::Loading));
        let failed = answers.iter().find_map(|answer| answer.err());
        let trouble = if !coming.is_empty() || loading {
            None
        } else if self.calendar.meta_items.is_empty() && self.has_series() {
            Some(
                "None of your addons knows when episodes come out. Stremio's own Cinemeta does."
                    .into(),
            )
        } else {
            failed.map(views::wrong)
        };
        Calendar {
            coming,
            loading,
            trouble,
        }
    }

    /// Whether there's a series in the library.
    pub fn has_series(&self) -> bool {
        let mut items = self.ctx.library.items.values();
        items.any(|item| item.r#type == "series" && !item.removed && !item.temp)
    }
}

fn coming_out(
    item: &MetaItem,
    video: &Video,
    first: NaiveDate,
    last: NaiveDate,
    now: DateTime<Utc>,
) -> Option<Coming> {
    let released = video.released?;
    let info = video.series_info.as_ref()?;
    let (day, time) = day(released, &Local);
    (first..=last).contains(&day).then(|| Coming {
        title: views::title(&item.preview),
        video: video.id.clone(),
        name: video.title.clone(),
        season: info.season,
        number: info.episode,
        still: video
            .thumbnail
            .as_deref()
            .and_then(|link| link.parse().ok()),
        day,
        time,
        out: released <= now,
        watched: false,
    })
}

impl AppModel {
    /// The same calendar for another app, which Stremio keeps up for the account.
    pub fn calendar_link(&self) -> Option<Url> {
        let auth = self.ctx.profile.auth.as_ref()?;
        let page = format!("https://www.strem.io/calendar/{}.ics", auth.user.id.0);
        Url::parse(&page).ok()
    }
}

impl Bridge {
    /// Asks for the calendar. Core keeps it up with the library from then on.
    pub fn open_calendar(&self) {
        self.dispatch(
            Some(Field::Calendar),
            Action::Load(ActionLoad::Calendar(None)),
        );
    }
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    #[test]
    fn a_day_without_a_time_is_that_day_everywhere() {
        let at = |text: &str| text.parse::<DateTime<Utc>>().unwrap();
        let date = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let (west, east) = (
            FixedOffset::west_opt(8 * 3600).unwrap(),
            FixedOffset::east_opt(19800).unwrap(),
        );
        let midnight = at("2026-12-24T00:00:00Z");
        assert_eq!(day(midnight, &west), (date(24), None));
        assert_eq!(day(midnight, &east), (date(24), None));
        let evening = at("2026-12-24T20:30:00Z");
        assert_eq!(
            day(evening, &east),
            (date(25), NaiveTime::from_hms_opt(2, 0, 0))
        );
        assert_eq!(
            day(evening, &west),
            (date(24), NaiveTime::from_hms_opt(12, 30, 0))
        );
    }
}
