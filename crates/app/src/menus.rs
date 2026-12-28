//! What a right click offers, and the changes to the account behind it.
//!
//! Core can't take these back: it forgets where a film was left as it's told to. So one with an
//! Undo waits here first. It shows at once, and reaches the account when the Undo has gone.

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use bridge::{Bridge, Episode, Left, Marks, Scope, Seen, Show, Standing, Title};
use gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, IntoElement, Pixels, SharedString,
    Window, div, prelude::*, px,
};
use zen::{ActiveTheme, ContextMenu, Icon, IconName, MenuEntry, MenuItem, Toast, ToastId, Tone};

use crate::{
    now::{Now, Wants},
    trakt::{SETTLES, Trakt},
};

/// The toast stays 10 seconds, and longer while it's pointed at.
pub const WAITS: Duration = Duration::from_secs(30);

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

pub fn icon(name: IconName) -> Icon {
    Icon::new(name).size(px(16.0))
}

pub fn ours(path: &'static str) -> Icon {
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
    titles: &Entity<Titles>,
    title: &Title,
    from: Option<String>,
) -> impl Fn(&mut Window, &mut App) -> Vec<MenuEntry> + 'static {
    let (titles, title) = (titles.clone(), title.clone());
    move |_, cx| {
        let of = titles.read(cx);
        let stands = of.standing(&title);
        let left = of.left_of(&title, cx).is_some_and(|left| left.at > 0.0);
        let trakt = of.trakt.read(cx);
        let trakts = trakt.is_on() && title.key().starts_with("tt");
        let listed = trakts.then(|| trakt.in_watchlist(&title));
        let item =
            |label: &'static str,
             name: Icon,
             does: fn(&mut Titles, Title, &mut Window, &mut Context<Titles>)| {
                let (titles, title) = (titles.clone(), title.clone());
                MenuItem::new(label)
                    .icon(name)
                    .on_select(move |window, cx| {
                        titles.update(cx, |titles, cx| does(titles, title.clone(), window, cx));
                    })
            };
        let goes = |label: &'static str, name: IconName, to: fn(Title, Option<String>) -> Wants| {
            let (titles, title, from) = (titles.clone(), title.clone(), from.clone());
            MenuItem::new(label)
                .icon(icon(name))
                .on_select(move |_, cx| {
                    let to = to(title.clone(), from.clone());
                    titles.update(cx, |_, cx| cx.emit(to));
                })
        };
        let plays = if left { "Resume" } else { "Play" };
        let mut items = vec![
            goes(plays, IconName::Play, Wants::Play).into(),
            goes(
                "Open details",
                IconName::InformationCircleMicro,
                Wants::Open,
            )
            .into(),
            MenuEntry::separator(),
        ];
        items.push(if stands.in_library {
            item(
                "Remove from library",
                icon(IconName::MinusMicro),
                |titles, t, w, cx| titles.change_later(What::LeaveLibrary, t, w, cx),
            )
            .into()
        } else {
            item(
                "Add to library",
                icon(IconName::PlusMicro),
                Titles::add_to_library,
            )
            .into()
        });
        if let Some(listed) = listed {
            let (says, name) = if listed {
                ("Remove from Trakt watchlist", IconName::MinusMicro)
            } else {
                ("Add to Trakt watchlist", IconName::PlusMicro)
            };
            items.push(item(says, icon(name), Titles::change_watchlist).into());
            items.push(
                item("Rate on Trakt", ours("star.svg"), |titles, t, _, cx| {
                    titles.ask_for_rating(t, cx);
                })
                .into(),
            );
        }
        items.extend(marks_of(&titles, &title, from.as_deref(), cx));
        if stands.in_library && has_episodes(&title) {
            let (titles, title) = (titles.clone(), title.clone());
            let silent = !stands.silent;
            let says = if silent {
                "Say nothing of new episodes"
            } else {
                "Say when there's a new episode"
            };
            let item = MenuItem::new(says).icon(ours("bell.svg"));
            items.push(
                item.on_select(move |_, cx| {
                    titles.update(cx, |titles, cx| {
                        titles.bridge.set_silent(&title, silent);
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
                    |titles, t, w, cx| titles.change_later(What::StopResuming, t, w, cx),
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
pub fn series_mark(
    titles: &Entity<Titles>,
    title: &Title,
    label: impl Into<SharedString>,
    season: Option<u32>,
    watched: bool,
) -> MenuEntry {
    let (titles, title) = (titles.clone(), title.clone());
    MenuItem::new(label)
        .icon(marks(watched))
        .on_select(move |window, cx| {
            titles.update(cx, |titles, cx| {
                titles.mark_series(title.clone(), season, watched, window, cx);
            });
        })
        .into()
}

pub fn episode_mark(
    titles: &Entity<Titles>,
    title: &Title,
    label: impl Into<SharedString>,
    video: &str,
    watched: bool,
) -> MenuEntry {
    let (titles, title, video) = (titles.clone(), title.clone(), video.to_owned());
    MenuItem::new(label)
        .icon(marks(watched))
        .on_select(move |window, cx| {
            titles.update(cx, |titles, cx| {
                titles.mark_episode(title.clone(), video.clone(), watched, window, cx);
            });
        })
        .into()
}

/// What marks a title as watched, and back: a film, or a series as a whole and the episode it's
/// at. What's halfway can go either way.
fn marks_of(
    titles: &Entity<Titles>,
    title: &Title,
    from: Option<&str>,
    cx: &App,
) -> Vec<MenuEntry> {
    if title.kind == "movie" {
        let watched = !titles.read(cx).standing(title).watched;
        let (titles, title) = (titles.clone(), title.clone());
        let mark = MenuItem::new(mark_words(watched))
            .icon(marks(watched))
            .on_select(move |window, cx| {
                titles.update(cx, |titles, cx| {
                    titles.mark_film(title.clone(), watched, window, cx);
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
        items.push(episode_mark(titles, title, label, video, true));
    }
    let seen = titles.read(cx).marks(title).seen;
    if seen != Seen::All {
        let label = "Mark the series as watched";
        items.push(series_mark(titles, title, label, None, true));
    }
    if seen != Seen::Not {
        let label = "Mark the series as unwatched";
        items.push(series_mark(titles, title, label, None, false));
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

/// How titles stand, and what's done with them wherever their posters are.
pub struct Titles {
    bridge: Bridge,
    now: Rc<Now>,
    trakt: Entity<Trakt>,
    pub later: Later,
    /// How posters are marked, by title, until something changes.
    marks: RefCell<HashMap<String, Marks>>,
}

impl EventEmitter<Wants> for Titles {}

impl Titles {
    pub fn new(bridge: &Bridge, now: &Rc<Now>, trakt: &Entity<Trakt>) -> Self {
        Self {
            bridge: bridge.clone(),
            now: now.clone(),
            trakt: trakt.clone(),
            later: Later::default(),
            marks: RefCell::default(),
        }
    }

    /// Something changed in the account.
    pub fn forget_marks(&self) {
        self.marks.borrow_mut().clear();
    }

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
        self.changed(cx);
        let this = cx.entity();
        let toast = Toast::new(match what {
            What::StopResuming => "Removed from Continue watching",
            What::LeaveLibrary => "Removed from your library",
            What::MarkWatched | What::MarkEpisodes { watched: true, .. } => "Marked as watched",
            What::MarkEpisodes { .. } => "Marked as unwatched",
        })
        .description(name)
        .action("Undo", move |_, cx| {
            this.update(cx, |this, cx| {
                this.later.take(id);
                this.changed(cx);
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
                    this.change_now(change, cx);
                    this.trakt
                        .update(cx, |trakt, cx| trakt.refresh(SETTLES, cx));
                    this.changed(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn change_now(&mut self, change: Waits, cx: &mut Context<Self>) {
        let Waits {
            what, title, show, ..
        } = change;
        match what {
            What::StopResuming => {
                self.bridge.stop_resuming(&title);
                self.trakt.update(cx, |trakt, _| trakt.leave_place(&title));
            }
            What::LeaveLibrary => self.bridge.set_in_library(&title, false),
            What::MarkWatched => {
                self.bridge.set_watched(&title, true);
                self.tell_trakt(&title.kind, &[title.key().to_owned()], true, cx);
            }
            What::MarkEpisodes { season, watched } => {
                if let Some(show) = show {
                    self.mark(&title, &show, &scope(season), watched, cx);
                }
            }
        }
    }

    /// Marks episodes in the account, and with Trakt.
    fn mark(
        &mut self,
        title: &Title,
        show: &Show,
        scope: &Scope,
        watched: bool,
        cx: &mut Context<Self>,
    ) {
        let changed = self.bridge.mark(title, show, scope, watched);
        // Trakt may have more of them as watched than the account does.
        let told = if watched {
            changed
        } else {
            show.videos(scope, false)
        };
        self.tell_trakt(&title.kind, &told, watched, cx);
        if watched && *scope == Scope::All {
            self.trakt.update(cx, |trakt, _| trakt.leave_place(title));
        }
    }

    /// Makes every change that still waits: the app is closing.
    pub fn change_all_now(&mut self, cx: &mut Context<Self>) {
        for change in std::mem::take(&mut self.later.waiting) {
            self.change_now(change, cx);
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
            self.change_now(change, cx);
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
            this.mark(&title, &show, &Scope::Episode(video), watched, cx);
            this.trakt
                .update(cx, |trakt, cx| trakt.refresh(SETTLES, cx));
            this.changed(cx);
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
            self.tell_trakt(&title.kind, &[title.key().to_owned()], false, cx);
        }
        self.changed(cx);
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
        let since = self.now.since();
        cx.spawn_in(window, async move |this, cx| {
            let found = job.await.unwrap_or_else(|_| Err("Asking stopped.".into()));
            let _ = this.update_in(cx, |this, window, cx| match found {
                _ if this.now.since() != since => {}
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
        self.changed(cx);
        Toast::new("Added to your library")
            .description(title.name)
            .show(window, cx);
        cx.notify();
    }

    /// Where to go on with a title, whoever knows best.
    pub fn left_of(&self, title: &Title, cx: &App) -> Option<Left> {
        let ours = self.bridge.read(|model| model.left(title));
        self.trakt.read(cx).left(title, ours)
    }

    fn tell_trakt(&self, kind: &str, videos: &[String], watched: bool, cx: &mut Context<Self>) {
        self.trakt
            .update(cx, |trakt, _| trakt.tell_marked(kind, videos, watched));
    }

    /// Into Trakt's watchlist, or out of it.
    pub fn change_watchlist(&mut self, title: Title, window: &mut Window, cx: &mut Context<Self>) {
        self.trakt.update(cx, |trakt, cx| {
            let there = trakt.in_watchlist(&title);
            trakt.set_in_watchlist(title, !there, window, cx);
        });
    }

    pub fn ask_for_rating(&self, title: Title, cx: &mut Context<Self>) {
        self.trakt
            .update(cx, |trakt, cx| trakt.ask_for_rating(title, cx));
    }

    fn changed(&self, cx: &mut Context<Self>) {
        self.forget_marks();
        cx.emit(Wants::Read);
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
