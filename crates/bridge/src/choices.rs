//! What was chosen while watching, for the next time: the release, the sound and the subtitles of a
//! title, and when a release's subtitles show.
//!
//! Core has a place for this too, but only finds it again for a stream with the same link, and a
//! debrid service gives a new one each time. So it's a file of our own, on this machine alone.
//! What was seen of a series that core can't say later ([`crate::marks`]) is in it too.
//!
//! It's one person's. Another account's, or another profile's of the same one, waits in a file of
//! its own until that's back: see [`Bridge::follow_account`].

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

/// One person's.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Mine {
    ours: Ours,
    pub(crate) finished: Vec<(String, Finished)>,
    /// The last one changed is last.
    titles: Vec<(String, ForTitle)>,
    releases: Vec<(String, ForRelease)>,
    /// What was played of each title, as whoever found it knows it again.
    played: Vec<(String, serde_json::Value)>,
    /// How they left the app, and like it to look, as it knows it.
    habits: serde_json::Value,
    /// What a debrid service was asked to get, as the app knows it.
    caching: serde_json::Value,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    /// The Stremio user's id, empty while nobody is signed in. None in a file from before there
    /// were profiles: it's whoever is there.
    whose: Option<String>,
    #[serde(flatten)]
    pub(crate) mine: Mine,
    /// How the app was left on this PC, whoever it was, as it knows it.
    looks: serde_json::Value,
}

/// Where the choices wait of somebody who isn't here.
fn file_of(whose: &str) -> String {
    match whose {
        "" => format!("{CHOICES}_of_nobody"),
        whose => format!("{CHOICES}_of_{whose}"),
    }
}

/// Whose choices are there now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Followed {
    /// Still the same person's.
    Same,
    /// Somebody else's, as they left them.
    Other,
    /// Somebody else's, who has none on this PC yet.
    New,
    /// The same ones: whoever signed in for the first time made them. Only core's own settings
    /// begin anew.
    First,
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
        find(&self.choices.lock().expect("choices").mine.titles, title)
    }

    pub fn choose_for(&self, title: &str, choice: ForTitle) {
        self.change_choices(|all| put(&mut all.mine.titles, title, choice, TITLES));
    }

    /// `release` is whatever tells one release of one episode from all others.
    pub fn set_for(&self, release: &str) -> ForRelease {
        find(
            &self.choices.lock().expect("choices").mine.releases,
            release,
        )
    }

    pub fn set_release(&self, release: &str, choice: ForRelease) {
        self.change_choices(|all| put(&mut all.mine.releases, release, choice, RELEASES));
    }

    /// The release of a title that was played last, by [`crate::Title::key`].
    pub fn played_of<T: DeserializeOwned>(&self, title: &str) -> Option<T> {
        let played = find(&self.choices.lock().expect("choices").mine.played, title);
        serde_json::from_value(played).ok()
    }

    /// None forgets it.
    pub fn set_played(&self, title: &str, played: Option<impl Serialize>) {
        let played = serde_json::to_value(played).unwrap_or_default();
        self.change_choices(|all| put(&mut all.mine.played, title, played, TITLES));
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

    /// Whoever is signed in now, for the name of a file: nothing of an address or a person.
    pub fn whose(&self) -> String {
        let choices = self.choices.lock().expect("choices");
        match choices.whose.as_deref() {
            None | Some("") => "nobody".into(),
            Some(uid) => crate::store::safe(uid),
        }
    }

    /// What `name` is called where it's kept for whoever is here alone. What was kept as `name`
    /// before there were profiles becomes theirs.
    pub fn own_name(&self, name: &str) -> String {
        let own = format!("{name}_of_{}", self.whose());
        let store = &DesktopEnv::shared().store;
        if let (Ok(Some(old)), Ok(None)) = (store.read(name), store.read(&own))
            && store.write(&own, Some(&old)).is_ok()
        {
            let _ = store.write(name, None);
        }
        own
    }

    /// How whoever is here left the app, as [`Bridge::keep_habits`] was told it.
    pub fn habits<T: DeserializeOwned>(&self) -> Option<T> {
        let habits = self.choices.lock().expect("choices").mine.habits.clone();
        serde_json::from_value(habits).ok()
    }

    pub fn keep_habits(&self, habits: &impl Serialize) {
        let habits = serde_json::to_value(habits).unwrap_or_default();
        self.change_choices(|all| all.mine.habits = habits);
    }

    /// Has the choices of whoever is signed in now take the place of the last one's, which wait
    /// for when they're back. To be asked before anything is read or changed for them.
    pub fn follow_account(&self) -> Followed {
        let now = self.read(|model| model.ctx.profile.uid());
        let now = now.map(|uid| uid.0).unwrap_or_default();
        let followed = {
            let mut all = self.choices.lock().expect("choices");
            if all.whose.as_ref() == Some(&now) {
                return Followed::Same;
            }
            let there = self.stored::<Mine>(&file_of(&now));
            match (all.whose.replace(now), there) {
                // The habits were kept with the looks then.
                (None, _) => {
                    all.mine.habits = all.looks.clone();
                    Followed::Same
                }
                // Whoever signs in for the first time chose what was chosen until then.
                (Some(nobody), None) if nobody.is_empty() => Followed::First,
                (Some(before), there) => {
                    let new = there.is_none();
                    let left = std::mem::replace(&mut all.mine, there.unwrap_or_default());
                    self.store(&file_of(&before), Some(&left));
                    if new { Followed::New } else { Followed::Other }
                }
            }
        };
        self.change_choices(|_| {});
        // What the last one's addons said of titles.
        *self.looks.lock().expect("looks") = Default::default();
        followed
    }

    /// What a debrid service was asked to get, as [`Bridge::keep_caching`] was told it.
    pub fn caching<T: DeserializeOwned>(&self) -> Option<T> {
        let caching = self.choices.lock().expect("choices").mine.caching.clone();
        serde_json::from_value(caching).ok()
    }

    pub fn keep_caching(&self, caching: &impl Serialize) {
        let caching = serde_json::to_value(caching).unwrap_or_default();
        self.change_choices(|all| all.mine.caching = caching);
    }

    /// By the id in the library.
    pub(crate) fn finished_for(&self, series: &str) -> Finished {
        find(&self.choices.lock().expect("choices").mine.finished, series)
    }

    pub(crate) fn set_finished(&self, series: &str, finished: Finished) {
        self.change_choices(|all| put(&mut all.mine.finished, series, finished, TITLES));
    }

    pub fn ours(&self) -> Ours {
        self.choices.lock().expect("choices").mine.ours
    }

    pub fn change_ours(&self, change: impl FnOnce(&mut Ours)) {
        self.change_choices(|all| change(&mut all.mine.ours));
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
        let there = find(&old.mine.titles, "tt1").subtitles;
        assert_eq!((there, old.whose), (Some(Subtitles::Off), None));
    }
}
