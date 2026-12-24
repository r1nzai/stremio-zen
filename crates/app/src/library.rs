//! Library: all that the account keeps, to look through.

use bridge::{Kept, Order, Seen, kind_name, plain_name};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonVariant, EmptyState, Icon, Input, Pill, Pills, Select, SelectItem,
    TextSize, ZenTextExt,
};

use serde::{Deserialize, Serialize};

use crate::{
    grid::Grid,
    menus::What,
    remembered::{Looks, change},
    root::{Page, Root},
};

const ORDERS: [(Order, &str, &str); 5] = [
    (Order::Watched, "watched", "Last watched"),
    (Order::Added, "added", "Recently added"),
    (Order::Name, "name", "Name, A to Z"),
    (Order::NameBackwards, "back", "Name, Z to A"),
    (Order::Most, "most", "Most watched"),
];

/// How far it's watched, as the marks on the posters have it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Which {
    #[default]
    Any,
    Unwatched,
    Begun,
    Watched,
}

const WHICH: [(Which, &str); 4] = [
    (Which::Any, "Any"),
    (Which::Unwatched, "Unwatched"),
    (Which::Begun, "In progress"),
    (Which::Watched, "Watched"),
];

impl Which {
    fn has(self, seen: &Seen) -> bool {
        match self {
            Self::Any => true,
            Self::Unwatched => matches!(seen, Seen::Not),
            // New episodes are something to go on with.
            Self::Begun => matches!(seen, Seen::Begun { .. } | Seen::New(_)),
            Self::Watched => matches!(seen, Seen::All | Seen::New(_)),
        }
    }
}

#[derive(Default)]
pub struct Library {
    /// Sorted.
    all: Vec<Kept>,
    /// The places in `all` of those that are shown.
    shown: Vec<usize>,
    order: Order,
    /// Films, series or another of the kinds there are; None for all.
    kind: Option<String>,
    which: Which,
    looked_for: String,
    pub grid: Grid,
}

impl Library {
    /// As it was left. What it was looked through for isn't: it would hide the rest for no reason
    /// that's still known.
    pub fn new(order: Order, looks: Looks) -> Self {
        Self {
            order,
            kind: looks.library_kind,
            which: looks.library_which,
            ..Self::default()
        }
    }

    /// The kinds there are, films and series first, and how many of each.
    fn kinds(&self) -> Vec<(String, usize)> {
        let mut kinds: Vec<(String, usize)> = vec![];
        for kept in &self.all {
            match kinds.iter_mut().find(|(kind, _)| *kind == kept.title.kind) {
                Some((_, count)) => *count += 1,
                None => kinds.push((kept.title.kind.clone(), 1)),
            }
        }
        let place = |kind: &str| ["movie", "series"].iter().position(|own| *own == kind);
        kinds.sort_by_key(|(kind, _)| (place(kind).unwrap_or(9), kind.clone()));
        kinds
    }

    fn choose(&mut self) {
        // The last of a kind may have gone.
        if self.kind.is_some()
            && !self
                .all
                .iter()
                .any(|k| Some(&k.title.kind) == self.kind.as_ref())
        {
            self.kind = None;
        }
        let shows = |kept: &Kept| {
            self.kind
                .as_ref()
                .is_none_or(|kind| *kind == kept.title.kind)
                && self.which.has(&kept.seen)
                && kept.is_called(&self.looked_for)
        };
        self.shown = (0..self.all.len())
            .filter(|&at| shows(&self.all[at]))
            .collect();
    }

    /// Other titles are shown, from the first.
    fn show(&mut self, change: impl FnOnce(&mut Self)) {
        change(self);
        self.choose();
        self.grid.begin_again();
    }
}

impl Root {
    /// Reads the library, while it's on screen or about to be.
    pub fn read_library(&mut self) {
        let mut all = self.bridge.library();
        all.retain(|kept| !self.later.has(What::LeaveLibrary, &kept.title));
        for kept in &mut all {
            if self.later.has(What::MarkWatched, &kept.title) {
                kept.seen = Seen::All;
            }
        }
        self.library.order.sort(&mut all);
        self.library.all = all;
        self.library.choose();
    }

    pub fn library_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.library.all.is_empty() {
            let signed_out = self.email.is_none();
            let empty = EmptyState::new("Nothing in your library yet")
                .icon(Icon::path("bookmark.svg"))
                .description(if signed_out {
                    "Sign in to bring yours here."
                } else {
                    "Add a film or series from its page, or with a right click on its poster."
                });
            let next = if signed_out {
                Button::new("sign-in")
                    .child("Sign in")
                    .on_click(cx.listener(|this, _, window, cx| this.go(Page::Account, window, cx)))
            } else {
                Button::new("board")
                    .variant(ButtonVariant::Outline)
                    .child("Go to Board")
                    .on_click(cx.listener(|this, _, window, cx| this.go(Page::Board, window, cx)))
            };
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(empty.child(next))
                .into_any_element();
        }
        let wide = window.viewport_size().width >= px(1100.0);
        let head = self.library_head(wide, cx);
        let foot = self.foot(window, cx);
        let library = &self.library;
        let (page, _) = library.grid.draw(
            "library",
            library.shown.len(),
            (head, if wide { 100.0 } else { 152.0 }),
            foot,
            |at, size, focus, window, cx| {
                let title = &library.all[library.shown[at]].title;
                let mut card = self.grid_card("kept", title, size, focus);
                // All of them are.
                card.marks.in_library = false;
                self.with_title_menu(card, title, window, cx)
            },
            window,
            cx,
        );
        if !library.shown.is_empty() {
            return page;
        }
        // What's chosen stays in reach, over the empty space.
        div()
            .relative()
            .size_full()
            .child(page)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(300.0))
                    .flex()
                    .justify_center()
                    .child(
                        EmptyState::new("Nothing like that in your library").child(
                            Button::new("show-all")
                                .variant(ButtonVariant::Outline)
                                .child("Show everything")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.library.show(|library| {
                                        library.kind = None;
                                        library.which = Which::Any;
                                        library.looked_for.clear();
                                    });
                                    change(&this.bridge, |looks| {
                                        looks.library_kind = None;
                                        looks.library_which = Which::Any;
                                    });
                                    this.library_typed += 1;
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// What's shown and in which order: in one line, or in two where there isn't the room.
    fn library_head(&self, wide: bool, cx: &mut Context<Self>) -> gpui::Div {
        let library = &self.library;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let (all, shown) = (library.all.len(), library.shown.len());
        let count = match (all, shown) {
            (1, 1) => "1 title".to_owned(),
            _ if all == shown => format!("{all} titles"),
            _ => format!("{shown} of {all}"),
        };
        let kinds = library.kinds();
        let kind_pill = |kind: Option<String>, name: String| {
            Pill::new(SharedString::from(name.clone()))
                .active(library.kind == kind)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let kind = kind.clone();
                    this.library.show(|library| library.kind = kind.clone());
                    change(&this.bridge, |looks| looks.library_kind = kind);
                    cx.notify();
                }))
        };
        // With one kind there's nothing to choose.
        let kinds = (kinds.len() > 1).then(|| {
            let each = kinds
                .iter()
                .map(|(kind, _)| kind_pill(Some(kind.clone()), kind_name(kind)));
            let all = std::iter::once(kind_pill(None, "All".into()));
            Pills::new("kinds", all.chain(each).collect::<Vec<_>>())
        });
        let which = Pills::new(
            "which",
            WHICH.map(|(which, name)| {
                Pill::new(name)
                    .active(library.which == which)
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.library.show(|library| library.which = which);
                        change(&this.bridge, |looks| looks.library_which = which);
                        cx.notify();
                    }))
            }),
        );
        let order = ORDERS.iter().find(|(order, ..)| *order == library.order);
        let this = cx.entity().downgrade();
        let order = Select::new("order")
            .w(px(180.0))
            .value(order.map(|(_, value, _)| *value))
            .items(ORDERS.map(|(_, value, name)| SelectItem::new(value, name)))
            .on_change(move |value, _, cx| {
                let chosen = ORDERS.iter().find(|(_, own, _)| *own == value.as_ref());
                let _ = this.update(cx, |this, cx| {
                    let Some((order, ..)) = chosen else { return };
                    this.bridge.change_ours(|ours| ours.library = *order);
                    let library = &mut this.library;
                    library.order = *order;
                    order.sort(&mut library.all);
                    library.show(|_| {});
                    cx.notify();
                });
            });
        let find = Input::new(("find-kept", self.library_typed))
            .placeholder("Find in your library")
            .aria_label("Find in your library")
            .default_value(library.looked_for.clone())
            .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                let text = plain_name(text);
                this.library.show(|library| library.looked_for = text);
                cx.notify();
            }));
        let name = div()
            .flex()
            .items_baseline()
            .gap(px(10.0))
            .child(
                div()
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Library"),
            )
            .child(div().text(TextSize::Xs).text_color(muted).child(count));
        let line = || div().h(px(40.0)).flex().items_center().gap(px(12.0));
        let looks = div()
            .flex_1()
            .flex()
            .justify_end()
            .gap(px(12.0))
            .child(div().w(px(220.0)).child(find))
            .child(order);
        let head = div().flex().flex_col().gap(px(12.0)).child(name);
        if wide {
            head.child(line().children(kinds).child(which).child(looks))
        } else {
            head.child(line().children(kinds).child(which))
                .child(line().child(looks.justify_start()))
        }
    }
}

#[cfg(test)]
mod tests {
    use bridge::Title;

    use super::*;

    fn kept(name: &str, kind: &str, seen: Seen) -> Kept {
        Kept {
            plain: plain_name(name),
            title: Title {
                name: name.into(),
                kind: kind.into(),
                ..Title::default()
            },
            seen,
            added: None,
            last: None,
            times: 0,
        }
    }

    #[test]
    fn shows_what_was_chosen() {
        let begun = Seen::Begun {
            episode: None,
            done: 0.5,
        };
        let mut library = Library {
            all: vec![
                kept("One", "movie", Seen::All),
                kept("Two", "series", Seen::New(2)),
                kept("Three", "series", begun),
                kept("Four", "movie", Seen::Not),
                kept("Five", "anime", Seen::Not),
            ],
            ..Library::default()
        };
        library.choose();
        assert_eq!(library.shown.len(), 5);
        let kinds = library.kinds();
        let kinds: Vec<_> = kinds.iter().map(|(kind, n)| (&**kind, *n)).collect();
        assert_eq!(kinds, [("movie", 2), ("series", 2), ("anime", 1)]);
        library.show(|l| l.which = Which::Watched);
        assert_eq!(library.shown, [0, 1]);
        library.show(|l| l.which = Which::Begun);
        assert_eq!(library.shown, [1, 2]);
        library.show(|l| l.looked_for = "tw".into());
        assert_eq!(library.shown, [1]);
        // The last of the kind that's chosen leaves the library.
        library.show(|l| {
            l.kind = Some("anime".into());
            l.which = Which::Any;
            l.looked_for.clear();
        });
        assert_eq!(library.shown, [4]);
        library.all.pop();
        library.choose();
        assert_eq!(library.shown.len(), 4);
    }
}
