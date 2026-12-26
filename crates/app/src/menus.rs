//! What a right click offers, and the changes to the account behind it.
//!
//! Core can't take these back: it forgets where a film was left as it's told to. So one with an
//! Undo waits here first. It shows at once, and reaches the account when the Undo has gone.

use std::time::Duration;

use bridge::{Episode, Marks, Scope, Seen, Shape, Show, Standing, Title};
use gpui::{
    AnyElement, App, ClipboardItem, ClipboardKind, Context, ElementId, FocusHandle, IntoElement,
    Pixels, SharedString, WeakEntity, Window, div, prelude::*, px,
};
use zen::{ActiveTheme, ContextMenu, Icon, IconName, MenuEntry, MenuItem, Toast, ToastId, Tone};

use crate::{card::Card, look::round, root::Root, trakt::SETTLES};

/// The toast stays 10 seconds, and longer while it's pointed at.
const WAITS: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    StopResuming,
    LeaveLibrary,
    /// A film.
    MarkWatched,
    /// A series or one season of it, as watched or not.
    MarkEpisodes {
        season: Option<u32>,
        watched: bool,
    },
}

fn scope(season: Option<u32>) -> Scope {
    season.map_or(Scope::All, Scope::Season)
}

struct Waits {
    id: u64,
    what: What,
    title: Title,
    /// Of a series, its episodes: core only knows those of the one that's open.
    show: Option<Show>,
    /// Which offers to undo it.
    toast: Option<ToastId>,
}

/// Changes that can still be undone.
#[derive(Default)]
pub struct Later {
    waiting: Vec<Waits>,
    next: u64,
}

impl Later {
    fn put(&mut self, what: What, title: Title, show: Option<Show>) -> u64 {
        self.drop_for(what, &title);
        self.next += 1;
        self.waiting.push(Waits {
            id: self.next,
            what,
            title,
            show,
            toast: None,
        });
        self.next
    }

    fn take(&mut self, id: u64) -> Option<Waits> {
        let at = self.waiting.iter().position(|had| had.id == id)?;
        Some(self.waiting.remove(at))
    }

    /// What waits to mark episodes of `title`.
    fn take_mark(&mut self, title: &Title) -> Option<Waits> {
        let at = self.waiting.iter().position(|had| {
            matches!(had.what, What::MarkEpisodes { .. }) && same(&had.title, title)
        })?;
        Some(self.waiting.remove(at))
    }

    /// Forgets such a change to `title`: it was asked back in another way.
    pub fn drop_for(&mut self, what: What, title: &Title) {
        self.waiting
            .retain(|had| had.what != what || !same(&had.title, title));
    }

    fn of<'a>(&'a self, title: &'a Title) -> impl Iterator<Item = What> + 'a {
        let own = self.waiting.iter().filter(|had| same(&had.title, title));
        own.map(|had| had.what)
    }

    pub fn has(&self, what: What, title: &Title) -> bool {
        self.of(title).any(|own| own == what)
    }

    /// Whether it was marked as a whole, and as what.
    pub fn marked(&self, title: &Title) -> Option<bool> {
        let marks = self.of(title).filter_map(|what| match what {
            What::MarkWatched => Some(true),
            What::MarkEpisodes {
                season: None,
                watched,
            } => Some(watched),
            _ => None,
        });
        marks.last()
    }

    /// Whether an episode is watched, if it `was` before what waits.
    pub fn is_watched(&self, title: &Title, episode: &Episode, was: bool) -> bool {
        self.of(title).fold(was, |is, what| match what {
            What::MarkEpisodes { season, watched }
                if scope(season).takes_episode(episode, watched) =>
            {
                watched
            }
            _ => is,
        })
    }

    /// How it stands for whoever looks, with what waits done.
    fn over(&self, title: &Title, stands: Standing) -> Standing {
        let left = self.has(What::LeaveLibrary, title);
        Standing {
            in_library: stands.in_library && !left,
            watched: self.marked(title).unwrap_or(stands.watched),
            resuming: stands.resuming && !self.hides(title),
            ..stands
        }
    }

    /// Whether Continue Watching goes without it.
    pub fn hides(&self, title: &Title) -> bool {
        // A season more or less leaves it where it is, or a little further.
        self.of(title).any(|what| {
            !matches!(
                what,
                What::MarkEpisodes {
                    season: Some(_),
                    ..
                }
            )
        })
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
        items.extend(marks_of(&this, &title, from.as_deref(), cx));
        if stands.in_library && has_episodes(&title) {
            let (this, title) = (this.clone(), title.clone());
            let silent = !stands.silent;
            let says = if silent {
                "Say nothing of new episodes"
            } else {
                "Say when there's a new episode"
            };
            let item = MenuItem::new(says).icon(ours("bell.svg"));
            items.push(
                item.on_select(move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.bridge.set_silent(&title, silent);
                        cx.notify();
                    });
                })
                .into(),
            );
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

fn marks(watched: bool) -> Icon {
    if watched {
        icon(IconName::CheckMicro)
    } else {
        ours("undone.svg")
    }
}

/// A line that marks `season` of a series, or all of it.
fn series_mark(
    this: &WeakEntity<Root>,
    title: &Title,
    label: impl Into<SharedString>,
    season: Option<u32>,
    watched: bool,
) -> MenuEntry {
    let (this, title) = (this.clone(), title.clone());
    MenuItem::new(label)
        .icon(marks(watched))
        .on_select(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.mark_series(title.clone(), season, watched, window, cx);
            });
        })
        .into()
}

fn episode_mark(
    this: &WeakEntity<Root>,
    title: &Title,
    label: impl Into<SharedString>,
    video: &str,
    watched: bool,
) -> MenuEntry {
    let (this, title, video) = (this.clone(), title.clone(), video.to_owned());
    MenuItem::new(label)
        .icon(marks(watched))
        .on_select(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.mark_episode(title.clone(), video.clone(), watched, window, cx);
            });
        })
        .into()
}

/// What marks a title as watched, and back: a film, or a series as a whole and the episode it's
/// at. What's halfway can go either way.
fn marks_of(
    this: &WeakEntity<Root>,
    title: &Title,
    from: Option<&str>,
    cx: &App,
) -> Vec<MenuEntry> {
    let Some(root) = this.upgrade() else {
        return vec![];
    };
    let root = root.read(cx);
    if title.kind == "movie" {
        let watched = !root.standing(title).watched;
        let (this, title) = (this.clone(), title.clone());
        let mark = MenuItem::new(mark_words(watched))
            .icon(marks(watched))
            .on_select(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.mark_film(title.clone(), watched, window, cx);
                });
            });
        return vec![mark.into()];
    }
    if !has_episodes(title) {
        return vec![];
    }
    let mut items = vec![];
    let number = from.and_then(|video| Some((video, crate::card::episode(video)?)));
    if let Some((video, (season, number))) = number {
        let label = format!("Mark S{season} E{number} as watched");
        items.push(episode_mark(this, title, label, video, true));
    }
    let seen = root.marks(title).seen;
    if seen != Seen::All {
        let label = "Mark the series as watched";
        items.push(series_mark(this, title, label, None, true));
    }
    if seen != Seen::Not {
        let label = "Mark the series as unwatched";
        items.push(series_mark(this, title, label, None, false));
    }
    items
}

pub fn mark_words(watched: bool) -> &'static str {
    if watched {
        "Mark as watched"
    } else {
        "Mark as unwatched"
    }
}

/// Whether it's made of episodes that can be marked. A channel's have no end.
pub fn has_episodes(title: &Title) -> bool {
    !matches!(title.kind.as_str(), "movie" | "tv" | "channel")
}

pub fn season_name(season: u32) -> String {
    match season {
        0 => "Specials".to_owned(),
        season => format!("Season {season}"),
    }
}

/// `season` is whether all of the episode's own was watched.
pub fn episode_menu(
    this: &WeakEntity<Root>,
    title: &Title,
    episode: &Episode,
    (watched, season): (bool, bool),
    left: bool,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let (this, title, id) = (this.clone(), title.clone(), episode.id.clone());
    let of = episode.season;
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
        let whole = format!(
            "Mark {} as {}",
            season_name(of).to_lowercase(),
            if season { "unwatched" } else { "watched" }
        );
        vec![
            plays.into(),
            MenuEntry::separator(),
            episode_mark(&this, &title, mark_words(!watched), &id, !watched),
            series_mark(&this, &title, whole, Some(of), !season),
        ]
    }
}

pub fn release_menu(
    this: &WeakEntity<Root>,
    at: usize,
    link: Option<SharedString>,
    // It isn't cached: what asking for it is called, and whether it can be now.
    caches: Option<(&'static str, bool)>,
    forgets: bool,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let this = this.clone();
    move |_, _| {
        let this = this.clone();
        let copied = link.clone();
        let forget = this.clone();
        let first = match caches {
            None => MenuItem::new("Play")
                .icon(icon(IconName::Play))
                .disabled(link.is_none())
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.play(Some(at), window, cx));
                }),
            Some((asks, can)) => MenuItem::new(asks)
                .icon(ours("cache.svg"))
                .disabled(!can)
                .on_select(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.start_caching(at, window, cx));
                }),
        };
        let mut entries = vec![
            first.into(),
            MenuItem::new("Copy link")
                .icon(ours("link.svg"))
                .disabled(link.is_none())
                .on_select(move |window, cx| {
                    if let Some(link) = &copied {
                        cx.write_clipboard(
                            ClipboardKind::Standard,
                            ClipboardItem::new_string(link.to_string()),
                        );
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
        match self.later.marked(title) {
            Some(true) => marks.seen = Seen::All,
            Some(false) => marks.seen = Seen::Not,
            None => {}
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
        self.change_with(what, title, None, window, cx);
    }

    fn change_with(
        &mut self,
        what: What,
        title: Title,
        show: Option<Show>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = match what {
            What::MarkEpisodes {
                season: Some(season),
                ..
            } => format!("{}, {}", title.name, season_name(season).to_lowercase()),
            _ => title.name.clone(),
        };
        let id = self.later.put(what, title, show);
        self.read_board();
        let root = cx.entity();
        let toast = Toast::new(match what {
            What::StopResuming => "Removed from Continue watching",
            What::LeaveLibrary => "Removed from your library",
            What::MarkWatched | What::MarkEpisodes { watched: true, .. } => "Marked as watched",
            What::MarkEpisodes { .. } => "Marked as unwatched",
        })
        .description(name)
        .action("Undo", move |_, cx| {
            root.update(cx, |this, cx| {
                this.later.take(id);
                this.read_board();
                cx.notify();
            });
        })
        .show(window, cx);
        if let Some(change) = self.later.waiting.last_mut() {
            change.toast = Some(toast);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(WAITS).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(change) = this.later.take(id) {
                    this.change_now(change);
                    this.refresh_trakt(SETTLES, cx);
                    this.read_board();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn change_now(&mut self, change: Waits) {
        let Waits {
            what, title, show, ..
        } = change;
        match what {
            What::StopResuming => {
                self.bridge.stop_resuming(&title);
                self.leave_trakts_place(&title);
            }
            What::LeaveLibrary => self.bridge.set_in_library(&title, false),
            What::MarkWatched => {
                self.bridge.set_watched(&title, true);
                self.tell_trakt_marked(&title.kind, &[title.key().to_owned()], true);
            }
            What::MarkEpisodes { season, watched } => {
                if let Some(show) = show {
                    self.mark(&title, &show, &scope(season), watched);
                }
            }
        }
    }

    /// Marks episodes in the account, and with Trakt.
    fn mark(&mut self, title: &Title, show: &Show, scope: &Scope, watched: bool) {
        let changed = self.bridge.mark(title, show, scope, watched);
        // Trakt may have more of them as watched than the account does.
        let told = if watched {
            changed
        } else {
            show.videos(scope, false)
        };
        self.tell_trakt_marked(&title.kind, &told, watched);
        if watched && *scope == Scope::All {
            self.leave_trakts_place(title);
        }
    }

    /// Makes every change that still waits: the app is closing.
    pub fn change_all_now(&mut self) {
        for change in std::mem::take(&mut self.later.waiting) {
            self.change_now(change);
        }
    }

    /// Marks a series or one season of it, once it's known which episodes that is.
    pub fn mark_series(
        &mut self,
        title: Title,
        season: Option<u32>,
        watched: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_show(title, window, cx, move |this, title, show, window, cx| {
            this.make_mark(&title, window, cx);
            let what = What::MarkEpisodes { season, watched };
            this.change_with(what, title, Some(show), window, cx);
        });
    }

    /// Makes the mark that waits for a series, before another: undoing that one goes back to this.
    fn make_mark(&mut self, title: &Title, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(change) = self.later.take_mark(title) {
            if let Some(toast) = change.toast {
                Toast::dismiss(toast, window, cx);
            }
            self.change_now(change);
        }
    }

    /// At once: the same press takes it back.
    pub fn mark_episode(
        &mut self,
        title: Title,
        video: String,
        watched: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_show(title, window, cx, move |this, title, show, window, cx| {
            this.make_mark(&title, window, cx);
            this.mark(&title, &show, &Scope::Episode(video), watched);
            this.refresh_trakt(SETTLES, cx);
            this.read_board();
            this.read_title(window, cx);
            cx.notify();
        });
    }

    pub fn mark_film(
        &mut self,
        title: Title,
        watched: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if watched {
            return self.change_later(What::MarkWatched, title, window, cx);
        }
        self.later.drop_for(What::MarkWatched, &title);
        if self.standing(&title).watched {
            self.bridge.set_watched(&title, false);
            self.tell_trakt_marked(&title.kind, &[title.key().to_owned()], false);
        }
        self.read_board();
        cx.notify();
    }

    /// Does something with a series' episodes, which are asked for if it isn't open.
    fn with_show(
        &mut self,
        title: Title,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, Title, Show, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let job = self.bridge.tokio().spawn(self.bridge.show(&title));
        let since = self.who.since();
        cx.spawn_in(window, async move |this, cx| {
            let found = job.await.unwrap_or_else(|_| Err("Asking stopped.".into()));
            let _ = this.update_in(cx, |this, window, cx| match found {
                _ if this.who.since() != since => {}
                Ok(show) => act(this, title, show, window, cx),
                Err(why) => {
                    Toast::new("That can't be marked")
                        .description(why)
                        .tone(Tone::Negative)
                        .show(window, cx);
                }
            });
        })
        .detach();
    }

    pub fn add_to_library(&mut self, title: Title, window: &mut Window, cx: &mut Context<Self>) {
        self.later.drop_for(What::LeaveLibrary, &title);
        self.bridge.set_in_library(&title, true);
        self.read_board();
        Toast::new("Added to your library")
            .description(title.name)
            .show(window, cx);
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
            silent: false,
        };
        let id = later.put(What::StopResuming, one.clone(), None);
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
        let first = later.put(What::LeaveLibrary, one.clone(), None);
        later.put(What::LeaveLibrary, one.clone(), None);
        later.put(What::MarkWatched, one.clone(), None);
        assert!(later.take(first).is_none());
        assert_eq!(later.waiting.len(), 2);
        later.drop_for(What::LeaveLibrary, &one);
        assert!(!later.has(What::LeaveLibrary, &one) && later.has(What::MarkWatched, &one));
    }

    #[test]
    fn a_mark_shows_on_the_episodes_its_about() {
        let marks = |season, watched| What::MarkEpisodes { season, watched };
        let of = |season, number: u32| Episode {
            id: format!("tt1:{season}:{number}"),
            season,
            number,
            ..Episode::default()
        };
        let mut later = Later::default();
        let one = title("tt0000001", None);
        later.put(marks(Some(2), true), one.clone(), None);
        assert!(later.is_watched(&one, &of(2, 1), false));
        assert!(!later.is_watched(&one, &of(1, 1), false));
        assert!(later.is_watched(&one, &of(1, 1), true));
        assert!(later.marked(&one).is_none() && !later.hides(&one));
        // It's made before there's another.
        assert!(later.take_mark(&one).is_some() && later.take_mark(&one).is_none());
        later.put(marks(Some(2), false), one.clone(), None);
        assert!(!later.is_watched(&one, &of(2, 1), true));
        later.take_mark(&one);
        // All of it is all of it, but for the specials.
        later.put(marks(None, true), one.clone(), None);
        assert_eq!(later.marked(&one), Some(true));
        assert!(later.is_watched(&one, &of(2, 1), false));
        assert!(!later.is_watched(&one, &of(0, 1), false));
    }
}
