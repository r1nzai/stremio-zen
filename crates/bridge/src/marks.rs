//! What a poster says of a title: watched, begun, in the library.
//!
//! Of a film core knows it all. Of a series it knows which episodes were watched, by their place
//! in a list it doesn't keep, so by itself it can't say whether that's all of them; the official
//! app ticks a series after one episode. Here it's ticked when nothing is left to watch: as seen
//! on its page the last time, or by where core stopped, since it goes on to the next episode as
//! long as there's one.

use stremio_core::types::{library::LibraryItem, resource::MetaItem};
use stremio_watched_bitfield::{BitField8, WatchedBitField, WatchedField};

use crate::{AppModel, Bridge, Title, choices::Finished};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    pub in_library: bool,
    pub seen: Seen,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Seen {
    #[default]
    Not,
    /// Some of it.
    Begun {
        /// The episode it's at, where that's known.
        episode: Option<String>,
        /// How far into the film or that episode, 0 to 1.
        done: f32,
    },
    /// All there was, and so many episodes have come since.
    New(usize),
    /// All of it.
    All,
}

impl AppModel {
    /// How a title is marked. `stopped` as if it had been taken out of Continue Watching.
    fn marks(&self, title: &Title, stopped: bool, finished: impl Fn(&str) -> Finished) -> Marks {
        let Some(item) = self.kept(title) else {
            return Marks::default();
        };
        let new = if stopped {
            0
        } else {
            self.new_episodes(&item.id)
        };
        Marks {
            in_library: !item.removed && !item.temp,
            seen: seen(item, new, stopped, &finished(&item.id)),
        }
    }

    /// How many have come since a series in the library was last watched.
    pub(crate) fn new_episodes(&self, id: &str) -> usize {
        self.ctx
            .notifications
            .items
            .get(id)
            .map_or(0, |new| new.len())
    }

    /// The series whose episodes are known just now, and whether all that's out was watched.
    fn finished(&self) -> Vec<(String, Finished)> {
        let opened = self.meta_details.meta_items.iter().filter_map(|answer| {
            let item = answer.content.as_ref()?.ready()?;
            Some((item, self.meta_details.watched.as_ref()?))
        });
        let playing = self.player.meta_item.as_ref().and_then(|answer| {
            let item = answer.content.as_ref()?.ready()?;
            Some((item, self.player.watched.as_ref()?))
        });
        opened
            .chain(playing)
            .filter_map(|(meta, watched)| {
                let item = self.ctx.library.items.get(&meta.preview.id)?;
                let when = self.live(item).state.watched.as_ref()?.to_string();
                let all = all_seen(meta, watched)?;
                Some((item.id.clone(), Finished { when, all }))
            })
            .collect()
    }
}

impl Bridge {
    /// How a title is marked, wherever its poster is.
    pub fn marks(&self, title: &Title, stopped: bool) -> Marks {
        self.read(|model| model.marks(title, stopped, |id| self.finished_for(id)))
    }

    /// Whether nothing is left of `item`, known from its episodes.
    pub(crate) fn keep_finished(&self, item: &LibraryItem, all: bool) {
        if let Some(field) = &item.state.watched {
            let when = field.to_string();
            self.set_finished(&item.id, Finished { when, all });
        }
    }

    /// Keeps whether the series that's open or playing has anything left. Ask after core's news.
    pub fn note_finished(&self) {
        for (id, finished) in self.read(AppModel::finished) {
            if self.finished_for(&id) != finished {
                self.set_finished(&id, finished);
            }
        }
    }
}

/// Whether every episode that's out was watched, the specials aside. None without episodes.
pub(crate) fn all_seen(meta: &MetaItem, watched: &WatchedBitField) -> Option<bool> {
    let now = chrono::Utc::now();
    let mut out = meta.videos.iter().filter(|video| {
        let special = video
            .series_info
            .as_ref()
            .is_none_or(|info| info.season == 0);
        !special && video.released.is_none_or(|released| released <= now)
    });
    let first = out.next()?;
    Some(watched.get_video(&first.id) && out.all(|video| watched.get_video(&video.id)))
}

pub(crate) fn seen(item: &LibraryItem, new: usize, stopped: bool, finished: &Finished) -> Seen {
    let state = &item.state;
    let begun = state.time_offset > 0 && !stopped;
    let done = if begun && state.duration > 0 {
        (state.time_offset as f64 / state.duration as f64) as f32
    } else {
        0.0
    };
    let field = state.watched.as_ref();
    if item.r#type != "series" && field.is_none() {
        return match (begun, item.watched()) {
            (true, _) => Seen::Begun {
                episode: None,
                done,
            },
            (_, true) => Seen::All,
            _ => Seen::Not,
        };
    }
    let episodes = field.map_or(0, how_many);
    let at = state.video_id.as_deref();
    let last = field
        .filter(|_| episodes > 0)
        .map(WatchedField::anchor_video);
    let all = if field.is_some_and(|field| field.to_string() == finished.when) {
        finished.all
    } else {
        // Marked as a whole, which counts once more than its episodes do; or it stopped on the
        // last one that was watched, with none to go on to.
        item.watched() && !begun && (state.times_watched as usize > episodes || last == at)
    };
    if all {
        return if new > 0 { Seen::New(new) } else { Seen::All };
    }
    if begun || episodes > 0 || item.watched() {
        return Seen::Begun {
            episode: at.filter(|at| Some(*at) != last).map(str::to_owned),
            done,
        };
    }
    Seen::Not
}

/// How many episodes it says were watched.
fn how_many(field: &WatchedField) -> usize {
    let text = field.to_string();
    let bits = text
        .rsplit(':')
        .next()
        .and_then(|bits| bits.parse::<BitField8>().ok());
    bits.map_or(0, |bits| {
        (0..bits.length).filter(|&at| bits.get(at)).count()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, state: serde_json::Value) -> LibraryItem {
        let mut whole = serde_json::json!({
            "timeWatched": 0, "timeOffset": 0, "overallTimeWatched": 0, "timesWatched": 0,
            "flaggedWatched": 0, "duration": 0,
        });
        let state = state.as_object().unwrap().clone();
        whole.as_object_mut().unwrap().extend(state);
        serde_json::from_value(serde_json::json!({
            "_id": "tt1", "name": "One", "type": kind, "removed": false, "temp": false,
            "_mtime": "2026-12-20T20:00:00Z", "state": whole,
        }))
        .unwrap()
    }

    /// As core writes it when the first `n` of ten episodes were watched.
    fn first(n: usize) -> String {
        let ids = (1..=10).map(|e| format!("tt1:1:{e}")).collect();
        let seen = (0..10).map(|at| at < n).collect();
        WatchedField::from(WatchedBitField::construct_from_array(seen, ids)).to_string()
    }

    fn said(item: &LibraryItem) -> Seen {
        seen(item, 0, false, &Finished::default())
    }

    #[test]
    fn a_film() {
        let film = |state| said(&item("movie", state));
        assert_eq!(film(serde_json::json!({})), Seen::Not);
        assert_eq!(film(serde_json::json!({ "timesWatched": 1 })), Seen::All);
        let again = serde_json::json!({ "timesWatched": 1, "timeOffset": 50, "duration": 100 });
        let half = Seen::Begun {
            episode: None,
            done: 0.5,
        };
        assert_eq!(film(again.clone()), half);
        let stopped = seen(&item("movie", again), 0, true, &Finished::default());
        assert_eq!(stopped, Seen::All);
    }

    #[test]
    fn a_series_isnt_watched_after_one_episode() {
        // Core went on to the second.
        let state = serde_json::json!({
            "timesWatched": 1, "timeOffset": 1, "duration": 100, "video_id": "tt1:1:2",
            "watched": first(1),
        });
        let series = item("series", state);
        let at = |seen: Seen| match seen {
            Seen::Begun { episode, .. } => episode,
            other => panic!("{other:?}"),
        };
        assert_eq!(at(said(&series)).as_deref(), Some("tt1:1:2"));
        // Taken out of Continue Watching it's still only begun.
        let stopped = seen(&series, 0, true, &Finished::default());
        assert_eq!(at(stopped).as_deref(), Some("tt1:1:2"));
    }

    #[test]
    fn a_series_with_nothing_left_is_watched() {
        let state = serde_json::json!({
            "timesWatched": 10, "video_id": "tt1:1:10", "watched": first(10),
        });
        let series = item("series", state.clone());
        assert_eq!(said(&series), Seen::All);
        let new = seen(&series, 2, false, &Finished::default());
        assert_eq!(new, Seen::New(2));
        // As a whole, in the official app.
        let state = serde_json::json!({ "timesWatched": 1 });
        assert_eq!(said(&item("series", state)), Seen::All);
        // Its page showed that there's more, or that there isn't.
        let known = |all, when| Finished { when, all };
        let more = seen(&series, 0, false, &known(false, first(10)));
        assert!(matches!(more, Seen::Begun { episode: None, .. }));
        let by_hand = serde_json::json!({ "watched": first(10) });
        let by_hand = item("series", by_hand);
        assert!(matches!(said(&by_hand), Seen::Begun { .. }));
        assert_eq!(seen(&by_hand, 0, false, &known(true, first(10))), Seen::All);
        // What was seen there is of another day.
        let old = seen(&by_hand, 0, false, &known(true, first(9)));
        assert!(matches!(old, Seen::Begun { .. }));
    }
}
