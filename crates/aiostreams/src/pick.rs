//! Which result Play best takes.

use crate::Stream;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub index: usize,
    pub cached: bool,
}

/// The first cached result that plays, else the first that plays. The order is the user's own
/// ranking in AIOStreams, so nothing is scored again here. `binge_group` asks for the release the
/// last episode was: it wins when it's there and no less cached than the alternative.
pub fn play_best(results: &[Stream], binge_group: Option<&str>) -> Option<Choice> {
    let playable = || {
        results
            .iter()
            .enumerate()
            .filter(|(_, stream)| stream.playable().is_ok())
    };
    let cached = |stream: &Stream| stream.cached == Some(true);
    let same = |stream: &Stream| {
        binge_group.is_some() && stream.binge_group.as_deref() == binge_group
    };
    playable()
        .find(|(_, s)| same(s) && cached(s))
        .or_else(|| playable().find(|(_, s)| cached(s)))
        .or_else(|| playable().find(|(_, s)| same(s)))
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
        assert_eq!(play_best(&results, Some("mine")).unwrap().index, 1);
        // Cached beats the same release uncached: a wait is worse than another release.
        let results = [
            stream(Some("https://x/1"), Some(true), "other"),
            stream(Some("https://x/2"), Some(false), "mine"),
        ];
        assert_eq!(play_best(&results, Some("mine")).unwrap().index, 0);
    }

    #[test]
    fn falls_back_to_uncached_and_then_to_nothing() {
        let results = [stream(Some("https://x/1"), None, "a")];
        assert!(!play_best(&results, None).unwrap().cached);
        assert_eq!(play_best(&[stream(None, Some(true), "a")], None), None);
    }
}
