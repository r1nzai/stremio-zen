//! What was searched for, which core keeps; and what a text in the search box can be besides
//! words: the link of a title or of an addon.

use std::sync::atomic::Ordering;

use percent_encoding::percent_decode_str;
use stremio_core::{runtime::msg::ActionCtx, types::addon::Descriptor};
use url::Url;

use crate::{AppModel, Bridge, Lead, addon_link, credits::lead};

/// So many of them are worth reading through.
const SHOWN: usize = 12;

/// What a pasted link leads to.
#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Pasted {
    /// A title by its IMDb id, of a kind that nobody has said.
    Imdb(String),
    Addon(Url),
    /// One of Stremio's own.
    Lead(Lead),
    /// Any other: a video, as far as anybody can tell. Often a credential.
    Video(Url),
}

/// What a link of Stremio's asks for that another program opened, such as a browser.
#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Called {
    /// An addon to look at.
    Addon(Url),
    /// A title's page, and which of its episodes.
    Title(String, String, Option<String>),
    Lead(Lead),
    /// One of the app's pages, by Stremio's name for it.
    Page(String),
}

/// `tt0111161`, and nothing round it.
fn imdb_id(text: &str) -> Option<String> {
    let digits = text.strip_prefix("tt")?;
    let is_one = (7..=10).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    is_one.then(|| text.to_owned())
}

impl AppModel {
    /// The latest first. What was only on the way to the next one isn't there: every pause in
    /// typing searches.
    fn searched(&self) -> Vec<String> {
        let items = &self.ctx.search_history.items;
        let mut all: Vec<_> = items.iter().filter(|(text, _)| !text.is_empty()).collect();
        all.sort_by(|(_, one), (_, other)| other.cmp(one));
        let mut kept: Vec<String> = vec![];
        for (text, _) in all {
            let begins = |later: &String| later.to_lowercase().starts_with(&text.to_lowercase());
            if !kept.iter().any(begins) {
                kept.push(text.clone());
            }
            if kept.len() == SHOWN {
                break;
            }
        }
        kept
    }

    /// What `link` asks for. Whoever made it isn't known: nothing is changed by it alone.
    pub fn called(&self, link: &str) -> Option<Called> {
        called(link, &self.ctx.profile.addons)
    }

    /// What `text` leads to, if it's more than words to search for.
    pub fn pasted(&self, text: &str) -> Option<Pasted> {
        pasted(text, &self.ctx.profile.addons)
    }
}

/// What `text` leads to, if it's more than words to search for.
fn pasted(text: &str, addons: &[Descriptor]) -> Option<Pasted> {
    let text = text.trim();
    if let Some(id) = imdb_id(text) {
        return Some(Pasted::Imdb(id));
    }
    let url = Url::parse(text).ok()?;
    let host = url.host_str().unwrap_or_default();
    let parts = || url.path_segments().into_iter().flatten();
    match (url.scheme(), host) {
        ("stremio", "") => lead(&url, addons).map(Pasted::Lead),
        ("https", "imdb.com" | "www.imdb.com" | "m.imdb.com") => {
            parts().find_map(imdb_id).map(Pasted::Imdb)
        }
        // `https://web.stremio.com/#/detail/movie/tt0111161`
        ("https", "web.stremio.com" | "app.strem.io") => {
            let own = Url::parse(&format!("stremio://{}", url.fragment()?)).ok()?;
            lead(&own, addons).map(Pasted::Lead)
        }
        // `https://www.strem.io/s/movie/the-shawshank-redemption-0111161`
        ("https", "strem.io" | "www.strem.io") if parts().next() == Some("s") => {
            let id = imdb_id(&format!("tt{}", parts().last()?.rsplit('-').next()?))?;
            let kind = parts().nth(1)?.to_owned();
            Some(Pasted::Lead(Lead::Title(kind, id)))
        }
        _ if url.scheme() == "stremio"
            || url.path().ends_with("/manifest.json")
            || url.path().ends_with("/configure") =>
        {
            addon_link(text).map(Pasted::Addon)
        }
        ("http" | "https", _) if url.path().len() > 1 => Some(Pasted::Video(url)),
        _ => None,
    }
}

fn called(link: &str, addons: &[Descriptor]) -> Option<Called> {
    let url = Url::parse(link.trim()).ok()?;
    if url.scheme() != "stremio" {
        return None;
    }
    if url.host_str().is_some_and(|host| !host.is_empty()) {
        return addon_link(link).map(Called::Addon);
    }
    match lead(&url, addons) {
        Some(Lead::Title(kind, id)) => {
            let video = url.path_segments()?.nth(3).filter(|part| !part.is_empty());
            let video = video.map(|part| percent_decode_str(part).decode_utf8_lossy().into_owned());
            Some(Called::Title(kind, id, video))
        }
        Some(lead) => Some(Called::Lead(lead)),
        None => Some(Called::Page(url.path_segments()?.next()?.to_owned())),
    }
}

impl Bridge {
    /// What was searched for before, the latest first.
    pub fn searched(&self) -> Vec<String> {
        if self.searches_hidden.load(Ordering::SeqCst) {
            return vec![];
        }
        self.read(AppModel::searched)
    }

    /// Takes them out of sight, or puts them back. Core can't bring back what it has forgotten.
    pub fn hide_searches(&self, hide: bool) {
        self.searches_hidden.store(hide, Ordering::SeqCst);
    }

    /// Forgets those that are out of sight, if they are. The next search does it too, and so does
    /// whoever leaves: another profile's aren't touched.
    pub fn forget_searches(&self) {
        if self.searches_hidden.swap(false, Ordering::SeqCst) {
            self.act(ActionCtx::ClearSearchHistory);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_from_elsewhere_opens_a_page_and_nothing_more() {
        let read = |link: &str| called(link, &[]);
        let title = |video: Option<&str>| {
            Some(Called::Title(
                "series".into(),
                "tt0903747".into(),
                video.map(Into::into),
            ))
        };
        assert_eq!(read("stremio:///detail/series/tt0903747"), title(None));
        let episode = title(Some("tt0903747:2:3"));
        for link in [
            "stremio:///detail/series/tt0903747/tt0903747:2:3",
            "stremio:///detail/series/tt0903747/tt0903747%3A2%3A3",
        ] {
            assert_eq!(read(link), episode, "{link}");
        }
        assert_eq!(
            read("stremio:///search?search=dune"),
            Some(Called::Lead(Lead::Search("dune".into())))
        );
        let addon = read("stremio://one.example/manifest.json");
        assert!(matches!(addon, Some(Called::Addon(_))));
        assert_eq!(
            read("stremio:///library"),
            Some(Called::Page("library".into()))
        );
        assert_eq!(read("https://one.example/film.mkv"), None);
        assert_eq!(read("file:///C:/film.mkv"), None);
        assert_eq!(read(""), None);
        let there = Lead::Title("series".into(), "kitsu:1/2".into());
        let link = crate::link_to(&there).unwrap();
        assert_eq!(
            read(&link),
            Some(Called::Title("series".into(), "kitsu:1/2".into(), None))
        );
    }

    #[test]
    fn reads_what_a_pasted_text_leads_to() {
        let read = |text: &str| pasted(text, &[]);
        let imdb = |id: &str| Some(Pasted::Imdb(id.to_owned()));
        assert_eq!(read(" tt0111161 "), imdb("tt0111161"));
        assert_eq!(
            read("https://www.imdb.com/title/tt0111161/?ref_=x"),
            imdb("tt0111161")
        );
        let title = |kind: &str| {
            Some(Pasted::Lead(Lead::Title(
                kind.to_owned(),
                "tt0111161".to_owned(),
            )))
        };
        for link in [
            "stremio:///detail/movie/tt0111161",
            "https://web.stremio.com/#/detail/movie/tt0111161",
            "https://www.strem.io/s/movie/the-shawshank-redemption-0111161",
        ] {
            assert_eq!(read(link), title("movie"), "{link}");
        }
        for link in [
            "stremio://one.example/manifest.json",
            "https://one.example/configure",
        ] {
            assert!(matches!(read(link), Some(Pasted::Addon(_))), "{link}");
        }
        let video = "https://one.example/a.key/A.Film.mkv?download=1";
        assert!(matches!(read(video), Some(Pasted::Video(_))));
        for words in [
            "ttyl",
            "tt12",
            "the wire",
            "https://one.example/",
            "alien: covenant",
        ] {
            assert_eq!(read(words), None, "{words}");
        }
    }
}
