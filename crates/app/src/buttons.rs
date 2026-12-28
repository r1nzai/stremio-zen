//! Small things that the title bar, the pages and the player's controls all have.

use gpui::{
    AccessibleAction, AnyElement, App, ClipboardItem, ClipboardKind, CursorStyle, Hsla,
    IntoElement, MouseButton, Role, SharedString, Window, WindowControlArea, div, prelude::*, px,
    rgb, white,
};
use url::Url;
use zen::{Button, ButtonSize, ButtonVariant, Icon, IconName, Toast, Tooltip};

/// Says what a button without words does, once the pointer rests on it.
pub fn hint(
    id: impl Into<SharedString>,
    says: impl Into<SharedString>,
    button: impl IntoElement,
) -> Tooltip {
    Tooltip::new((id.into(), 1usize))
        .trigger(button)
        .child(says.into())
}

pub fn copy_link(link: &Url, window: &mut Window, cx: &mut App) {
    cx.write_clipboard(
        ClipboardKind::Standard,
        ClipboardItem::new_string(link.to_string()),
    );
    Toast::new("Link copied").show(window, cx);
}

/// A button with an icon alone, for the bars.
pub fn icon_button(id: &'static str, label: &'static str, icon: Icon) -> Button {
    Button::new(id)
        .variant(ButtonVariant::Ghost)
        .size(ButtonSize::Icon)
        .label(label)
        .child(icon.size(px(20.0)))
}

/// What there is instead of a page, in the middle of it.
pub fn alone(this: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(this)
        .into_any_element()
}

/// Minimize, maximize and close, as wide and as tall as Windows makes them. Windows itself presses
/// them, which is what brings up its snap layouts over the middle one.
pub fn window_buttons(color: Hsla, window: &Window) -> AnyElement {
    if window.is_fullscreen() {
        return div().w(px(16.0)).into_any_element();
    }
    let button = |id: &'static str, name: &'static str, icon: Icon, area: WindowControlArea| {
        let closes = area == WindowControlArea::Close;
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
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
        let press = move |window: &mut Window| match area {
            WindowControlArea::Min => window.minimize_window(),
            WindowControlArea::Max => window.zoom_window(),
            _ => window.remove_window(),
        };
        button
            .on_a11y_action(AccessibleAction::Click, move |_, window, _| press(window))
            // Windows itself does what the mouse asks for.
            .when(!cfg!(windows), |button| {
                button
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, _| press(window))
            })
    };
    let large = window.is_maximized();
    div()
        .h_full()
        .flex()
        .flex_none()
        .text_color(color)
        .child(button(
            "minimize",
            "Minimize",
            Icon::path("minimize.svg"),
            WindowControlArea::Min,
        ))
        .child(button(
            "maximize",
            if large { "Restore" } else { "Maximize" },
            Icon::path(if large { "restore.svg" } else { "maximize.svg" }),
            WindowControlArea::Max,
        ))
        .child(button(
            "close",
            "Close",
            Icon::new(IconName::XMark),
            WindowControlArea::Close,
        ))
        .into_any_element()
}
