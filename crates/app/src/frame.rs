//! What's round every page: the bar down the side, and the title bar, which is the app's own.

use gpui::{
    AnyElement, App, Context, CursorStyle, FontWeight, Hsla, IntoElement, MouseButton,
    SharedString, Window, WindowControlArea, div, prelude::*, px, rgb, white,
};
use zen::{
    ActiveTheme, Align, GlassExt, Icon, IconName, Input, PressableExt, Side, Spinner, TextSize,
    Tooltip, ZenTextExt,
};

use crate::root::{Page, Root};

pub const SIDE: f32 = 72.0;
pub const TOP: f32 = 56.0;
/// From a page's edges to what's in it.
pub const MARGIN: f32 = 32.0;
/// Narrower than this, a title's name and the search box take turns.
const TIGHT: f32 = 900.0;

impl Root {
    pub fn side_bar(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = *cx.theme();
        let t = theme.tokens;
        let link = |id: &'static str, icon: Icon, page: Page, cx: &mut Context<Self>| {
            let active = self.page == page;
            let button = div()
                .id(id)
                .pressable(id, cx)
                .relative()
                .size(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .text_color(if active {
                    t.foreground.color(1.0)
                } else {
                    t.muted_foreground.color(1.0)
                })
                .when(active, |b| b.bg(t.primary.color(0.18)))
                .hover(|s| s.bg(t.tint.color(0.07)).text_color(t.foreground.color(1.0)))
                .child(icon.size(px(22.0)))
                .children((page == Page::Updates && self.updates.waiting()).then(|| {
                    div()
                        .absolute()
                        .top(px(9.0))
                        .right(px(9.0))
                        .size(px(8.0))
                        .rounded_full()
                        .bg(t.primary.color(1.0))
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go(page, window, cx);
                }));
            Tooltip::new((id, 1usize))
                .side(Side::Beside)
                // Clear of the bar.
                .offset((SIDE - 44.0) / 2.0 + 6.0)
                .px_3()
                .py(px(6.0))
                .text(TextSize::Xs)
                .align(Align::Center)
                .trigger(button)
                .child(id)
        };
        div()
            .flex_none()
            .w(px(SIDE))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .pt(px(6.0))
            .pb(px(14.0))
            .glass(&theme)
            .glass_blur()
            .border_0()
            .border_r_1()
            // As much title bar as the rest of the top.
            .child(
                div()
                    .w_full()
                    .h(px(TOP - 6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        Icon::new(IconName::Play)
                            .size(px(24.0))
                            .color(t.primary.color(1.0)),
                    ),
            )
            .child(link("Board", Icon::path("home.svg"), Page::Board, cx))
            .child(div().flex_1())
            .child(link("Speed", Icon::path("gauge.svg"), Page::Speed, cx))
            .child(link(
                "Updates",
                Icon::new(IconName::ArrowPath),
                Page::Updates,
                cx,
            ))
            .child(link("Account", Icon::path("person.svg"), Page::Account, cx))
    }

    pub fn top_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.theme().tokens;
        let name = match self.page {
            Page::Board => "Board",
            Page::Search => "Search",
            Page::Speed => "Speed",
            Page::Updates => "Updates",
            Page::Account => "Account",
            Page::Title => "",
        };
        // A title's name and facts, once they've left the page.
        let title = self.title.as_ref().filter(|_| self.page == Page::Title);
        let shown = title.map_or(0.0, |title| title.in_header(window.viewport_size()));
        let name = match title {
            Some(title) if shown > 0.0 => {
                let facts: Vec<_> = title.number().into_iter().chain(title.facts()).collect();
                div()
                    .opacity(shown)
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .tracking_tight()
                            .child(title.title.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text(TextSize::Xs)
                            .line_height(px(16.0))
                            .text_color(t.muted_foreground.color(1.0))
                            .child(facts.join("  ·  ")),
                    )
            }
            _ => div()
                .truncate()
                .text(TextSize::Lg)
                .font_weight(FontWeight::SEMIBOLD)
                .tracking_tight()
                .child(name),
        };
        // Where the name and the search box don't both fit, the box waits behind its icon.
        let room = window.viewport_size().width - px(SIDE);
        let small = room < px(TIGHT) && shown > 0.0 && !self.search.focus.is_focused(window);
        let back = self.can_go_back().then(|| {
            icon_button("back", "Back", Icon::new(IconName::ArrowLeft), cx)
                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
        });
        let search = Input::new("search")
            .placeholder("Search films and series   Ctrl K")
            .aria_label("Search")
            .track_focus(&self.search.focus)
            .on_change(cx.listener(|this, text: &SharedString, window, cx| {
                this.typed(text.to_string(), window, cx);
            }))
            .rounded_full()
            .w_full();
        // Over the page, which scrolls under it. At the top of a title's page there's only its
        // picture there.
        let bare =
            self.page == Page::Title && self.title.as_ref().is_some_and(|title| title.at_top());
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOP))
            .flex()
            .items_center()
            .window_control_area(WindowControlArea::Drag)
            .when(!bare, |bar| {
                bar.bg(t.background.color(0.6))
                    .backdrop_blur(px(24.0))
                    .border_b_1()
                    .border_color(t.tint.color(0.05))
            })
            .pl(px(MARGIN - 8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(back)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pl(px(8.0))
                            .pr(px(16.0))
                            .child(name),
                    ),
            )
            .child(if small {
                icon_button("find", "Search", Icon::new(IconName::Search), cx)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.search.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                div()
                    .w((room * 0.32).clamp(px(220.0), px(380.0)))
                    .flex_none()
                    .child(search)
                    .into_any_element()
            })
            .child(
                div()
                    .when(!small, |end| end.flex_1())
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(12.0))
                    .children(self.busy().then(|| Spinner::new().size(px(16.0))))
                    .child(window_buttons(t.foreground.color(1.0), window, cx)),
            )
    }
}

/// Says what a button without words does, once the pointer rests on it.
pub fn hint(id: &'static str, says: &'static str, button: impl IntoElement) -> Tooltip {
    Tooltip::new((id, 1usize))
        .px_3()
        .py(px(6.0))
        .text(TextSize::Xs)
        .align(Align::Center)
        .trigger(button)
        .child(says)
}

/// A round button with an icon, for the bars.
pub fn icon_button(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let t = cx.theme().tokens;
    div()
        .id(id)
        .pressable(label, cx)
        .flex_none()
        .size(px(36.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .hover(|s| s.bg(t.tint.color(0.1)))
        .child(icon.size(px(20.0)))
}

/// Minimize, maximize and close, as wide and as tall as Windows makes them. Windows itself presses
/// them, which is what brings up its snap layouts over the middle one.
pub fn window_buttons(color: Hsla, window: &Window, _: &mut App) -> AnyElement {
    if window.is_fullscreen() {
        return div().w(px(16.0)).into_any_element();
    }
    let button = |id: &'static str, icon: Icon, area: WindowControlArea| {
        let closes = area == WindowControlArea::Close;
        let button = div()
            .id(id)
            .w(px(46.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::Arrow)
            .hover(move |s| {
                if closes {
                    s.bg(rgb(0xc42b1c)).text_color(white())
                } else {
                    s.bg(color.opacity(0.1))
                }
            })
            .active(move |s| s.opacity(0.7))
            .window_control_area(area)
            .child(icon.size(px(18.0)));
        if cfg!(windows) {
            return button;
        }
        button
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, _| match area {
                WindowControlArea::Min => window.minimize_window(),
                WindowControlArea::Max => window.zoom_window(),
                _ => window.remove_window(),
            })
    };
    div()
        .h_full()
        .flex()
        .flex_none()
        .text_color(color)
        .child(button(
            "minimize",
            Icon::path("minimize.svg"),
            WindowControlArea::Min,
        ))
        .child(button(
            "maximize",
            if window.is_maximized() {
                Icon::path("restore.svg")
            } else {
                Icon::path("maximize.svg")
            },
            WindowControlArea::Max,
        ))
        .child(button(
            "close",
            Icon::new(IconName::XMark),
            WindowControlArea::Close,
        ))
        .into_any_element()
}
