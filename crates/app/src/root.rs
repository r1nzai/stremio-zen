//! The window: which page shows, and what the pages know.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use bridge::{Addon, Bridge, Change, Event, Field, Marks, Title};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use gpui::{
    AppContext, Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Keystroke, MouseButton,
    NavigationDirection, ParentElement, Render, SharedString, Styled, Task, WeakEntity, Window,
    WindowBackgroundAppearance, div, prelude::*, px,
};
use zen::{ActiveTheme, Backdrop, PageTransition, Toast, Toaster, Tone};

use crate::{
    account::AccountForm,
    addons::Addons,
    arrows::{self, Way},
    art::Art,
    board::Board,
    caching::Cachings,
    calendar::CalendarPage,
    discover::Discover,
    door::{Behind, Door},
    frame::place,
    library::Library,
    look::{MARGIN, words},
    menus::Later,
    mini::with_hole,
    people::Follows,
    place::Looking,
    profiles::Profiles,
    remembered::habits,
    search::Search,
    settings::{Section, Settings},
    sources::Sources,
    speed::Speed,
    streams::{Found, Streams},
    title::TitlePage,
    trakt::{SETTLES, Trakt},
    tray,
    update::{self, Updates},
    watch::{Asked, Happened, Watch},
    who::Who,
    zoom::{self, zoomed},
};

/// How long core's news is gathered before the pages read it: less than two frames, and a burst
/// of a hundred changes becomes one.
const GATHER: Duration = Duration::from_millis(25);
/// How long after an addon's answer changed Board is read again.
const SETTLE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Board,
    Discover,
    Library,
    Calendar,
    Search,
    Title,
    Speed,
    Updates,
    Account,
    Addons,
    Settings,
    /// Who's watching.
    Who,
}

impl Page {
    /// Opened from another page, and left for it again.
    pub fn has_a_way_back(self) -> bool {
        matches!(
            self,
            Self::Title
                | Self::Speed
                | Self::Updates
                | Self::Account
                | Self::Addons
                | Self::Settings
        )
    }

    /// Opened from the menu at the right: from one to another, the way back stays the same.
    pub fn is_in_the_menu(self) -> bool {
        self.has_a_way_back() && self != Self::Title
    }
}

/// Somewhere to go back to.
enum Step {
    Page(Page),
    /// What was searched for.
    Search(String),
    /// A title's page that another took the place of, as it was left.
    Title(Box<TitlePage>),
}

/// From one title to who's in it and on to another: further back than this nobody goes.
const STEPS: usize = 20;

pub struct Root {
    /// For what's made while it's being drawn.
    pub itself: WeakEntity<Self>,
    pub bridge: Bridge,
    pub art: Entity<Art>,
    pub page: Page,
    before: Vec<Step>,
    pub focus: FocusHandle,
    pub board: Board,
    pub search: Search,
    pub discover: Discover,
    pub library: Library,
    pub calendar: CalendarPage,
    /// Goes up as its search box is to be emptied.
    pub library_typed: usize,
    pub title: Option<TitlePage>,
    /// Streams found lately, by film or episode.
    pub found: HashMap<String, Found>,
    pub addons: Vec<Addon>,
    pub email: Option<String>,
    /// From the installed AIOStreams addon.
    pub aiostreams: Option<aiostreams::Client>,
    pub account: AccountForm,
    pub speed: Speed,
    /// So many times as large as the system has it.
    pub zoom: f32,
    /// Whether a dialog is open, of those drawn so far.
    asks: Cell<bool>,
    pub settings: Settings,
    pub looking: Looking,
    pub addon_page: Addons,
    pub updates: Updates,
    pub sources: Sources,
    pub trakt: Trakt,
    pub who: Who,
    pub profiles: Profiles,
    pub later: Later,
    pub caching: Cachings,
    /// How posters are marked, by title, until something changes.
    pub marks: RefCell<HashMap<String, Marks>>,
    pub watch: Option<Entity<Watch>>,
    /// A link from another program, until somebody says who's watching.
    pub called: Option<String>,
    /// To play as soon as the one before has let go.
    pub next: Option<Asked>,
    refresh: Option<Task<()>>,
    /// Until the window has stopped being moved.
    pub moved: Option<Task<()>>,
    /// Escape is Zen's for now.
    passes_escape: bool,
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
            discover: Discover::default(),
            library: Library::new(bridge.ours().library, habits(&bridge)),
            library_typed: 0,
            calendar: CalendarPage::default(),
            title: None,
            found: HashMap::new(),
            addons: vec![],
            email: None,
            aiostreams: None,
            account: AccountForm::default(),
            speed: Speed::new(started),
            zoom: zoom::of(&bridge),
            asks: Cell::default(),
            settings: Settings::new(&bridge, &folder),
            looking: Looking::default(),
            addon_page: Addons::default(),
            updates: Updates::new(&folder),
            sources: Sources::new(&folder, &bridge.whose()),
            trakt: Trakt::new(&bridge, &folder),
            who: Who::new(window, cx),
            profiles: Profiles::new(cx),
            later: Later::default(),
            caching: Cachings::default(),
            marks: RefCell::default(),
            watch: None,
            called: None,
            next: None,
            refresh: None,
            moved: None,
            passes_escape: false,
            _changes: Self::listen(changes, window, cx),
            bridge,
        };
        Self::follow_window(window, cx);
        Self::tell_of_crash(&folder, window, cx);
        this.read_profile();
        this.ask_at_start();
        this.begin_spotlight();
        this.go_on_caching(window, cx);
        this.rate_posters(cx);
        this.read_board();
        this.bridge.sync();
        this.watch_for_updates(window, cx);
        if update::take_over(&folder) {
            this.update_from_source(window, cx);
        }
        Self::listen_at(Door::open(Behind::App), window, cx);
        this.refresh_trakt(Duration::ZERO, cx);
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.trakt_may_be_old(cx);
            }
        })
        .detach();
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
        // Before anything is read or written for whoever it is by now.
        self.follow_account(window, cx);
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
            self.read_board();
        }
        if fields.contains(&Field::Ctx) {
            match self.page {
                Page::Library => self.read_library(),
                Page::Addons => self.read_addons(),
                Page::Settings => self.read_settings(),
                _ => {}
            }
        }
        if self.page == Page::Discover
            && (fields.contains(&Field::Discover) || fields.contains(&Field::Ctx))
        {
            self.read_discover();
        }
        if self.page == Page::Calendar
            && (fields.contains(&Field::Calendar) || fields.contains(&Field::Ctx))
        {
            self.read_calendar();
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
            Event::ProfileSwitched { .. } => self.is_them(window, cx),
            Event::AddonsPulledFromAPI { .. } => {
                self.refresh_soon(window, cx);
                self.addons_came(window, cx);
            }
            Event::AddonInstalled { id, .. } | Event::AddonUpgraded { id, .. } => {
                self.told_of_addon(&id, true, window, cx);
                self.refresh_soon(window, cx);
            }
            Event::AddonUninstalled { id, .. } => {
                self.told_of_addon(&id, false, window, cx);
                self.refresh_soon(window, cx);
            }
            Event::Error { error, source } => {
                let text = bridge::error_text(&error);
                tracing::warn!("core: {text}");
                if matches!(*source, Event::ProfileSwitched { .. }) {
                    self.isnt_them(text, window, cx);
                } else if std::mem::take(&mut self.account.signing_in) {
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

    pub fn read_profile(&mut self) {
        let (addons, email) = self
            .bridge
            .read(|model| (model.addons(), model.email().map(str::to_owned)));
        if addons != self.addons {
            self.forget_found();
            let account = addons
                .iter()
                .find_map(|addon| aiostreams::Account::from_manifest(&addon.link))
                .or_else(from_environment);
            if account.as_ref() != self.aiostreams.as_ref().map(|client| client.account()) {
                self.aiostreams = account.and_then(|account| aiostreams::Client::new(account).ok());
            }
        }
        (self.addons, self.email) = (addons, email);
        self.tell_trakt();
    }

    pub fn busy(&self) -> bool {
        self.who.is_going()
            || self.page == Page::Board && self.board.loading()
            || self.page == Page::Discover && self.discover.loading()
            || self.page == Page::Calendar && self.calendar.loading()
            || self.page == Page::Search && self.search.waiting() > 0
    }

    pub fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.who.is_locked() {
            return;
        }
        if page != Page::Settings {
            self.open_profiles(false);
        }
        if !page.has_a_way_back() {
            self.before.clear();
        } else if self.page != page && !(self.page.is_in_the_menu() && page.is_in_the_menu()) {
            self.before.push(match self.page {
                // Asked for from the page that was there before.
                Page::Who => Step::Page(Page::Board),
                Page::Search => Step::Search(self.search.typed().to_owned()),
                page => Step::Page(page),
            });
            let far = self.before.len().saturating_sub(STEPS);
            self.before.drain(..far);
        }
        if !page.is_in_the_menu() {
            self.looking.forget();
        }
        if page == Page::Search {
            self.search.focus.focus(window, cx);
        } else {
            // What was pressed has gone with its page, and the keys would go nowhere.
            self.focus.focus(window, cx);
        }
        self.show(page, cx);
        self.read_page();
        if page == Page::Account {
            self.check_aiostreams(cx);
        }
        cx.notify();
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        // What was searched for stays with the page that answers it.
        if !matches!(page, Page::Search | Page::Title) && !self.search.typed().is_empty() {
            self.fill_search("", cx);
        }
        self.page = page;
    }

    /// What's read only while it's looked at.
    pub fn read_page(&mut self) {
        match self.page {
            Page::Discover => self.read_discover(),
            Page::Library => self.read_library(),
            Page::Calendar => self.open_calendar(),
            Page::Settings => self.read_settings(),
            Page::Addons => self.read_addons(),
            Page::Updates => self.updates.find_source(),
            _ => {}
        }
    }

    /// Of where it was nothing is left.
    pub fn leave_steps(&mut self) {
        self.before.clear();
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Who {
            return self.back_from_who(window, cx);
        }
        if !self.has_a_way_back() || self.page == Page::Title && self.back_to_episodes(cx) {
            return;
        }
        if self.page.is_in_the_menu() && self.looking.forget() {
            cx.notify();
            return;
        }
        if self.page == Page::Title {
            self.title = None;
        }
        let page = match self.before.pop().unwrap_or(Step::Page(Page::Board)) {
            Step::Page(page) => page,
            Step::Search(text) => {
                if text != self.search.typed() {
                    self.fill_search(&text, cx);
                }
                Page::Search
            }
            Step::Title(title) => {
                self.open_again(*title, window, cx);
                Page::Title
            }
        };
        self.show(page, cx);
        self.read_page();
        self.focus.focus(window, cx);
        // To the poster it was opened from.
        match page {
            Page::Board => self.board.come_back(window, cx),
            Page::Discover => self.discover.grid.come_back(window, cx),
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
        if self.who.is_locked() {
            return;
        }
        let id = title.key().to_owned();
        self.bridge.open_title(&title.kind, &id);
        let film = title.kind == "movie";
        let played = self.bridge.played_of(title.key());
        let showing = habits(&self.bridge).releases;
        let left = self.left_of(&title);
        self.read_trakts_episodes(&title, cx);
        let halfway = left.as_ref().filter(|left| left.at > 0.0);
        let video = film
            .then_some(id)
            .or(from)
            .or_else(|| halfway.map(|left| left.video.clone()));
        let mut page = TitlePage::new(title, video.clone(), left, played, showing);
        page.play = Some(cx.focus_handle());
        if let Some(last) = self.title.replace(page)
            && self.page == Page::Title
        {
            self.before.push(Step::Title(Box::new(last)));
        }
        self.go(Page::Title, window, cx);
        if let Some(video) = video {
            self.find_streams(video, window, cx);
        }
        self.read_title(window, cx);
    }

    /// Asks once more for whatever of the title's page didn't come.
    pub fn title_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.title else {
            return;
        };
        if page.is_untold() {
            let title = &page.title;
            self.bridge.open_title_again(&title.kind, title.key());
        }
        let failed = matches!(page.streams, Streams::Failed(_));
        if let Some(video) = page.video().filter(|_| failed).cloned() {
            self.find_streams(video, window, cx);
        }
        cx.notify();
    }

    /// A title's page as it was left.
    fn open_again(&mut self, page: TitlePage, window: &mut Window, cx: &mut Context<Self>) {
        self.bridge.open_title(&page.title.kind, page.title.key());
        let video = page.video().cloned();
        self.title = Some(page);
        if let Some(video) = video {
            self.find_streams(video, window, cx);
        }
        self.read_title(window, cx);
    }

    /// Search and Discover have one only if a title's page led there.
    pub fn has_a_way_back(&self) -> bool {
        self.page.has_a_way_back()
            || self.page == Page::Who
            || matches!(self.page, Page::Search | Page::Discover) && !self.before.is_empty()
    }

    /// Goes to a place that something on a title's page leads to, with a way back to it.
    pub fn set_out(&mut self, to: Page, window: &mut Window, cx: &mut Context<Self>) {
        let mut before = std::mem::take(&mut self.before);
        before.push(match (self.page, self.title.take()) {
            (Page::Title, Some(title)) => Step::Title(Box::new(title)),
            (page, _) => Step::Page(page),
        });
        self.go(to, window, cx);
        // The keys are for the titles found, not for more typing.
        self.focus.focus(window, cx);
        self.before = before;
    }

    /// The room below what a page has, so that its end can be scrolled clear of the small player.
    pub fn foot(&self, window: &Window, cx: &gpui::App) -> gpui::Pixels {
        let covered = self
            .watch
            .as_ref()
            .map(|watch| watch.read(cx).covers(window));
        covered.unwrap_or_default() + px(MARGIN)
    }

    /// Something was watched to its end, and nothing plays after it: the title's page shows it as
    /// watched, with `video` as the one picked.
    fn back_to_title(
        &mut self,
        title: Title,
        video: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_here = |page: &TitlePage| page.title.key() == title.key();
        if self.page != Page::Title || !self.title.as_ref().is_some_and(is_here) {
            return self.open(title, Some(video), window, cx);
        }
        self.back_to_episodes(cx);
        if self.title.as_ref().and_then(TitlePage::video) != Some(&video) {
            self.choose(video, window, cx);
        }
        self.read_title(window, cx);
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
                        if watch.read(cx).is_outside() {
                            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                        }
                        this.focus.focus(window, cx);
                        // With how far it is by now.
                        this.refresh_trakt(SETTLES, cx);
                        this.read_board();
                        this.read_title(window, cx);
                    }
                    Happened::Grown => {}
                    Happened::Leads(lead) => this.follow(lead, window, cx),
                    Happened::Episode(video) => this.change_episode(video.clone(), window, cx),
                    Happened::Again => {
                        let asked = watch.read(cx).once_more();
                        this.watch_this(asked, window, cx);
                    }
                    Happened::Nearly(next) => this.look_ahead(next.clone(), window, cx),
                    Happened::Closed => {
                        this.refresh_trakt(SETTLES, cx);
                        this.may_rate(watch, window, cx);
                        let watch = watch.read(cx);
                        let shows = watch.shows().filter(|_| !watch.is_small());
                        let shows = shows.filter(|_| !watch.title().is_pasted());
                        let shows = shows.map(|video| (watch.title().clone(), video.to_owned()));
                        this.speed.played(watch.started_in());
                        // Closed from its corner, it leaves whoever is typing alone.
                        if !watch.is_small() {
                            this.focus.focus(window, cx);
                        }
                        this.watch = None;
                        this.updated_while_watching(window, cx);
                        this.tell_of_caching(window, cx);
                        if let Some((title, video)) = shows {
                            this.back_to_title(title, video, window, cx);
                        }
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
        self.note_active();
        tray::note(&self.bridge);
        if self.updates.goes_on() && tray::comes() {
            update::hand_over(self.settings.folder());
        }
        self.bridge.finish();
    }

    /// Saves where what's playing is, for when there may be no other chance.
    pub fn save_position(&mut self, cx: &mut gpui::App) {
        if let Some(watch) = &self.watch {
            watch.update(cx, |watch, _| watch.save());
        }
    }

    /// An open list or dialog is closed by Escape, and nothing else is. Zen does that with a key
    /// that nobody has taken, and only then says whether there was one: so it's asked first.
    fn escape(this: &WeakEntity<Self>, key: Keystroke, window: &mut Window, cx: &mut gpui::App) {
        let pass = |on: bool, cx: &mut gpui::App| {
            let _ = this.update(cx, |this, _| this.passes_escape = on);
        };
        pass(true, cx);
        let taken = window.dispatch_keystroke(key, cx);
        pass(false, cx);
        if !taken {
            let _ = this.update(cx, |this, cx| this.back(window, cx));
        }
    }

    /// The search box, over what was searched for before.
    fn start_searching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Search {
            self.go(Page::Search, window, cx);
        }
        self.search.focus.focus(window, cx);
    }

    /// Where an arrow leads that nothing on the page had a use for: from what's chosen to what's
    /// nearest that way, and from nothing to what the page is for.
    fn arrow(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        // Under a film there's nothing to go to, and neither from a dialog nor from the search box
        // to what's beside it.
        let typing = self.search.focus.is_focused(window);
        let covered = self.watch.as_ref().is_some_and(|w| !w.read(cx).is_small());
        if covered || self.asks.get() || typing && way != Way::Down {
            return;
        }
        let went = if self.focus.is_focused(window) || typing {
            way != Way::Up && self.enter(window, cx)
        } else {
            arrows::go(way, window, cx)
        };
        if went {
            cx.stop_propagation();
        }
    }

    /// To the first of the posters, the button that plays, or whatever is first.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let main = match self.page {
            Page::Discover if self.discover.grid.enter(window, cx) => return true,
            Page::Library if self.library.grid.enter(window, cx) => return true,
            Page::Search if self.search.grid.enter(window, cx) => return true,
            Page::Board => self.board.spotlight.main(),
            Page::Title => self.title.as_ref().and_then(|page| page.play.clone()),
            _ => None,
        };
        // It may not be there, or can't be pressed yet.
        if let Some(main) = main.filter(|main| main.is_rendered(window)) {
            main.focus(window, cx);
            return true;
        }
        arrows::enter(window, cx)
    }

    /// `open`, of a dialog: the page under it leaves the keys alone while it is.
    pub fn asks(&self, open: bool) -> bool {
        self.asks.set(self.asks.get() || open);
        open
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.who.is_locked() && key.key != "f11" {
            return;
        }
        match key.key.as_str() {
            "escape" if self.has_a_way_back() => {
                if self.passes_escape {
                    return;
                }
                let (this, key) = (cx.weak_entity(), key.clone());
                window.defer(cx, move |window, cx| Self::escape(&this, key, window, cx));
            }
            "left" if key.modifiers.alt => self.back(window, cx),
            "f" | "k" | "l" if key.modifiers.control => self.start_searching(window, cx),
            "=" | "+" if key.modifiers.control => self.zoom_by(1, cx),
            "-" if key.modifiers.control => self.zoom_by(-1, cx),
            "0" if key.modifiers.control => self.set_zoom(100, cx),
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
            "," if key.modifiers.control => self.open_settings(None, window, cx),
            "/" if key.modifiers.control => {
                self.open_settings(Some(Section::Keys), window, cx);
            }
            "f11" => window.toggle_fullscreen(),
            // Without Ctrl too, as in the official app, unless it's typed into something.
            key if !event.keystroke.modifiers.modified() && self.focus.is_focused(window) => {
                match key {
                    "0" => self.start_searching(window, cx),
                    "5" => self.go(Page::Addons, window, cx),
                    "6" => self.open_settings(None, window, cx),
                    "f" => window.toggle_fullscreen(),
                    "backspace" => self.back(window, cx),
                    other => match (place(other), Way::of(other)) {
                        (Some(page), _) => self.go(page, window, cx),
                        (_, Some(way)) => return self.arrow(way, window, cx),
                        _ => return,
                    },
                }
            }
            other if !key.modifiers.modified() => {
                if let Some(way) = Way::of(other) {
                    self.arrow(way, window, cx);
                }
                return;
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        zoomed(self.zoom, move |window, cx| {
            this.update(cx, |this, cx| this.whole(window, cx).into_any_element())
        })
    }
}

impl Root {
    fn whole(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        self.speed.drawn(&self.board);
        self.asks.set(false);
        tracing::trace!("drawing {:?}", self.page);
        // What had it may have gone, and the keys would go nowhere.
        if window.focused(cx).is_none() && self.watch.is_none() {
            self.focus.focus(window, cx);
        }
        let t = cx.theme().tokens;
        let here = |this: &mut Self| this.who.touched = chrono::Utc::now();
        let whole = words(div())
            .relative()
            .size_full()
            .on_mouse_move(cx.listener(move |this, _, _, _| here(this)))
            .capture_any_mouse_down(cx.listener(move |this, _, _, _| here(this)))
            .capture_key_down(cx.listener(move |this, _, _, _| here(this)))
            .text_color(t.foreground.color(1.0));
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
            Page::Discover => self.discover_page(window, cx),
            Page::Library => self.library_page(window, cx),
            Page::Calendar => self.calendar_page(window, cx),
            Page::Search => self.search_page(window, cx),
            Page::Title => self.title_page(window, cx),
            Page::Speed => self.speed_page(window, cx),
            Page::Updates => self.updates_page(window, cx),
            Page::Account => self.account_page(window, cx),
            Page::Addons => self.addons_page(window, cx),
            Page::Settings => self.settings_page(window, cx),
            Page::Who => self.who_page(window, cx),
        };
        let which = match (&self.page, &self.title) {
            (Page::Title, Some(title)) => format!("title {}", title.title.id),
            // One place: what's round its pages stays as one follows another.
            (page, _) if page.is_in_the_menu() => "place".to_owned(),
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
            .child(self.rating_dialog(window, cx))
            .child(self.about_dialog(window, cx))
            .child(self.pin_dialog(window, cx))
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
