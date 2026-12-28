//! Who made a title and who is in it: a line or two on its page, and all of it in a dialog.

use std::iter;

use bridge::{Cast, Lead, Teller};
use gpui::{Entity, Font, FontWeight, TextRun, font};
use zen::{ButtonTone, Dialog, DialogFooter};

use crate::{
    art::Art,
    buttons::copy_link,
    look::FONT,
    people::{FACE, Follows, all_of_it, member, person},
};

use super::*;

/// How high a line of names is. Under that of directors and writers are faces, or names alone in
/// two lines.
const MADE: f32 = FACE / 2.0;
/// Of each trade, on the page itself.
const MAKERS: usize = 2;
const FACES_WIDE: f32 = 152.0;
const FACES_GAP: f32 = 20.0;
/// How many lines of names there are, and how far one is from the next.
const LINES: usize = 2;
const GAP: f32 = 10.0;
const NAME_SIZE: f32 = 14.0;
const MORE: &str = "More";
/// What a description has at least if it doesn't fit its three lines.
const LONG: usize = 230;

/// How wide `words` are among the names on the page.
pub(super) fn words_wide(words: &str, size: f32, window: &Window) -> Pixels {
    // An addon can send anything, and only one line can be measured.
    let words = SharedString::from(words.replace(['\n', '\r'], " "));
    let run = TextRun {
        len: words.len(),
        font: Font {
            weight: FontWeight::MEDIUM,
            ..font(FONT)
        },
        ..TextRun::default()
    };
    let system = window.text_system();
    let line = system.shape_line(words, px(size), &[run], None);
    line.width.ceil()
}

/// How many of these stand in so many `lines`, `gap` apart and with room for `last` after them.
fn fit(
    each: impl Iterator<Item = Pixels>,
    gap: f32,
    last: Option<Pixels>,
    lines: usize,
    wide: Pixels,
) -> usize {
    let (mut line, mut at) = (1, px(0.0));
    let mut fit = 0;
    for (n, one) in each.enumerate() {
        // A name wider than the page is cut there.
        let one = one.min(wide);
        if at > px(0.0) && at + one > wide {
            (line, at) = (line + 1, px(0.0));
        }
        if line > lines {
            break;
        }
        at += one + px(gap);
        if line < lines || last.is_none_or(|last| at + last <= wide) {
            fit = n + 1;
        }
    }
    fit
}

/// Why there's no cast, once everybody who was asked has answered.
fn without_cast(tellers: &[Teller]) -> Option<SharedString> {
    if tellers
        .iter()
        .any(|teller| matches!(teller.cast, Cast::Waiting | Cast::Sent))
    {
        return None;
    }
    let those = |failed: bool, and: &str| {
        let those = tellers.iter();
        let those = those.filter(|teller| matches!(teller.cast, Cast::Failed(_)) == failed);
        let names: Vec<_> = those.map(|teller| teller.addon.as_str()).collect();
        (!names.is_empty()).then(|| names.join(and))
    };
    let none = those(false, " or ").map(|names| format!("No cast from {names}."));
    let failed = those(true, " and ").map(|names| format!("{names} had trouble."));
    let all: Vec<_> = none.into_iter().chain(failed).collect();
    (!all.is_empty()).then(|| all.join(" ").into())
}

impl Opened {
    /// Whether there's more to say than the page has room for.
    fn has_more(&self) -> bool {
        let about = |title: &Title| title.about.as_ref().map_or(0, String::len) > LONG;
        self.details().map_or(about(&self.title), |details| {
            !details.credits.is_empty() || !details.others.is_empty() || about(&details.title)
        })
    }
}

impl Follows for TitlePage {
    fn art(&self) -> &Entity<Art> {
        &self.shared.art
    }

    fn follow(&mut self, lead: &Lead, _: &mut Window, cx: &mut Context<Self>) {
        self.page.tells_all = false;
        cx.emit(Wants::Follow(lead.clone()));
    }
}

impl TitlePage {
    /// Who made it and who is in it, in two lines of names or one of faces, in a page this `wide`.
    /// Where nobody told the cast, it says who was asked.
    pub(super) fn credits(
        &self,
        wide: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let page = &self.page;
        let t = cx.theme().tokens;
        let (muted, told) = (t.muted_foreground.color(1.0), t.foreground.color(0.82));
        let lines = |credits: Option<AnyElement>, cast: Option<AnyElement>| {
            div()
                // The same whatever there is of it, or what's under it would move as it comes.
                .h(px((MADE + 2.0) + 8.0 + (FACE + 2.0)))
                .debug_selector(|| "credits".into())
                .flex()
                .flex_col()
                .gap(px(8.0))
                .text(TextSize::Sm)
                .children(credits)
                .children(cast)
                .into_any_element()
        };
        let line = |high: f32, gap: f32| {
            div()
                .flex()
                .flex_wrap()
                .text_color(told)
                .content_start()
                .line_height(px(MADE))
                .gap_x(px(gap))
                // With room for a face's glow.
                .h(px(high + 2.0))
                .overflow_hidden()
        };
        let Some(details) = page.details() else {
            // Names, as most addons send them: whether there are faces isn't known.
            let words = |at: usize, wide| waits::words(("credits-wait", at), wide, MADE);
            let waits = page.details.is_none();
            return waits.then(|| {
                let cast = line(FACE, GAP)
                    .child(words(1, 640.0))
                    .child(words(2, 480.0));
                lines(
                    Some(line(MADE, 8.0).child(words(0, 300.0)).into_any_element()),
                    Some(cast.into_any_element()),
                )
            });
        };
        let credits = &details.credits;
        let mut made = vec![];
        for (trade, people) in [
            ("Directed by", &credits.directors),
            ("Written by", &credits.writers),
        ] {
            if people.is_empty() {
                continue;
            }
            // What doesn't fit is cut off: never between the trade and who comes first.
            let mut of = div().flex().gap(px(8.0));
            if !made.is_empty() {
                of = of.child(div().text_color(muted).child("·"));
            }
            let mut people = people.iter().take(MAKERS).enumerate();
            let mut who = || {
                let (at, who) = people.next()?;
                Some(person(format!("{trade} {at}"), who, cx))
            };
            let of = of.child(div().text_color(muted).child(trade));
            made.push(of.children(who()).into_any_element());
            made.extend(iter::from_fn(who));
        }
        // At the end of the names and like them, only that it's quieter.
        let more = page.has_more().then(|| {
            Button::new("all-about")
                .variant(ButtonVariant::Link)
                .tone(ButtonTone::Muted)
                .child(MORE)
                .on_click(cx.listener(|this, _, _, cx| {
                    let page = &mut this.page;
                    page.tells_all = true;
                    cx.notify();
                }))
        });
        let made = (!made.is_empty()).then(|| line(MADE, 8.0).children(made).into_any_element());
        let more_wide = more.as_ref().map(|_| words_wide(MORE, NAME_SIZE, window));
        let wide = wide.min(px(WORDS));
        if credits.cast.iter().any(|who| who.photo.is_some()) {
            let each = credits.cast.iter().map(|who| {
                let role = who.role.as_ref().map(|role| words_wide(role, 12.0, window));
                let words = words_wide(&who.name, NAME_SIZE, window).max(role.unwrap_or_default());
                (px(FACE + 10.0) + words).min(px(FACES_WIDE))
            });
            let fit = fit(each, FACES_GAP, more_wide, 1, wide);
            let some = credits.cast.iter().take(fit).enumerate();
            let faces: Vec<_> = some
                .map(|(at, who)| {
                    let member = member(self, ("face", at), who, window, cx);
                    div().max_w(px(FACES_WIDE)).child(member)
                })
                .collect();
            let cast = line(FACE, FACES_GAP)
                .items_center()
                .children(faces)
                .children(more);
            return Some(lines(made, Some(cast.into_any_element())));
        }
        let mut first = vec![];
        if !credits.cast.is_empty() {
            first.push(("With".into(), None));
        } else if let Some(why) = without_cast(&details.tellers) {
            first.push((why, None));
        } else if made.is_none() && more.is_none() {
            // It keeps its room: somebody may say it yet.
            return Some(lines(None, None));
        }
        let names = credits.cast.iter().enumerate();
        let names = names.map(|(at, who)| (who.name.clone().into(), Some((at, who))));
        let said: Vec<(SharedString, _)> = first.into_iter().chain(names).collect();
        let words = said
            .iter()
            .map(|(words, _)| words_wide(words, NAME_SIZE, window));
        let fit = fit(words, GAP, more_wide, LINES, wide);
        let said: Vec<_> = said
            .into_iter()
            .take(fit)
            .map(|(words, who)| match who {
                Some((at, who)) => person(format!("cast {at}"), who, cx),
                None => div().text_color(muted).child(words).into_any_element(),
            })
            .collect();
        let cast = line(FACE, GAP)
            .children(said)
            .children(more)
            .into_any_element();
        Some(lines(made, Some(cast)))
    }

    /// Everything that's known of the title, over its page.
    pub fn about_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = &self.page;
        let open = self.shared.now.page() == Page::Title && page.tells_all;
        let name = page.title.name.clone();
        let this = cx.weak_entity();
        let dialog = Dialog::new("about", self.shared.now.asks(open), name)
            .w(px(680.0))
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    let page = &mut this.page;
                    page.tells_all = open;
                    cx.notify();
                });
            });
        let Some(details) = page.details().filter(|_| open) else {
            return dialog;
        };
        let imdb = details.imdb.clone().map(|link| {
            Button::new("imdb")
                .variant(ButtonVariant::Outline)
                .child("Open on IMDb")
                .on_click(move |_, _, cx| cx.open_url(link.as_str()))
        });
        let share = details.share.clone().map(|link| {
            Button::new("share")
                .variant(ButtonVariant::Outline)
                .child("Copy link")
                .on_click(move |_, window, cx| copy_link(&link, window, cx))
        });
        let foot = (imdb.is_some() || share.is_some())
            .then(|| DialogFooter::new().children(imdb).children(share));
        dialog
            .child(all_of_it(self, details, 2, window, cx))
            .children(foot)
    }
}

#[cfg(test)]
mod tests {
    use bridge::{Credits, Person};

    use super::*;
    use crate::stage::{self, Stage};

    fn told(cast: usize) -> Details {
        let person = |at: usize| Person {
            name: format!("Somebody With a Name {at}"),
            ..Person::default()
        };
        Details {
            title: stage::title("tt0000004", "movie", "Paper Harbour"),
            credits: Credits {
                cast: (0..cast).map(person).collect(),
                directors: vec![person(100)],
                ..Credits::default()
            },
            ..Details::default()
        }
    }

    #[gpui::test]
    fn more_stands_at_the_end_of_the_names(cx: &mut gpui::TestAppContext) {
        let film = stage::title("tt0000004", "movie", "Paper Harbour");
        let mut stage = Stage::new(cx, |shared, window, cx| {
            TitlePage::new(shared, film, None, false, window, cx)
        });
        // One line of names, a full one, two, and more than there's room for.
        for cast in [1, 3, 4, 7, 40] {
            for wide in [2560.0, 1600.0, 720.0] {
                stage.resize(wide);
                stage.change(|page, _, cx| {
                    page.page.details = Some(Ok(told(cast)));
                    cx.notify();
                });
                let more = stage.place("all-about").unwrap();
                let names = [
                    "cast 0", "cast 1", "cast 2", "cast 3", "cast 4", "cast 5", "cast 6", "cast 7",
                    "cast 8", "cast 9",
                ];
                let names = names.into_iter().take(cast);
                let names: Vec<_> = names.map_while(|name| stage.place(name)).collect();
                let last = names.last().unwrap();
                let on_its_line = last.top() == more.top() && last.right() + px(GAP) == more.left();
                let on_the_next = more.top() > last.top() && more.left() < last.left();
                assert!(
                    on_its_line || on_the_next,
                    "{cast} at {wide}: {more:?} after {last:?}"
                );
                assert_eq!(more.size.height, last.size.height);
                assert!(more.top() - names[0].top() <= px(MADE), "{cast} at {wide}");
                assert!(more.right() <= px(wide - MARGIN), "{cast} at {wide}");
            }
        }
        stage.press("all-about");
        stage.change(|page, _, _| assert!(page.page.tells_all));
    }

    #[test]
    fn says_who_sent_no_cast_once_all_have_answered() {
        let tellers = |all: &[(&str, Cast)]| -> Vec<Teller> {
            let teller = |(addon, cast): &(&str, Cast)| Teller {
                addon: (*addon).to_owned(),
                cast: cast.clone(),
            };
            all.iter().map(teller).collect()
        };
        let failed = || Cast::Failed("It took too long to answer.".into());
        let says = |all: &[(&str, Cast)]| without_cast(&tellers(all));
        assert_eq!(says(&[]), None);
        assert_eq!(says(&[("One", Cast::None), ("Two", Cast::Waiting)]), None);
        assert_eq!(says(&[("One", Cast::None), ("Two", Cast::Sent)]), None);
        let none = says(&[
            ("One", Cast::None),
            ("Two", Cast::None),
            ("Three", failed()),
        ]);
        assert_eq!(none.unwrap(), "No cast from One or Two. Three had trouble.");
    }
}
