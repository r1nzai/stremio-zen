//! What's round every page: the title bar, which is the app's own and holds all the ways round it.

use gpui::{
    AnyElement, App, ClipboardItem, ClipboardKind, Context, CursorStyle, FontWeight, Hsla,
    IntoElement, MouseButton, Pixels, SharedString, Window, WindowControlArea, div,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, white,
};
use url::Url;
use zen::{
    ActiveTheme, Avatar, Badge, Button, ButtonSize, ButtonVariant, Icon, IconName, InputGroup,
    InputGroupAddon, InputGroupInput, Kbd, Menu, MenuEntry, MenuItem, PressableExt, Spinner,
    TextSize, Toast, Tooltip, ZenTextExt,
};

use crate::{
    look::{MARGIN, TOP, ink, round},
    people::face,
    remembered::looks,
    root::{Page, Root},
    tray,
};

/// Narrower than this, a page's name and the search box take turns.
const TIGHT: f32 = 972.0;
/// Narrower than this, only the page that's shown has its name beside its icon.
const ROOMY: f32 = 1270.0;
/// As wide as this, a title's name and facts fit beside the names of the pages.
const WIDE: f32 = 1900.0;
/// Narrower than this, no page has its name there.
const NARROW: f32 = 840.0;
type Place = (Page, &'static str, fn() -> Icon);
/// The pages the title bar leads to, each with its key: Ctrl and its place in the row.
const PLACES: [Place; 4] = [
    (Page::Board, "Board", || Icon::path("home.svg")),
    (Page::Discover, "Discover", || Icon::path("compass.svg")),
    (Page::Library, "Library", || Icon::path("bookmark.svg")),
    (Page::Calendar, "Calendar", || Icon::new(IconName::Calendar)),
];

/// The page Ctrl and a digit go to.
pub fn place(key: &str) -> Option<Page> {
    let at: usize = key.parse().ok()?;
    Some(PLACES.get(at.checked_sub(1)?)?.0)
}

impl Root {
    /// Where to go, at the left: with their names wherever there's room, so they stay where they
    /// are from page to page.
    fn places(&self, room: Pixels, bare: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // A way back stands beside them, and on a title's page its name.
        let wants = match self.page {
            Page::Title => WIDE,
            _ if self.has_a_way_back() => ROOMY + 104.0,
            _ => ROOMY,
        };
        let full = room >= px(wants);
        let mut row = div().flex_none().flex().items_center().gap(px(4.0));
        for (at, (page, name, icon)) in PLACES.into_iter().enumerate() {
            let here = self.page == page;
            let named = full || here && room >= px(NARROW);
            let button = Button::new(name)
                .variant(if here {
                    ButtonVariant::Secondary
                } else {
                    ButtonVariant::Ghost
                })
                .size(if named {
                    ButtonSize::Default
                } else {
                    ButtonSize::Icon
                })
                .label(name)
                .when(bare && !here, |button| button.color(ink()))
                .child(icon().size(px(20.0)))
                .children(named.then_some(name))
                .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)));
            row = row.child(hint(name, format!("{name} (Ctrl+{})", at + 1), button));
        }
        row
    }

    /// Whose app it is, at the right, and what's opened now and then: a dot says there's a new
    /// version.
    fn account_menu(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.theme().tokens;
        let new = self.updates.waiting();
        let member = self.bridge.read(|model| model.member());
        let button = div()
            .id("account-button")
            .pressable(
                if new {
                    "Account, new version"
                } else {
                    "Account"
                },
                cx,
            )
            .relative()
            .flex_none()
            .size(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(round(cx))
            .hover(|s| s.bg(t.tint.color(0.07)))
            .child(match (&member, &self.email) {
                (Some(member), _) => {
                    let photo = member.face();
                    face(&self.art, &member.name, photo.as_ref(), 28.0, window, cx)
                        .into_any_element()
                }
                (None, Some(email)) => Avatar::new(email.clone()).size(px(28.0)).into_any_element(),
                (None, None) => Icon::path("person.svg").size(px(20.0)).into_any_element(),
            })
            .children(new.then(|| {
                div()
                    .absolute()
                    .top(px(4.0))
                    .right(px(4.0))
                    .size(px(10.0))
                    .rounded_full()
                    .border_2()
                    .border_color(t.background.color(1.0))
                    .bg(t.primary.color(1.0))
            }));
        let this = cx.entity().downgrade();
        let item = |name: &'static str, icon: Icon, page: Page| {
            let this = this.clone();
            MenuItem::new(name)
                .icon(icon.size(px(16.0)))
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.go(page, window, cx));
                })
        };
        let name = member.as_ref().map(|member| member.name.clone());
        let name = name.or_else(|| self.email.clone());
        let who = div()
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .child(name.unwrap_or("Not signed in".into())),
            )
            .child(
                div()
                    .text(TextSize::Xs)
                    .text_color(t.muted_foreground.color(1.0))
                    .child(match (&member, &self.email) {
                        (Some(member), Some(email)) if member.is_main => email.clone(),
                        (Some(_), _) => "Profile".into(),
                        (None, Some(_)) => "Stremio account".into(),
                        (None, None) => "Your addons and library come with an account".into(),
                    }),
            );
        let others = self.others(window, cx);
        let apart = (!others.is_empty()).then(MenuEntry::separator);
        Menu::new("account-menu")
            .aria_label("Account")
            .min_w(px(240.0))
            .max_w(px(320.0))
            .offset(6.0)
            .trigger(button)
            .item(MenuEntry::header([who.into_any_element()]))
            .separator()
            .items(others)
            .items(apart)
            .item(item(
                if self.email.is_some() {
                    "Account"
                } else {
                    "Sign in"
                },
                Icon::path("person.svg"),
                Page::Account,
            ))
            .item(item("Addons", Icon::path("addons.svg"), Page::Addons))
            .item(item("Settings", Icon::path("settings.svg"), Page::Settings))
            .item(
                item("Updates", Icon::new(IconName::ArrowPath), Page::Updates)
                    .children(new.then(|| Badge::new().child("New version"))),
            )
            .item(item("Speed", Icon::path("gauge.svg"), Page::Speed))
            .items(self.quit_item())
    }

    /// Where closing the window leaves an icon, there's another way that doesn't.
    fn quit_item(&self) -> Vec<MenuEntry> {
        if !tray::stays(&looks(&self.bridge)) {
            return vec![];
        }
        let quit = MenuItem::new("Quit Stremio Zen")
            .icon(Icon::path("quit.svg").size(px(16.0)))
            .on_select(|window, _| {
                tray::quit();
                window.remove_window();
            });
        vec![MenuEntry::separator(), quit.into()]
    }

    /// While it's asked who's watching there's nowhere to go, but back if it wasn't locked.
    fn bar_of_who(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let back = (!self.who.is_locked()).then(|| {
            icon_button("back", "Back", Icon::new(IconName::ArrowLeft))
                .on_click(cx.listener(|this, _, window, cx| this.back_from_who(window, cx)))
        });
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOP))
            .pl(px(MARGIN - 8.0))
            .flex()
            .items_center()
            .justify_between()
            .window_control_area(WindowControlArea::Drag)
            .child(div().children(back))
            .child(window_buttons(
                cx.theme().tokens.foreground.color(1.0),
                window,
            ))
    }

    pub fn top_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.page == Page::Who {
            return self.bar_of_who(window, cx).into_any_element();
        }
        let t = cx.theme().tokens;
        // A title's name and facts, once they've left the page.
        let title = self.title.as_ref().filter(|_| self.page == Page::Title);
        let shown = title.map_or(0.0, |title| title.in_header(window.viewport_size()));
        let says = shown > 0.0;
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
            // The others are lit in the row of places, or say it themselves.
            _ => div(),
        };
        // At the top of a title's page, or of a Board with a spotlight, there's only a picture
        // under the bar.
        let bare = self.page == Page::Title
            && self.title.as_ref().is_some_and(|title| title.at_top())
            || self.page == Page::Board && self.board.is_bare();
        // Where the name and the search box don't both fit, the box waits behind its icon.
        let room = window.viewport_size().width;
        let small = room < px(TIGHT) && says && !self.search.focus.is_focused(window);
        let back = self.has_a_way_back().then(|| {
            icon_button("back", "Back", Icon::new(IconName::ArrowLeft))
                .when(bare, |button| button.color(ink()))
                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)))
        });
        let search = InputGroup::new("search-box")
            .child(InputGroupAddon::new().child(Icon::new(IconName::Search).size(px(16.0))))
            .child(
                InputGroupInput::new(("search", self.search.filled))
                    .default_value(self.search.typed().to_owned())
                    .placeholder("Search films and series")
                    .aria_label("Search")
                    .track_focus(&self.search.focus)
                    .on_change(cx.listener(|this, text: &SharedString, window, cx| {
                        this.typed(text.to_string(), window, cx);
                    })),
            )
            // They'd leave too little of a small one.
            .children((room >= px(TIGHT)).then(|| {
                InputGroupAddon::new()
                    .child(Kbd::new("Ctrl"))
                    .child(Kbd::new("K"))
            }));
        // In the middle, and out of the way of the pages' names.
        let across = if room < px(ROOMY) {
            room * 0.32
        } else {
            room - px(2.0 * 490.0)
        };
        let across = across.clamp(px(220.0), px(380.0));
        // Over the page, which scrolls under it.
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOP))
            .flex()
            .items_center()
            .window_control_area(WindowControlArea::Drag)
            // The page's own under it isn't pressed.
            .occlude()
            // Dark enough for what stands on it, whatever the picture is.
            .when(bare, |bar| {
                let dark = |much, at| linear_color_stop(t.background.color(much), at);
                bar.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        // Clear of the spotlight's name, which is close under it in a low window.
                        .h(px(TOP * 3.0).min(window.viewport_size().height * 0.2))
                        .bg(linear_gradient(180.0, dark(0.85, 0.0), dark(0.0, 1.0))),
                )
            })
            .when(!bare, |bar| {
                bar.bg(t.background.color(0.6))
                    .backdrop_blur(px(24.0))
                    .border_b_1()
                    .border_color(t.tint.color(0.05))
            })
            // The first icon stands on the page's margin.
            .pl(px(MARGIN - if back.is_some() { 8.0 } else { 12.0 }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(self.places(room, bare, cx))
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
                icon_button("find", "Search", Icon::new(IconName::Search))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.search.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                div().w(across).flex_none().child(search).into_any_element()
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
                    .children(self.updating(cx))
                    .child(self.account_menu(window, cx))
                    .child(window_buttons(t.foreground.color(1.0), window)),
            )
            .into_any_element()
    }
}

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
