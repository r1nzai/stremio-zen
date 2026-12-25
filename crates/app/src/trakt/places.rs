//! Where Trakt has each film and series, beside where Stremio has it: which of the two is newer,
//! and one list to go on from.

use bridge::{Left, Resume, Shape, Title};
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use trakt::{About, Listed, Paused, Rated, UpNext, What};

/// What's watched here is told to both, a moment apart. Trakt's is newer only from here on.
const APART: TimeDelta = TimeDelta::minutes(2);
/// As near as this, it's the same place.
const NEAR: f64 = 0.02;
/// Of those Stremio doesn't have. Trakt's go back for years.
const MOST: usize = 20;
/// Of a film whose length nobody said. Only the share of it counts.
const USUAL: f64 = 6000.0;

/// What Trakt last said. Kept on disk, so that Board opens with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lists {
    pub paused: Vec<Paused>,
    pub next: Vec<UpNext>,
    pub watchlist: Vec<Listed>,
    pub ratings: Vec<Rated>,
    pub films: Picks,
    pub shows: Picks,
    /// Whatever Trakt says of when something changed.
    pub changes: String,
    pub picked_at: Option<DateTime<Utc>>,
}

/// Where one title stands in the lists that the user changes.
pub struct Entry {
    what: What,
    listed: Option<(usize, Listed)>,
    rated: Option<(usize, Rated)>,
}

impl Lists {
    pub fn entry(&self, what: &What) -> Entry {
        let listed = self.watchlist.iter().position(|one| one.what == *what);
        let rated = self.ratings.iter().position(|one| one.what == *what);
        Entry {
            what: what.clone(),
            listed: listed.map(|at| (at, self.watchlist[at].clone())),
            rated: rated.map(|at| (at, self.ratings[at].clone())),
        }
    }

    /// Undoes what was done to that title, and nothing that was done to others since.
    pub fn put_back(&mut self, was: Entry) {
        let Entry {
            what,
            listed,
            rated,
        } = was;
        self.watchlist.retain(|one| one.what != what);
        if let Some((at, listed)) = listed {
            self.watchlist.insert(at.min(self.watchlist.len()), listed);
        }
        self.ratings.retain(|one| one.what != what);
        if let Some((at, rated)) = rated {
            self.ratings.insert(at.min(self.ratings.len()), rated);
        }
    }
}

/// Recommended, or what everyone watches where there's nothing to recommend from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picks {
    pub titles: Vec<Listed>,
    pub trending: bool,
}

/// Where Trakt has one title.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub title: Title,
    /// As Stremio calls it.
    video: String,
    /// How much of it was seen. None if it's the episode after one that was watched.
    share: Option<f64>,
    minutes: Option<u32>,
    when: DateTime<Utc>,
}

/// As the app has it. The poster is Stremio's own, which it has for every IMDb id.
pub fn title(what: &What, about: &About) -> Title {
    let (id, kind) = match what {
        What::Film(id) => (id, "movie"),
        What::Show(id) | What::Episode { show: id, .. } => (id, "series"),
    };
    Title {
        id: id.clone(),
        kind: kind.into(),
        name: about.title.clone(),
        year: about.year,
        poster: format!("https://images.metahub.space/poster/small/{id}/img")
            .parse()
            .ok(),
        shape: Shape::Poster,
        imdb: Some(id.clone()),
        rating: None,
        about: about.overview.clone(),
    }
}

fn video(what: &What) -> String {
    match what {
        What::Film(id) | What::Show(id) => id.clone(),
        What::Episode {
            show,
            season,
            number,
        } => format!("{show}:{season}:{number}"),
    }
}

/// Each title once, at the newest that's known of it, the latest first.
pub fn places(lists: &Lists) -> Vec<Place> {
    let paused = lists.paused.iter().map(|paused| Place {
        title: title(&paused.what, &paused.about),
        video: video(&paused.what),
        share: Some(paused.share),
        minutes: paused.runtime,
        when: paused.at,
    });
    let next = lists.next.iter().filter_map(|next| {
        Some(Place {
            title: title(&next.what, &next.about),
            video: video(&next.what),
            share: None,
            minutes: None,
            when: next.watched_at?,
        })
    });
    let mut all: Vec<_> = paused.chain(next).collect();
    all.sort_by_key(|place| std::cmp::Reverse(place.when));
    let mut once: Vec<Place> = vec![];
    for place in all {
        if !once.iter().any(|had| had.title.id == place.title.id) {
            once.push(place);
        }
    }
    once
}

impl Place {
    /// Whether it's news to whoever had it at `video`, `share` of the way through, `when`.
    fn is_news(&self, video: &str, share: f64, when: Option<DateTime<Utc>>) -> bool {
        let same = self.video == video && (self.share.unwrap_or(0.0) - share).abs() < NEAR;
        !same && when.is_none_or(|when| self.when > when + APART)
    }

    pub fn left(&self) -> Left {
        let whole = self
            .minutes
            .filter(|minutes| *minutes > 0)
            .map_or(USUAL, |minutes| f64::from(minutes) * 60.0);
        let share = self.share.unwrap_or(0.0);
        Left {
            video: self.video.clone(),
            at: share * whole,
            progress: share as f32,
            whole: Some(whole),
            rough: true,
            when: Some(self.when),
        }
    }

    fn resume(&self) -> Resume {
        let left = self.left();
        Resume {
            title: self.title.clone(),
            minutes_left: self.minutes.filter(|_| left.at > 0.0).map(|minutes| {
                (f64::from(minutes) * (1.0 - self.share.unwrap_or(0.0))).round() as u32
            }),
            video: left.video,
            progress: left.progress,
            new_episodes: 0,
            at: left.at,
            when: left.when,
        }
    }
}

/// Where to go on with a title: Stremio's place, or Trakt's if that's newer.
pub fn newer(ours: Option<Left>, theirs: Option<&Place>) -> Option<Left> {
    match (ours, theirs) {
        (Some(ours), Some(place))
            if !place.is_news(&ours.video, f64::from(ours.progress), ours.when) =>
        {
            Some(ours)
        }
        (_, Some(place)) => Some(place.left()),
        (ours, None) => ours,
    }
}

/// Continue watching, from both. Stremio's keep their order. Those that Trakt has further on, and
/// those that only Trakt has, come in by when they were watched. `seen` is when Stremio last had a
/// title played that isn't in `ours`.
pub fn merged(
    ours: Vec<Resume>,
    theirs: &[Place],
    seen: impl Fn(&Title) -> Option<DateTime<Utc>>,
) -> Vec<Resume> {
    let mut all: Vec<Resume> = vec![];
    // Each with the title as whoever had it first has it: its poster and its name.
    let mut news: Vec<Resume> = vec![];
    let mut known = vec![];
    for resume in ours {
        let id = resume.title.imdb.as_ref();
        let place = theirs.iter().find(|place| Some(&place.title.id) == id);
        known.extend(id.cloned());
        match place {
            Some(place) if place.is_news(&resume.video, resume.progress.into(), resume.when) => {
                news.push(Resume {
                    title: resume.title,
                    ..place.resume()
                });
            }
            _ => all.push(resume),
        }
    }
    let others = theirs
        .iter()
        .filter(|place| !known.contains(&place.title.id))
        // Seen to its end here since, or taken out.
        .filter(|place| seen(&place.title).is_none_or(|when| place.when > when + APART))
        .take(MOST);
    news.extend(others.map(Place::resume));
    for resume in news {
        let earlier = |other: &Resume| other.when < resume.when;
        let at = all.iter().position(earlier).unwrap_or(all.len());
        all.insert(at, resume);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000 + n * 86_400, 0).unwrap()
    }

    fn about(name: &str, id: &str) -> About {
        serde_json::from_value(serde_json::json!({ "title": name, "ids": { "imdb": id } })).unwrap()
    }

    #[test]
    fn a_change_is_undone_without_those_made_since() {
        let listed = |id: &str| Listed {
            what: What::video("movie", id).unwrap(),
            about: about(id, id),
        };
        let mut lists = Lists {
            watchlist: vec![listed("tt0000001"), listed("tt0000002")],
            ..Lists::default()
        };
        let first = listed("tt0000001");
        let was = lists.entry(&first.what);
        lists.watchlist.remove(0);
        // Another one comes, and is rated.
        let other = listed("tt0000003");
        lists.watchlist.insert(0, other.clone());
        let rated = Rated {
            what: other.what.clone(),
            rating: 8,
        };
        lists.ratings.push(rated.clone());
        lists.put_back(was);
        assert_eq!(lists.watchlist, [first, other, listed("tt0000002")]);
        assert_eq!(lists.ratings, vec![rated.clone()]);
        // One that wasn't there goes again.
        let new = What::video("movie", "tt0000004").unwrap();
        let was = lists.entry(&new);
        lists.ratings.push(Rated {
            what: new,
            rating: 1,
        });
        lists.put_back(was);
        assert_eq!(lists.ratings, [rated]);
    }

    fn paused(id: &str, share: f64, when: i64) -> Paused {
        let kind = if id.contains(':') { "series" } else { "movie" };
        Paused {
            what: What::video(kind, id).unwrap(),
            about: about(id, id.split(':').next().unwrap()),
            share,
            at: day(when),
            runtime: Some(100),
        }
    }

    fn next(id: &str, when: i64) -> UpNext {
        UpNext {
            what: What::video("series", id).unwrap(),
            about: about(id, id.split(':').next().unwrap()),
            watched_at: Some(day(when)),
        }
    }

    fn resume(video: &str, progress: f32, when: i64) -> Resume {
        let id = video.split(':').next().unwrap();
        Resume {
            title: Title {
                id: id.into(),
                imdb: Some(id.into()),
                ..Title::default()
            },
            video: video.into(),
            progress,
            minutes_left: None,
            new_episodes: 0,
            at: 60.0,
            when: Some(day(when)),
        }
    }

    #[test]
    fn has_each_title_once_at_its_newest() {
        let lists = Lists {
            paused: vec![paused("tt1:1:2", 0.4, 3), paused("tt2:1:1", 0.4, 9)],
            next: vec![next("tt1:1:5", 5), next("tt2:1:1", 8)],
            ..Lists::default()
        };
        let places = places(&lists);
        let videos: Vec<_> = places.iter().map(|place| &*place.video).collect();
        assert_eq!(videos, ["tt2:1:1", "tt1:1:5"]);
        assert_eq!((places[0].share, places[1].share), (Some(0.4), None));
    }

    #[test]
    fn goes_on_from_whichever_is_newer() {
        let lists = Lists {
            paused: vec![
                paused("tt1", 0.5, 5),
                paused("tt3", 0.301, 9),
                paused("tt4", 0.7, 7),
                paused("tt5", 0.2, 1),
            ],
            next: vec![next("tt2:2:4", 10)],
            ..Lists::default()
        };
        let places = places(&lists);
        let ours = vec![
            // The same place as Trakt has it, told a moment later.
            resume("tt3", 0.3, 8),
            // Went on elsewhere since.
            resume("tt2:2:1", 0.1, 4),
            // Went on here since.
            resume("tt1", 0.8, 6),
        ];
        let all = merged(ours, &places, |title| {
            (title.id == "tt5").then(|| day(2)) // Watched to its end here.
        });
        let all: Vec<_> = all
            .iter()
            .map(|r| (&*r.video, (r.progress * 100.0).round(), r.at > 0.0))
            .collect();
        assert_eq!(
            all,
            [
                ("tt2:2:4", 0.0, false),
                ("tt3", 30.0, true),
                ("tt4", 70.0, true),
                ("tt1", 80.0, true),
            ]
        );
    }

    #[test]
    fn opens_a_title_where_it_was_left_last() {
        let lists = Lists {
            paused: vec![paused("tt1", 0.5, 5)],
            ..Lists::default()
        };
        let places = places(&lists);
        let ours = |when| Left {
            video: "tt1".into(),
            at: 600.0,
            progress: 0.1,
            whole: Some(6000.0),
            rough: false,
            when: Some(day(when)),
        };
        let here = newer(Some(ours(6)), places.first()).unwrap();
        assert!(!here.rough && here.at == 600.0);
        let there = newer(Some(ours(4)), places.first()).unwrap();
        assert!(there.rough && there.at / there.whole.unwrap() == 0.5);
        assert!(newer(None, places.first()).unwrap().rough);
        assert_eq!(newer(None, None), None);
    }
}
