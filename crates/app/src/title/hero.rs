//! The top of a title's page: its name, the button that plays, and what's known of it.

use bridge::{Lead, Named, Opinion};

use gpui::{App, Entity, Pixels, Size};
use url::Url;

use crate::{
    art::{Art, Look},
    look::{Lines, ink},
    menus::Titles,
    people::named,
};

use super::*;

/// No wider than this is a title's logo.
const LOGO: f32 = 420.0;
/// A line of what it's about.
const ABOUT: f32 = 24.0;
/// The least that Play has where an episode's number comes on it.
const PLAY: f32 = 168.0;

/// A title's name as its own lettering, no larger than `area`, or in words. Those stay until the
/// lettering is there if they're `said` already.
pub fn lettering(
    art: &Entity<Art>,
    logo: Option<&Url>,
    name: &str,
    said: bool,
    area: Size<Pixels>,
    window: &Window,
    cx: &mut App,
) -> AnyElement {
    let logo = logo.map(|link| art.update(cx, |art, cx| art.get_whole(link, area, window, cx)));
    match logo {
        Some(Look::Ready(image, faded)) => {
            let size = image.size(0);
            let (wide, high) = (size.width.0 as f32, size.height.0 as f32);
            let fit = (f32::from(area.width) / wide)
                .min(f32::from(area.height) / high)
                .min(1.0);
            gpui::img(image)
                .w(px(wide * fit))
                .h(px(high * fit))
                .opacity(faded)
                .into_any_element()
        }
        // Not the name for a moment and then the logo. Most are about so wide for their height.
        Some(Look::Loading) if !said => {
            Skeleton::new(SharedString::from(format!("logo-waits {name}")))
                .w((area.height * 2.5).min(area.width))
                .h(area.height * 0.75)
                .into_any_element()
        }
        _ if name.is_empty() => Skeleton::new("name-waits")
            .w(px(280.0))
            .h(px(TextSize::Xl4.line_height()))
            .into_any_element(),
        _ => div()
            // A very long one is smaller, so that all of it can be read somewhere.
            .map(|words| match name.chars().count() {
                ..=60 => words.text(TextSize::Xl4).lines(2),
                _ => words.text(TextSize::Xl).lines(3),
            })
            .font_weight(FontWeight::BOLD)
            .tracking_tight()
            .child(name.to_owned())
            .into_any_element(),
    }
}

impl TitlePage {
    /// The name, the facts, the button and what it's about.
    pub(super) fn hero(&self, wide: Pixels, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let page = &self.page;
        let about = page
            .details()
            .and_then(|details| details.title.about.clone())
            .or_else(|| page.title.about.clone());
        let waits = (about.is_none() && page.details.is_none()).then(|| {
            let lines = [740.0, 700.0, 420.0].into_iter().enumerate();
            lines.map(|(at, wide)| waits::words(("about-waits", at), wide, ABOUT))
        });
        div()
            .max_w(px(WORDS))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.name_or_logo(page, window, cx))
            .child(self.facts(page, cx))
            .child(self.play_row(cx))
            .child(
                div()
                    .min_h(px(3.0 * ABOUT))
                    .text(TextSize::Base)
                    .line_height(px(ABOUT))
                    .text_color(t.foreground.color(0.82))
                    .children(waits.into_iter().flatten())
                    .children(about.map(|about| div().lines(3).child(about))),
            )
            .children(self.credits(wide, window, cx))
            .into_any_element()
    }

    /// At the foot of its box, so that what's under it stays where it is whichever it is.
    fn name_or_logo(
        &self,
        page: &Opened,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let area = size(px(LOGO), px(NAME));
        let logo = page.details().and_then(|details| details.logo.as_ref());
        let words = &page.title.name;
        let said = page.waited.get() && !words.is_empty();
        let name = lettering(&self.shared.art, logo, words, said, area, window, cx);
        div()
            .h(px(NAME))
            .flex()
            .flex_col()
            .justify_end()
            .items_start()
            .child(name)
    }

    /// Year, length, rating and genres in a line, the last two leading somewhere.
    fn facts(&self, page: &Opened, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let mut facts: Vec<AnyElement> = page
            .measures()
            .map(|fact| div().child(fact).into_any_element())
            .collect();
        let details = page.details();
        facts.extend(page.rating().map(|rating| {
            let link = details.and_then(|details| details.imdb.clone());
            let rating = Named {
                name: rating,
                to: link.map(Lead::Web),
            };
            named("rating".into(), &rating, cx)
        }));
        let genres = details.iter().flat_map(|details| &details.genres).take(3);
        facts.extend(
            genres
                .enumerate()
                .map(|(at, genre)| named(format!("genre {at}"), genre, cx)),
        );
        let dot = || div().child("·").into_any_element();
        let facts = facts
            .into_iter()
            .enumerate()
            .flat_map(|(at, fact)| (at > 0).then(dot).into_iter().chain([fact]));
        div()
            .h(px(20.0))
            .flex()
            .flex_wrap()
            .overflow_hidden()
            .gap_x(px(8.0))
            .text(TextSize::Sm)
            .text_color(muted)
            .children(facts)
            // What else there is comes after what's known already.
            .children(
                page.details
                    .is_none()
                    .then(|| waits::words("facts-wait", 180.0, 20.0)),
            )
    }

    /// The one bright button, and what it will play.
    pub(super) fn play_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = &self.page;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let does = if self.watching(cx).is_some() {
            "Back to"
        } else if page.start() > 0.0 {
            "Resume"
        } else {
            "Play"
        };
        let label = match page.video.as_deref().and_then(episode) {
            Some((season, number)) => format!("{does} S{season} E{number}"),
            None if does == "Back to" => "Back to it".into(),
            None => does.into(),
        };
        let (what, able) = match &page.streams {
            Streams::None => (String::new(), false),
            Streams::Waiting if page.play_soon => {
                ("Starts as soon as a release is found".into(), false)
            }
            Streams::Waiting => ("Finding releases".into(), true),
            Streams::Nobody => ("None of your addons has releases".into(), false),
            Streams::Failed(why) => (why.clone(), false),
            Streams::Ready(data) => match page.takes(data) {
                Some((at, takes)) => {
                    let what = data.results[at].summary();
                    let what = match takes {
                        Takes::Best => what,
                        Takes::Again => format!("Last used: {what}"),
                        Takes::Nearest => format!("Nearest to your last choice: {what}"),
                        Takes::BestInstead => format!("Your last choice is gone. The best: {what}"),
                    };
                    (what, true)
                }
                None if page
                    .video
                    .as_ref()
                    .is_some_and(|v| self.shared.finder.read(cx).caching.has(v)) =>
                {
                    let coming = page
                        .video
                        .as_ref()
                        .is_some_and(|v| self.shared.finder.read(cx).caching.is_coming(v));
                    let what = if coming {
                        "Being cached. It can be played once that's done."
                    } else {
                        "Asked for. It can be played once it's cached."
                    };
                    (what.into(), false)
                }
                None if data.results.iter().any(Stream::is_to_be_cached) => (
                    "No release of it is cached yet. Start caching one of them.".into(),
                    false,
                ),
                None => ("No release that plays was found".into(), false),
            },
        };
        let mut play = Button::new("play")
            .size(ButtonSize::Lg)
            .disabled(!able && !page.play_soon)
            .loading(page.play_soon)
            // As wide with an episode's number as before that's known: the others stay put.
            .when(has_episodes(&page.title), |play| play.min_w(px(PLAY)))
            .child(Icon::new(IconName::Play).size(px(20.0)))
            .child(label)
            .on_click(cx.listener(|this, _, window, cx| this.play(None, window, cx)));
        if let Some(focus) = &page.play {
            play = play.focus_handle(focus);
        }
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(play)
            .children(page.one_pane.then(|| {
                Button::new("releases")
                    .variant(ButtonVariant::Outline)
                    .child("Releases")
                    .on_click(cx.listener(|this, _, _, cx| this.show_releases(cx)))
            }))
            .child(self.keeps(page, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(buttons)
            .child(
                div()
                    .h(px(20.0))
                    .truncate()
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child(what),
            )
            .into_any_element()
    }

    /// Whether it's in the library and watched, what's thought of it, with Trakt whether it's in
    /// the watchlist and rated, and its trailer. What isn't known yet has its button already, and
    /// the trailer is last: nobody knows of one before it's there, and it moves none of the others.
    fn keeps(&self, page: &Opened, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = &page.title;
        let tone = cx.theme().tokens.primary.color(1.0);
        let button = |id: &'static str, says: String, icon: Icon, on: bool| {
            let icon = icon.size(px(20.0)).when(on, |icon| icon.color(tone));
            let button = Button::new(id)
                .variant(ButtonVariant::Ghost)
                .color(ink())
                .size(ButtonSize::Icon)
                .label(says.clone())
                .child(icon);
            (id, says, button)
        };
        let shown = |(id, says, button): (&'static str, String, Button),
                     does: fn(&mut Titles, Title, &mut Window, &mut Context<Titles>),
                     cx: &mut Context<Self>| {
            let title = title.clone();
            let button = button.on_click(cx.listener(move |this, _, window, cx| {
                let title = title.clone();
                let titles = &this.shared.titles;
                titles.update(cx, |titles, cx| does(titles, title, window, cx));
            }));
            hint(id, says, button)
        };
        let library = if self.shared.titles.read(cx).standing(title).in_library {
            shown(
                button(
                    "keep",
                    "Remove from library".into(),
                    Icon::path("bookmark.svg"),
                    true,
                ),
                |this, title, window, cx| this.change_later(What::LeaveLibrary, title, window, cx),
                cx,
            )
        } else {
            let add = button(
                "keep",
                "Add to library".into(),
                Icon::path("bookmark-empty.svg"),
                false,
            );
            shown(add, Titles::add_to_library, cx)
        };
        let trakts = self.shared.trakt.read(cx).is_on() && title.key().starts_with("tt");
        let watchlist = trakts.then(|| {
            let says = if self.shared.trakt.read(cx).in_watchlist(title) {
                "Remove from Trakt watchlist"
            } else {
                "Add to Trakt watchlist"
            };
            shown(
                button(
                    "list",
                    says.into(),
                    Icon::path("list.svg"),
                    self.shared.trakt.read(cx).in_watchlist(title),
                ),
                Titles::change_watchlist,
                cx,
            )
        });
        let rating = trakts.then(|| {
            let (says, icon) = match self.shared.trakt.read(cx).rating(title) {
                Some(rating) => (format!("You gave it {rating} of 10"), "star-full.svg"),
                None => ("Rate on Trakt".into(), "star.svg"),
            };
            let rated = self.shared.trakt.read(cx).rating(title).is_some();
            shown(
                button("rate-it", says, Icon::path(icon), rated),
                |this, title, _, cx| this.ask_for_rating(title, cx),
                cx,
            )
        });
        // None where there's nothing to mark.
        let watched = if title.kind == "movie" {
            Some(self.shared.titles.read(cx).standing(title).watched)
        } else {
            let waits = page.details.is_none().then_some(false);
            let seen = self.all_seen(None, cx).or(waits);
            seen.filter(|_| has_episodes(title))
        };
        let seen = watched.map(|watched| {
            let (id, says, button) = button(
                "seen",
                mark_words(!watched).into(),
                Icon::path("watched.svg"),
                watched,
            );
            let title = title.clone();
            let known = title.kind == "movie" || page.details.is_some();
            let button = button.disabled(!known);
            let button = button.on_click(cx.listener(move |this, _, window, cx| {
                let title = title.clone();
                let titles = &this.shared.titles;
                titles.update(cx, |titles, cx| match &*title.kind {
                    "movie" => titles.mark_film(title, !watched, window, cx),
                    _ => titles.mark_series(title, None, !watched, window, cx),
                });
            }));
            hint(id, says, button)
        });
        let trailer = page.details().and_then(|details| details.trailer.clone());
        let trailer = trailer.map(|link| {
            let (id, says, button) = button(
                "trailer",
                "Trailer".into(),
                Icon::path("trailer.svg"),
                false,
            );
            let button = button.on_click(move |_, _, cx| cx.open_url(link.as_str()));
            hint(id, says, button)
        });
        let (opinion, asked) = self
            .shared
            .bridge
            .read(|model| (model.opinion(), model.is_asked_for_opinion()));
        let thinks = opinion.or(asked.then_some(Opinion::None)).map(|now| {
            [
                (
                    Opinion::Liked,
                    "like",
                    "Like",
                    ["thumb.svg", "thumb-full.svg"].map(Icon::path),
                ),
                (
                    Opinion::Loved,
                    "love",
                    "Love",
                    [IconName::Heart, IconName::HeartSolid].map(Icon::new),
                ),
            ]
            .map(|(this, id, says, icons)| {
                let on = now == this;
                let [off, lit] = icons;
                let icon = if on { lit } else { off };
                let (id, says, button) = button(id, says.into(), icon, on);
                let next = if on { Opinion::None } else { this };
                let button = button
                    .disabled(opinion.is_none())
                    .pressed(on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shared.bridge.set_opinion(next);
                        cx.notify();
                    }));
                hint(id, says, button)
            })
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(library)
            .children(seen)
            .children(thinks.into_iter().flatten())
            .children(watchlist)
            .children(rating)
            .children(trailer)
    }
}
