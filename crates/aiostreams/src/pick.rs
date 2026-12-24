//! Which release Play takes.

use serde::{Deserialize, Serialize};

use crate::Stream;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub index: usize,
    pub cached: bool,
}

/// The first cached result that plays, else the first that plays. The order is the user's own
/// ranking in AIOStreams, so nothing is scored again here.
pub fn play_best(results: &[Stream]) -> Option<Choice> {
    let cached = playable(results).find(|(_, stream)| is_cached(stream));
    cached.or_else(|| playable(results).next()).map(choice)
}

fn playable(results: &[Stream]) -> impl Iterator<Item = (usize, &Stream)> {
    let all = results.iter().enumerate();
    all.filter(|(_, stream)| stream.playable().is_ok())
}

fn is_cached(stream: &Stream) -> bool {
    stream.cached == Some(true)
}

fn choice((index, stream): (usize, &Stream)) -> Choice {
    Choice {
        index,
        cached: is_cached(stream),
    }
}

/// A release, by what it will still have when it's found again: its links change every time.
/// There's nothing secret in it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    filename: Option<String>,
    info_hash: Option<String>,
    binge_group: Option<String>,
    /// The debrid service.
    service: Option<String>,
    addon: Option<String>,
    resolution: Option<String>,
    quality: Option<String>,
    release_group: Option<String>,
    visual_tags: Vec<String>,
    languages: Vec<String>,
    cached: bool,
}

/// How near what's there comes to a release that was played before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Again {
    /// Another release, as large and from the same service.
    Close,
    /// Another episode of the same release.
    Same,
    /// The very file.
    File,
}

impl From<&Stream> for Known {
    fn from(stream: &Stream) -> Self {
        let file = &stream.parsed_file;
        Self {
            filename: stream.filename.clone(),
            info_hash: stream.info_hash.clone(),
            binge_group: stream.binge_group.clone(),
            service: stream.service.clone(),
            addon: stream.addon.clone(),
            resolution: file.resolution.clone(),
            quality: file.quality.clone(),
            release_group: file.release_group.clone(),
            visual_tags: file.visual_tags.clone(),
            languages: file.languages.clone(),
            cached: is_cached(stream),
        }
    }
}

/// Both have it, and it's the same.
fn both<T: PartialEq>(one: &Option<T>, other: &Option<T>) -> bool {
    one.is_some() && one == other
}

impl Known {
    /// How near `stream` is. None for one that has little in common with it.
    fn nearness(&self, stream: &Stream) -> Option<Again> {
        let file = &stream.parsed_file;
        let service = self.service == stream.service;
        let size = self.resolution == file.resolution;
        // A season in one torrent has one hash, so that alone says nothing of the file.
        if both(&self.filename, &stream.filename) {
            return Some(if service { Again::File } else { Again::Same });
        }
        // What's in a binge group is up to the settings in AIOStreams: it can be as little as a
        // place in the list.
        let made = both(&self.release_group, &file.release_group) && self.quality == file.quality;
        let follows = both(&self.binge_group, &stream.binge_group) || made;
        match (
            service && size,
            follows || both(&self.info_hash, &stream.info_hash),
        ) {
            (true, true) => Some(Again::Same),
            (true, false) => Some(Again::Close),
            _ => None,
        }
    }

    /// Between releases that are as near as each other: what they have in common, what matters
    /// more first.
    fn alike(&self, stream: &Stream) -> [bool; 6] {
        let file = &stream.parsed_file;
        [
            both(&self.release_group, &file.release_group),
            self.quality == file.quality,
            both(&self.binge_group, &stream.binge_group),
            self.languages == file.languages,
            self.visual_tags == file.visual_tags,
            self.addon == stream.addon,
        ]
    }

    /// The release among `results`, or what comes nearest. A cached one wins over a nearer one
    /// that isn't: a wait is worse than another release. Unless it wasn't cached when it was
    /// chosen either.
    pub fn find(&self, results: &[Stream]) -> Option<(Choice, Again)> {
        let any = playable(results).any(|(_, stream)| is_cached(stream));
        let ready = |stream: &Stream, again: Again| {
            is_cached(stream) || !any || !self.cached && again == Again::File
        };
        let mut found: Option<(Choice, Again, [bool; 6])> = None;
        for (index, stream) in playable(results) {
            let Some(again) = self.nearness(stream).filter(|a| ready(stream, *a)) else {
                continue;
            };
            let alike = self.alike(stream);
            // In the order of the list where nothing else tells them apart.
            if found.is_none_or(|(_, was, before)| (again, alike) > (was, before)) {
                found = Some((choice((index, stream)), again, alike));
            }
        }
        found.map(|(choice, again, _)| (choice, again))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(url: Option<&str>, cached: Option<bool>, name: &str) -> Stream {
        Stream {
            url: url.map(str::to_owned),
            info_hash: Some(format!("hash of {name}")),
            cached,
            filename: Some(name.into()),
            ..Default::default()
        }
    }

    /// "service resolution group", cached.
    fn made(what: &str, name: &str) -> Stream {
        let parts: Vec<_> = what.split(' ').map(|part| Some(part.to_owned())).collect();
        Stream {
            service: parts[0].clone(),
            parsed_file: crate::ParsedFile {
                resolution: parts[1].clone(),
                release_group: parts[2].clone(),
                ..Default::default()
            },
            ..stream(Some("https://x/1"), Some(true), name)
        }
    }

    fn find(like: &Stream, results: &[Stream]) -> Option<(usize, Again)> {
        let found = Known::from(like).find(results);
        found.map(|(choice, again)| (choice.index, again))
    }

    #[test]
    fn takes_the_first_cached_one_that_plays() {
        let results = [
            stream(None, Some(true), "a"),
            stream(Some("https://x/1"), Some(false), "b"),
            stream(Some("https://x/2"), Some(true), "c"),
            stream(Some("https://x/3"), Some(true), "d"),
        ];
        let choice = play_best(&results).unwrap();
        assert_eq!((choice.index, choice.cached), (2, true));
    }

    #[test]
    fn falls_back_to_uncached_and_then_to_nothing() {
        let results = [stream(Some("https://x/1"), None, "a")];
        assert!(!play_best(&results).unwrap().cached);
        assert_eq!(play_best(&[stream(None, Some(true), "a")]), None);
    }

    #[test]
    fn finds_the_file_that_was_chosen_among_its_likes() {
        let mine = made("torbox 1080p B", "film.b.mkv");
        let results = [
            made("torbox 2160p A", "film.a.mkv"),
            made("torbox 1080p B", "film.b.extended.mkv"),
            made("realdebrid 1080p B", "film.b.mkv"),
            made("torbox 1080p B", "film.b.mkv"),
        ];
        assert_eq!(find(&mine, &results), Some((3, Again::File)));
        // Without it: the same file from elsewhere, or the same release there, as the list has it.
        assert_eq!(find(&mine, &results[..3]), Some((1, Again::Same)));
        // What's written down and read again is the same.
        let kept = serde_json::to_string(&Known::from(&mine)).unwrap();
        assert!(!kept.contains("https://"), "{kept}");
        let again: Known = serde_json::from_str(&kept).unwrap();
        assert_eq!(again, Known::from(&mine));
    }

    #[test]
    fn stays_with_the_service_and_the_size_when_its_gone() {
        let mine = made("torbox 1080p B", "s1e1.b.mkv");
        let results = [
            made("realdebrid 1080p C", "s1e2.c.mkv"),
            made("torbox 2160p C", "s1e2.c.4k.mkv"),
            made("torbox 1080p D", "s1e2.d.mkv"),
            made("torbox 1080p B", "s1e2.b.mkv"),
        ];
        assert_eq!(find(&mine, &results), Some((3, Again::Same)));
        assert_eq!(find(&mine, &results[..3]), Some((2, Again::Close)));
        assert_eq!(find(&mine, &results[..2]), None);
    }

    #[test]
    fn a_binge_group_alone_isnt_enough() {
        let grouped = |what, name| Stream {
            binge_group: Some("aio|1".into()),
            ..made(what, name)
        };
        let mine = grouped("torbox 1080p B", "s1e1.mkv");
        let results = [
            grouped("torbox 2160p A", "s1e2.a.mkv"),
            grouped("torbox 1080p A", "s1e2.c.mkv"),
        ];
        assert_eq!(find(&mine, &results), Some((1, Again::Same)));
        assert_eq!(find(&mine, &results[..1]), None);
    }

    #[test]
    fn a_wait_is_worse_than_another_release() {
        let mine = made("torbox 1080p B", "b.mkv");
        let not = |stream: &Stream| Stream {
            cached: Some(false),
            ..stream.clone()
        };
        let results = [made("torbox 1080p A", "a.mkv"), not(&mine)];
        assert_eq!(find(&mine, &results), Some((0, Again::Close)));
        // Nothing is cached, or it wasn't when it was chosen.
        assert_eq!(find(&mine, &results[1..]), Some((0, Again::File)));
        assert_eq!(find(&not(&mine), &results), Some((1, Again::File)));
    }
}
