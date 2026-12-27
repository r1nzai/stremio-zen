//! Skipping opening titles and recaps, and knowing when the credits start. Only for an account with
//! Stremio premium: without, nothing here shows and nothing is looked for.

use bridge::SkipTimes;
use gpui::{AnyElement, Context, IntoElement, black, div, prelude::*, px};
use player::{Chapter, Phase};
use zen::{Button, ButtonSize, ButtonVariant, Icon, IconName};

use super::{BAR, Watch, bar::ROUND_IT, glass::Is, side::PANEL};
use crate::look::{round, tint};

/// The button shows by itself this long, and after that with the bar.
const OFFERED: f64 = 15.0;
/// So near its end there's nothing left to skip.
const NEARLY: f64 = 2.0;
/// Longer than any opening titles.
const LONGEST: f64 = 300.0;
const SHORTEST: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Recap,
    Titles,
}

impl Kind {
    fn offer(self) -> &'static str {
        match self {
            Self::Recap => "Skip recap",
            Self::Titles => "Skip intro",
        }
    }

    fn done(self) -> &'static str {
        match self {
            Self::Recap => "Recap skipped",
            Self::Titles => "Intro skipped",
        }
    }
}

/// Something that can be skipped, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    kind: Kind,
    from: f64,
    to: f64,
}

#[derive(Default)]
pub struct Skips {
    pub premium: bool,
    told: SkipTimes,
    parts: Vec<Part>,
    /// When the credits start.
    pub credits: Option<f64>,
    /// Skipped without asking, once: whoever goes back wants to see it.
    skipped: Vec<Kind>,
    /// When the credits began to play, to go on a little after.
    pub credits_seen: Option<f64>,
    /// What was logged last.
    logged: SkipTimes,
}

/// What there is to skip: Stremio's times, and from the file's chapters what Stremio doesn't know.
fn parts(told: SkipTimes, chapters: &[Chapter], whole: f64) -> (Vec<Part>, Option<f64>) {
    let makes_sense = |part: &Part| {
        let long = part.to - part.from;
        (SHORTEST..=LONGEST).contains(&long) && part.from >= 0.0 && part.from < whole * 0.5
    };
    let ends = |credits: &f64| *credits > whole * 0.5 && whole - credits >= SHORTEST;
    let mut parts: Vec<Part> = told
        .titles
        .map(|(from, to)| Part {
            kind: Kind::Titles,
            from,
            to,
        })
        .into_iter()
        .filter(makes_sense)
        .collect();
    let mut credits = told.credits.filter(ends);
    for (n, chapter) in chapters.iter().enumerate() {
        let Some(is) = meaning(chapter.title.as_deref().unwrap_or_default()) else {
            continue;
        };
        let to = chapters.get(n + 1).map_or(whole, |next| next.time);
        match is {
            Meaning::Part(kind) => {
                let part = Part {
                    kind,
                    // mpv counts from the first sound or picture, so this can be just under 0.
                    from: chapter.time.max(0.0),
                    to,
                };
                if makes_sense(&part) && parts.iter().all(|known| known.kind != kind) {
                    parts.push(part);
                }
            }
            Meaning::Credits => credits = credits.or(Some(chapter.time).filter(ends)),
        }
    }
    (parts, credits)
}

#[derive(Debug, PartialEq)]
enum Meaning {
    Part(Kind),
    Credits,
}

/// What a chapter is by its name. Most are called `Chapter 5`, or after what happens in them.
fn meaning(title: &str) -> Option<Meaning> {
    let title = title.trim().to_lowercase();
    let title = title.trim_matches(|c: char| !c.is_alphanumeric());
    Some(match title {
        "op" | "intro" | "opening" | "opening credits" | "opening titles" | "opening theme"
        | "title sequence" | "main title" | "main titles" | "titles" | "theme song" => {
            Meaning::Part(Kind::Titles)
        }
        "recap" | "previously" | "previously on" => Meaning::Part(Kind::Recap),
        "ed" | "ending" | "outro" | "credits" | "end credits" | "closing credits"
        | "ending credits" | "end titles" | "ending theme" => Meaning::Credits,
        other if other.starts_with("previously on ") => Meaning::Part(Kind::Recap),
        _ => return None,
    })
}

impl Watch {
    /// Takes in what's new of when things are.
    pub(super) fn read_skips(&mut self) {
        let (premium, told) = self
            .bridge
            .read(|model| (model.has_premium(), model.skip_times()));
        self.skips.premium = premium;
        self.skips.told = told;
        if !premium {
            (self.skips.parts, self.skips.credits) = (vec![], None);
            return;
        }
        let whole = self.state.duration.unwrap_or(0.0);
        (self.skips.parts, self.skips.credits) = parts(told, &self.state.chapters, whole);
        if told != self.skips.logged {
            self.skips.logged = told;
            tracing::info!(
                "skip times: Stremio {}; titles {}, credits {}",
                match (told.asked, told.answered) {
                    (false, _) => "wasn't asked",
                    (_, false) => "was asked",
                    _ => "answered",
                },
                if told.titles.is_some() {
                    "known"
                } else {
                    "not known"
                },
                if told.credits.is_some() {
                    "known"
                } else {
                    "not known"
                },
            );
        }
    }

    /// What plays now and can be skipped.
    fn skippable(&self) -> Option<Part> {
        if self.state.phase != Phase::Showing {
            return None;
        }
        let now = self.state.time;
        let mut parts = self.skips.parts.iter();
        parts
            .find(|part| part.from <= now && now < part.to - NEARLY)
            .copied()
    }

    /// The one that's offered, by a button that shows.
    pub(super) fn offered_skip(&self) -> Option<Part> {
        let part = self.skippable()?;
        (self.controls || self.state.time < part.from + OFFERED).then_some(part)
    }

    pub(super) fn skip(&mut self, part: Part, cx: &mut Context<Self>) {
        self.seek_to(part.to, cx);
        self.skips.skipped.push(part.kind);
        self.tell(
            part.kind.done().into(),
            Icon::new(IconName::Forward),
            0.0,
            cx,
        );
    }

    /// With each new time.
    pub(super) fn skip_by_itself(&mut self, cx: &mut Context<Self>) {
        if !self.skips.premium || self.state.paused {
            return;
        }
        if let Some(part) = self.skippable()
            && self.ours.skips
            && !self.skips.skipped.contains(&part.kind)
            // Someone who starts in the middle of it, or goes there, is shown the button.
            && self.state.time < part.from + 5.0
        {
            self.skip(part, cx);
        }
    }

    /// The same in the small window, where there's no bar to show it with: `seen` is whether the
    /// buttons are there.
    pub(super) fn small_skip(&self, seen: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let part = self.skippable()?;
        (seen || self.state.time < part.from + OFFERED).then(|| {
            Button::new("skip-part")
                .variant(ButtonVariant::Outline)
                .size(ButtonSize::Sm)
                .focusable(false)
                .child(part.kind.offer())
                .on_click(cx.listener(move |this, _, _, cx| this.skip(part, cx)))
                .into_any_element()
        })
    }

    pub(super) fn skip_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let part = self.offered_skip()?;
        let aside = if self.side.is_some() { PANEL } else { 0.0 };
        Some(
            div()
                .id("skip")
                .occlude()
                .absolute()
                .right(px(ROUND_IT + aside))
                .bottom(px(BAR + 24.0))
                .rounded(round(cx))
                .bg(if self.state.has_glass {
                    tint()
                } else {
                    black().opacity(0.8)
                })
                .child(self.pane(round(cx), Is::There))
                .child(
                    Button::new("skip-part")
                        .variant(ButtonVariant::Outline)
                        .focusable(false)
                        .label(format!("{} (Enter)", part.kind.offer()))
                        .child(part.kind.offer())
                        .child(Icon::new(IconName::Forward).size(px(18.0)))
                        .on_click(cx.listener(move |this, _, _, cx| this.skip(part, cx))),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chapters(all: &[(&str, f64)]) -> Vec<Chapter> {
        let chapter = |(title, time): &(&str, f64)| Chapter {
            title: Some((*title).to_owned()),
            time: *time,
        };
        all.iter().map(chapter).collect()
    }

    const EPISODE: f64 = 2700.0;

    #[test]
    fn stremios_times_come_first_and_chapters_fill_in() {
        let told = SkipTimes {
            asked: true,
            answered: true,
            titles: Some((61.0, 150.0)),
            credits: None,
        };
        let file = chapters(&[
            ("Previously on Glass Letters", -0.02),
            ("Intro", 58.0),
            ("Part A", 148.0),
            ("End Credits", 2580.0),
        ]);
        let (found, credits) = parts(told, &file, EPISODE);
        let part = |kind, from, to| Part { kind, from, to };
        assert_eq!(
            found,
            [
                part(Kind::Titles, 61.0, 150.0),
                part(Kind::Recap, 0.0, 58.0)
            ]
        );
        assert_eq!(credits, Some(2580.0));
        let (found, _) = parts(SkipTimes::default(), &file, EPISODE);
        assert!(found.contains(&part(Kind::Titles, 58.0, 148.0)));
    }

    #[test]
    fn leaves_out_what_makes_no_sense() {
        let told = |titles, credits| SkipTimes {
            asked: true,
            answered: true,
            titles,
            credits,
        };
        for titles in [
            (100.0, 90.0),
            (100.0, 101.0),
            (100.0, 900.0),
            (2000.0, 2090.0),
        ] {
            assert_eq!(parts(told(Some(titles), None), &[], EPISODE).0, []);
        }
        for credits in [0.0, 600.0, EPISODE - 1.0, EPISODE + 100.0] {
            assert_eq!(parts(told(None, Some(credits)), &[], EPISODE).1, None);
        }
        // Not known how long it is yet.
        assert_eq!(
            parts(told(Some((60.0, 150.0)), Some(100.0)), &[], 0.0),
            (vec![], None)
        );
    }

    #[test]
    fn knows_chapters_by_their_names() {
        assert_eq!(meaning(" OP "), Some(Meaning::Part(Kind::Titles)));
        assert_eq!(meaning("[Opening]"), Some(Meaning::Part(Kind::Titles)));
        assert_eq!(meaning("Ending"), Some(Meaning::Credits));
        for other in ["Chapter 5", "The Opening Night", "Episode", "", "Operation"] {
            assert_eq!(meaning(other), None, "{other}");
        }
    }
}
