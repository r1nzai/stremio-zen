//! What a right click offers, and the changes to the account behind it.
//!
//! Core can't take these back: it forgets where a film was left as it's told to. So one with an
//! Undo waits here first. It shows at once, and reaches the account when the Undo has gone.

use std::time::Duration;

use bridge::{Episode, Marks, Seen, Shape, Standing, Title};
use gpui::{
    AnyElement, App, ClipboardItem, Context, ElementId, FocusHandle, IntoElement, Pixels,
    SharedString, WeakEntity, Window, div, prelude::*, px,
};
use zen::{ActiveTheme, ContextMenu, Icon, IconName, MenuEntry, MenuItem, Toast};

use crate::{card::Card, look::round, root::Root, trakt::SETTLES};

/// The toast stays 10 seconds, and longer while it's pointed at.
const WAITS: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    StopResuming,
    LeaveLibrary,
    MarkWatched,
}

/// Changes that can still be undone.
#[derive(Default)]
pub struct Later {
    waiting: Vec<(u64, What, Title)>,
    next: u64,
}

impl Later {
    fn put(&mut self, what: What, title: Title) -> u64 {
        self.drop_for(what, &title);
        self.next += 1;
        self.waiting.push((self.next, what, title));
        self.next
    }

    fn take(&mut self, id: u64) -> Option<(What, Title)> {
        let at = self.waiting.iter().position(|(own, ..)| *own == id)?;
        let (_, what, title) = self.waiting.remove(at);
        Some((what, title))
    }

    /// Forgets such a change to `title`: it was asked back in another way.
    pub fn drop_for(&mut self, what: What, title: &Title) {
        self.waiting
            .retain(|(_, own, waits)| *own != what || !same(waits, title));
    }

    pub fn has(&self, what: What, title: &Title) -> bool {
        self.waiting
            .iter()
            .any(|(_, own, waits)| *own == what && same(waits, title))
    }

    /// How it stands for whoever looks, with what waits done.
    fn over(&self, title: &Title, stands: Standing) -> Standing {
        let left = self.has(What::LeaveLibrary, title);
        let watched = self.has(What::MarkWatched, title);
        Standing {
            in_library: stands.in_library && !left,
            watched: stands.watched || watched,
            resuming: stands.resuming && !self.hides(title),
        }
    }

    /// Whether Continue Watching goes without it.
    pub fn hides(&self, title: &Title) -> bool {
        self.waiting.iter().any(|(_, _, waits)| same(waits, title))
    }
}

/// The library has it under one id, and a row may have it under another.
fn same(one: &Title, other: &Title) -> bool {
    one.id == other.id || one.imdb.is_some() && one.imdb == other.imdb
}

fn icon(name: IconName) -> Icon {
    Icon::new(name).size(px(16.0))
}

fn ours(path: &'static str) -> Icon {
    Icon::path(path).size(px(16.0))
}

/// `child` with a menu on a right click, the menu key and Shift+F10, its `items` made when it
/// opens. A ring says what the menu is for: round a card, or a row as `wide` as its list.
pub fn with_menu(
    id: impl Into<ElementId>,
    radius: Pixels,
    wide: bool,
    child: AnyElement,
    items: impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static,
    cx: &App,
) -> AnyElement {
    let ring = cx.theme().tokens.primary.color(0.9);
    ContextMenu::new(id, move |open| {
        let ringed = div().relative().child(child).children(open.then(|| {
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .border_2()
                .border_color(ring)
        }));
        div().flex().child(if wide {
            ringed.flex_1().min_w_0()
        } else {
            ringed.flex_none()
        })
    })
    .items_with(items)
    .min_w(px(220.0))
    .into_any_element()
}

/// The menu of a title, wherever its poster is. `from` is where it was left, if it's a card of
/// Continue Watching.
pub fn title_menu(
    this: &WeakEntity<Root>,
    title: &Title,
    from: Option<String>,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let (this, title) = (this.clone(), title.clone());
    move |_, cx| {
        let Some(root) = this.upgrade() else {
            return vec![];
        };
        let stands = root.read(cx).standing(&title);
        let item =
            |label: &'static str,
             name: Icon,
             does: fn(&mut Root, Title, &mut Window, &mut Context<Root>)| {
                let (this, title) = (this.clone(), title.clone());
                MenuItem::new(label)
                    .icon(name)
                    .on_select(move |window, cx| {
                        let _ = this.update(cx, |this, cx| does(this, title.clone(), window, cx));
                    })
            };
        let plays = {
            let (this, title, from) = (this.clone(), title.clone(), from.clone());
            let left = root.read(cx).left_of(&title);
            let left = left.is_some_and(|left| left.at > 0.0);
            MenuItem::new(if left { "Resume" } else { "Play" })
                .icon(icon(IconName::Play))
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.open_and_play(title.clone(), from.clone(), window, cx);
                    });
                })
        };
        let opens = {
            let (this, title, from) = (this.clone(), title.clone(), from.clone());
            MenuItem::new("Open details")
                .icon(icon(IconName::InformationCircleMicro))
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.open(title.clone(), from.clone(), window, cx);
                    });
                })
        };
        let mut items = vec![plays.into(), opens.into(), MenuEntry::separator()];
        items.push(if stands.in_library {
            item(
                "Remove from library",
                icon(IconName::MinusMicro),
                |this, t, w, cx| {
                    this.change_later(What::LeaveLibrary, t, w, cx);
                },
            )
            .into()
        } else {
            item(
                "Add to library",
                icon(IconName::PlusMicro),
                Root::add_to_library,
            )
            .into()
        });
        if root.read(cx).trakt.is_on() && title.key().starts_with("tt") {
            let listed = root.read(cx).trakt.in_watchlist(&title);
            items.push(if listed {
                item(
                    "Remove from Trakt watchlist",
                    icon(IconName::MinusMicro),
                    |this, t, w, cx| this.set_in_watchlist(t, false, w, cx),
                )
                .into()
            } else {
                item(
                    "Add to Trakt watchlist",
                    icon(IconName::PlusMicro),
                    |this, t, w, cx| this.set_in_watchlist(t, true, w, cx),
                )
                .into()
            });
            items.push(
                item("Rate on Trakt", ours("star.svg"), |this, t, _, cx| {
                    this.ask_for_rating(t, cx);
                })
                .into(),
            );
        }
        // Of a series it would mean every episode, here and in Trakt's history: too much for one
        // press. Its episodes have it each.
        if title.kind == "movie" {
            items.push(if stands.watched {
                item("Mark as unwatched", ours("undone.svg"), |this, t, _, cx| {
                    this.mark_unwatched(t, cx);
                })
                .into()
            } else {
                item(
                    "Mark as watched",
                    icon(IconName::CheckMicro),
                    |this, t, w, cx| {
                        this.change_later(What::MarkWatched, t, w, cx);
                    },
                )
                .into()
            });
        }
        if stands.resuming || from.is_some() {
            items.push(MenuEntry::separator());
            items.push(
                item(
                    "Remove from Continue watching",
                    icon(IconName::XMarkMicro),
                    |this, t, w, cx| this.change_later(What::StopResuming, t, w, cx),
                )
                .into(),
            );
        }
        items
    }
}

pub fn episode_menu(
    this: &WeakEntity<Root>,
    episode: &Episode,
    left: bool,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let (this, id, watched) = (this.clone(), episode.id.clone(), episode.watched);
    move |_, _| {
        let plays = {
            let (this, id) = (this.clone(), id.clone());
            MenuItem::new(if left { "Resume" } else { "Play" })
                .icon(icon(IconName::Play))
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.play_episode(id.clone(), window, cx);
                    });
                })
        };
        let (this, id) = (this.clone(), id.clone());
        let (label, name) = if watched {
            ("Mark as unwatched", ours("undone.svg"))
        } else {
            ("Mark as watched", icon(IconName::CheckMicro))
        };
        let marks = MenuItem::new(label)
            .icon(name)
            .on_select(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.bridge.set_episode_watched(&id, !watched);
                    if !watched {
                        this.tell_trakt_watched("series", &id);
                        this.refresh_trakt(SETTLES, cx);
                    }
                    this.read_title(window, cx);
                    cx.notify();
                });
            });
        vec![plays.into(), marks.into()]
    }
}

pub fn release_menu(
    this: &WeakEntity<Root>,
    at: usize,
    link: Option<SharedString>,
    forgets: bool,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let this = this.clone();
    move |_, _| {
        let this = this.clone();
        let copied = link.clone();
        let forget = this.clone();
        let mut entries = vec![
            MenuItem::new("Play")
                .icon(icon(IconName::Play))
                .disabled(link.is_none())
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.play(Some(at), window, cx));
                })
                .into(),
            MenuItem::new("Copy link")
                .icon(ours("link.svg"))
                .disabled(link.is_none())
                .on_select(move |window, cx| {
                    if let Some(link) = &copied {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.to_string()));
                        Toast::new("Link copied")
                            .description("It's a private one: whoever has it can play this.")
                            .show(window, cx);
                    }
                })
                .into(),
        ];
        if forgets {
            entries.push(
                MenuItem::new("Forget the release I chose")
                    .icon(icon(IconName::XMark))
                    .on_select(move |_, cx| {
                        let _ = forget.update(cx, |this, cx| this.forget_played(cx));
                    })
                    .into(),
            );
        }
        entries
    }
}

impl Root {
    /// How a title stands, with what's waiting to be done as if it were.
    pub fn standing(&self, title: &Title) -> Standing {
        let stands = self.bridge.read(|model| model.standing(title));
        self.later.over(title, stands)
    }

    /// How a title's poster is marked, with what's waiting to be done as if it were. Worked out once
    /// after each change: a page asks for every poster in view with every frame.
    pub fn marks(&self, title: &Title) -> Marks {
        if let Some(known) = self.marks.borrow().get(title.key()) {
            return known.clone();
        }
        let stopped = self.later.has(What::StopResuming, title);
        let mut marks = self.bridge.marks(title, stopped);
        marks.in_library &= !self.later.has(What::LeaveLibrary, title);
        if self.later.has(What::MarkWatched, title) {
            marks.seen = Seen::All;
        }
        let key = title.key().to_owned();
        self.marks.borrow_mut().insert(key, marks.clone());
        marks
    }

    /// A title's card for a grid, in its size, taking its focus.
    pub fn grid_card<'a>(
        &self,
        place: &str,
        title: &'a Title,
        size: (f32, f32),
        focus: FocusHandle,
    ) -> Card<'a> {
        let id = format!("{place}-{}-{}", title.kind, title.id);
        let mut card = Card::poster(id, title, Shape::Poster);
        card.size = size;
        card.named = true;
        card.marks = self.marks(title);
        card.focus = Some(focus);
        card
    }

    /// `card` drawn, opening its title's page and with its menu.
    pub fn with_title_menu(
        &self,
        card: Card,
        title: &Title,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let this = self.itself.clone();
        let id = SharedString::from(format!("menu {}", card.id));
        let menu = title_menu(&this, title, None);
        let opens = title.clone();
        let card = card.draw(
            &self.art,
            move |window, cx| {
                let _ = this.update(cx, |this, cx| this.open(opens.clone(), None, window, cx));
            },
            window,
            cx,
        );
        with_menu(id, round(cx), false, card, menu, cx)
    }

    /// Shows a change at once and makes it once it can't be undone any more.
    pub fn change_later(
        &mut self,
        what: What,
        title: Title,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = title.name.clone();
        let id = self.later.put(what, title);
        self.read_board(cx);
        let root = cx.entity();
        Toast::new(match what {
            What::StopResuming => "Removed from Continue watching",
            What::LeaveLibrary => "Removed from your library",
            What::MarkWatched => "Marked as watched",
        })
        .description(name)
        .action("Undo", move |_, cx| {
            root.update(cx, |this, cx| {
                this.later.take(id);
                this.read_board(cx);
                cx.notify();
            });
        })
        .show(window, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAITS).await;
            let _ = this.update(cx, |this, cx| {
                if let Some((what, title)) = this.later.take(id) {
                    this.change_now(what, &title);
                    this.refresh_trakt(SETTLES, cx);
                    this.read_board(cx);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn change_now(&mut self, what: What, title: &Title) {
        match what {
            What::StopResuming => {
                self.bridge.stop_resuming(title);
                self.leave_trakts_place(title);
            }
            What::LeaveLibrary => self.bridge.set_in_library(title, false),
            What::MarkWatched => {
                self.bridge.set_watched(title, true);
                self.tell_trakt_watched(&title.kind, title.key());
            }
        }
    }

    /// Makes every change that still waits: the app is closing.
    pub fn change_all_now(&mut self) {
        for (_, what, title) in std::mem::take(&mut self.later.waiting) {
            self.change_now(what, &title);
        }
    }

    pub fn add_to_library(&mut self, title: Title, window: &mut Window, cx: &mut Context<Self>) {
        self.later.drop_for(What::LeaveLibrary, &title);
        self.bridge.set_in_library(&title, true);
        self.read_board(cx);
        Toast::new("Added to your library")
            .description(title.name)
            .show(window, cx);
        cx.notify();
    }

    fn mark_unwatched(&mut self, title: Title, cx: &mut Context<Self>) {
        self.later.drop_for(What::MarkWatched, &title);
        if self.standing(&title).watched {
            self.bridge.set_watched(&title, false);
        }
        self.read_board(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(id: &str, imdb: Option<&str>) -> Title {
        Title {
            id: id.into(),
            imdb: imdb.map(Into::into),
            ..Title::default()
        }
    }

    #[test]
    fn a_change_shows_at_once_and_is_undone_whole() {
        let mut later = Later::default();
        let one = title("tt0000001", Some("tt0000001"));
        let stands = Standing {
            in_library: true,
            watched: false,
            resuming: true,
        };
        let id = later.put(What::StopResuming, one.clone());
        assert!(later.hides(&one) && later.over(&one, stands).in_library);
        assert!(!later.over(&one, stands).resuming);
        // The same title as another addon has it, and another title.
        assert!(later.hides(&title("tmdb:1", Some("tt0000001"))));
        assert!(!later.hides(&title("tmdb:2", None)));

        assert!(later.take(id).is_some());
        assert_eq!(later.over(&one, stands), stands);
        assert!(later.take(id).is_none());
    }

    #[test]
    fn asking_twice_waits_once() {
        let mut later = Later::default();
        let one = title("tt0000001", None);
        let first = later.put(What::LeaveLibrary, one.clone());
        later.put(What::LeaveLibrary, one.clone());
        later.put(What::MarkWatched, one.clone());
        assert!(later.take(first).is_none());
        assert_eq!(later.waiting.len(), 2);
        later.drop_for(What::LeaveLibrary, &one);
        assert!(!later.has(What::LeaveLibrary, &one) && later.has(What::MarkWatched, &one));
    }
}
