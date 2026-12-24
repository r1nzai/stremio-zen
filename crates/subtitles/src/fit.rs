//! Where a file's lines fit what's heard.
//!
//! What's heard is a level for each twentieth of a second, of the frequencies people speak in.
//! Someone speaks while a line shows and is mostly silent while none does, so with the lines moved
//! to their right place it's louder under them than between them. Every place within a minute is
//! tried, and for each of the speeds a film is released at.
//!
//! A wrong answer is worse than none: it's only given when one place stands out from all the
//! others, and separate parts of what was heard agree on it.

use crate::Cue;

/// Seconds between one level and the next.
pub const STEP: f64 = 0.05;
/// Seconds either way.
const REACH: f64 = 60.0;
/// A film shot at 24 pictures a second runs at 25 on European television, and so do the files made
/// for that.
const SPEEDS: [f64; 3] = [1.0, 25.0 / 23.976, 23.976 / 25.0];
/// Places this near each other are one: speech goes on for seconds.
const NEAR: f64 = 1.5;
/// How far the best place is above the best of the others.
const STANDS_OUT: f64 = 1.5;
/// How much better another speed than the usual one has to fit.
const OTHER_SPEED: f64 = 1.15;
/// Lines there have to be in what was heard.
const FEWEST: usize = 14;
/// It's told apart from what's around it by this many seconds each way: music and noise stay on for
/// longer than a line.
const AROUND: f64 = 30.0;

/// What's heard from `from` on.
#[derive(Clone, Debug, Default)]
pub struct Levels {
    /// Seconds into the film.
    pub from: f64,
    /// Decibels, one every [`STEP`].
    pub db: Vec<f32>,
}

impl Levels {
    pub fn seconds(&self) -> f64 {
        self.db.len() as f64 * STEP
    }
}

/// A line at `t` is to show at `t * speed + delay`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub delay: f64,
    pub speed: f64,
}

/// None when it can't be told, by what was heard so far.
pub fn fit(heard: &Levels, cues: &[Cue]) -> Option<Fit> {
    let loud = Loud::new(&stand_out(&heard.db));
    let tried: Vec<(f64, Vec<f64>)> = SPEEDS
        .iter()
        .map(|&speed| {
            let lines = lines(heard.from, cues, speed);
            let score = |by| loud.score(&lines, by, 0..loud.len());
            (speed, places().map(score).collect())
        })
        .collect();
    let delay = |place: usize| place as f64 * STEP - REACH;
    let mut best = (0.0, 1.0, 0.0);
    for (speed, scores) in &tried {
        let (at, top) = peak(scores)?;
        // The usual speed comes first: over a short time they're much the same.
        if top > best.0 * if best.0 > 0.0 { OTHER_SPEED } else { 1.0 } {
            best = (top, *speed, delay(at));
        }
    }
    let (top, speed, moved) = best;
    // The best of the places that are somewhere else in the middle of what was heard.
    let middle = heard.from + heard.seconds() / 2.0;
    let line = (middle - moved) / speed;
    let others = tried
        .iter()
        .flat_map(|(speed, scores)| {
            let from = line * speed - middle;
            scores
                .iter()
                .enumerate()
                .filter(move |(place, _)| (from + delay(*place)).abs() > NEAR)
        })
        .fold(0.0, |most: f64, (_, score)| most.max(*score));
    let by = (moved / STEP).round() as i64;
    let lines = lines(heard.from, cues, speed);
    let under = lines
        .iter()
        .filter(|(start, end)| end + by > 0 && start + by < loud.len() as i64)
        .count();
    if under < FEWEST || top < others * STANDS_OUT || !agree(&loud, &lines, by) {
        return None;
    }
    Some(Fit {
        delay: (by + nudge(&loud, &lines, by)) as f64 * STEP,
        speed,
    })
}

/// Whether each third of what was heard says the same by itself, or two of them do and the other
/// doesn't say otherwise.
fn agree(loud: &Loud, lines: &[(i64, i64)], by: i64) -> bool {
    let part = loud.len() / 3;
    let near = (NEAR / 2.0 / STEP) as i64;
    let mut same = 0;
    for third in 0..3 {
        let within = third * part..(third + 1) * part;
        if loud.score(lines, by, within.clone()) <= 0.0 {
            return false;
        }
        let scores: Vec<f64> = places()
            .map(|by| loud.score(lines, by, within.clone()))
            .collect();
        let own = peak(&scores).map(|(at, _)| at as i64 - (REACH / STEP) as i64);
        same += usize::from(own.is_some_and(|own| (own - by).abs() <= near));
    }
    same >= 2
}

/// Lines stay on after what's said, so the middle of the fit is a little early. Where people begin
/// to speak is sharper: the last step goes by that.
fn nudge(loud: &Loud, lines: &[(i64, i64)], by: i64) -> i64 {
    let edge = (0.3 / STEP) as i64;
    let far = (0.7 / STEP) as i64;
    (-far..=far)
        .max_by(|a, b| {
            let rise = |nudge: i64| -> f64 {
                lines
                    .iter()
                    .map(|(start, _)| {
                        let at = start + by + nudge;
                        loud.sum(at, at + edge) - loud.sum(at - edge, at)
                    })
                    .sum()
            };
            rise(*a).total_cmp(&rise(*b))
        })
        .unwrap_or(0)
}

fn places() -> impl Iterator<Item = i64> {
    let reach = (REACH / STEP) as i64;
    -reach..=reach
}

fn peak(scores: &[f64]) -> Option<(usize, f64)> {
    scores
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// When each line shows, in steps from the first level.
fn lines(from: f64, cues: &[Cue], speed: f64) -> Vec<(i64, i64)> {
    let step = |time: f64| ((time * speed - from) / STEP).round() as i64;
    cues.iter()
        .map(|cue| (step(cue.start), step(cue.end)))
        .collect()
}

/// Each level by how far it is above or below what's usual around it.
fn stand_out(db: &[f32]) -> Vec<f64> {
    // Digital silence is minus infinity.
    let db: Vec<f64> = db
        .iter()
        .map(|db| f64::from(db.clamp(-70.0, 0.0)))
        .collect();
    let squares: Vec<f64> = db.iter().map(|db| db * db).collect();
    let (sums, squares) = (running(&db), running(&squares));
    let around = (AROUND / STEP) as usize;
    db.iter()
        .enumerate()
        .map(|(i, level)| {
            let (from, to) = (i.saturating_sub(around), (i + around).min(db.len()));
            let count = (to - from) as f64;
            let mean = (sums[to] - sums[from]) / count;
            let spread = ((squares[to] - squares[from]) / count - mean * mean).max(0.0);
            ((level - mean) / spread.sqrt().max(3.0)).clamp(-2.5, 2.5)
        })
        .collect()
}

fn running(values: &[f64]) -> Vec<f64> {
    let mut sum = 0.0;
    std::iter::once(0.0)
        .chain(values.iter().map(|value| {
            sum += value;
            sum
        }))
        .collect()
}

struct Loud {
    sums: Vec<f64>,
}

impl Loud {
    fn new(levels: &[f64]) -> Self {
        Self {
            sums: running(levels),
        }
    }

    fn len(&self) -> usize {
        self.sums.len() - 1
    }

    fn sum(&self, from: i64, to: i64) -> f64 {
        let at = |i: i64| self.sums[i.clamp(0, self.len() as i64) as usize];
        at(to) - at(from)
    }

    /// How much louder it is under the lines than it would be by chance, with all of them moved.
    fn score(&self, lines: &[(i64, i64)], by: i64, within: std::ops::Range<usize>) -> f64 {
        let (low, high) = (within.start as i64, within.end as i64);
        let whole = (high - low) as f64;
        let (mut under, mut steps) = (0.0, 0.0);
        let mut done = low;
        for (start, end) in lines {
            let from = (start + by).max(done);
            let to = (end + by).min(high);
            if to > from {
                under += self.sum(from, to);
                steps += (to - from) as f64;
                done = to;
            }
        }
        // Next to none, or nearly all: nothing to tell it by.
        if steps < whole * 0.05 || steps > whole * 0.95 {
            return 0.0;
        }
        let usual = self.sum(low, high) / whole;
        (under - steps * usual) / (steps * (1.0 - steps / whole)).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that look thrown, the same each time.
    struct Dice(u64);

    impl Dice {
        fn throw(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as f64 / (1u64 << 31) as f64
        }
    }

    fn talk(seed: u64, until: f64) -> Vec<Cue> {
        let mut dice = Dice(seed);
        let mut at = 2.0;
        let mut cues = vec![];
        while at < until {
            let long = 0.8 + dice.throw() * 2.5;
            cues.push(Cue {
                start: at,
                end: at + long,
                text: String::new(),
            });
            at += long + 0.1 + dice.throw().powi(3) * 9.0;
        }
        cues
    }

    /// A film in which `cues` are said, under music and noise that has nothing to do with them.
    fn film(cues: &[Cue], from: f64, seconds: f64, over: f64) -> Levels {
        let mut dice = Dice(99);
        let mut music = 0.0;
        let db = (0..(seconds / STEP) as usize)
            .map(|i| {
                let time = from + i as f64 * STEP;
                music = music * 0.995 + (dice.throw() - 0.5) * 1.2;
                // A pause between words now and then.
                let said = cues
                    .iter()
                    .any(|cue| cue.start <= time && time < cue.end - 0.3)
                    && dice.throw() > 0.15;
                let level = -38.0 + music + dice.throw() * 8.0 + if said { over } else { 0.0 };
                level as f32
            })
            .collect();
        Levels { from, db }
    }

    fn moved(cues: &[Cue], by: f64, speed: f64) -> Vec<Cue> {
        cues.iter()
            .map(|cue| Cue {
                start: (cue.start - by) / speed,
                end: (cue.end - by) / speed,
                text: String::new(),
            })
            .collect()
    }

    #[test]
    fn finds_how_late_they_are() {
        let said = talk(5, 1500.0);
        let heard = film(&said, 600.0, 180.0, 12.0);
        for by in [0.0, 2.7, -1.4, 31.0, -48.5] {
            let fit = fit(&heard, &moved(&said, by, 1.0)).expect("sure");
            assert_eq!(fit.speed, 1.0);
            assert!((fit.delay - by).abs() < 0.16, "{by}: {fit:?}");
        }
    }

    #[test]
    fn finds_a_file_made_for_another_speed() {
        let said = talk(6, 1500.0);
        let heard = film(&said, 900.0, 200.0, 12.0);
        let speed = 25.0 / 23.976;
        let fit = fit(&heard, &moved(&said, 3.0, speed)).expect("sure");
        assert_eq!(fit.speed, speed);
        assert!((fit.delay - 3.0).abs() < 0.2, "{fit:?}");
    }

    #[test]
    fn would_rather_not_say_than_be_wrong() {
        let said = talk(5, 1500.0);
        let heard = film(&said, 600.0, 240.0, 12.0);
        let mut told = 0;
        for other in 20..60 {
            told += usize::from(fit(&heard, &talk(other, 1500.0)).is_some());
        }
        assert_eq!(told, 0, "of 40 other films' files");
        // Nothing said, too little of it, and nothing at all.
        let silent = Levels {
            from: 0.0,
            db: vec![f32::NEG_INFINITY; 4000],
        };
        assert_eq!(fit(&silent, &said), None);
        assert_eq!(fit(&film(&said, 600.0, 20.0, 12.0), &said), None);
        assert_eq!(fit(&heard, &[]), None);
        assert_eq!(fit(&Levels::default(), &said), None);
    }

    /// How often it's right, and how often sure of another film's file. 1.5 for [`STANDS_OUT`] is
    /// from here: at 1.3 it was sure of 1 in 100 of those, at 1.5 of 1 in 1600.
    ///
    ///     cargo test --release -p subtitles how_often -- --ignored --nocapture
    #[test]
    #[ignore = "it counts, and asserts nothing"]
    fn how_often() {
        for (from, seconds) in [(600.0, 120.0), (600.0, 300.0)] {
            for over in [4.0, 9.0] {
                let (mut right, mut wrong, mut false_) = (0, 0, 0);
                for n in 0..400 {
                    let said = talk(1000 + n, 1500.0);
                    let heard = film(&said, from, seconds, over);
                    match fit(&heard, &moved(&said, 4.0, 1.0)) {
                        Some(fit) if (fit.delay - 4.0).abs() < 0.3 && fit.speed == 1.0 => {
                            right += 1
                        }
                        Some(_) => wrong += 1,
                        None => {}
                    }
                    false_ += usize::from(fit(&heard, &talk(5000 + n, 1500.0)).is_some());
                }
                println!(
                    "{from} {seconds} s, {over} dB: right {right}, wrong {wrong}; another film's {false_}"
                );
            }
        }
    }

    #[test]
    fn hears_through_loud_music() {
        let said = talk(8, 1500.0);
        let quiet = film(&said, 300.0, 300.0, 5.0);
        if let Some(fit) = fit(&quiet, &moved(&said, 4.0, 1.0)) {
            assert!((fit.delay - 4.0).abs() < 0.3, "{fit:?}");
        }
        let fit = fit(&film(&said, 300.0, 300.0, 7.0), &moved(&said, 4.0, 1.0)).expect("sure");
        assert!((fit.delay - 4.0).abs() < 0.3, "{fit:?}");
    }
}
