//! What every page has in hand. A page is an entity of its own, with its state, and draws itself
//! from these. It never reaches for the window or for another page: it says what it [`Wants`], and
//! `root.rs` does it. See `specs/architecture.md`.

use std::{path::Path, rc::Rc};

use bridge::{Bridge, Shape, Title};
use gpui::{AnyElement, App, AppContext, Context, Entity, FocusHandle, SharedString, Window};

pub use crate::now::{Now, Page, Section, Wants};
use crate::{
    art::Art,
    card::Card,
    look::round,
    menus::{Titles, title_menu, with_menu},
    streams::Finder,
    trakt::Trakt,
};

#[derive(Clone)]
pub struct Shared {
    pub bridge: Bridge,
    pub art: Entity<Art>,
    pub now: Rc<Now>,
    pub titles: Entity<Titles>,
    pub trakt: Entity<Trakt>,
    pub finder: Entity<Finder>,
}

impl Shared {
    pub fn new(bridge: Bridge, art: Entity<Art>, folder: &Path, cx: &mut App) -> Self {
        let now = Rc::new(Now::new(folder));
        let trakt = cx.new(|_| Trakt::new(&bridge, &now));
        let titles = cx.new(|_| Titles::new(&bridge, &now, &trakt));
        let finder = cx.new(|_| Finder::new(&bridge, &now));
        Self {
            bridge,
            art,
            now,
            titles,
            trakt,
            finder,
        }
    }

    /// Whatever is still to be written down is this person's, and is before anybody else comes.
    pub fn let_go(&self, window: &mut Window, cx: &mut App) {
        self.now.take_next();
        if let Some(watch) = self.now.watch() {
            watch.update(cx, |watch, cx| watch.end(window, cx));
        }
        let titles = &self.titles;
        titles.update(cx, |titles, cx| titles.change_all_now(cx));
    }

    pub fn sign_out(&self, window: &mut Window, cx: &mut App) {
        self.let_go(window, cx);
        self.bridge.sign_out();
    }
}

impl Shared {
    /// A title's card for a grid, in its size, taking its focus.
    pub fn grid_card<'a>(
        &self,
        place: &str,
        title: &'a Title,
        size: (f32, f32),
        focus: FocusHandle,
        cx: &App,
    ) -> Card<'a> {
        let id = format!("{place}-{}-{}", title.kind, title.id);
        let mut card = Card::poster(id, title, Shape::Poster);
        card.size = size;
        card.named = true;
        card.marks = self.titles.read(cx).marks(title);
        card.focus = Some(focus);
        card
    }

    /// `card` drawn, opening its title's page, on the episode `from`, and with its menu.
    pub fn with_title_menu(
        &self,
        card: Card,
        title: &Title,
        from: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let id = SharedString::from(format!("menu {}", card.id));
        let menu = title_menu(&self.titles, title, from.clone());
        let (titles, opens) = (self.titles.clone(), title.clone());
        let card = card.draw(
            &self.art,
            move |_, cx| {
                let to = Wants::Open(opens.clone(), from.clone());
                titles.update(cx, |_, cx| cx.emit(to));
            },
            window,
            cx,
        );
        with_menu(id, round(cx), false, card, menu, cx)
    }
}

/// A page, or a part of one, drawn where it's asked for.
pub trait Drawn: Sized + 'static {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement;
}

pub fn drawn<P: Drawn>(page: &Entity<P>, window: &mut Window, cx: &mut App) -> AnyElement {
    page.update(cx, |page, cx| page.draw(window, cx))
}
