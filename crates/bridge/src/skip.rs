//! When the opening titles and the credits are, as Stremio knows it from others who watched.

use stremio_core::models::common::Loadable;

use crate::AppModel;

/// Seconds from the start, for a file exactly as long as the one that plays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkipTimes {
    /// Stremio has been asked, which core does for an account with premium alone.
    pub asked: bool,
    /// It has answered, with or without them.
    pub answered: bool,
    pub titles: Option<(f64, f64)>,
    pub credits: Option<f64>,
}

impl AppModel {
    pub fn skip_times(&self) -> SkipTimes {
        let seconds = |ms: u64| ms as f64 / 1000.0;
        // Core has picked those for this length out of all that came.
        let known = self.player.intro_outro.as_ref();
        SkipTimes {
            asked: self.player.skip_gaps.is_some(),
            answered: matches!(&self.player.skip_gaps, Some((_, answer)) if !matches!(answer, Loadable::Loading)),
            titles: known
                .and_then(|known| known.intro.as_ref())
                .map(|titles| (seconds(titles.from), seconds(titles.to))),
            credits: known.and_then(|known| known.outro).map(seconds),
        }
    }
}
