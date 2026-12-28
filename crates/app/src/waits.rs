//! What stands in for what's on its way: as large as that will be, and where it will be. Pages lay
//! out both with the same code, so what's here is only the pieces.

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, Pixels, Size, Window, div, prelude::*, px,
};
use zen::{ActiveTheme, Skeleton};

use crate::{
    art::Look,
    card,
    look::{MARGIN, round},
    shelf::GAP,
};

/// As high as Zen's buttons, boxes and selects are.
pub const CONTROL: f32 = 40.0;

/// A line of words that are given no size of their own, by GPUI's line height for them.
pub const BODY: f32 = 26.0;

/// How many of these it takes, `gap` apart, to fill `room` to its end or past it.
pub fn enough(room: Pixels, each: f32, gap: f32) -> usize {
    ((f32::from(room) + gap) / (each + gap)).ceil().max(1.0) as usize
}

/// The light edge of a poster, on top so that it shows on any picture.
pub fn hairline(cx: &App) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(round(cx))
        .border_1()
        .border_color(cx.theme().tokens.tint.color(0.08))
}

/// For a poster.
pub fn poster(id: impl Into<ElementId>, (w, h): (f32, f32), cx: &App) -> Div {
    let id = id.into();
    let name = id.clone();
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .debug_selector(move || name.to_string())
        .child(Skeleton::new(id).size_full().rounded(round(cx)))
        .child(hairline(cx))
}

/// For a row of posters: as many as the window is wide.
pub fn shelf(id: &str, size: (f32, f32), window: &Window, cx: &App) -> Div {
    let room = window.viewport_size().width - px(MARGIN);
    div()
        .px(px(MARGIN))
        .flex()
        .gap(px(GAP))
        .overflow_hidden()
        .children(
            (0..enough(room, size.0, GAP))
                .map(|at| poster(ElementId::Name(format!("{id}-{at}").into()), size, cx)),
        )
}

/// For a line of words in a line that's `high`: as high as the letters are, in the middle of it.
pub fn words(id: impl Into<ElementId>, wide: f32, high: f32) -> Div {
    div().h(px(high)).max_w_full().flex().items_center().child(
        Skeleton::new(id)
            .w(px(wide))
            .max_w_full()
            .h(px((high * 0.55).round())),
    )
}

/// A picture in its box, from when it's asked for: what stands in for it, then the picture coming
/// up over that, or the bare box where there's none.
pub fn picture(
    id: impl Into<ElementId>,
    look: Look,
    area: Size<Pixels>,
    radius: Pixels,
    cx: &App,
) -> AnyElement {
    let t = cx.theme().tokens;
    let whole = |of: Div| of.absolute().inset_0().rounded(radius);
    match look {
        Look::Loading => Skeleton::new(id)
            .absolute()
            .inset_0()
            .rounded(radius)
            .into_any_element(),
        Look::Missing => whole(div()).bg(t.muted.color(0.5)).into_any_element(),
        Look::Ready(_, faded) => whole(div())
            // As light as what stood there, or it would go dark for a moment.
            .when(faded < 1.0, |under| under.bg(t.tint.color(0.04)))
            .children(card::picture(look, area, radius))
            .into_any_element(),
    }
}
