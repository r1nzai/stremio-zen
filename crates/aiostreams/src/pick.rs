//! Which result Play best takes.

use crate::Stream;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub index: usize,
    pub cached: bool,
}

/// The first cached result that plays, else the first that plays. The order is the user's own
/// ranking in AIOStreams, so nothing is scored again here. `like` asks for the release the last
/// episode was: its binge group, or else the same group's work in the same quality. It wins when
/// it's there and no less cached than the alternative.
pub fn play_best(results: &[Stream], like: Option<&Stream>) -> Option<Choice> {
    let playable = || {
        results
            .iter()
            .enumerate()
            .filter(|(_, stream)| stream.playable().is_ok())
    };
    let cached = |stream: &Stream| stream.cached == Some(true);
    let follows = |stream: &Stream| {
        like.is_some_and(|like| {
            like.binge_group.is_some() && stream.binge_group == like.binge_group
        })
    };
    let alike = |stream: &Stream| {
        like.is_some_and(|like| {
            let (one, other) = (&stream.parsed_file, &like.parsed_file);
            one.release_group.is_some()
                && one.release_group == other.release_group
                && one.resolution == other.resolution
                && one.quality == other.quality
        })
    };
    playable()
        .find(|(_, s)| follows(s) && cached(s))
        .or_else(|| playable().find(|(_, s)| alike(s) && cached(s)))
        .or_else(|| playable().find(|(_, s)| cached(s)))
        .or_else(|| playable().find(|(_, s)| follows(s) || alike(s)))
        .or_else(|| playable().next())
        .map(|(index, stream)| Choice {
            index,
            cached: cached(stream),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(url: Option<&str>, cached: Option<bool>, group: &str) -> Stream {
        Stream {
            url: url.map(str::to_owned),
            info_hash: Some("abc".into()),
            cached,
            binge_group: Some(group.into()),
            ..Default::default()
        }
    }

    #[test]
    fn takes_the_first_cached_one_that_plays() {
        let results = [
            stream(None, Some(true), "a"),
            stream(Some("https://x/1"), Some(false), "b"),
            stream(Some("https://x/2"), Some(true), "c"),
            stream(Some("https://x/3"), Some(true), "d"),
        ];
        let choice = play_best(&results, None).unwrap();
        assert_eq!((choice.index, choice.cached), (2, true));
    }

    #[test]
    fn stays_on_the_release_when_it_can() {
        let results = [
            stream(Some("https://x/1"), Some(true), "other"),
            stream(Some("https://x/2"), Some(true), "mine"),
        ];
        let mine = stream(None, None, "mine");
        assert_eq!(play_best(&results, Some(&mine)).unwrap().index, 1);
        // Cached beats the same release uncached: a wait is worse than another release.
        let results = [
            stream(Some("https://x/1"), Some(true), "other"),
            stream(Some("https://x/2"), Some(false), "mine"),
        ];
        assert_eq!(play_best(&results, Some(&mine)).unwrap().index, 0);
    }

    #[test]
    fn stays_with_the_same_group_and_quality_without_a_binge_group() {
        let by = |group: &str, resolution: &str| Stream {
            binge_group: None,
            parsed_file: crate::ParsedFile {
                release_group: Some(group.into()),
                resolution: Some(resolution.into()),
                ..Default::default()
            },
            ..stream(Some("https://x/1"), Some(true), "")
        };
        let results = [by("A", "2160p"), by("B", "2160p"), by("B", "1080p")];
        let like = by("B", "1080p");
        assert_eq!(play_best(&results, Some(&like)).unwrap().index, 2);
        assert_eq!(play_best(&results[..2], Some(&like)).unwrap().index, 0);
    }

    #[test]
    fn falls_back_to_uncached_and_then_to_nothing() {
        let results = [stream(Some("https://x/1"), None, "a")];
        assert!(!play_best(&results, None).unwrap().cached);
        assert_eq!(play_best(&[stream(None, Some(true), "a")], None), None);
    }
}
