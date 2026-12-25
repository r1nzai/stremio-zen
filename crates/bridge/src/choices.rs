//! What was chosen while watching, for the next time: the release, the sound and the subtitles of a
//! title, and when a release's subtitles show.
//!
//! Core has a place for this too, but only finds it again for a stream with the same link, and a
//! debrid service gives a new one each time. So it's a file of our own, on this machine alone.
//! What was seen of a series that core can't say later ([`crate::marks`]) is in it too.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use stremio_core::runtime::{Env, EnvFutureExt};

use crate::{Bridge, DesktopEnv, Order};

/// Our own file beside core's.
pub(crate) const CHOICES: &str = "stremio_zen_choices";
/// The oldest go first.
const TITLES: usize = 400;
const RELEASES: usize = 400;

/// A track, by what the next episode's will have in common with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picked {
    /// As `subtitles::language::code` has it.
    pub lang: String,
    /// What it's called in the file.
    pub title: String,
    /// The addon it's from. Empty for one that's in the file.
    pub from: String,
}

/// Chosen for a film, or for all of a series.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForTitle {
    pub audio: Option<Picked>,
    /// None when nobody chose.
    pub subtitles: Option<Subtitles>,
    pub speed: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Subtitles {
    Off,
    On(Picked),
}

/// When subtitles show: a line at `t` at `t * speed + delay`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    /// Seconds.
    pub delay: f64,
    pub speed: f64,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            delay: 0.0,
            speed: 1.0,
        }
    }
}

/// Set for one release of a film or an episode.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForRelease {
    /// By subtitles, as whoever sets them tells them apart.
    pub timings: Vec<(String, Timing)>,
    /// Seconds.
    pub audio_delay: f64,
}

/// Settings that core has no place for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ours {
    /// Opening titles and recaps are skipped without asking.
    pub skips: bool,
    pub library: Order,
}

/// Whether a series had anything left to watch when its episodes were last seen here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Finished {
    /// Core's record of its episodes then. With another it says nothing any more.
    pub when: String,
    pub all: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    ours: Ours,
    pub(crate) finished: Vec<(String, Finished)>,
    /// The last one changed is last.
    titles: Vec<(String, ForTitle)>,
    releases: Vec<(String, ForRelease)>,
    /// What was played of each title, as whoever found it knows it again.
    played: Vec<(String, serde_json::Value)>,
    /// How the app was left, as it knows it.
    looks: serde_json::Value,
    /// What a debrid service was asked to get, as the app knows it.
    caching: serde_json::Value,
}

pub(crate) type Shared = Arc<Mutex<Choices>>;

fn find<T: Clone + Default>(all: &[(String, T)], key: &str) -> T {
    let found = all.iter().find(|(known, _)| known == key);
    found.map(|(_, choice)| choice.clone()).unwrap_or_default()
}

fn put<T: Default + PartialEq>(all: &mut Vec<(String, T)>, key: &str, choice: T, most: usize) {
    all.retain(|(known, _)| known != key);
    if choice != T::default() {
        all.push((key.to_owned(), choice));
    }
    let too_many = all.len().saturating_sub(most);
    all.drain(..too_many);
}

impl Bridge {
    /// By [`crate::Title::key`].
    pub fn chosen_for(&self, title: &str) -> ForTitle {
        find(&self.choices.lock().expect("choices").titles, title)
    }

    pub fn choose_for(&self, title: &str, choice: ForTitle) {
        self.change_choices(|all| put(&mut all.titles, title, choice, TITLES));
    }

    /// `release` is whatever tells one release of one episode from all others.
    pub fn set_for(&self, release: &str) -> ForRelease {
        find(&self.choices.lock().expect("choices").releases, release)
    }

    pub fn set_release(&self, release: &str, choice: ForRelease) {
        self.change_choices(|all| put(&mut all.releases, release, choice, RELEASES));
    }

    /// The release of a title that was played last, by [`crate::Title::key`].
    pub fn played_of<T: DeserializeOwned>(&self, title: &str) -> Option<T> {
        let played = find(&self.choices.lock().expect("choices").played, title);
        serde_json::from_value(played).ok()
    }

    /// None forgets it.
    pub fn set_played(&self, title: &str, played: Option<impl Serialize>) {
        let played = serde_json::to_value(played).unwrap_or_default();
        self.change_choices(|all| put(&mut all.played, title, played, TITLES));
    }

    /// How the app was left, as [`Bridge::keep_looks`] was told it.
    pub fn looks<T: DeserializeOwned>(&self) -> Option<T> {
        let looks = self.choices.lock().expect("choices").looks.clone();
        serde_json::from_value(looks).ok()
    }

    pub fn keep_looks(&self, looks: &impl Serialize) {
        let looks = serde_json::to_value(looks).unwrap_or_default();
        self.change_choices(|all| all.looks = looks);
    }

    /// What a debrid service was asked to get, as [`Bridge::keep_caching`] was told it.
    pub fn caching<T: DeserializeOwned>(&self) -> Option<T> {
        let caching = self.choices.lock().expect("choices").caching.clone();
        serde_json::from_value(caching).ok()
    }

    pub fn keep_caching(&self, caching: &impl Serialize) {
        let caching = serde_json::to_value(caching).unwrap_or_default();
        self.change_choices(|all| all.caching = caching);
    }

    /// By the id in the library.
    pub(crate) fn finished_for(&self, series: &str) -> Finished {
        find(&self.choices.lock().expect("choices").finished, series)
    }

    pub(crate) fn set_finished(&self, series: &str, finished: Finished) {
        self.change_choices(|all| put(&mut all.finished, series, finished, TITLES));
    }

    pub fn ours(&self) -> Ours {
        self.choices.lock().expect("choices").ours
    }

    pub fn change_ours(&self, change: impl FnOnce(&mut Ours)) {
        self.change_choices(|all| change(&mut all.ours));
    }

    fn change_choices(&self, change: impl FnOnce(&mut Choices)) {
        let mut all = self.choices.lock().expect("choices");
        change(&mut all);
        let writes = DesktopEnv::set_storage(CHOICES, Some(&*all));
        DesktopEnv::exec_sequential(
            async move {
                if let Err(error) = writes.await {
                    tracing::warn!("a choice couldn't be written: {error}");
                }
            }
            .boxed_env(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_and_nothing_empty() {
        let mut all: Vec<(String, u32)> = vec![];
        for n in 1..=5 {
            put(&mut all, &format!("title {n}"), n, 3);
        }
        put(&mut all, "title 3", 30, 3);
        assert_eq!(find(&all, "title 1"), 0);
        assert_eq!(find(&all, "title 3"), 30);
        assert_eq!(all.last().unwrap().0, "title 3");
        put(&mut all, "title 3", 0, 3);
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn reads_a_file_from_before_something_was_added() {
        let old = r#"{"titles":[["tt1",{"subtitles":"Off"}]]}"#;
        let old: Choices = serde_json::from_str(old).unwrap();
        assert_eq!(find(&old.titles, "tt1").subtitles, Some(Subtitles::Off));
    }
}
