//! Core's state as the screens draw it: plain, owned, and small.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use stremio_core::{
    models::{
        catalogs_with_extra::CatalogsWithExtra,
        common::{Loadable, ResourceError},
        ctx::Ctx,
    },
    runtime::EnvError,
    types::{
        addon::{Descriptor, ResourceRequest},
        library::LibraryItem,
        resource::{MetaItem, MetaItemPreview, PosterShape},
    },
};
use url::Url;

use crate::{
    AppModel,
    watching::{Left, left},
};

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

impl Title {
    /// What its page is opened with, and its library record kept under: the id that every stream
    /// addon understands, where there's one.
    pub fn key(&self) -> &str {
        self.imdb.as_deref().unwrap_or(&self.id)
    }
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
    /// It was mostly one title over and over, and its addon may have more.
    pub short: bool,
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
    /// None when nobody saved how long it is.
    pub minutes_left: Option<u32>,
    /// Episodes that came out since it was last watched. It can be here for these alone.
    pub new_episodes: usize,
    /// Seconds in, where it was left.
    pub at: f64,
    /// When it was last watched.
    pub when: Option<DateTime<Utc>>,
}

/// What a title's own page shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub title: Title,
    pub backdrop: Option<Url>,
    pub runtime: Option<String>,
    pub genres: Vec<String>,
    /// In order; the specials last. Empty for a film.
    pub episodes: Vec<Episode>,
}

impl Details {
    /// The episode before `video` and the one after it. Seasons follow each other; the specials
    /// are apart, and what isn't out yet is never next.
    pub fn around(&self, video: &str, now: DateTime<Utc>) -> (Option<&Episode>, Option<&Episode>) {
        let Some(at) = self.episodes.iter().position(|e| e.id == video) else {
            return (None, None);
        };
        let special = |episode: &Episode| episode.season == 0;
        let with = |other: Option<usize>| {
            let other = self.episodes.get(other?)?;
            (other.is_out(now) && special(other) == special(&self.episodes[at])).then_some(other)
        };
        (with(at.checked_sub(1)), with(at.checked_add(1)))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Episode {
    /// What the stream addons know it by.
    pub id: String,
    pub name: String,
    pub season: u32,
    pub number: u32,
    pub about: Option<String>,
    pub still: Option<Url>,
    pub released: Option<DateTime<Utc>>,
    pub watched: bool,
}

impl Episode {
    pub fn is_out(&self, now: DateTime<Utc>) -> bool {
        is_out(self.released, now)
    }
}

/// Whether an episode can be watched yet. One whose day nobody says can.
pub(crate) fn is_out(released: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    released.is_none_or(|released| released <= now)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Addon {
    pub id: String,
    pub name: String,
    /// It can hold a password: not for the log.
    pub link: Url,
}

impl From<&Descriptor> for Addon {
    fn from(addon: &Descriptor) -> Self {
        Self {
            id: addon.manifest.id.clone(),
            name: addon.manifest.name.clone(),
            link: addon.transport_url.clone(),
        }
    }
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
            .map(|item| resume(self.live(&item.library_item), item.notifications))
            .collect()
    }

    /// What the title opened last is, from the first addon that knew. None while they're asked.
    pub fn details(&self) -> Option<Result<Details, String>> {
        let answers = &self.meta_details.meta_items;
        let ready = |answer: &'_ _| match answer {
            Some(Loadable::Ready(item)) => {
                let watched = self.meta_details.watched.as_ref();
                Some(details(item, |id| {
                    watched.is_some_and(|watched| watched.get_video(id))
                }))
            }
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
                wrong,
            )))
    }

    /// What the title that's playing is, once core has it.
    pub fn playing(&self) -> Option<Details> {
        let item = self.player.meta_item.as_ref()?.content.as_ref()?.ready()?;
        let watched = self.player.watched.as_ref();
        Some(details(item, |id| {
            watched.is_some_and(|watched| watched.get_video(id))
        }))
    }

    /// Those that can answer here. Whoever picks an addon to ask, or to show, picks among these.
    pub(crate) fn there(&self) -> impl Iterator<Item = &Descriptor> {
        let addons = self.ctx.profile.addons.iter();
        addons.filter(|addon| !is_local_files(&addon.transport_url))
    }

    pub fn addons(&self) -> Vec<Addon> {
        self.there().map(Addon::from).collect()
    }

    pub fn email(&self) -> Option<&str> {
        let auth = self.ctx.profile.auth.as_ref()?;
        Some(&auth.user.email)
    }
}

/// Stremio's Local Files. The official app's own server answers for it, on this PC, and there's no
/// such server here: nothing asks it, and nothing speaks of it. `link` is the addon's own, or
/// something that's asked of it.
pub(crate) fn is_local_files(link: &Url) -> bool {
    matches!(link.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
        && link.path().starts_with("/local-addon/")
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
            let mut short = false;
            Some(Row {
                key: row_key(&first.request),
                name: format!("{name} · {}", kind_name(&path.r#type)),
                addon: addon.map_or_else(String::new, |addon| addon.manifest.name.clone()),
                state: match &first.content {
                    None => RowState::Waiting,
                    Some(Loadable::Loading) => RowState::Loading,
                    Some(Loadable::Err(ResourceError::EmptyContent)) => RowState::Ready(vec![]),
                    Some(Loadable::Err(error)) => RowState::Failed(wrong(error)),
                    Some(Loadable::Ready(_)) => {
                        let all: Vec<_> = pages
                            .iter()
                            .filter_map(|page| page.content.as_ref()?.ready())
                            .flatten()
                            .map(title)
                            .collect();
                        let given = all.len();
                        let titles = once(all);
                        let last = pages.last().and_then(|page| page.content.as_ref()?.ready());
                        short = titles.len() < ENOUGH
                            && titles.len() < given
                            && pages.len() < PAGES
                            && last.is_some_and(|last| !last.is_empty());
                        RowState::Ready(titles)
                    }
                },
                short,
            })
        })
        .collect()
}

/// A row with fewer titles than this looks empty on a wide screen.
const ENOUGH: usize = 15;
/// Asked for at most, to fill one.
const PAGES: usize = 5;

/// Each title once, where it came first. A history has an entry for every episode watched, all of
/// them the same series; the first is the latest.
#[derive(Default)]
pub(crate) struct Once {
    pub kept: Vec<Title>,
    /// Two that are the same share one of these, so only those need a closer look.
    under: HashMap<String, Vec<usize>>,
}

impl Extend<Title> for Once {
    fn extend<T: IntoIterator<Item = Title>>(&mut self, titles: T) {
        for title in titles {
            let known_by = [Some(&title.id), title.imdb.as_ref(), Some(&title.name)];
            let known_by: Vec<_> = known_by.into_iter().flatten().cloned().collect();
            let mut known = known_by.iter().filter_map(|word| self.under.get(word));
            if known.any(|places| places.iter().any(|&at| same(&self.kept[at], &title))) {
                continue;
            }
            for word in known_by {
                self.under.entry(word).or_default().push(self.kept.len());
            }
            self.kept.push(title);
        }
    }
}

fn once(titles: Vec<Title>) -> Vec<Title> {
    let mut once = Once::default();
    once.extend(titles);
    once.kept
}

/// What went wrong with an addon's answer, in words.
pub(crate) fn wrong(error: &ResourceError) -> String {
    match error {
        ResourceError::EmptyContent => "It has nothing for this.".into(),
        ResourceError::UnexpectedResponse(_) => "Its answer couldn't be read.".into(),
        ResourceError::Env(error) => said(error),
    }
}

pub(crate) fn said(error: &EnvError) -> String {
    match error {
        // By `DesktopEnv`, for people.
        EnvError::Fetch(why) => format!("{why}."),
        error => error.message(),
    }
}

/// The same for the same catalog of the same addon.
pub(crate) fn row_key(request: &ResourceRequest) -> String {
    let path = &request.path;
    format!("{}|{}|{}", request.base, path.r#type, path.id)
}

/// Whether one addon's two entries are one title. Stricter than Search's rule, which has to match
/// what different addons call it.
fn same(a: &Title, b: &Title) -> bool {
    if a.kind != b.kind {
        return false;
    }
    if let (Some(a), Some(b)) = (&a.imdb, &b.imdb) {
        return a == b;
    }
    a.id == b.id
        || a.name == b.name
            && a.year == b.year
            && (a.year.is_some() || a.poster.is_some() && a.poster == b.poster)
}

/// What an addon's type is called: `movie` is "Films".
pub fn kind_name(kind: &str) -> String {
    match kind {
        "movie" => "Films".into(),
        "tv" => "TV".into(),
        "channel" => "Channels".into(),
        other => capital(other),
    }
}

/// What one of that type is: `movie` is "Film".
pub fn kind_of_one(kind: &str) -> String {
    match kind {
        "movie" => "Film".into(),
        "channel" => "Channel".into(),
        other => kind_name(other),
    }
}

/// With its first letter large.
pub(crate) fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

pub(crate) fn title(item: &MetaItemPreview) -> Title {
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

fn details(item: &MetaItem, watched: impl Fn(&str) -> bool) -> Details {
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
                watched: watched(&video.id),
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

fn resume(item: &LibraryItem, new_episodes: usize) -> Resume {
    let state = &item.state;
    let Left {
        video,
        at,
        progress,
        when,
        ..
    } = left(item);
    Resume {
        when,
        video,
        progress,
        at,
        minutes_left: (state.duration > 0)
            .then(|| (state.duration.saturating_sub(state.time_offset) / 60_000) as u32),
        new_episodes,
        title: of_item(item),
    }
}

/// What the library has of a title, which is less than a catalog.
pub(crate) fn of_item(item: &LibraryItem) -> Title {
    Title {
        id: item.id.clone(),
        kind: item.r#type.clone(),
        name: item.name.clone(),
        poster: item.poster.clone(),
        shape: shape(&item.poster_shape),
        imdb: imdb_id(&item.id),
        ..Title::default()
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
    fn a_history_shows_each_series_once() {
        let entry = |id: &str, imdb: Option<&str>, name: &str, year, poster: &str| Title {
            id: id.into(),
            kind: "series".into(),
            name: name.into(),
            imdb: imdb.map(Into::into),
            year,
            poster: poster.parse().ok(),
            ..Title::default()
        };
        let poster = "https://a.example/1.jpg";
        let titles = once(vec![
            entry("tt0000001", Some("tt0000001"), "One", None, ""),
            entry("tt0000001", Some("tt0000001"), "One", None, ""),
            // An id for each episode, and nothing else to tell by but what's shown.
            entry("trakt:9:1", None, "Two", Some(2024), ""),
            entry("trakt:9:2", None, "Two", Some(2024), ""),
            entry("trakt:7:1", None, "Three", None, poster),
            entry("trakt:7:2", None, "Three", None, poster),
            entry("tt0000001", Some("tt0000001"), "One", None, ""),
            // Namesakes, by their year and by their ids.
            entry("trakt:5:1", None, "Two", Some(1999), ""),
            entry("tt0000002", Some("tt0000002"), "One", None, ""),
        ]);
        let ids: Vec<_> = titles.iter().map(|title| &*title.id).collect();
        assert_eq!(
            ids,
            [
                "tt0000001",
                "trakt:9:1",
                "trakt:7:1",
                "trakt:5:1",
                "tt0000002"
            ]
        );
    }

    #[test]
    fn a_row_being_read_again_keeps_its_posters() {
        let row = |key: &str, state| Row {
            key: key.into(),
            name: String::new(),
            addon: String::new(),
            state,
            short: false,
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

    #[test]
    fn seasons_follow_each_other_and_specials_dont() {
        let episode = |season, number, day: Option<&str>| Episode {
            id: format!("tt1:{season}:{number}"),
            name: String::new(),
            season,
            number,
            about: None,
            still: None,
            released: day.map(|day| format!("{day}T00:00:00Z").parse().unwrap()),
            watched: false,
        };
        let details = Details {
            title: Title::default(),
            backdrop: None,
            runtime: None,
            genres: vec![],
            episodes: vec![
                episode(1, 1, None),
                episode(1, 2, Some("2020-01-01")),
                episode(2, 1, Some("2020-02-01")),
                episode(2, 2, Some("2030-01-01")),
                episode(0, 1, None),
            ],
        };
        let around = |video| {
            let (before, after) = details.around(video, "2026-01-01T00:00:00Z".parse().unwrap());
            let id = |episode: Option<&Episode>| episode.map_or("", |e| &e.id).to_owned();
            (id(before), id(after))
        };
        assert_eq!(around("tt1:1:1"), (String::new(), "tt1:1:2".into()));
        assert_eq!(around("tt1:1:2"), ("tt1:1:1".into(), "tt1:2:1".into()));
        assert_eq!(around("tt1:2:1"), ("tt1:1:2".into(), String::new()));
        assert_eq!(around("tt1:0:1"), (String::new(), String::new()));
        assert_eq!(around("tt1:9:9"), (String::new(), String::new()));
    }
}
