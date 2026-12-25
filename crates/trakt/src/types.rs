use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ids {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trakt: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
}

/// Something that's watched, listed or rated, by its IMDb id: that's what the app knows it by.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum What {
    Film(String),
    Show(String),
    Episode {
        show: String,
        season: u32,
        number: u32,
    },
}

impl What {
    /// From how Stremio has it: `movie` or `series`, and the id of the film or the episode. None
    /// for what isn't known by an IMDb id.
    pub fn video(kind: &str, id: &str) -> Option<Self> {
        let mut parts = id.split(':');
        let imdb = parts.next().filter(|id| is_imdb(id))?.to_owned();
        match kind {
            "movie" => Some(Self::Film(imdb)),
            "series" => Some(Self::Episode {
                show: imdb,
                season: parts.next()?.parse().ok()?,
                number: parts.next()?.parse().ok()?,
            }),
            _ => None,
        }
    }

    /// The film or the whole series.
    pub fn title(kind: &str, id: &str) -> Option<Self> {
        let imdb = Some(id).filter(|id| is_imdb(id))?.to_owned();
        match kind {
            "movie" => Some(Self::Film(imdb)),
            "series" => Some(Self::Show(imdb)),
            _ => None,
        }
    }

    pub(crate) fn imdb(&self) -> &str {
        match self {
            Self::Film(id) | Self::Show(id) | Self::Episode { show: id, .. } => id,
        }
    }

    /// As a scrobble names it.
    pub(crate) fn scrobbled(&self) -> Value {
        let ids = json!({ "imdb": self.imdb() });
        match self {
            Self::Film(_) => json!({ "movie": { "ids": ids } }),
            Self::Show(_) => json!({ "show": { "ids": ids } }),
            Self::Episode { season, number, .. } => json!({
                "show": { "ids": ids },
                "episode": { "season": season, "number": number },
            }),
        }
    }

    /// As history, the watchlist and ratings take it, with `more` said of it.
    pub(crate) fn listed(&self, more: Value) -> Value {
        let with = |mut item: Value| {
            if let (Some(item), Some(more)) = (item.as_object_mut(), more.as_object()) {
                item.extend(more.clone());
            }
            item
        };
        let ids = json!({ "imdb": self.imdb() });
        match self {
            Self::Film(_) => json!({ "movies": [with(json!({ "ids": ids }))] }),
            Self::Show(_) => json!({ "shows": [with(json!({ "ids": ids }))] }),
            Self::Episode { season, number, .. } => json!({ "shows": [{
                "ids": ids,
                "seasons": [{
                    "number": season,
                    "episodes": [with(json!({ "number": number }))],
                }],
            }]}),
        }
    }
}

/// Many of them in one list, each with `more` said of it.
pub(crate) fn listed_together(all: &[What], more: &Value) -> Value {
    let mut whole = json!({ "movies": [], "shows": [] });
    for what in all {
        let mut one = what.listed(more.clone());
        for list in ["movies", "shows"] {
            if let (Some(Value::Array(some)), Some(to)) = (
                one.get_mut(list).map(Value::take),
                whole[list].as_array_mut(),
            ) {
                some.into_iter().for_each(|item| put(to, item));
            }
        }
    }
    whole
}

/// A series that's in the list already takes the episode in, and so does its season.
fn put(list: &mut Vec<Value>, mut item: Value) {
    let same = list.iter_mut().find(|had| {
        had.get("ids") == item.get("ids")
            && had.get("number") == item.get("number")
            && had.get("seasons").is_some() == item.get("seasons").is_some()
            && had.get("episodes").is_some() == item.get("episodes").is_some()
    });
    let within = ["seasons", "episodes"]
        .into_iter()
        .find(|name| item.get(name).is_some());
    match (same, within) {
        (Some(had), Some(name)) => {
            let (Value::Array(some), Some(to)) = (item[name].take(), had[name].as_array_mut())
            else {
                return;
            };
            some.into_iter().for_each(|one| put(to, one));
        }
        _ => list.push(item),
    }
}

fn is_imdb(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// A film or a series, as Trakt describes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    #[serde(deserialize_with = "or_default")]
    pub title: String,
    pub year: Option<u16>,
    pub ids: Ids,
    pub overview: Option<String>,
    /// Minutes.
    pub runtime: Option<u32>,
    /// Out of 10, from Trakt's users.
    pub rating: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(crate) struct AboutEpisode {
    pub season: u32,
    pub number: u32,
    pub runtime: Option<u32>,
}

/// Something in a list of theirs. Which of these there is depends on what it is.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Entry {
    pub movie: Option<About>,
    pub show: Option<About>,
    pub episode: Option<AboutEpisode>,
    pub progress: Option<f64>,
    pub paused_at: Option<DateTime<Utc>>,
    pub listed_at: Option<DateTime<Utc>>,
    pub watched_at: Option<DateTime<Utc>>,
    pub rating: Option<u8>,
}

/// Left halfway, in any app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paused {
    pub what: What,
    pub about: About,
    /// 0 to 1.
    pub share: f64,
    pub at: DateTime<Utc>,
    /// How long it is, in minutes.
    pub runtime: Option<u32>,
}

/// The next episode of a series that was begun.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UpNext {
    pub what: What,
    pub about: About,
    /// When the one before was watched.
    pub watched_at: Option<DateTime<Utc>>,
}

/// A film or a series in a list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub what: What,
    pub about: About,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rated {
    pub what: What,
    /// 1 to 10.
    pub rating: u8,
}

impl Entry {
    /// The film or the series it's of.
    fn title(&self) -> Option<Listed> {
        let (about, film) = match (&self.movie, &self.show) {
            (Some(movie), _) => (movie, true),
            (None, Some(show)) => (show, false),
            (None, None) => return None,
        };
        let imdb = about.ids.imdb.clone().filter(|id| is_imdb(id))?;
        Some(Listed {
            what: if film {
                What::Film(imdb)
            } else {
                What::Show(imdb)
            },
            about: about.clone(),
        })
    }

    /// The film or the episode it's of.
    fn video(&self) -> Option<Listed> {
        let title = self.title()?;
        Some(match (title.what, &self.episode) {
            (What::Show(show), Some(episode)) => Listed {
                what: What::Episode {
                    show,
                    season: episode.season,
                    number: episode.number,
                },
                about: title.about,
            },
            (What::Show(_), None) => return None,
            (what, _) => Listed {
                what,
                about: title.about,
            },
        })
    }

    pub fn listed(self) -> Option<Listed> {
        // A season or an episode can be in a watchlist too, which is something else than its show.
        self.episode.is_none().then(|| self.title())?
    }

    /// What was watched, of a line of history.
    pub fn watched(&self) -> Option<What> {
        self.watched_at?;
        Some(self.video()?.what)
    }

    pub fn paused(self) -> Option<Paused> {
        let Listed { what, about } = self.video()?;
        let episode = self.episode.and_then(|episode| episode.runtime);
        Some(Paused {
            share: (self.progress? / 100.0).clamp(0.0, 1.0),
            at: self.paused_at?,
            runtime: episode.or(about.runtime),
            what,
            about,
        })
    }

    pub fn rated(self) -> Option<Rated> {
        let rating = self.rating?;
        Some(Rated {
            what: self.listed()?.what,
            rating,
        })
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Progressed {
    show: Option<About>,
    progress: Option<Progress>,
    /// Where they'd be without a `progress` around them.
    next_episode: Option<AboutEpisode>,
    last_watched_at: Option<DateTime<Utc>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Progress {
    next_episode: Option<AboutEpisode>,
    last_watched_at: Option<DateTime<Utc>>,
}

impl Progressed {
    pub fn up_next(self) -> Option<UpNext> {
        let progress = self.progress.unwrap_or_default();
        let next = progress.next_episode.or(self.next_episode)?;
        let about = self.show?;
        Some(UpNext {
            what: What::Episode {
                show: about.ids.imdb.clone().filter(|id| is_imdb(id))?,
                season: next.season,
                number: next.number,
            },
            about,
            watched_at: progress.last_watched_at.or(self.last_watched_at),
        })
    }
}

/// Null where there should be something reads as nothing.
fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    from: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_stremio_calls_it() {
        let episode = What::Episode {
            show: "tt0903747".into(),
            season: 2,
            number: 5,
        };
        assert_eq!(What::video("series", "tt0903747:2:5"), Some(episode));
        assert_eq!(
            What::video("movie", "tt0111161"),
            Some(What::Film("tt0111161".into()))
        );
        for (kind, id) in [
            ("series", "tt0903747"),
            ("series", "kitsu:12:3"),
            ("movie", "tmdb:12"),
            ("movie", "tt"),
            ("channel", "tt0111161"),
        ] {
            assert_eq!(What::video(kind, id), None, "{kind} {id}");
        }
        assert_eq!(
            What::title("series", "tt0903747"),
            Some(What::Show("tt0903747".into()))
        );
    }

    #[test]
    fn says_it_as_trakt_wants_to_hear_it() {
        let episode = What::video("series", "tt0903747:2:5").unwrap();
        assert_eq!(
            episode.scrobbled(),
            json!({ "show": { "ids": { "imdb": "tt0903747" } }, "episode": { "season": 2, "number": 5 } })
        );
        assert_eq!(
            episode.listed(json!({ "watched_at": "2026-12-24T10:00:00Z" })),
            json!({ "shows": [{ "ids": { "imdb": "tt0903747" }, "seasons": [{ "number": 2, "episodes": [
                { "number": 5, "watched_at": "2026-12-24T10:00:00Z" },
            ] }] }] })
        );
        let all: Vec<What> = ["tt2:1:1", "tt2:1:2", "tt2:2:1", "tt3:1:1"]
            .iter()
            .filter_map(|id| What::video("series", id))
            .chain([What::Film("tt1".into()), What::Show("tt4".into())])
            .collect();
        let one = |number: u32| json!({ "number": number });
        assert_eq!(
            super::listed_together(&all, &json!({})),
            json!({
                "movies": [{ "ids": { "imdb": "tt1" } }],
                "shows": [
                    { "ids": { "imdb": "tt2" }, "seasons": [
                        { "number": 1, "episodes": [one(1), one(2)] },
                        { "number": 2, "episodes": [one(1)] },
                    ] },
                    { "ids": { "imdb": "tt3" }, "seasons": [{ "number": 1, "episodes": [one(1)] }] },
                    { "ids": { "imdb": "tt4" } },
                ],
            })
        );
        assert_eq!(
            What::Film("tt1".into()).listed(json!({ "rating": 8 })),
            json!({ "movies": [{ "ids": { "imdb": "tt1" }, "rating": 8 }] })
        );
    }
}
