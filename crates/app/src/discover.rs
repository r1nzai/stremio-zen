//! Discover: any catalog of any addon, narrowed as the addon lets it be, page after page.

use std::rc::Rc;

use bridge::{Choice, Explore, Filling, Place};
use gpui::{
    AnyElement, Context, Div, EventEmitter, FontWeight, IntoElement, SharedString, Window, div,
    prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonVariant, EmptyState, Icon, LoadMore, Pill, Pills, Select,
    SelectItem, TextSize, ZenTextExt,
};

use crate::{
    buttons::alone,
    grid::{Grid, head_height, over},
    remembered::{change_habits, habits},
    shared::{Drawn, Page, Shared, Wants},
};

#[derive(Default)]
pub struct Discover {
    seen: Explore,
    pub grid: Grid,
    /// It's being asked for again from the start, and what was there stays until it's back.
    again: bool,
}

impl Discover {
    pub fn loading(&self) -> bool {
        matches!(self.seen.filling, Filling::Loading | Filling::LoadingMore)
    }

    fn catalog(&self) -> Option<&Choice> {
        self.seen.catalogs.iter().find(|catalog| catalog.chosen)
    }
}

/// After a page failed all of them are asked for again: what's shown while `new` hasn't as much
/// as `old`, and whether the next page is to be asked for.
fn catch_up(old: &Explore, mut new: Explore) -> (Explore, bool) {
    let further = new.filling == Filling::Ready { more: true };
    new.titles.clone_from(&old.titles);
    if !matches!(new.filling, Filling::Failed(_)) {
        new.filling = Filling::LoadingMore;
    }
    (new, further)
}

/// The page of it.
pub struct DiscoverPage {
    shared: Shared,
    pub discover: Discover,
}

impl EventEmitter<Wants> for DiscoverPage {}

impl DiscoverPage {
    pub fn new(shared: &Shared) -> Self {
        Self {
            shared: shared.clone(),
            discover: Discover::default(),
        }
    }

    /// For somebody else's addons.
    pub fn begin_again(&mut self) {
        self.shared.bridge.leave_discover();
        self.discover = Discover::default();
    }

    /// Reads what's to discover, while it's on screen or about to be.
    pub fn read(&mut self) {
        // The first time, or once the addon it was from has gone.
        if !self.shared.bridge.read(|model| model.is_exploring()) {
            let last = habits(&self.shared.bridge).discover;
            let last = last.and_then(|spot| self.shared.bridge.read(|model| model.place_at(&spot)));
            self.shared.bridge.explore(last);
            self.discover.grid.begin_again();
        }
        let mut now = self.shared.bridge.read(|model| model.explore());
        let discover = &mut self.discover;
        if discover.again {
            let failed = matches!(now.filling, Filling::Failed(_));
            let end = now.filling == Filling::Ready { more: false };
            if now.titles.len() < discover.seen.titles.len() && !end {
                let further;
                (now, further) = catch_up(&discover.seen, now);
                if further {
                    self.shared.bridge.explore_further();
                }
                discover.again = !failed;
            } else {
                discover.again = false;
            }
        }
        discover.seen = now;
    }

    pub fn look_at(&mut self, place: Place, cx: &mut Context<Self>) {
        self.discover.again = false;
        self.discover.grid.begin_again();
        if let Some(spot) = self.shared.bridge.read(|model| model.spot(&place)) {
            change_habits(&self.shared.bridge, |habits| habits.discover = Some(spot));
        }
        self.shared.bridge.explore(Some(place));
        self.read();
        cx.notify();
    }

    fn discover_again(&mut self, cx: &mut Context<Self>) {
        self.discover.again = true;
        self.shared.bridge.explore_again();
        self.read();
        cx.notify();
    }

    fn nothing_to_discover(&self, cx: &mut Context<Self>) -> AnyElement {
        let Filling::Failed(why) = &self.discover.seen.filling else {
            return EmptyState::new("Nothing here")
                .description("The addon has no titles for this.")
                .into_any_element();
        };
        let addon = self.discover.catalog().map_or("The addon", |own| &own.from);
        EmptyState::new(format!("{addon} didn't answer"))
            .description(why.clone())
            .child(
                Button::new("again")
                    .variant(ButtonVariant::Outline)
                    .child("Try again")
                    .on_click(cx.listener(|this, _, _, cx| this.discover_again(cx))),
            )
            .into_any_element()
    }

    /// What's looked through: in one line, or in two where there isn't the room.
    fn discover_head(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let discover = &self.discover;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let kinds = Pills::new(
            "kinds",
            discover
                .seen
                .kinds
                .iter()
                .map(|kind| {
                    let place = kind.place.clone();
                    Pill::new(SharedString::from(kind.name.clone()))
                        .active(kind.chosen)
                        .child(kind.name.clone())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.look_at(place.clone(), cx);
                        }))
                })
                .collect::<Vec<_>>(),
        );
        let catalogs = choose("catalog", &discover.seen.catalogs, cx).w(px(260.0));
        let filters = discover.seen.filters.iter().map(|filter| {
            choose(SharedString::from(filter.name.clone()), &filter.choices, cx).w(px(180.0))
        });
        let choices = [catalogs].into_iter().chain(filters);
        let from = discover.catalog().map_or("", |catalog| &catalog.from);
        let name = div()
            .flex()
            .items_baseline()
            .gap(px(10.0))
            .child(
                div()
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Discover"),
            )
            .child(
                div()
                    .text(TextSize::Xs)
                    .text_color(muted)
                    .child(from.to_owned()),
            );
        let line = || div().h(px(40.0)).flex().items_center().gap(px(12.0));
        let head = div().flex().flex_col().gap(px(12.0)).child(name);
        if wide {
            head.child(line().child(kinds).children(choices))
        } else {
            head.child(line().child(kinds))
                .child(line().children(choices))
        }
    }
}

impl Drawn for DiscoverPage {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let discover = &self.discover;
        let seen = &discover.seen;
        if seen.kinds.is_empty() {
            let empty = EmptyState::new("Nothing to look through yet")
                .icon(Icon::path("compass.svg"))
                .description("Catalogs of films and series come from your addons.");
            let (name, page) = match self.shared.now.is_signed_in() {
                true => ("Open Addons", Page::Addons),
                false => ("Sign in", Page::Account),
            };
            let there = Button::new("addons")
                .child(name)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Wants::Go(page))));
            return alone(empty.child(there));
        }
        // One line has room for the kinds, the catalog and two choices more.
        let wide = window.viewport_size().width >= px(1100.0) && seen.filters.len() <= 2;
        let head = (self.discover_head(wide, cx), head_height(wide));
        let foot = self.shared.now.foot();
        let count = seen.titles.len();
        if count == 0 && discover.loading() {
            return discover.grid.waiting("discover", head, window, cx);
        }
        let (more, loading) = (
            seen.filling == Filling::Ready { more: true },
            seen.filling == Filling::LoadingMore,
        );
        let failed = matches!(seen.filling, Filling::Failed(_));
        let (this, again) = (cx.weak_entity(), failed);
        // Another one for each page, as one asks by itself only once.
        let tail = LoadMore::new(("more", count), more || loading || failed, move |_, cx| {
            let _ = this.update(cx, |this, cx| match again {
                true => this.discover_again(cx),
                false => this.shared.bridge.explore_further(),
            });
        });
        let (page, drawn) = discover.grid.draw(
            "discover",
            count,
            head,
            (count > 0).then(|| tail.loading(loading).failed(failed).into_any_element()),
            foot,
            |at, size, focus, window, cx| {
                let title = &seen.titles[at];
                let card = self.shared.grid_card("discover", title, size, focus, cx);
                self.shared.with_title_menu(card, title, None, window, cx)
            },
            window,
            cx,
        );
        // The last line is drawn some lines before it's in view: its page is there by then.
        if more && count > 0 && drawn.end == count {
            self.shared.bridge.explore_further();
        }
        if count > 0 {
            return page;
        }
        over(page, self.nothing_to_discover(cx))
    }
}

/// A list to choose from; what's from another addon stands under that addon's name.
fn choose(
    id: impl Into<SharedString>,
    choices: &[Choice],
    cx: &mut Context<DiscoverPage>,
) -> Select {
    let places: Rc<[Place]> = choices.iter().map(|choice| choice.place.clone()).collect();
    let chosen = choices.iter().position(|choice| choice.chosen);
    let this = cx.weak_entity();
    let mut select = Select::new(id.into())
        .value(chosen.map(|at| at.to_string()))
        .on_change(move |value, _, cx| {
            let place = value.parse().ok().and_then(|at: usize| places.get(at));
            let Some(place) = place.cloned() else { return };
            let _ = this.update(cx, |this, cx| this.look_at(place, cx));
        });
    let mut from = "";
    for (at, choice) in choices.iter().enumerate() {
        let item = SelectItem::new(at.to_string(), choice.name.clone());
        select = if choice.from == from {
            select.item(item)
        } else {
            select.group(choice.from.clone(), [item])
        };
        from = &choice.from;
    }
    select
}

#[cfg(test)]
mod tests {
    use bridge::Title;

    use super::*;

    #[test]
    fn what_was_there_stays_while_its_asked_for_again() {
        let explore = |count, filling| Explore {
            titles: vec![Title::default(); count],
            filling,
            ..Explore::default()
        };
        let old = explore(40, Filling::Failed("late".into()));
        let after = |new| {
            let (now, further) = catch_up(&old, new);
            (now.titles.len(), now.filling, further)
        };
        assert_eq!(
            after(explore(0, Filling::Loading)),
            (40, Filling::LoadingMore, false)
        );
        assert_eq!(
            after(explore(20, Filling::Ready { more: true })),
            (40, Filling::LoadingMore, true)
        );
        let failed = Filling::Failed("again".into());
        assert_eq!(after(explore(20, failed.clone())), (40, failed, false));
    }
}
