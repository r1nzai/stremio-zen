//! Zen's own measures, for what the app draws itself. Zen's parts are used as they come; these
//! are for the rows, posters and panels that Zen doesn't have, so that they look like its own.
//! What departs from Zen's look, and why, is listed in specs/design.md under "Zen's look".

use gpui::{App, Hsla, Pixels, Styled, black, px, white};
use zen::{ActiveTheme, GlassExt};

/// What's pressed: a row, a poster, a button. As Zen's buttons, fields and menu items.
pub fn round(cx: &App) -> Pixels {
    px(cx.theme().tokens.radius)
}

/// What holds other things: a panel, a pane, a card. As Zen's cards and menus.
pub fn round_card(cx: &App) -> Pixels {
    px(cx.theme().tokens.radius + 2.0)
}

/// What's inside one of those: a still in its row, a mark on a poster. As Zen's badges.
pub fn round_inside(cx: &App) -> Pixels {
    px(cx.theme().tokens.radius - 2.0)
}

/// What a window's text is like, before anything in it says otherwise.
pub fn words<E: Styled>(whole: E) -> E {
    whole
        .font_family("Geist")
        .text_size(px(14.0))
        .line_height(px(20.0))
}

/// What stands on a film or a picture is written in this: Zen's grey is for a page. Zen's buttons
/// go to white when they're pointed at.
pub fn ink() -> Hsla {
    white().opacity(0.9)
}

pub trait OnPicture: Styled + Sized {
    /// Under buttons that stand on a picture, one or a few together: dark enough for them where
    /// it's white, and with a light edge for where it's black.
    fn behind_buttons(self, cx: &App) -> Self {
        self.rounded(round(cx))
            .bg(black().opacity(0.66))
            .border_1()
            .border_color(white().opacity(0.24))
    }

    /// Zen's glass for what stands on a picture, darker than on a page: the film isn't drawn by
    /// the app, so there's nothing to blur, and it can be white.
    fn on_picture(self, cx: &App) -> Self {
        self.glass(cx.theme())
            .bg(black().opacity(0.8))
            .border_color(cx.theme().tokens.tint.color(0.14))
    }

    /// Zen's glass as it comes, where mpv has the film soft behind it.
    fn on_glass(self, cx: &App) -> Self {
        self.glass(cx.theme())
    }
}

impl<E: Styled> OnPicture for E {}
