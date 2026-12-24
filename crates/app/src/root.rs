//! The window: which page shows, and what the pages know.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use bridge::{Addon, Bridge, Change, Event, Field, Marks, Title};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, MouseButton,
    NavigationDirection, ParentElement, Render, SharedString, Styled, Task, WeakEntity, Window,
    WindowBackgroundAppearance, div, prelude::*, px,
};
use zen::{ActiveTheme, Backdrop, PageTransition, Toast, Toaster, Tone};

use crate::{
    account::AccountForm,
    art::Art,
    board::Board,
    frame::{MARGIN, place},
    library::Library,
    menus::Later,
    mini::with_hole,
    remembered::looks,
    search::Search,
    speed::Speed,
    streams::{Found, Then},
    title::TitlePage,
    update::Updates,
    watch::{Asked, Happened, Watch},
};

/// How long core's news is gathered before the pages read it: less than two frames, and a burst
/// of a hundred changes becomes one.
const GATHER: Duration = Duration::from_millis(25);
/// How long after an addon's answer changed Board is read again.
const SETTLE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Board,
    Library,
    Search,
    Title,
    Speed,
    Updates,
    Account,
}

impl Page {
    /// Opened from another page, and left for it again.
    pub fn has_a_way_back(self) -> bool {
        matches!(
            self,
            Self::Title | Self::Speed | Self::Updates | Self::Account
        )
    }

    /// Opened from the menu at the right: from one to another, the way back stays the same.
    fn is_in_the_menu(self) -> bool {
        self.has_a_way_back() && self != Self::Title
    }
}

pub struct Root {
    /// For what's made while it's being drawn.
    pub itself: WeakEntity<Self>,
    pub bridge: Bridge,
    pub art: Entity<Art>,
    pub page: Page,
    before: Vec<Page>,
    pub focus: FocusHandle,
    pub board: Board,
    pub search: Search,
    pub library: Library,
    /// Goes up as its search box is to be emptied.
    pub library_typed: usize,
    pub title: Option<TitlePage>,
    /// Streams found lately, by film or episode.
    pub found: HashMap<String, Found>,
    /// Being searched for, and what waits for it.
    pub asking: HashMap<String, Vec<Then>>,
    pub addons: Vec<Addon>,
    pub email: Option<String>,
    /// From the installed AIOStreams addon.
    pub aiostreams: Option<aiostreams::Client>,
    pub account: AccountForm,
    pub speed: Speed,
    pub updates: Updates,
    pub later: Later,
    /// How posters are marked, by title, until something changes.
    pub marks: RefCell<HashMap<String, Marks>>,
    pub watch: Option<Entity<Watch>>,
    /// To play as soon as the one before has let go.
    pub next: Option<Asked>,
    refresh: Option<Task<()>>,
    /// Until the window has stopped being moved.
    pub moved: Option<Task<()>>,
    _changes: Task<()>,
}

impl Root {
    pub fn new(
        bridge: Bridge,
        changes: UnboundedReceiver<Change>,
        folder: PathBuf,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let art = cx.new(|_| Art::new(folder.join("art"), bridge.tokio()));
        cx.observe(&art, |_, _, cx| cx.notify()).detach();
        cx.on_app_quit(|this, cx| {
            this.finish(cx);
            async {}
        })
        .detach();
        // Closing the window comes first, and takes this with it: nothing is left to hear the
        // app quit then.
        cx.on_release(Self::finish).detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            itself: cx.weak_entity(),
            art,
            page: Page::Board,
            before: vec![],
            focus,
            board: Board::default(),
            search: Search::new(cx),
            library: Library::new(bridge.ours().library, looks(&bridge)),
            library_typed: 0,
            title: None,
            found: HashMap::new(),
            asking: HashMap::new(),
            addons: vec![],
            email: None,
            aiostreams: None,
            account: AccountForm::default(),
            speed: Speed::new(started),
            updates: Updates::new(&folder),
            later: Later::default(),
            marks: RefCell::default(),
            watch: None,
            next: None,
            refresh: None,
            moved: None,
            _changes: Self::listen(changes, window, cx),
            bridge,
        };
        Self::follow_window(window, cx);
        Self::tell_of_crash(&folder, window, cx);
        this.read_profile();
        this.read_board(cx);
        this.bridge.sync();
        this.watch_for_updates(window, cx);
        this
    }

    fn listen(
        mut changes: UnboundedReceiver<Change>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while let Some(first) = changes.next().await {
                cx.background_executor().timer(GATHER).await;
                let mut heard = vec![first];
                while let Ok(more) = changes.try_recv() {
                    heard.push(more);
                }
                let went = this.update_in(cx, |this, window, cx| this.hear(heard, window, cx));
                if went.is_err() {
                    return;
                }
            }
        })
    }

    fn hear(&mut self, heard: Vec<Change>, window: &mut Window, cx: &mut Context<Self>) {
        let mut fields: Vec<Field> = vec![];
        let mut events = false;
        for change in heard {
            match change {
                Change::State(new) => fields.extend(new),
                Change::Event(event) => {
                    events = true;
                    self.hear_event(*event, window, cx);
                }
                Change::Refreshed => self.refresh_soon(window, cx),
            }
        }
        if fields.contains(&Field::Player)
            && let Some(watch) = &self.watch
        {
            watch.update(cx, |watch, cx| watch.read(cx));
        }
        // How far what's playing is, every few seconds. Nothing on a page moves with it.
        if !events && fields.iter().all(|field| *field == Field::Player) {
            return;
        }
        self.bridge.note_finished();
        self.marks.borrow_mut().clear();
        if fields.contains(&Field::Ctx) {
            self.read_profile();
        }
        if fields.contains(&Field::Board) || fields.contains(&Field::ContinueWatching) {
            self.read_board(cx);
        }
        if fields.contains(&Field::Ctx) && self.page == Page::Library {
            self.read_library();
        }
        if fields.contains(&Field::Search) {
            self.read_search();
        }
        if fields.contains(&Field::MetaDetails) {
            self.read_title(window, cx);
        }
        cx.notify();
    }

    fn hear_event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::UserAuthenticated { .. } => {
                self.account.signing_in = false;
                self.account.password = String::new();
                self.bridge.sync();
                Toast::new("Signed in")
                    .description("Your addons and library are on their way.")
                    .show(window, cx);
                if self.page == Page::Account {
                    self.go(Page::Board, window, cx);
                }
            }
            Event::AddonsPulledFromAPI { .. } => self.refresh_soon(window, cx),
            Event::Error { error, .. } => {
                let text = bridge::error_text(&error);
                tracing::warn!("core: {text}");
                if std::mem::take(&mut self.account.signing_in) {
                    self.account.failed = Some(text);
                } else if !self.account.is_known(&text) {
                    Toast::new("Something didn't work")
                        .description(text)
                        .tone(Tone::Negative)
                        .show(window, cx);
                }
            }
            _ => {}
        }
    }

    /// Reads Board again once the news has settled.
    fn refresh_soon(&mut self, window: &Window, cx: &Context<Self>) {
        self.refresh = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, _| {
                this.refresh = None;
                this.bridge.reload_board(this.board.wanted());
            });
        }));
    }

    fn read_profile(&mut self) {
        let (addons, email) = self
            .bridge
            .read(|model| (model.addons(), model.email().map(str::to_owned)));
        if addons != self.addons {
            let account = addons
                .iter()
                .find_map(|addon| aiostreams::Account::from_manifest(&addon.link))
                .or_else(from_environment);
            if account.as_ref() != self.aiostreams.as_ref().map(|client| client.account()) {
                self.found.clear();
                self.aiostreams = account.and_then(|account| aiostreams::Client::new(account).ok());
            }
        }
        (self.addons, self.email) = (addons, email);
    }

    pub fn busy(&self) -> bool {
        self.page == Page::Board && self.board.loading()
            || self.page == Page::Search && self.search.waiting() > 0
    }

    pub fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if !page.has_a_way_back() {
            self.before.clear();
        } else if self.page != page && !(self.page.is_in_the_menu() && page.is_in_the_menu()) {
            self.before.push(self.page);
        }
        if page == Page::Search {
            self.search.focus.focus(window, cx);
        } else {
            // What was pressed has gone with its page, and the keys would go nowhere.
            self.focus.focus(window, cx);
        }
        self.page = page;
        if page == Page::Library {
            self.read_library();
        }
        cx.notify();
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.page.has_a_way_back() || self.page == Page::Title && self.back_to_episodes(cx) {
            return;
        }
        let page = self.before.pop().unwrap_or(Page::Board);
        if self.page == Page::Title {
            self.title = None;
        }
        self.page = page;
        if page == Page::Library {
            self.read_library();
        }
        self.focus.focus(window, cx);
        // To the poster it was opened from.
        match page {
            Page::Library => self.library.grid.come_back(window, cx),
            Page::Search => self.search.grid.come_back(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Opens a title's page, on the episode `from` or where it was left.
    pub fn open(
        &mut self,
        title: Title,
        from: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = title.key().to_owned();
        self.bridge.open_title(&title.kind, &id);
        let film = title.kind == "movie";
        let played = self.bridge.played_of(title.key());
        let showing = looks(&self.bridge).releases;
        let left = self.bridge.read(|model| model.left(&title));
        let halfway = left.as_ref().filter(|left| left.at > 0.0);
        let video = film
            .then_some(id)
            .or(from)
            .or_else(|| halfway.map(|left| left.video.clone()));
        self.title = Some(TitlePage::new(title, video.clone(), left, played, showing));
        self.go(Page::Title, window, cx);
        if let Some(video) = video {
            self.find_streams(video, window, cx);
        }
        self.read_title(window, cx);
    }

    /// The room below what a page has, so that its end can be scrolled clear of the small player.
    pub fn foot(&self, window: &Window, cx: &gpui::App) -> gpui::Pixels {
        let covered = self
            .watch
            .as_ref()
            .map(|watch| watch.read(cx).covers(window));
        covered.unwrap_or_default() + px(MARGIN)
    }

    /// Opens a title and plays it as soon as there's something to play.
    pub fn open_and_play(
        &mut self,
        title: Title,
        from: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(title, from, window, cx);
        self.play(None, window, cx);
    }

    /// Shows `watch` in place of the pages, which wait behind it.
    pub fn start_watching(
        &mut self,
        watch: Entity<Watch>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            &watch,
            window,
            |this, watch, what: &Happened, window, cx| {
                match what {
                    Happened::Shrunk => {
                        this.focus.focus(window, cx);
                        // With how far it is by now.
                        this.read_board(cx);
                        this.read_title(window, cx);
                    }
                    Happened::Grown => {}
                    Happened::Episode(video) => this.change_episode(video.clone(), window, cx),
                    Happened::Nearly(next) => this.look_ahead(next.clone(), window, cx),
                    Happened::Closed => {
                        let watch = watch.read(cx);
                        this.speed.played(watch.started_in());
                        // Closed from its corner, it leaves whoever is typing alone.
                        if !watch.is_small() {
                            this.focus.focus(window, cx);
                        }
                        this.watch = None;
                        this.updated_while_watching(window, cx);
                        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        if let Some(next) = this.next.take() {
                            this.watch_this(next, window, cx);
                        }
                    }
                }
                cx.notify();
            },
        )
        .detach();
        self.watch = Some(watch);
        cx.notify();
    }

    /// The last chance to write down what's still to be.
    fn finish(&mut self, cx: &mut gpui::App) {
        self.save_position(cx);
        self.change_all_now();
        self.bridge.finish();
    }

    /// Saves where what's playing is, for when there may be no other chance.
    pub fn save_position(&mut self, cx: &mut gpui::App) {
        if let Some(watch) = &self.watch {
            watch.update(cx, |watch, _| watch.save());
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "escape" if self.page.has_a_way_back() => self.back(window, cx),
            "left" if key.modifiers.alt => self.back(window, cx),
            "f" | "k" | "l" if key.modifiers.control => self.search.focus.focus(window, cx),
            "space" | "enter" if key.modifiers.control => {
                let Some(watch) = self.watch.clone() else {
                    return;
                };
                watch.update(cx, |watch, cx| match key.key.as_str() {
                    "space" => watch.pause(cx),
                    _ => watch.grow(window, cx),
                });
            }
            digit if key.modifiers.control && place(digit).is_some() => {
                self.focus.focus(window, cx);
                self.go(place(digit).unwrap_or(self.page), window, cx);
            }
            "f11" => window.toggle_fullscreen(),
            "down" if !key.modifiers.modified() => {
                let grid = match self.page {
                    Page::Library => &self.library.grid,
                    Page::Search => &self.search.grid,
                    _ => return,
                };
                if !grid.enter(window, cx) {
                    return;
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}

/// An account for testing without the addon installed: `STREMIO_ZEN_AIOSTREAMS` is the addon's
/// link, as it's installed anywhere else.
fn from_environment() -> Option<aiostreams::Account> {
    let link = std::env::var("STREMIO_ZEN_AIOSTREAMS").ok()?;
    aiostreams::Account::from_manifest(&link.parse().ok()?)
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.speed.drawn(&self.board);
        tracing::trace!("drawing {:?}", self.page);
        let t = cx.theme().tokens;
        let whole = div()
            .relative()
            .size_full()
            .text_color(t.foreground.color(1.0))
            .font_family("Geist")
            .text_size(px(14.0))
            .line_height(px(20.0));
        if let Some(watch) = &self.watch
            && !watch.read(cx).is_small()
        {
            return whole.child(watch.clone()).child(Toaster::new());
        }
        let hole = self
            .watch
            .as_ref()
            .and_then(|watch| watch.read(cx).hole(window));
        let page = match self.page {
            Page::Board => self.board_page(window, cx),
            Page::Library => self.library_page(window, cx),
            Page::Search => self.search_page(window, cx),
            Page::Title => self.title_page(window, cx),
            Page::Speed => self.speed_page(window, cx),
            Page::Updates => self.updates_page(window, cx),
            Page::Account => self.account_page(window, cx),
        };
        let which = match (&self.page, &self.title) {
            (Page::Title, Some(title)) => format!("title {}", title.title.id),
            (page, _) => format!("{page:?}"),
        };
        let pages = div()
            .absolute()
            .inset_0()
            .bg(t.background.color(1.0))
            .child(Backdrop::contours("topo.svg"))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        PageTransition::new("page", SharedString::from(which))
                            .size_full()
                            .child(page),
                    )
                    .child(self.top_bar(window, cx)),
            )
            .into_any_element();
        let whole = whole
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.back(window, cx)),
            );
        match (hole, &self.watch) {
            (Some(hole), Some(watch)) => whole
                .child(with_hole(pages, hole))
                .child(watch.clone())
                // Clear of it, wherever it is.
                .child(Toaster::new().bottom(f32::from(hole.size.height) + 24.0)),
            _ => whole.child(pages).child(Toaster::new()),
        }
    }
}
