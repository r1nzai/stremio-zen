//! A title as a poster, or as a wide still with how far it's watched.

use bridge::{Shape, Title};
use gpui::{
    AnyElement, App, Entity, FontWeight, IntoElement, SharedString, Size, Window, black, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, size, white,
};
use std::time::Duration;
use url::Url;
use zen::{ActiveTheme, Icon, IconName, PressableExt, TextSize, ZenTextExt, ease};

use crate::art::{Art, Look};

pub const HEIGHT: f32 = 252.0;
pub const RADIUS: f32 = 10.0;

pub fn width(shape: Shape) -> f32 {
    match shape {
        Shape::Poster => 168.0,
        Shape::Landscape => 448.0,
        Shape::Square => HEIGHT,
    }
}

pub struct Card<'a> {
    pub id: SharedString,
    pub title: &'a Title,
    pub size: (f32, f32),
    /// In place of the title's own poster.
    pub picture: Option<Url>,
    /// 0 to 1, for something left halfway.
    pub progress: Option<f32>,
    /// Whether its name shows without pointing at it.
    pub named: bool,
    pub note: Option<String>,
    /// Takes it away from here: a button on it, for the pointer over it and for Tab.
    pub remove: Option<OnRemove>,
}

type OnRemove = Box<dyn Fn(&mut Window, &mut App)>;

impl<'a> Card<'a> {
    pub fn poster(id: impl Into<SharedString>, title: &'a Title, shape: Shape) -> Self {
        Self {
            id: id.into(),
            title,
            size: (width(shape), HEIGHT),
            picture: None,
            progress: None,
            named: false,
            note: None,
            remove: None,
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
        let first = self.picture.as_ref();
        let look = first
            .into_iter()
            .chain(self.title.poster.as_ref())
            .map(|link| look(art, link, area, window, cx))
            .find(|look| !matches!(look, Look::Missing))
            .unwrap_or(Look::Missing);
        let bare = matches!(look, Look::Missing);
        let note = self
            .note
            .or_else(|| self.title.year.map(|year| year.to_string()));
        let always = self.named;
        let group = SharedString::from(format!("{}-card", self.id));
        let remove = self.remove.map(|remove| {
            div()
                .id(SharedString::from(format!("{}-remove", self.id)))
                .pressable(format!("Remove {name}"), cx)
                .absolute()
                .top(px(8.0))
                .right(px(8.0))
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(black().opacity(0.7))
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
                })
        });
        div()
            .id(self.id)
            .pressable(name.clone(), cx)
            .group(group.clone())
            .relative()
            .w(px(w))
            .h(px(h))
            .rounded(px(RADIUS))
            .bg(t.muted.color(0.5))
            .transition(Duration::from_millis(160), ease::out())
            .hover(|s| s.layer_scale(1.03))
            .active(|s| s.layer_scale(0.99))
            .children(picture(look, area, RADIUS))
            // Without a picture its name stands in for one.
            .when(bare, |card| {
                card.child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_center()
                        .text(TextSize::Base)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.muted_foreground.color(1.0))
                        .child(name.clone()),
                )
            })
            .when(!bare || always, |card| {
                card.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .pt(px(40.0))
                        .px(px(12.0))
                        .pb(px(if self.progress.is_some() { 16.0 } else { 12.0 }))
                        .rounded_b(px(RADIUS))
                        .bg(linear_gradient(
                            180.0,
                            linear_color_stop(black().opacity(0.0), 0.0),
                            linear_color_stop(black().opacity(0.86), 1.0),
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
                                .line_clamp(2)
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
            .children(self.progress.map(|progress| {
                div()
                    .absolute()
                    .left(px(12.0))
                    .right(px(12.0))
                    .bottom(px(8.0))
                    .h(px(3.0))
                    .rounded_full()
                    .bg(white().opacity(0.25))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(progress.clamp(0.02, 1.0)))
                            .rounded_full()
                            .bg(t.primary.color(1.0)),
                    )
            }))
            // The hairline is on top, so it shows on any picture.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(t.tint.color(0.08))
                    .group_hover(group, |s| s.border_color(t.tint.color(0.32))),
            )
            .children(remove)
            .on_click(move |_, window, cx| open(window, cx))
            .into_any_element()
    }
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

/// The picture over its whole box, fading in when it has just come.
pub fn picture(look: Look, area: Size<gpui::Pixels>, radius: f32) -> Option<AnyElement> {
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
            .rounded(px(radius))
            .object_fit(gpui::ObjectFit::Cover)
            .opacity(faded)
            .into_any_element(),
    )
}
