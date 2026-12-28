//! A title as a poster, or as a wide still with how far it's watched.

use bridge::{Marks, Seen, Shape, Title};
use gpui::{
    AnyElement, App, Entity, FocusHandle, FontWeight, IntoElement, Pixels, SharedString, Size,
    Window, black, div, img, linear_color_stop, linear_gradient, prelude::*, px, size, white,
};
use std::{
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};
use url::Url;
use zen::{ActiveTheme, Badge, Icon, IconName, PressableExt, TextSize, ZenTextExt, ease};

use crate::{
    art::{Art, Look},
    buttons::hint,
    look::{Lines, round, round_inside},
};

/// In percent of the usual, everywhere posters are.
static SCALE: AtomicU32 = AtomicU32::new(100);

pub fn set_scale(percent: u32) {
    SCALE.store(percent, Ordering::Relaxed);
}

/// Of whole pixels, or the posters' edges would blur.
fn scaled(usual: f32) -> f32 {
    (usual * SCALE.load(Ordering::Relaxed) as f32 / 100.0).round()
}

pub fn height() -> f32 {
    scaled(252.0)
}

pub fn width(shape: Shape) -> f32 {
    scaled(match shape {
        Shape::Poster => 168.0,
        Shape::Landscape => 448.0,
        Shape::Square => 252.0,
    })
}

pub struct Card<'a> {
    pub id: SharedString,
    pub title: &'a Title,
    pub size: (f32, f32),
    /// In place of the title's own poster.
    pub picture: Option<Url>,
    /// What the account knows of it, in its corners.
    pub marks: Marks,
    /// 0 to 1, for something left halfway.
    pub progress: Option<f32>,
    /// Whether its name shows on its picture without pointing at it.
    pub named: bool,
    pub note: Option<String>,
    /// Takes it away from here: a button on it, for the pointer over it and for Tab.
    pub remove: Option<OnRemove>,
    /// To be given the keyboard with. Without one it has its own.
    pub focus: Option<FocusHandle>,
}

type OnRemove = Box<dyn Fn(&mut Window, &mut App)>;

impl<'a> Card<'a> {
    pub fn poster(id: impl Into<SharedString>, title: &'a Title, shape: Shape) -> Self {
        Self {
            id: id.into(),
            title,
            size: (width(shape), height()),
            picture: None,
            marks: Marks::default(),
            progress: None,
            named: false,
            note: None,
            remove: None,
            focus: None,
        }
    }

    pub fn draw(
        self,
        art: &Entity<Art>,
        open: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = cx.theme().tokens;
        let (w, h) = self.size;
        let area = size(px(w), px(h));
        let name = SharedString::from(self.title.name.clone());
        let rated = art.read(cx).rated(self.title);
        let first = self.picture.as_ref().or(rated.as_ref());
        let look = first
            .into_iter()
            .chain(self.title.poster.as_ref())
            .map(|link| look(art, link, area, window, cx))
            .find(|look| !matches!(look, Look::Missing))
            .unwrap_or(Look::Missing);
        let bare = matches!(look, Look::Missing);
        let fact = self
            .note
            .or_else(|| self.title.year.map(|year| year.to_string()));
        // In words too, for whoever points at it or has it read out.
        let words = in_words(&self.marks);
        let said = words.clone().into_iter().filter(|_| !self.named);
        let note = Some(fact.clone().into_iter().chain(said).collect::<Vec<_>>())
            .filter(|parts| !parts.is_empty())
            .map(|parts| parts.join(" · "));
        let spoken = [vec![name.to_string()], words].concat().join(", ");
        // For whoever came with the keys, as for whoever points at it.
        let keys = window.last_input_was_keyboard();
        let chosen = self
            .focus
            .as_ref()
            .is_some_and(|f| keys && f.is_focused(window));
        let always = self.named || chosen;
        let group = SharedString::from(format!("{}-card", self.id));
        let remove = self.remove.map(|remove| {
            let button = div()
                .id(SharedString::from(format!("{}-remove", self.id)))
                .pressable(format!("Remove {name}"), cx)
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(round_inside(cx))
                .bg(black().opacity(0.76))
                .text_color(white())
                .opacity(0.0)
                .group_hover(group.clone(), |s| s.opacity(1.0))
                .focus_visible(|s| s.opacity(1.0).border_2().border_color(white()))
                .hover(|s| s.bg(black().opacity(0.9)))
                .child(Icon::new(IconName::XMarkMicro).size(px(16.0)))
                // Not the card's as well.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    remove(window, cx);
                });
            div().absolute().top(px(8.0)).right(px(8.0)).child(hint(
                format!("{}-remove", self.id),
                "Remove",
                button,
            ))
        });
        div()
            .id(self.id)
            .pressable(spoken, cx)
            .when_some(self.focus, |card, focus| card.track_focus(&focus))
            .group(group.clone())
            .relative()
            .w(px(w))
            .h(px(h))
            .rounded(round(cx))
            .bg(t.muted.color(0.5))
            .transition(Duration::from_millis(160), ease::out())
            .hover(|s| s.layer_scale(1.03))
            .active(|s| s.layer_scale(0.99))
            .children(picture(look, area, round(cx)))
            // Without a picture its name stands in for one.
            .when(bare, |card| {
                card.child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(4.0))
                        .text_center()
                        .text_color(t.muted_foreground.color(1.0))
                        .child(
                            div()
                                .text(TextSize::Base)
                                .font_weight(FontWeight::SEMIBOLD)
                                .lines(lines_in(h))
                                .child(name.clone()),
                        )
                        .children(fact.map(|fact| div().text(TextSize::Xs).lines(2).child(fact))),
                )
            })
            .when(!bare, |card| {
                card.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .pt(px(40.0))
                        .px(px(12.0))
                        // Clear of the bar that some have there: all names stand on one line.
                        .pb(px(20.0))
                        .rounded_b(round(cx))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(black().opacity(0.0), 0.0),
                            linear_color_stop(black().opacity(0.88), 0.7),
                        ))
                        .text_color(white())
                        .when(!always, |caption| {
                            caption
                                .opacity(0.0)
                                .group_hover(group.clone(), |s| s.opacity(1.0))
                        })
                        .child(
                            div()
                                .text(TextSize::Sm)
                                .font_weight(FontWeight::SEMIBOLD)
                                .lines(2)
                                .child(name),
                        )
                        .children(note.map(|note| {
                            div()
                                .text(TextSize::Xs)
                                .text_color(white().opacity(0.72))
                                .child(note)
                        })),
                )
            })
            .children(self.progress.map(|done| progress(done, 12.0, cx)))
            .children(marks(&self.marks, cx))
            // The hairline is on top, so it shows on any picture.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(round(cx))
                    .border_1()
                    .border_color(t.tint.color(0.08))
                    .group_hover(group, |s| s.border_color(t.tint.color(0.32))),
            )
            .children(remove)
            .on_click(move |_, window, cx| open(window, cx))
            .into_any_element()
    }
}

/// How many lines of its name fit on a card as high as that, clear of the marks in its corners and
/// of the line under it.
fn lines_in(height: f32) -> usize {
    let room = height - 2.0 * 40.0 - 20.0;
    (room / TextSize::Base.line_height()).max(1.0) as usize
}

fn halfway(marks: &Marks) -> Option<f32> {
    match marks.seen {
        Seen::Begun { done, .. } if done >= 0.01 => Some(done),
        _ => None,
    }
}

fn numbered(id: Option<&String>) -> Option<String> {
    let (season, number) = episode(id?)?;
    Some(format!("S{season} E{number}"))
}

fn in_words(marks: &Marks) -> Vec<String> {
    let seen = match &marks.seen {
        Seen::Not => None,
        Seen::Begun { episode, done } => Some(match numbered(episode.as_ref()) {
            Some(number) => format!("Up to {number}"),
            None if *done > 0.0 => format!("{:.0}% watched", (done * 100.0).max(1.0)),
            None => "Begun".into(),
        }),
        Seen::New(1) => Some("1 new episode".into()),
        Seen::New(n) => Some(format!("{n} new episodes")),
        Seen::All => Some("Watched".into()),
    };
    let kept = marks.in_library.then(|| "In library".to_owned());
    seen.into_iter().chain(kept).collect()
}

/// Zen's badge, for something said on a picture: white on nearly black, whatever is under it.
fn mark() -> Badge {
    Badge::new()
        .absolute()
        .bg(black().opacity(0.76))
        .border_color(white().opacity(0.2))
        .text_color(white())
}

/// Watched.
pub fn tick() -> Badge {
    mark().child(Icon::new(IconName::CheckMicro).size(px(16.0)))
}

/// The marks on a poster at rest. White on nearly black glass with a light edge, so they stand on
/// any picture, and each has a shape or words of its own: a tick for watched, an episode's number
/// and a bar for begun, a ribbon for the library.
fn marks(marks: &Marks, cx: &App) -> Vec<AnyElement> {
    let words = |text: String| mark().top(px(8.0)).left(px(8.0)).child(text);
    let seen = match &marks.seen {
        Seen::Not => None,
        Seen::All => Some(tick().top(px(8.0)).left(px(8.0))),
        Seen::New(n) => Some(words(format!("{n} new"))),
        Seen::Begun { episode, .. } => match numbered(episode.as_ref()) {
            Some(number) => Some(words(number)),
            // The bar says it.
            None if halfway(marks).is_some() => None,
            None => Some(words("Begun".into())),
        },
    };
    let bar = halfway(marks).map(|done| {
        div()
            .absolute()
            .left(px(8.0))
            .right(px(8.0))
            .bottom(px(8.0))
            .h(px(8.0))
            .p(px(2.0))
            .rounded_full()
            .bg(black().opacity(0.76))
            .child(
                div()
                    .h_full()
                    .w(gpui::relative(done.clamp(0.04, 1.0)))
                    .rounded_full()
                    .bg(cx.theme().tokens.primary.color(1.0)),
            )
    });
    let kept = marks.in_library.then(|| {
        mark()
            .top(px(8.0))
            .right(px(8.0))
            .child(Icon::path("bookmark.svg").size(px(16.0)))
    });
    let bar = bar.map(IntoElement::into_any_element);
    let said = seen.into_iter().chain(kept);
    said.map(IntoElement::into_any_element).chain(bar).collect()
}

/// How far it's watched, along the bottom of its picture.
pub fn progress(done: f32, inset: f32, cx: &App) -> impl IntoElement + use<> {
    div()
        .absolute()
        .left(px(inset))
        .right(px(inset))
        .bottom(px(8.0))
        .h(px(3.0))
        .rounded_full()
        .bg(white().opacity(0.25))
        .child(
            div()
                .h_full()
                .w(gpui::relative(done.clamp(0.02, 1.0)))
                .rounded_full()
                .bg(cx.theme().tokens.primary.color(1.0)),
        )
}

pub fn look(
    art: &Entity<Art>,
    link: &Url,
    area: Size<gpui::Pixels>,
    window: &Window,
    cx: &mut App,
) -> Look {
    art.update(cx, |art, cx| art.get(link, area, window, cx))
}

/// An episode's still, too coarse to give anything away if it's `hidden`.
pub fn still_of(
    art: &Entity<Art>,
    link: &Url,
    area: Size<gpui::Pixels>,
    hidden: bool,
    window: &Window,
    cx: &mut App,
) -> Look {
    let area = if hidden {
        area.map(|side| side / 16.0)
    } else {
        area
    };
    look(art, link, area, window, cx)
}

/// The picture over its whole box, fading in when it has just come.
pub fn picture(look: Look, area: Size<gpui::Pixels>, radius: Pixels) -> Option<AnyElement> {
    let Look::Ready(image, faded) = look else {
        return None;
    };
    Some(
        img(image)
            .absolute()
            .top_0()
            .left_0()
            .w(area.width)
            .h(area.height)
            .rounded(radius)
            .object_fit(gpui::ObjectFit::Cover)
            .opacity(faded)
            .into_any_element(),
    )
}

/// The season and number in an episode's IMDb id: `tt0903747:2:5`. Others count in ways of their
/// own.
pub fn episode(id: &str) -> Option<(u32, u32)> {
    let mut parts = id.strip_prefix("tt")?.split(':').skip(1);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// A wide picture of a title. Cinemeta serves one for every IMDb id, and it's Stremio's own.
pub fn still(title: &Title) -> Option<Url> {
    let id = title.imdb.as_ref()?;
    format!("https://images.metahub.space/background/small/{id}/img")
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_stays_on_its_card() {
        assert_eq!(lines_in(252.0), 6);
        assert_eq!(lines_in(189.0), 3);
        assert_eq!(lines_in(60.0), 1);
    }

    #[test]
    fn reads_an_episode_out_of_its_id() {
        assert_eq!(episode("tt0903747:2:5"), Some((2, 5)));
        assert_eq!(episode("kitsu:123:5"), None);
        assert_eq!(episode("tt0111161"), None);
    }
}
