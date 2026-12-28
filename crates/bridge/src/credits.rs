//! Who made a title and who is in it, and the links that came with it.
//!
//! Addons say it in up to four places: links by category, which is what core keeps; lists of
//! names, as Cinemeta has them; lists with roles as The Movie Database has them, which Cinemeta
//! had too; and lists with roles and photos under `app_extras`, as AIOMetadata has them. Core
//! drops all but the first, so they're read here as an answer comes in.

use std::collections::VecDeque;

use percent_encoding::percent_decode_str;
use serde::Deserialize;
use serde_json::Value;
use stremio_core::{
    constants::CATALOG_RESOURCE_NAME,
    types::{
        addon::{Descriptor, ExtraValue, ResourcePath, ResourceRequest},
        resource::Link,
    },
};
use url::Url;

use crate::Place;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub name: String,
    /// Who they play.
    pub role: Option<String>,
    pub photo: Option<Url>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Credits {
    pub directors: Vec<Person>,
    pub writers: Vec<Person>,
    pub cast: Vec<Person>,
}

impl Credits {
    pub fn is_empty(&self) -> bool {
        self.directors.is_empty() && self.writers.is_empty() && self.cast.is_empty()
    }

    fn parts(&mut self) -> [&mut Vec<Person>; 3] {
        [&mut self.directors, &mut self.writers, &mut self.cast]
    }

    /// With what `other` says of the parts this one says nothing of.
    pub(crate) fn or(mut self, mut other: Self) -> Self {
        for (own, theirs) in self.parts().into_iter().zip(other.parts()) {
            if own.is_empty() {
                std::mem::swap(own, theirs);
            }
        }
        self
    }
}

/// Where a link that came with a title leads.
#[derive(Clone, Debug, PartialEq)]
pub enum Lead {
    Search(String),
    Catalog(Place),
    /// A title's page: its type and id.
    Title(String, String),
    /// For a browser.
    Web(Url),
}

/// Something said of a title that may lead somewhere.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub name: String,
    pub to: Option<Lead>,
}

/// What the links of a title say.
#[derive(Default)]
pub(crate) struct Links {
    pub credits: Credits,
    pub genres: Vec<Named>,
    pub imdb: Option<Url>,
    pub share: Option<Url>,
    /// The other categories an addon made up, in its order.
    pub others: Vec<(String, Vec<Named>)>,
}

impl Links {
    pub fn read(links: &[Link], addons: &[Descriptor]) -> Self {
        let mut all = Self::default();
        for link in links.iter().filter(|link| !link.name.trim().is_empty()) {
            let to = lead(&link.url, addons);
            let name = one_line(&link.name);
            let person = || Person {
                name: name.clone(),
                ..Person::default()
            };
            match link.category.to_lowercase().as_str() {
                "imdb" => {
                    let theirs = |url: &&Url| {
                        let host = url.host_str().unwrap_or_default();
                        url.scheme() == "https" && (host == "imdb.com" || host == "www.imdb.com")
                    };
                    all.imdb = Some(&link.url).filter(theirs).cloned();
                }
                "share" => all.share = Some(link.url.clone()).filter(|url| url.scheme() == "https"),
                "genres" | "genre" => all.genres.push(Named { name, to }),
                "cast" | "actors" | "actor" => put(&mut all.credits.cast, person()),
                "directors" | "director" => put(&mut all.credits.directors, person()),
                "writers" | "writer" => put(&mut all.credits.writers, person()),
                _ => {
                    let named = Named { name, to };
                    let of = |(category, _): &&mut (String, _)| *category == link.category;
                    match all.others.iter_mut().find(of) {
                        Some((_, there)) => there.push(named),
                        None => all.others.push((link.category.clone(), vec![named])),
                    }
                }
            }
        }
        all
    }
}

/// Names are drawn in lines, and an addon can send anything.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Each person once.
fn put(people: &mut Vec<Person>, person: Person) {
    if !people.iter().any(|there| there.name == person.name) {
        people.push(person);
    }
}

/// Stremio's own links (`stremio:///search?search=...` and the like), and those to the web.
pub(crate) fn lead(url: &Url, addons: &[Descriptor]) -> Option<Lead> {
    if url.scheme() == "https" {
        return Some(Lead::Web(url.clone()));
    }
    if url.scheme() != "stremio" || url.host().is_some_and(|host| !host.to_string().is_empty()) {
        return None;
    }
    let decoded = |part: &str| percent_decode_str(part).decode_utf8_lossy().into_owned();
    let mut parts = url.path().split('/').skip(1).map(decoded);
    match parts.next()?.as_str() {
        "search" => {
            let mut pairs = url.query_pairs();
            let asked = pairs.find(|(name, _)| name == "search" || name == "query")?;
            Some(Lead::Search(asked.1.into_owned()))
        }
        "discover" => {
            let base = Url::parse(&parts.next()?).ok()?;
            // It only leads somewhere while its addon is there.
            let addon = addons.iter().find(|addon| addon.transport_url == base)?;
            let (kind, id) = (parts.next()?, parts.next()?);
            let mut catalogs = addon.manifest.catalogs.iter();
            catalogs.find(|catalog| catalog.r#type == kind && catalog.id == id)?;
            let extra = url.query_pairs().map(|(name, value)| ExtraValue {
                name: name.into_owned(),
                value: value.into_owned(),
            });
            Some(Lead::Catalog(Place(ResourceRequest {
                path: ResourcePath {
                    resource: CATALOG_RESOURCE_NAME.to_owned(),
                    r#type: kind,
                    id,
                    extra: extra.collect(),
                },
                base,
            })))
        }
        "detail" | "metadetails" => Some(Lead::Title(parts.next()?, parts.next()?)),
        _ => None,
    }
}

/// A link of Stremio's own to where `lead` leads, if it's a title's page.
pub fn link_to(lead: &Lead) -> Option<String> {
    let Lead::Title(kind, id) = lead else {
        return None;
    };
    let mut link = Url::parse("stremio:///detail").expect("it's an address");
    link.path_segments_mut().ok()?.push(kind).push(id);
    Some(link.into())
}

/// What the last few titles' answers said beyond what core keeps, by who was asked.
#[derive(Default)]
pub(crate) struct Told(VecDeque<(String, Credits)>);

/// The spotlight looks at a dozen titles by itself, each asked of every addon that may know it, and
/// core doesn't ask again for the one that's open.
const TOLD: usize = 120;

impl Told {
    /// Reads it out of `body`, if `url` asked about a title.
    pub fn hear(&mut self, url: &Url, body: &[u8]) {
        if !url.path().contains("/meta/") {
            return;
        }
        let key = url.to_string();
        self.0.retain(|(there, _)| *there != key);
        let answer = serde_json::from_slice::<Answer>(body);
        let credits = answer.map_or_else(|_| Credits::default(), |answer| credits(answer.meta));
        if !credits.is_empty() {
            self.0.push_front((key, credits));
            self.0.truncate(TOLD);
        }
    }

    /// `known` is what the links said: without photos, so it only fills in. What's read stays
    /// longest.
    pub fn with(&mut self, request: &ResourceRequest, known: Credits) -> Credits {
        let key = address(request);
        let told = self
            .0
            .iter()
            .position(|(there, _)| Some(there) == key.as_ref());
        let Some(told) = told.and_then(|at| self.0.remove(at)) else {
            return known;
        };
        let credits = told.1.clone();
        self.0.push_front(told);
        credits.or(known)
    }
}

/// Where core asks for it.
fn address(request: &ResourceRequest) -> Option<String> {
    let mut url = request.base.clone();
    let base = url.path().strip_suffix("/manifest.json")?.to_owned();
    url.set_path(&base);
    let path = &request.path;
    let id = format!("{}.json", path.id);
    let whole = format!("{url}/");
    let encoded = [&path.resource, &path.r#type, &id].map(|part| {
        percent_encoding::utf8_percent_encode(
            part,
            stremio_core::constants::URI_COMPONENT_ENCODE_SET,
        )
        .to_string()
    });
    Some(Url::parse(&(whole + &encoded.join("/"))).ok()?.to_string())
}

/// Hundreds of episodes may come with it, which aren't read here.
#[derive(Deserialize)]
struct Answer {
    meta: Said,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Said {
    directors: Value,
    director: Value,
    writers: Value,
    writer: Value,
    cast: Value,
    actors: Value,
    credits_cast: Value,
    credits_crew: Value,
    app_extras: Value,
}

fn credits(meta: Said) -> Credits {
    let either = |one: &Value, other: &Value| {
        let found = people(one);
        if found.is_empty() {
            people(other)
        } else {
            found
        }
    };
    let read = |of: &Said| Credits {
        directors: either(&of.directors, &of.director),
        writers: either(&of.writers, &of.writer),
        cast: either(&of.cast, &of.actors),
    };
    let crew = |jobs: &[&str]| {
        let all = meta.credits_crew.as_array().into_iter().flatten();
        let done = |one: &&Value| one["job"].as_str().is_some_and(|job| jobs.contains(&job));
        people(&all.filter(done).cloned().collect())
    };
    // With roles, so before the names alone.
    let plain = Credits {
        cast: people(&meta.credits_cast),
        ..Credits::default()
    };
    let plain = plain.or(read(&meta)).or(Credits {
        directors: crew(&["Director"]),
        writers: crew(&["Writer", "Screenplay", "Teleplay"]),
        cast: vec![],
    });
    let extras: Said = serde_json::from_value(meta.app_extras).unwrap_or_default();
    read(&extras).or(plain)
}

/// A list of names, of names with more about them, or names in one text.
fn people(value: &Value) -> Vec<Person> {
    let mut found = vec![];
    match value {
        Value::String(names) => {
            for name in names.split(',') {
                found.extend(person(&Value::String(name.into())));
            }
        }
        Value::Array(all) => found.extend(all.iter().filter_map(person)),
        _ => {}
    }
    let mut once = vec![];
    for person in found {
        put(&mut once, person);
    }
    once
}

fn person(value: &Value) -> Option<Person> {
    let text = |names: &[&str]| {
        let mut found = names.iter().filter_map(|name| value[*name].as_str());
        found.find(|text| !text.trim().is_empty()).map(str::trim)
    };
    let name = value.as_str().map(str::trim).or_else(|| text(&["name"]))?;
    let photo = text(&["photo", "profile", "image"]).and_then(|link| Url::parse(link).ok());
    (!name.is_empty() && name != "N/A").then(|| Person {
        name: one_line(name),
        role: text(&["character", "role"]).map(one_line),
        photo: photo.filter(|link| matches!(link.scheme(), "https" | "http")),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn credits(meta: Value) -> Credits {
        super::credits(serde_json::from_value(meta).unwrap())
    }

    fn names(people: &[Person]) -> Vec<&str> {
        people.iter().map(|person| &*person.name).collect()
    }

    fn request() -> ResourceRequest {
        ResourceRequest::new(
            Url::parse("https://one.example/me%20too/manifest.json").unwrap(),
            ResourcePath::without_extra("meta", "movie", "tmdb:12"),
        )
    }

    #[test]
    fn reads_names_roles_and_photos_wherever_they_are() {
        // As Cinemeta has them.
        let plain = credits(json!({
            "director": ["A One"], "writer": "B Two, C Three", "cast": ["D Four", "E\n Five", "D Four"],
        }));
        assert_eq!(names(&plain.directors), ["A One"]);
        assert_eq!(names(&plain.writers), ["B Two", "C Three"]);
        assert_eq!(names(&plain.cast), ["D Four", "E Five"]);
        // As AIOMetadata has them, with less in the old places.
        let rich = credits(json!({
            "cast": ["D Four"], "writer": ["B Two"],
            "app_extras": {"cast": [
                {"name": "D Four", "character": "The baker", "photo": "https://pictures.example/4.jpg"},
                {"name": "E Five", "character": "", "photo": null},
                {"character": "Nobody"},
            ], "directors": [], "writers": null},
        }));
        assert_eq!(names(&rich.cast), ["D Four", "E Five"]);
        assert_eq!(rich.cast[0].role.as_deref(), Some("The baker"));
        assert!(rich.cast[0].photo.is_some() && rich.cast[1].photo.is_none());
        assert_eq!(names(&rich.writers), ["B Two"]);
        assert!(credits(json!({"cast": null, "director": "N/A"})).is_empty());
        // As The Movie Database has them.
        let theirs = credits(json!({
            "cast": null, "director": null, "links": [],
            "credits_cast": [{"name": "D Four", "character": "The baker", "profile_path": "/4.jpg", "id": 4}],
            "credits_crew": [
                {"name": "A One", "job": "Director", "department": "Directing"},
                {"name": "B Two", "job": "Screenplay", "department": "Writing"},
                {"name": "C Three", "job": "Gaffer", "department": "Lighting"},
            ],
        }));
        assert_eq!(names(&theirs.cast), ["D Four"]);
        assert_eq!(theirs.cast[0].role.as_deref(), Some("The baker"));
        assert_eq!(names(&theirs.directors), ["A One"]);
        assert_eq!(names(&theirs.writers), ["B Two"]);
    }

    #[test]
    fn finds_what_an_answer_said_by_who_was_asked() {
        let mut told = Told::default();
        let url = Url::parse("https://one.example/me%20too/meta/movie/tmdb%3A12.json").unwrap();
        told.hear(&url, br#"{"meta": {"cast": ["D Four"]}}"#);
        let known = Credits {
            directors: vec![Person {
                name: "A One".into(),
                ..Person::default()
            }],
            ..Credits::default()
        };
        let all = told.with(&request(), known.clone());
        assert_eq!(names(&all.cast), ["D Four"]);
        assert_eq!(names(&all.directors), ["A One"]);
        // It says so no more.
        told.hear(&url, br#"{"meta": {}}"#);
        assert_eq!(told.with(&request(), known.clone()), known);
        let streams = Url::parse("https://one.example/stream/movie/tt1.json").unwrap();
        told.hear(&streams, br#"{"meta": {"cast": ["D Four"]}}"#);
        assert!(told.0.is_empty());
    }

    #[test]
    fn keeps_what_the_open_title_said_while_others_are_looked_at() {
        let mut told = Told::default();
        let said = br#"{"meta": {"cast": ["D Four"]}}"#;
        let url = |id: &str| {
            Url::parse(&format!(
                "https://one.example/me%20too/meta/movie/{id}.json"
            ))
            .unwrap()
        };
        told.hear(&url("tmdb%3A12"), said);
        // A spotlight's titles, each asked of four addons.
        for n in 0..2 * TOLD {
            told.hear(&url(&format!("tt{n}")), said);
            if n % 48 == 47 {
                let all = told.with(&request(), Credits::default());
                assert_eq!(names(&all.cast), ["D Four"], "after {n}");
            }
        }
        assert_eq!(told.0.len(), TOLD);
    }

    #[test]
    fn sorts_links_by_what_they_are() {
        let link = |category: &str, name: &str, url: &str| Link {
            name: name.into(),
            category: category.into(),
            url: Url::parse(url).unwrap(),
        };
        let all = Links::read(
            &[
                link("Cast", "D Four", "stremio:///search?search=D%20Four"),
                link("Genres", "Drama", "stremio:///discover"),
                link("imdb", "8.1", "https://imdb.com/title/tt1"),
                link("share", "Film", "https://www.strem.io/s/movie/film-1"),
                link("Franchise", "More", "stremio:///detail/movie/tt2"),
                link("Franchise", "A page", "https://more.example/"),
                link("Franchise", "Not here", "http://plain.example/"),
            ],
            &[],
        );
        assert_eq!(names(&all.credits.cast), ["D Four"]);
        assert_eq!(all.genres[0].to, None);
        assert!(all.imdb.is_some() && all.share.is_some());
        let [(category, more)] = &all.others[..] else {
            panic!("{:?}", all.others);
        };
        assert_eq!((category.as_str(), more.len()), ("Franchise", 3));
        assert_eq!(more[0].to, Some(Lead::Title("movie".into(), "tt2".into())));
        assert!(matches!(more[1].to, Some(Lead::Web(_))));
        assert_eq!(more[2].to, None);
        let searched = lead(
            &Url::parse("stremio:///search?search=D%20Four").unwrap(),
            &[],
        );
        assert_eq!(searched, Some(Lead::Search("D Four".into())));
    }
}
