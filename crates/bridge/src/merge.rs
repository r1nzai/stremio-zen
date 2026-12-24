//! One list from every addon's search results, each title once (specs/00-bar.md, B2).

use std::collections::{HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use crate::Title;

#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    /// The entry that says most, and that every stream addon understands if one does.
    pub title: Title,
    /// All its ids, this one's first.
    pub ids: Vec<String>,
    /// How many rows had it.
    pub found_in: usize,
}

/// `rows` in the order the addons are installed, each with its results in the addon's own order.
pub fn merge(query: &str, rows: &[Vec<Title>]) -> Vec<Merged> {
    let entries: Vec<Entry> = rows
        .iter()
        .enumerate()
        .flat_map(|(row, titles)| {
            titles.iter().enumerate().map(move |(rank, title)| Entry {
                title,
                name: plain(&title.name),
                row,
                rank,
            })
        })
        .collect();

    let mut groups = Groups::new(&entries);
    // Ids are certain.
    groups.join_same(|entry| Some((entry.title.kind.clone(), entry.title.id.clone())));
    groups.join_same(|entry| entry.title.imdb.clone());
    // A name and a year are nearly so, unless two IMDb ids say otherwise.
    groups.join_same(|entry| {
        let year = entry.title.year?;
        (!entry.name.is_empty()).then(|| (kind(entry), entry.name.clone(), year))
    });
    // Without a year, only when there's nothing else it could be.
    for at in 0..entries.len() {
        let entry = &entries[at];
        if entry.title.year.is_some() || entry.name.is_empty() {
            continue;
        }
        let same: HashSet<usize> = (0..entries.len())
            .filter(|&other| {
                entries[other].name == entry.name && kind(&entries[other]) == kind(entry)
            })
            .map(|other| groups.root(other))
            .filter(|&root| root != groups.root(at))
            .collect();
        if let [only] = *same.into_iter().collect::<Vec<_>>() {
            groups.join(at, only);
        }
    }

    let query = plain(query);
    let mut merged: Vec<_> = groups
        .collect()
        .into_iter()
        .map(|members| {
            let members: Vec<&Entry> = members.into_iter().map(|at| &entries[at]).collect();
            let best = members
                .iter()
                .max_by_key(|entry| {
                    (
                        worth(entry.title),
                        std::cmp::Reverse((entry.row, entry.rank)),
                    )
                })
                .expect("a group has a member");
            let mut title = best.title.clone();
            // What the best one lacks, another may have.
            title.poster = title
                .poster
                .or_else(|| members.iter().find_map(|m| m.title.poster.clone()));
            title.year = title
                .year
                .or_else(|| members.iter().find_map(|m| m.title.year));
            title.imdb = title
                .imdb
                .or_else(|| members.iter().find_map(|m| m.title.imdb.clone()));
            let mut ids = vec![title.id.clone()];
            for member in &members {
                if !ids.contains(&member.title.id) {
                    ids.push(member.title.id.clone());
                }
            }
            let found_in = members.iter().map(|m| m.row).collect::<HashSet<_>>().len();
            let order = (
                members.iter().map(|m| closeness(&m.name, &query)).min(),
                std::cmp::Reverse(found_in),
                members.iter().map(|m| (m.rank, m.row)).min(),
            );
            (
                order,
                Merged {
                    title,
                    ids,
                    found_in,
                },
            )
        })
        .collect();
    merged.sort_by_key(|(order, _)| *order);
    merged.into_iter().map(|(_, merged)| merged).collect()
}

struct Entry<'a> {
    title: &'a Title,
    name: String,
    row: usize,
    rank: usize,
}

/// Films apart from everything with episodes: addons call the latter series, anime, tv or show.
fn kind(entry: &Entry) -> bool {
    entry.title.kind == "movie"
}

fn worth(title: &Title) -> (bool, bool, bool, usize) {
    (
        title.imdb.as_deref() == Some(&title.id),
        title.poster.is_some(),
        title.year.is_some(),
        title.about.as_deref().map_or(0, str::len),
    )
}

fn closeness(name: &str, query: &str) -> u8 {
    if name == query {
        0
    } else if name.starts_with(query) {
        1
    } else if query
        .split(' ')
        .all(|word| name.split(' ').any(|n| n.starts_with(word)))
    {
        2
    } else {
        3
    }
}

/// A name without what addons write differently: case, accents, punctuation, "The" in front.
pub(crate) fn plain(name: &str) -> String {
    let letters: String = name
        .replace('&', " and ")
        .nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c) && !matches!(c, '\'' | '’'))
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut words: Vec<&str> = letters.split_whitespace().collect();
    if words.len() > 1 && words[0] == "the" {
        words.remove(0);
    }
    words.join(" ")
}

/// Which entries are the same title: each points at one like it, the last at itself.
struct Groups {
    parent: Vec<usize>,
    /// The IMDb id of each root's group, once one of them has one.
    imdb: Vec<Option<String>>,
    entries: Vec<EntryKeys>,
}

#[derive(Clone)]
struct EntryKeys {
    title: Title,
    name: String,
}

impl Groups {
    fn new(entries: &[Entry]) -> Self {
        Self {
            parent: (0..entries.len()).collect(),
            imdb: entries.iter().map(|e| e.title.imdb.clone()).collect(),
            entries: entries
                .iter()
                .map(|e| EntryKeys {
                    title: e.title.clone(),
                    name: e.name.clone(),
                })
                .collect(),
        }
    }

    fn root(&self, mut at: usize) -> usize {
        while self.parent[at] != at {
            at = self.parent[at];
        }
        at
    }

    /// Two different IMDb ids are two titles, whatever else agrees.
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b || matches!((&self.imdb[a], &self.imdb[b]), (Some(x), Some(y)) if x != y) {
            return;
        }
        let (first, second) = (a.min(b), a.max(b));
        self.parent[second] = first;
        self.imdb[first] = self.imdb[first].take().or(self.imdb[second].take());
    }

    fn join_same<K: std::hash::Hash + Eq>(&mut self, key: impl Fn(&Entry) -> Option<K>) {
        let mut seen: HashMap<K, Vec<usize>> = HashMap::new();
        for at in 0..self.entries.len() {
            let EntryKeys { title, name } = self.entries[at].clone();
            let entry = Entry {
                title: &title,
                name,
                row: 0,
                rank: 0,
            };
            if let Some(key) = key(&entry) {
                let same = seen.entry(key).or_default();
                for &other in same.iter() {
                    self.join(at, other);
                }
                same.push(at);
            }
        }
    }

    fn collect(&self) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = vec![vec![]; self.parent.len()];
        for at in 0..self.parent.len() {
            groups[self.root(at)].push(at);
        }
        groups.retain(|group| !group.is_empty());
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: &str, kind: &str, name: &str, year: u16) -> Title {
        Title {
            id: id.into(),
            kind: kind.into(),
            name: name.into(),
            year: (year != 0).then_some(year),
            imdb: id.starts_with("tt").then(|| id.into()),
            ..Title::default()
        }
    }

    fn names(merged: &[Merged]) -> Vec<(&str, usize)> {
        merged.iter().map(|m| (&*m.title.id, m.found_in)).collect()
    }

    #[test]
    fn one_film_from_three_addons_is_one_result() {
        let mut tmdb = title("tmdb:438631", "movie", "Dune: Part One", 2021);
        tmdb.imdb = Some("tt1160419".into());
        let rows = [
            vec![title("tt1160419", "movie", "Dune", 2021)],
            vec![tmdb],
            vec![title("other:1", "movie", "DUNE", 2021)],
        ];
        let merged = merge("dune", &rows);
        assert_eq!(names(&merged), [("tt1160419", 3)]);
        assert_eq!(merged[0].ids, ["tt1160419", "tmdb:438631", "other:1"]);
    }

    #[test]
    fn remakes_and_namesakes_stay_apart() {
        let rows = [vec![
            title("tt1160419", "movie", "Dune", 2021),
            title("tt0087182", "movie", "Dune", 1984),
            title("tt0142032", "series", "Dune", 2000),
            // The same name in the same year, but two films by their ids.
            title("tt9999999", "movie", "Dune", 2021),
        ]];
        assert_eq!(merge("dune", &rows).len(), 4);
    }

    #[test]
    fn without_a_year_it_joins_only_what_it_must_be() {
        let one = [
            vec![title(
                "tt0111161",
                "movie",
                "The Shawshank Redemption",
                1994,
            )],
            vec![title("x:1", "movie", "Shawshank Redemption", 0)],
        ];
        assert_eq!(merge("shawshank", &one).len(), 1);
        let two = [
            vec![
                title("tt1160419", "movie", "Dune", 2021),
                title("tt0087182", "movie", "Dune", 1984),
            ],
            vec![title("x:1", "movie", "Dune", 0)],
        ];
        assert_eq!(merge("dune", &two).len(), 3);
    }

    #[test]
    fn spelling_differences_dont_count() {
        let rows = [
            vec![title("a:1", "movie", "Amélie", 2001)],
            vec![title("b:1", "movie", "AMELIE", 2001)],
            vec![title("a:2", "series", "Law & Order: S.V.U.", 1999)],
            vec![title("b:2", "anime", "Law and Order – S V U", 1999)],
        ];
        assert_eq!(merge("a", &rows).len(), 2);
    }

    #[test]
    fn what_was_typed_comes_first() {
        let rows = [
            vec![
                title("tt0000001", "movie", "Children of Dune", 2003),
                title("tt0000002", "movie", "Dune Drifter", 2020),
                title("tt0000003", "movie", "Dune", 2021),
            ],
            vec![title("tt0000001", "movie", "Children of Dune", 2003)],
        ];
        let merged = merge("Dune", &rows);
        let order: Vec<_> = merged.iter().map(|m| &*m.title.id).collect();
        assert_eq!(order, ["tt0000003", "tt0000002", "tt0000001"]);
    }

    #[test]
    fn keeps_the_fullest_entry_and_fills_its_gaps() {
        let mut bare = title("tt0111161", "movie", "Heat", 0);
        bare.poster = None;
        let mut full = title("x:1", "movie", "Heat", 1995);
        full.poster = Some("https://a.example/p.jpg".parse().unwrap());
        full.imdb = Some("tt0111161".into());
        let merged = merge("heat", &[vec![full], vec![bare]]);
        let [only] = &merged[..] else {
            panic!("{merged:?}")
        };
        assert_eq!(only.title.id, "tt0111161");
        assert_eq!(only.title.year, Some(1995));
        assert!(only.title.poster.is_some());
    }
}
