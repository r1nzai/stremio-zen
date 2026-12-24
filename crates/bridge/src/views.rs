//! Core's state as the screens draw it: plain, owned, and small.

use stremio_core::{
    models::{
        catalogs_with_extra::CatalogsWithExtra,
        common::{Loadable, ResourceError},
        ctx::Ctx,
    },
    types::{
        library::LibraryItem,
        resource::{MetaItem, MetaItemPreview, PosterShape},
    },
};
use url::Url;

use crate::AppModel;

/// Something to watch, as a poster shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    pub id: String,
    /// `movie`, `series`, or what else an addon says.
    pub kind: String,
    pub name: String,
    pub year: Option<u16>,
    pub poster: Option<Url>,
    pub shape: Shape,
    /// Its IMDb id, wherever the addon put it.
    pub imdb: Option<String>,
    pub rating: Option<String>,
    pub about: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Poster,
    Landscape,
    Square,
}

/// One addon's catalog.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The same for the same catalog of the same addon, from one reading to the next.
    pub key: String,
    pub name: String,
    pub addon: String,
    pub state: RowState,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowState {
    /// Nobody has asked for it yet.
    Waiting,
    Loading,
    Ready(Vec<Title>),
    Failed(String),
}

/// Something left halfway.
#[derive(Clone, Debug, PartialEq)]
pub struct Resume {
    pub title: Title,
    /// What to play: an episode's id, or the film's.
    pub video: String,
    /// 0 to 1.
    pub progress: f32,
    pub minutes_left: u32,
    /// Seconds in, where it was left.
    pub at: f64,
}

/// What a title's own page shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    pub title: Title,
    pub backdrop: Option<Url>,
    pub runtime: Option<String>,
    pub genres: Vec<String>,
    /// In order; the specials last. Empty for a film.
    pub episodes: Vec<Episode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Episode {
    /// What the stream addons know it by.
    pub id: String,
    pub name: String,
    pub season: u32,
    pub number: u32,
    pub about: Option<String>,
    pub still: Option<Url>,
    pub released: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Addon {
    pub id: String,
    pub name: String,
    /// It can hold a password: not for the log.
    pub link: Url,
}

impl AppModel {
    pub fn board_rows(&self) -> Vec<Row> {
        rows(&self.board, &self.ctx)
    }

    pub fn search_rows(&self) -> Vec<Row> {
        rows(&self.search, &self.ctx)
    }

    pub fn resumes(&self) -> Vec<Resume> {
        self.continue_watching
            .items
            .iter()
            .map(|item| resume(&item.library_item))
            .collect()
    }

    /// What the title opened last is, from the first addon that knew. None while they're asked.
    pub fn details(&self) -> Option<Result<Details, String>> {
        let answers = &self.meta_details.meta_items;
        let ready = |answer: &'_ _| match answer {
            Some(Loadable::Ready(item)) => Some(details(item)),
            _ => None,
        };
        if let Some(found) = answers.iter().find_map(|answer| ready(&answer.content)) {
            return Some(Ok(found));
        }
        let waiting = |content: &Option<Loadable<_, ResourceError>>| {
            matches!(content, None | Some(Loadable::Loading))
        };
        if self.meta_details.selected.is_none() || answers.iter().any(|a| waiting(&a.content)) {
            return None;
        }
        Some(Err(answers
            .iter()
            .find_map(|answer| answer.content.as_ref()?.err())
            .map_or_else(
                || "None of your addons describes this title.".to_owned(),
                ToString::to_string,
            )))
    }

    pub fn addons(&self) -> Vec<Addon> {
        self.ctx
            .profile
            .addons
            .iter()
            .map(|addon| Addon {
                id: addon.manifest.id.clone(),
                name: addon.manifest.name.clone(),
                link: addon.transport_url.clone(),
            })
            .collect()
    }

    pub fn email(&self) -> Option<&str> {
        let auth = self.ctx.profile.auth.as_ref()?;
        Some(&auth.user.email)
    }
}

/// `new`, with what `old` had where a row is only being read again: a refresh mustn't blink.
pub fn keep_ready(old: &[Row], mut new: Vec<Row>) -> Vec<Row> {
    for row in &mut new {
        if matches!(row.state, RowState::Waiting | RowState::Loading)
            && let Some(before) = old.iter().find(|before| before.key == row.key)
            && matches!(before.state, RowState::Ready(_))
        {
            row.state = before.state.clone();
        }
    }
    new
}

fn rows(catalogs: &CatalogsWithExtra, ctx: &Ctx) -> Vec<Row> {
    catalogs
        .catalogs
        .iter()
        .filter_map(|pages| {
            let first = pages.first()?;
            let path = &first.request.path;
            let addon = ctx
                .profile
                .addons
                .iter()
                .find(|addon| addon.transport_url == first.request.base);
            let name = addon
                .and_then(|addon| {
                    addon
                        .manifest
                        .catalogs
                        .iter()
                        .find(|catalog| catalog.id == path.id && catalog.r#type == path.r#type)
                })
                .and_then(|catalog| catalog.name.clone())
                .unwrap_or_else(|| path.id.clone());
            Some(Row {
                key: format!("{}|{}|{}", first.request.base, path.r#type, path.id),
                name: format!("{name} · {}", kind_name(&path.r#type)),
                addon: addon.map_or_else(String::new, |addon| addon.manifest.name.clone()),
                state: match &first.content {
                    None => RowState::Waiting,
                    Some(Loadable::Loading) => RowState::Loading,
                    Some(Loadable::Err(ResourceError::EmptyContent)) => RowState::Ready(vec![]),
                    Some(Loadable::Err(error)) => RowState::Failed(error.to_string()),
                    Some(Loadable::Ready(_)) => RowState::Ready(
                        pages
                            .iter()
                            .filter_map(|page| page.content.as_ref()?.ready())
                            .flatten()
                            .map(title)
                            .collect(),
                    ),
                },
            })
        })
        .collect()
}

fn kind_name(kind: &str) -> String {
    match kind {
        "movie" => "Films".into(),
        "series" => "Series".into(),
        other => {
            let mut letters = other.chars();
            letters
                .next()
                .map(|first| first.to_uppercase().chain(letters).collect())
                .unwrap_or_default()
        }
    }
}

fn title(item: &MetaItemPreview) -> Title {
    let link = item.links.iter().find(|link| link.category == "imdb");
    let hinted = item.behavior_hints.default_video_id.as_deref();
    Title {
        imdb: imdb_id(&item.id)
            .or_else(|| link.and_then(|link| link.url.path_segments()?.find_map(imdb_id)))
            .or_else(|| hinted.and_then(imdb_id)),
        id: item.id.clone(),
        kind: item.r#type.clone(),
        name: item.name.clone(),
        year: item
            .release_info
            .as_deref()
            .and_then(first_year)
            .or_else(|| item.released.map(|at| chrono::Datelike::year(&at) as u16)),
        poster: item.poster.clone(),
        shape: shape(&item.poster_shape),
        rating: link.map(|link| link.name.clone()).filter(|r| !r.is_empty()),
        about: item.description.clone(),
    }
}

fn details(item: &MetaItem) -> Details {
    let about = &item.preview;
    let mut episodes: Vec<_> = item
        .videos
        .iter()
        .filter_map(|video| {
            let info = video.series_info.as_ref()?;
            Some(Episode {
                id: video.id.clone(),
                name: video.title.clone(),
                season: info.season,
                number: info.episode,
                about: video.overview.clone().filter(|text| !text.is_empty()),
                still: video
                    .thumbnail
                    .as_deref()
                    .and_then(|link| link.parse().ok()),
                released: video.released,
            })
        })
        .collect();
    episodes.sort_by_key(|episode| (episode.season == 0, episode.season, episode.number));
    Details {
        title: title(about),
        backdrop: about.background.clone(),
        runtime: about.runtime.clone().filter(|text| !text.is_empty()),
        genres: about
            .links
            .iter()
            .filter(|link| link.category.eq_ignore_ascii_case("genres"))
            .map(|link| link.name.clone())
            .collect(),
        episodes,
    }
}

fn resume(item: &LibraryItem) -> Resume {
    let state = &item.state;
    Resume {
        video: state.video_id.clone().unwrap_or_else(|| item.id.clone()),
        progress: (item.progress() / 100.0) as f32,
        at: state.time_offset as f64 / 1000.0,
        minutes_left: (state.duration.saturating_sub(state.time_offset) / 60_000) as u32,
        title: Title {
            id: item.id.clone(),
            kind: item.r#type.clone(),
            name: item.name.clone(),
            poster: item.poster.clone(),
            shape: shape(&item.poster_shape),
            imdb: imdb_id(&item.id),
            ..Title::default()
        },
    }
}

fn shape(shape: &PosterShape) -> Shape {
    match shape {
        PosterShape::Landscape => Shape::Landscape,
        PosterShape::Square => Shape::Square,
        _ => Shape::Poster,
    }
}

/// `tt0111161` from itself or from an episode's `tt0111161:1:2`.
fn imdb_id(text: &str) -> Option<String> {
    let id = text.split(':').next()?;
    let digits = id.strip_prefix("tt")?;
    (digits.len() >= 5 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_owned())
}

/// 2008 from `2008-2013`, `2008–` or `Jan 20, 2008`.
fn first_year(text: &str) -> Option<u16> {
    text.split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|year| year.parse().ok())
        .filter(|year| (1870..=2200).contains(year))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ids_and_years() {
        assert_eq!(imdb_id("tt0903747:1:2").as_deref(), Some("tt0903747"));
        assert_eq!(imdb_id("tmdb:1396"), None);
        assert_eq!(imdb_id("ttabc"), None);
        assert_eq!(first_year("2008-2013"), Some(2008));
        assert_eq!(first_year("2024–"), Some(2024));
        assert_eq!(first_year("Jan 20, 2008"), Some(2008));
        assert_eq!(first_year("S01"), None);
    }

    #[test]
    fn a_row_being_read_again_keeps_its_posters() {
        let row = |key: &str, state| Row {
            key: key.into(),
            name: String::new(),
            addon: String::new(),
            state,
        };
        let ready = RowState::Ready(vec![Title::default()]);
        let old = [row("a", ready.clone()), row("b", RowState::Loading)];
        let new = vec![
            row("a", RowState::Loading),
            row("b", RowState::Waiting),
            row("c", RowState::Loading),
        ];
        let kept = keep_ready(&old, new);
        assert_eq!(kept[0].state, ready);
        assert_eq!(kept[1].state, RowState::Waiting);
        assert_eq!(kept[2].state, RowState::Loading);
        // A failure is news, not a blink.
        let failed = vec![row("a", RowState::Failed("x".into()))];
        assert!(matches!(
            keep_ready(&old, failed)[0].state,
            RowState::Failed(_)
        ));
    }
}
