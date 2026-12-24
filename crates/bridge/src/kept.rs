//! Everything in the account's library, for a page of its own. Core has a model for that, which
//! gives a hundred at a time, sorted but not searched; here it's all of it, and the page does both.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{Bridge, Seen, Title, marks, merge::plain, views};

/// Something in the library.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub title: Title,
    /// Its name for looking it up and sorting: without case, accents or "The".
    pub plain: String,
    pub seen: Seen,
    pub added: Option<DateTime<Utc>>,
    /// Watched last, or added: core has one date for both.
    pub last: Option<DateTime<Utc>>,
    /// How often, a series' episodes together.
    pub times: u32,
}

impl Kept {
    /// Whether each word of `looked_for`, itself [`plain_name`]d, begins one of its name's.
    pub fn is_called(&self, looked_for: &str) -> bool {
        let words = looked_for
            .split(' ')
            .all(|word| self.plain.split(' ').any(|own| own.starts_with(word)));
        // "The" isn't in the plain one, and is typed first all the same.
        words || self.title.name.to_lowercase().starts_with(looked_for)
    }
}

/// What the library is sorted by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    /// The latest first. Something just added counts as watched now, as in the official apps.
    #[default]
    Watched,
    Added,
    Name,
    NameBackwards,
    /// The most often watched first.
    Most,
}

impl Order {
    pub fn sort(self, all: &mut [Kept]) {
        match self {
            Self::Watched => all.sort_by(|a, b| (b.last, &a.plain).cmp(&(a.last, &b.plain))),
            Self::Added => all.sort_by(|a, b| (b.added, &a.plain).cmp(&(a.added, &b.plain))),
            Self::Name => all.sort_by(|a, b| a.plain.cmp(&b.plain)),
            Self::NameBackwards => all.sort_by(|a, b| b.plain.cmp(&a.plain)),
            Self::Most => all.sort_by(|a, b| (b.times, &a.plain).cmp(&(a.times, &b.plain))),
        }
    }
}

/// As [`Kept::plain`] has it.
pub fn plain_name(name: &str) -> String {
    plain(name)
}

impl Bridge {
    /// All that's in the library, in no order.
    pub fn library(&self) -> Vec<Kept> {
        let finished: HashMap<_, _> = {
            let choices = self.choices.lock().expect("choices");
            choices.finished.iter().cloned().collect()
        };
        self.read(|model| {
            let items = model.ctx.library.items.values();
            items
                .filter(|item| !item.removed && !item.temp)
                .map(|item| {
                    let item = model.live(item);
                    let title = views::of_item(item);
                    Kept {
                        plain: plain(&title.name),
                        title,
                        seen: marks::seen(
                            item,
                            model.new_episodes(&item.id),
                            false,
                            finished.get(&item.id).unwrap_or(&Default::default()),
                        ),
                        added: item.ctime,
                        last: item.state.last_watched,
                        times: item.state.times_watched,
                    }
                })
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(name: &str, times: u32, day: i64) -> Kept {
        let day = DateTime::from_timestamp(day * 86_400, 0);
        Kept {
            title: Title {
                name: name.into(),
                ..Title::default()
            },
            plain: plain(name),
            seen: Seen::Not,
            added: day,
            last: day,
            times,
        }
    }

    #[test]
    fn sorts_as_a_shelf_does() {
        let mut all = [
            kept("The Wire", 3, 1),
            kept("Élite", 3, 5),
            kept("Dark", 0, 9),
        ];
        let mut names = |order: Order| {
            order.sort(&mut all);
            all.each_ref().map(|kept| kept.title.name.clone())
        };
        assert_eq!(names(Order::Name), ["Dark", "Élite", "The Wire"]);
        assert_eq!(names(Order::NameBackwards), ["The Wire", "Élite", "Dark"]);
        assert_eq!(names(Order::Watched), ["Dark", "Élite", "The Wire"]);
        assert_eq!(names(Order::Most), ["Élite", "The Wire", "Dark"]);
    }

    #[test]
    fn is_found_by_the_beginnings_of_its_words() {
        let wire = kept("The Wire", 0, 0);
        for typed in ["the", "The W", "wir", "Wire"] {
            assert!(wire.is_called(&plain_name(typed)), "{typed}");
        }
        assert!(!wire.is_called(&plain_name("ire")));
        assert!(kept("Élite: Short Stories", 0, 0).is_called(&plain_name("sto elite")));
        assert!(wire.is_called(""));
    }
}
