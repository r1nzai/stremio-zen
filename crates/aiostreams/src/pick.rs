//! Which release Play takes.

use serde::{Deserialize, Serialize};

use crate::Stream;

/// The place in the list of the first cached result, else of the first that may play at once. The
/// order is the user's own ranking in AIOStreams, so nothing is scored again here.
pub fn play_best(results: &[Stream]) -> Option<usize> {
    let cached = ready(results).find(|(_, stream)| is_cached(stream));
    let best = cached.or_else(|| ready(results).next());
    best.map(|(index, _)| index)
}

/// What plays when it's pressed: nothing that the debrid service has yet to get.
fn ready(results: &[Stream]) -> impl Iterator<Item = (usize, &Stream)> {
    let all = results.iter().enumerate();
    all.filter(|(_, stream)| stream.playable().is_ok() && !stream.is_to_be_cached())
}

fn is_cached(stream: &Stream) -> bool {
    stream.cached == Some(true)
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

    /// The release among those of `results` that play at once, or what comes nearest. A cached one
    /// wins over a nearer one of which that isn't known, unless it's the very file.
    pub fn find(&self, results: &[Stream]) -> Option<(usize, Again)> {
        let any = ready(results).any(|(_, stream)| is_cached(stream));
        let may = |stream: &Stream, again: Again| is_cached(stream) || !any || again == Again::File;
        let mut found: Option<(usize, Again, [bool; 6])> = None;
        for (index, stream) in ready(results) {
            let Some(again) = self.nearness(stream).filter(|a| may(stream, *a)) else {
                continue;
            };
            let alike = self.alike(stream);
            // In the order of the list where nothing else tells them apart.
            if found.is_none_or(|(_, was, before)| (again, alike) > (was, before)) {
                found = Some((index, again, alike));
            }
        }
        found.map(|(index, again, _)| (index, again))
    }

    /// Whether `stream` is this very file, from the same service.
    pub fn is(&self, stream: &Stream) -> bool {
        // Files of one name can be in two torrents.
        let another = self.info_hash.is_some()
            && stream.info_hash.is_some()
            && self.info_hash != stream.info_hash;
        !another && self.nearness(stream) == Some(Again::File)
    }

    /// Whether `stream` is cached with it: this very file, or another of the same torrent, as a
    /// service gets all of one at once. A torrent that isn't cached yet is often called something
    /// else than the file that's found in it later.
    pub fn comes_with(&self, stream: &Stream) -> bool {
        let (own, other) = (&self.info_hash, &stream.info_hash);
        let torrent = own.as_ref().zip(other.as_ref());
        match torrent {
            Some((own, other)) => own.eq_ignore_ascii_case(other) && self.service == stream.service,
            None => self.is(stream),
        }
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
        Known::from(like).find(results)
    }

    #[test]
    fn takes_the_first_cached_one_that_plays() {
        let results = [
            stream(None, Some(true), "a"),
            stream(Some("https://x/1"), Some(false), "b"),
            stream(Some("https://x/2"), Some(true), "c"),
            stream(Some("https://x/3"), Some(true), "d"),
        ];
        assert_eq!(play_best(&results), Some(2));
    }

    #[test]
    fn falls_back_to_what_doesnt_say_and_never_to_what_isnt_cached() {
        let results = [
            stream(Some("https://x/1"), Some(false), "a"),
            stream(Some("https://x/2"), None, "b"),
        ];
        assert_eq!(play_best(&results), Some(1));
        assert_eq!(play_best(&results[..1]), None);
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
    fn what_isnt_cached_is_never_taken() {
        let mine = made("torbox 1080p B", "b.mkv");
        let as_known = |cached| Stream {
            cached,
            ..mine.clone()
        };
        let other = made("torbox 1080p A", "a.mkv");
        let results = [other.clone(), as_known(Some(false))];
        assert_eq!(find(&mine, &results), Some((0, Again::Close)));
        assert_eq!(find(&mine, &results[1..]), None);
        // Its addon doesn't say: it's still what was chosen.
        let results = [other, as_known(None)];
        assert_eq!(find(&mine, &results), Some((1, Again::File)));
    }

    #[test]
    fn knows_a_file_again_when_its_there() {
        let mine = made("torbox 1080p B", "b.mkv");
        assert!(Known::from(&mine).is(&mine));
        assert!(!Known::from(&mine).is(&made("realdebrid 1080p B", "b.mkv")));
        assert!(!Known::from(&mine).is(&made("torbox 1080p B", "c.mkv")));
        let elsewhere = Stream {
            info_hash: Some("another".into()),
            ..mine.clone()
        };
        assert!(!Known::from(&mine).is(&elsewhere));
    }
}
