//! Who made a title and who is in it: a line or two on its page, and all of it in a dialog.

use bridge::Lead;
use gpui::Entity;
use zen::{Dialog, DialogFooter};

use crate::{
    art::Art,
    frame::copy_link,
    people::{FACE, Follows, all_of_it, member, person},
    root::Page,
};

use super::*;

/// How high the line of directors and writers is. Under it are faces, or names alone in two lines.
const MADE: f32 = FACE / 2.0;
/// Of each trade, on the page itself.
const MAKERS: usize = 2;
const FACES: usize = 8;
const FACES_WIDE: f32 = 152.0;
const NAMES: usize = 14;
/// What a description has at least if it doesn't fit its three lines.
const LONG: usize = 230;

impl TitlePage {
    /// Whether there's more to say than the page has room for.
    fn has_more(&self) -> bool {
        let about = |title: &Title| title.about.as_ref().map_or(0, String::len) > LONG;
        self.details().map_or(about(&self.title), |details| {
            !details.credits.is_empty() || !details.others.is_empty() || about(&details.title)
        })
    }
}

impl Follows for Root {
    fn art(&self) -> &Entity<Art> {
        &self.art
    }

    /// Where a name on a title's page leads.
    fn follow(&mut self, lead: &Lead, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(page) = &mut self.title {
            page.tells_all = false;
        }
        match lead {
            Lead::Search(text) => {
                self.set_out(Page::Search, window, cx);
                self.fill_search(text, cx);
            }
            Lead::Catalog(place) => {
                self.set_out(Page::Discover, window, cx);
                self.look_at(place.clone(), cx);
            }
            Lead::Title(kind, id) => {
                let title = Title::unknown(kind.clone(), id.clone());
                self.open(title, None, window, cx);
            }
            Lead::Web(url) => cx.open_url(url.as_str()),
        }
    }
}

impl Root {
    /// Who made it and who is in it, in two lines. Nothing at all where nothing is known.
    pub(super) fn credits(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = self.title.as_ref()?;
        let t = cx.theme().tokens;
        let (muted, told) = (t.muted_foreground.color(1.0), t.foreground.color(0.82));
        let lines = |credits: Option<AnyElement>, cast: Option<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .text(TextSize::Sm)
                .children(credits)
                .children(cast)
                .into_any_element()
        };
        let Some(details) = page.details() else {
            // It has its room from the start, so that nothing moves as it comes.
            let waits = page.details.is_none();
            return waits.then(|| div().h(px(MADE + 8.0 + FACE)).into_any_element());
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
            if !made.is_empty() {
                made.push(div().text_color(muted).child("·").into_any_element());
            }
            made.push(div().text_color(muted).child(trade).into_any_element());
            for (at, who) in people.iter().take(MAKERS).enumerate() {
                made.push(person(format!("{trade} {at}"), who, cx));
            }
        }
        let more = page.has_more().then(|| {
            Button::new("all-about")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .child("More")
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(page) = &mut this.title {
                        page.tells_all = true;
                    }
                    cx.notify();
                }))
        });
        // As many as fit: what comes after is on a line further down, out of sight.
        let faces = credits.cast.iter().any(|who| who.photo.is_some());
        let line = |high: f32, gap: f32| {
            div()
                .flex()
                .flex_wrap()
                .text_color(told)
                .content_start()
                .line_height(px(MADE))
                .gap_x(px(gap))
                .gap_y(px(if high > MADE && faces { 8.0 } else { 0.0 }))
                // With room for a face's glow.
                .h(px(high + 2.0))
                .overflow_hidden()
        };
        let made = (!made.is_empty()).then(|| line(MADE, 8.0).children(made).into_any_element());
        let cast: Vec<_> = if faces {
            let some = credits.cast.iter().take(FACES).enumerate();
            some.map(|(at, who)| {
                let member = member(self, ("face", at), who, window, cx);
                div().max_w(px(FACES_WIDE)).child(member).into_any_element()
            })
            .collect()
        } else {
            let some = credits.cast.iter().take(NAMES).enumerate();
            let with = div().text_color(muted).child("With").into_any_element();
            let names = some.map(|(at, who)| person(format!("cast {at}"), who, cx));
            let any = !credits.cast.is_empty();
            any.then_some(with).into_iter().chain(names).collect()
        };
        if made.is_none() && cast.is_empty() && more.is_none() {
            return None;
        }
        let gap = if faces { 20.0 } else { 10.0 };
        let cast = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .children((!cast.is_empty()).then(|| line(FACE, gap).min_w_0().children(cast)))
            .children(more)
            .into_any_element();
        Some(lines(made, Some(cast)))
    }

    /// Everything that's known of the title, over its page.
    pub fn about_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.title.as_ref();
        let open = self.page == Page::Title && page.is_some_and(|page| page.tells_all);
        let name = page.map_or(String::new(), |page| page.title.name.clone());
        let this = cx.weak_entity();
        let dialog = Dialog::new("about", self.asks(open), name)
            .w(px(680.0))
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if let Some(page) = &mut this.title {
                        page.tells_all = open;
                    }
                    cx.notify();
                });
            });
        let Some(details) = page.filter(|_| open).and_then(TitlePage::details) else {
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
