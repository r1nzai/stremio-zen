//! What's round every page: the title bar, which is the app's own and holds all the ways round it.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Pixels, SharedString, Window, WindowControlArea,
    div, linear_color_stop, linear_gradient, prelude::*, px,
};
use zen::{
    ActiveTheme, Avatar, Badge, Button, ButtonSize, ButtonVariant, Icon, IconName, InputGroup,
    InputGroupAddon, InputGroupInput, Kbd, Menu, MenuEntry, MenuItem, PressableExt, Spinner,
    TextSize, ZenTextExt,
};

use crate::{
    buttons::{hint, icon_button, window_buttons},
    look::{MARGIN, TOP, ink, round},
    people::face,
    remembered::looks,
    root::Root,
    shared::Page,
    title::Opened,
    tray,
};

/// Narrower than this, a title's name and the search box take turns.
const TIGHT: f32 = 972.0;
/// As wide as this, the places have their names beside their icons.
const ROOMY: f32 = 1320.0;
/// What those take with Back beside them, up to the search box.
const SIDE: f32 = 558.0;
/// As wide as this, a title's name and facts fit beside the names of the places too.
const WIDE: f32 = 1900.0;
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
    /// Where to go, at the left. How wide they are is up to the window alone, never to the page:
    /// they stay where they are as one follows another.
    fn places(&self, room: Pixels, bare: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let named = room >= px(ROOMY);
        let mut row = div().flex_none().flex().items_center().gap(px(4.0));
        for (at, (page, name, icon)) in PLACES.into_iter().enumerate() {
            let here = self.page() == page;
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
        let new = self.updates.read(cx).updates.waiting();
        let member = self.shared.bridge.read(|model| model.member());
        let email = self.shared.now.account().email.clone();
        let button = div()
            .id("account-button")
            .debug_selector(|| "account".into())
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
            .child(match (&member, &email) {
                (Some(member), _) => {
                    let photo = member.face();
                    face(
                        &self.shared.art,
                        &member.name,
                        photo.as_ref(),
                        28.0,
                        window,
                        cx,
                    )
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
        let name = name.or_else(|| email.clone());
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
                    .child(match (&member, &email) {
                        (Some(member), Some(email)) if member.is_main => email.clone(),
                        (Some(_), _) => "Profile".into(),
                        (None, Some(_)) => "Stremio account".into(),
                        (None, None) => "Your addons and library come with an account".into(),
                    }),
            );
        let others = self.who.update(cx, |who, cx| who.others(window, cx));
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
            // What's in Settings anyway, beside its own pages, is only here while there's a reason.
            .items(
                email
                    .is_none()
                    .then(|| item("Sign in", Icon::path("person.svg"), Page::Account)),
            )
            .item(item("Addons", Icon::path("addons.svg"), Page::Addons))
            .item(item("Settings", Icon::path("settings.svg"), Page::Settings))
            .items(new.then(|| {
                item("Updates", Icon::new(IconName::ArrowPath), Page::Updates)
                    .children([Badge::new().child("New version")])
            }))
            .items(self.quit_item())
    }

    /// Where closing the window leaves an icon, there's another way that doesn't.
    fn quit_item(&self) -> Vec<MenuEntry> {
        if !tray::stays(&looks(&self.shared.bridge)) {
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
        let back = (!self.who.read(cx).is_locked()).then(|| {
            let button = icon_button("back", "Back", Icon::new(IconName::ArrowLeft))
                .on_click(cx.listener(|this, _, window, cx| this.back_from_who(window, cx)));
            hint("back", "Back (Esc)", button)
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
        if self.page() == Page::Who {
            return self.bar_of_who(window, cx).into_any_element();
        }
        let t = cx.theme().tokens;
        // A title's name and facts, once they've left the page.
        let title = self.title.as_ref().map(|title| &title.read(cx).page);
        let title = title.filter(|_| self.page() == Page::Title);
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
        let bare = self.page() == Page::Title && title.is_some_and(Opened::at_top)
            || self.page() == Page::Board && self.board.read(cx).board.is_bare();
        // Where the name and the search box don't both fit, the box waits behind its icon.
        let room = window.viewport_size().width;
        let search = &self.search.read(cx).search;
        let crowded = room < px(TIGHT) || (px(ROOMY)..px(WIDE)).contains(&room);
        let small = crowded && says && !search.focus.is_focused(window);
        let back = self.has_a_way_back().then(|| {
            let button = icon_button("back", "Back", Icon::new(IconName::ArrowLeft))
                .when(bare, |button| button.color(ink()))
                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)));
            hint("back", "Back (Esc)", button)
        });
        // In the middle, and out of the way of the pages' names.
        let across = if room < px(ROOMY) {
            room * 0.32
        } else {
            room - px(2.0 * SIDE)
        };
        let across = across.clamp(px(200.0), px(380.0));
        let find = InputGroup::new("search-box")
            .child(InputGroupAddon::new().child(Icon::new(IconName::Search).size(px(16.0))))
            .child(
                InputGroupInput::new(("search", search.filled))
                    .default_value(search.typed().to_owned())
                    .placeholder("Search films and series")
                    .aria_label("Search")
                    .track_focus(&search.focus)
                    .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                        let text = text.to_string();
                        this.search.update(cx, |search, cx| search.typed(text, cx));
                    })),
            )
            // They'd leave too little of a small one.
            .children((across >= px(300.0)).then(|| {
                InputGroupAddon::new()
                    .child(Kbd::new("Ctrl"))
                    .child(Kbd::new("K"))
            }));
        let updating = self.updates.update(cx, |updates, cx| updates.updating(cx));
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
                // Not a border: what's in the bar would stand half of it higher than without.
                let line = div().absolute().bottom_0().left_0().right_0().h(px(1.0));
                bar.bg(t.background.color(0.6))
                    .backdrop_blur(px(24.0))
                    .child(line.bg(t.tint.color(0.05)))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    // The first icon stands on the page's margin. In here, or the two sides of the
                    // search box wouldn't be the same.
                    .child(
                        div()
                            .flex_none()
                            .pl(px(MARGIN - 12.0))
                            .child(self.places(room, bare, cx)),
                    )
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
                let button = icon_button("find", "Search", Icon::new(IconName::Search)).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.search.read(cx).search.focus.clone().focus(window, cx);
                        cx.notify();
                    }),
                );
                hint("find", "Search (Ctrl+K)", button).into_any_element()
            } else {
                div()
                    .debug_selector(|| "search-box".into())
                    .w(across)
                    .flex_none()
                    .child(find)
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
                    // One thing that turns is enough, and the smallest window has no room for two.
                    .children(
                        (updating.is_none() && self.busy(cx))
                            .then(|| Spinner::new().size(px(16.0))),
                    )
                    .children(updating)
                    .child(self.account_menu(window, cx))
                    .child(window_buttons(t.foreground.color(1.0), window)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use gpui::{Bounds, TestAppContext, size};

    use super::*;
    use crate::{remembered::LEAST, stage};

    /// They're drawn by the app, so nothing else tells a screen reader what they are.
    #[gpui::test]
    fn the_windows_own_buttons_have_names(cx: &mut TestAppContext) {
        let shared = stage::shared(cx);
        let make = |window: &mut Window, cx: &mut Context<Root>| {
            Root::of(shared, Instant::now(), window, cx)
        };
        let (_, mut cx) = cx.add_window_view(make);
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked_with_frame();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        let tree: serde_json::Value = serde_json::from_str(&tree.unwrap()).unwrap();
        for name in ["Minimize", "Maximize", "Close"] {
            let mut nodes = tree["nodes"].as_object().unwrap().values();
            let is_it = |node: &serde_json::Value| {
                let aria = &node["aria"];
                aria["label"] == name && aria["on_action"][0] == "Click"
            };
            assert!(nodes.any(is_it), "nothing called {name} to press");
        }
    }

    /// Where everything in the bar is, in windows from the smallest up.
    #[gpui::test]
    fn nothing_in_the_bar_moves_from_page_to_page(cx: &mut TestAppContext) {
        let shared = stage::shared(cx);
        let make = |window: &mut Window, cx: &mut Context<Root>| {
            Root::of(shared, Instant::now(), window, cx)
        };
        let (root, mut cx) = cx.add_window_view(make);
        let parts = PLACES.map(|(_, name, _)| name);
        let parts = parts.into_iter().chain(["search-box", "account"]);
        let widths = [
            LEAST.width.as_f32(),
            960.0,
            ROOMY - 1.0,
            ROOMY,
            1600.0,
            2048.0,
            2560.0,
            5120.0,
        ];
        for wide in widths {
            cx.simulate_resize(size(px(wide), px(900.0)));
            let mut at_first: Option<Vec<Bounds<Pixels>>> = None;
            for step in 0..10 {
                let page = root.update_in(&mut cx, |root, window, cx| {
                    match step {
                        0 => root.go(Page::Board, window, cx),
                        1 => root.go(Page::Discover, window, cx),
                        2 => root.go(Page::Library, window, cx),
                        3 => root.go(Page::Calendar, window, cx),
                        4 => root.go(Page::Search, window, cx),
                        5 => {
                            let film = stage::title("tt0000001", "movie", "Paper Harbour");
                            root.open(film, None, window, cx);
                        }
                        6 => root.go(Page::Settings, window, cx),
                        7 => root.go(Page::Addons, window, cx),
                        8 => root.go(Page::Updates, window, cx),
                        // Its ring comes, and goes.
                        _ => root.updates.update(cx, |page, _| {
                            page.pretend(true);
                        }),
                    }
                    cx.notify();
                    root.page()
                });
                cx.update(|window, _| window.refresh());
                cx.run_until_parked_with_frame();
                let now = parts.clone().map(|part| {
                    let there = cx.debug_bounds(part);
                    there.unwrap_or_else(|| panic!("no {part} on {page:?} at {wide}"))
                });
                let now: Vec<_> = now.collect();
                for (one, next) in now.iter().zip(&now[1..]) {
                    assert!(one.right() <= next.left(), "{page:?} at {wide}: {now:?}");
                }
                if let Some(back) = cx.debug_bounds("back") {
                    let between = now[3].right() <= back.left() && back.right() <= now[4].left();
                    assert!(between, "{page:?} at {wide}: Back at {back:?} in {now:?}");
                }
                match &at_first {
                    Some(first) => assert_eq!(first, &now, "{page:?} (step {step}) at {wide}"),
                    None => at_first = Some(now),
                }
            }
            root.update_in(&mut cx, |root, _, cx| {
                root.updates.update(cx, |page, _| page.pretend(false));
            });
        }
    }
}
