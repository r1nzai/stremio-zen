//! The window: which page shows, and what the pages ask of it. A page has its own state and draws
//! itself; what's about more than one of them is done here.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use bridge::{Addon, Bridge, Change, Event, Field, Followed, Lead, Pasted, RowState, Title};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, IntoElement,
    KeyDownEvent, Keystroke, MouseButton, NavigationDirection, ParentElement, Render, SharedString,
    Styled, Task, WeakEntity, Window, div, prelude::*,
};
use zen::{ActiveTheme, Backdrop, PageTransition, Toast, Toaster, Tone};

use crate::{
    account::AccountPage,
    addons::AddonsPage,
    arrows::{self, Way},
    art::Art,
    board::BoardPage,
    calendar::CalendarPage,
    crashes,
    discover::DiscoverPage,
    door::{Behind, Door},
    frame::place,
    library::LibraryPage,
    look::words,
    mini::with_hole,
    place::{Places, Spot, sheet},
    remembered::{self, Place, change_habits, habits},
    search::SearchPage,
    settings::{OfBoard, SettingsPage, wear},
    shared::{Page, Section, Shared, Wants, drawn},
    speed::SpeedPage,
    streams::{Finder, Says},
    title::TitlePage,
    tray,
    update::{self, UpdatesPage},
    who::WhoPage,
    zoom::{self, zoomed},
};

/// How long core's news is gathered before the pages read it: less than two frames, and a burst
/// of a hundred changes becomes one.
const GATHER: Duration = Duration::from_millis(25);
/// How long after an addon's answer changed Board is read again.
const SETTLE: Duration = Duration::from_millis(500);

/// A window is moved and sized in many steps. The last one is enough.
const MOVED: Duration = Duration::from_millis(800);

/// Somewhere to go back to.
enum Step {
    Page(Page),
    /// What was searched for.
    Search(String),
    /// A title's page that another took the place of, as it was left.
    Title(Entity<TitlePage>),
}

/// From one title to who's in it and on to another: further back than this nobody goes.
const STEPS: usize = 20;

pub struct Root {
    pub shared: Shared,
    before: Vec<Step>,
    pub focus: FocusHandle,
    pub board: Entity<BoardPage>,
    pub discover: Entity<DiscoverPage>,
    pub library: Entity<LibraryPage>,
    pub calendar: Entity<CalendarPage>,
    pub search: Entity<SearchPage>,
    pub title: Option<Entity<TitlePage>>,
    pub speed: Entity<SpeedPage>,
    pub updates: Entity<UpdatesPage>,
    pub account: Entity<AccountPage>,
    pub addons: Entity<AddonsPage>,
    pub settings: Entity<SettingsPage>,
    pub who: Entity<WhoPage>,
    /// What's round those behind the account's menu.
    places: Entity<Places>,
    /// So many times as large as the system has it.
    zoom: f32,
    /// A link from another program, until somebody says who's watching.
    pub called: Option<String>,
    /// The episode that the player waits for a release of.
    pub awaits: Option<String>,
    refresh: Option<Task<()>>,
    /// Until the window has stopped being moved.
    moved: Option<Task<()>>,
    /// Escape is Zen's for now.
    passes_escape: bool,
    _changes: Task<()>,
}

impl Root {
    pub fn new(
        bridge: Bridge,
        changes: UnboundedReceiver<Change>,
        folder: &Path,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let art = cx.new(|_| Art::new(folder.join("art"), bridge.tokio()));
        cx.observe(&art, |_, _, cx| cx.notify()).detach();
        let shared = Shared::new(bridge, art, folder, cx);
        let mut this = Self::of(shared, started, window, cx);
        this._changes = Self::listen(changes, window, cx);
        cx.on_app_quit(|this, cx| {
            this.finish(cx);
            async {}
        })
        .detach();
        // Closing the window comes first, and takes this with it: nothing is left to hear the
        // app quit then.
        cx.on_release(Self::finish).detach();
        Self::follow_window(window, cx);
        crashes::tell(folder, window, cx);
        this.read_profile(cx);
        if this.who.update(cx, |who, _| who.ask_at_start()) {
            this.shared.now.set_page(Page::Who);
        }
        this.begin_spotlight();
        let finder = &this.shared.finder;
        finder.update(cx, |finder, cx| finder.go_on_caching(cx));
        let sources = this.settings.read(cx).sources.clone();
        sources.update(cx, |sources, cx| sources.rate_posters(cx));
        this.read_board(cx);
        this.shared.bridge.sync();
        this.updates.update(cx, |updates, cx| {
            updates.watch_for_updates(window, cx);
            if update::take_over(folder) {
                updates.update_from_source(window, cx);
            }
        });
        Self::listen_at(Door::open(Behind::App), window, cx);
        this.refresh_trakt(Duration::ZERO, cx);
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.shared
                    .trakt
                    .update(cx, |trakt, cx| trakt.may_be_old(cx));
            }
        })
        .detach();
        this
    }

    /// All the pages, before anything has been read or asked.
    pub fn of(
        shared: Shared,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let this = Self {
            before: vec![],
            focus,
            board: heard(cx.new(|_| BoardPage::new(&shared)), window, cx),
            discover: heard(cx.new(|_| DiscoverPage::new(&shared)), window, cx),
            library: heard(cx.new(|_| LibraryPage::new(&shared)), window, cx),
            calendar: heard(cx.new(|_| CalendarPage::new(&shared)), window, cx),
            search: heard(cx.new(|cx| SearchPage::new(&shared, cx)), window, cx),
            title: None,
            speed: heard(cx.new(|_| SpeedPage::new(&shared, started)), window, cx),
            updates: heard(cx.new(|_| UpdatesPage::new(&shared)), window, cx),
            account: heard(cx.new(|_| AccountPage::new(&shared)), window, cx),
            addons: heard(cx.new(|_| AddonsPage::new(&shared)), window, cx),
            settings: heard(cx.new(|cx| SettingsPage::new(&shared, cx)), window, cx),
            who: heard(cx.new(|cx| WhoPage::new(&shared, window, cx)), window, cx),
            places: heard(cx.new(|_| Places::new(&shared.now)), window, cx),
            zoom: zoom::of(&shared.bridge),
            called: None,
            awaits: None,
            refresh: None,
            moved: None,
            passes_escape: false,
            _changes: Task::ready(()),
            shared,
        };
        heard(this.shared.titles.clone(), window, cx);
        heard(this.shared.trakt.clone(), window, cx);
        heard(this.shared.finder.clone(), window, cx);
        let settings = this.settings.read(cx);
        let (profiles, sources) = (settings.profiles.clone(), settings.sources.clone());
        heard(profiles, window, cx);
        heard(sources.clone(), window, cx);
        cx.subscribe_in(&this.shared.finder, window, Self::hear_finder)
            .detach();
        this
    }

    /// Remembers where the window is, whenever it has been moved.
    fn follow_window(window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_bounds(window, |this, window, cx| {
            this.moved = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(MOVED).await;
                let _ = this.update_in(cx, |this, window, _| {
                    let place = Place::of(window);
                    remembered::change(&this.shared.bridge, |looks| looks.window = Some(place));
                });
            }));
        })
        .detach();
    }

    /// Core has it off for everyone. Here it's there until it's turned off.
    fn begin_spotlight(&self) {
        let bridge = &self.shared.bridge;
        if !habits(bridge).knows_spotlight {
            change_habits(bridge, |habits| habits.knows_spotlight = true);
            bridge.show_spotlight(true);
        }
    }

    pub fn page(&self) -> Page {
        self.shared.now.page()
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
        let has = |field: Field| fields.contains(&field);
        if has(Field::Player)
            && let Some(watch) = self.shared.now.watch()
        {
            watch.update(cx, |watch, cx| watch.read(cx));
        }
        // How far what's playing is, every few seconds. Nothing on a page moves with it.
        if !events && fields.iter().all(|field| *field == Field::Player) {
            return;
        }
        self.shared.bridge.note_finished();
        self.shared.titles.read(cx).forget_marks();
        if has(Field::Ctx) {
            self.read_profile(cx);
        }
        if has(Field::Board) || has(Field::ContinueWatching) {
            self.read_board(cx);
        }
        let reads = match self.page() {
            Page::Library | Page::Addons | Page::Settings => has(Field::Ctx),
            Page::Discover => has(Field::Discover) || has(Field::Ctx),
            Page::Calendar => has(Field::Calendar) || has(Field::Ctx),
            _ => false,
        };
        match self.page() {
            // It's asked for as it's opened, and only read here.
            Page::Calendar if reads => self.calendar.update(cx, |page, _| page.read()),
            _ if reads => self.read_page(cx),
            _ => {}
        }
        if has(Field::Search) {
            self.search.update(cx, |search, _| search.read());
        }
        if has(Field::MetaDetails) {
            self.read_title(window, cx);
        }
        cx.notify();
    }

    fn hear_event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::UserAuthenticated { .. } => {
                self.account.update(cx, |page, _| page.account.is_in());
                self.shared.bridge.sync();
                Toast::new("Signed in")
                    .description("Your addons and library are on their way.")
                    .show(window, cx);
                if self.page() == Page::Account {
                    self.go(Page::Board, window, cx);
                }
            }
            Event::ProfileSwitched { .. } => self.who.update(cx, |who, cx| who.is_them(cx)),
            Event::AddonsPulledFromAPI { .. } => {
                self.refresh_soon(window, cx);
                self.who.update(cx, |who, cx| who.addons_came(cx));
            }
            Event::AddonInstalled { id, .. } | Event::AddonUpgraded { id, .. } => {
                self.told_of_addon(&id, true, window, cx);
            }
            Event::AddonUninstalled { id, .. } => self.told_of_addon(&id, false, window, cx),
            Event::Error { error, source } => {
                let text = bridge::error_text(&error);
                tracing::warn!("core: {text}");
                if matches!(*source, Event::ProfileSwitched { .. }) {
                    self.who
                        .update(cx, |who, cx| who.isnt_them(text, window, cx));
                } else if !self
                    .account
                    .update(cx, |page, _| page.account.takes_trouble(&text))
                {
                    Toast::new("Something didn't work")
                        .description(text)
                        .tone(Tone::Negative)
                        .show(window, cx);
                }
            }
            _ => {}
        }
    }

    fn told_of_addon(&mut self, id: &str, came: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.addons
            .update(cx, |page, cx| page.told(id, came, window, cx));
        self.refresh_soon(window, cx);
    }

    /// Does what a page wants.
    fn does(&mut self, wants: &Wants, window: &mut Window, cx: &mut Context<Self>) {
        match wants {
            Wants::Go(page) => self.go(*page, window, cx),
            Wants::Settings(section) => self.open_settings(Some(*section), window, cx),
            Wants::Open(title, from) => self.open(title.clone(), from.clone(), window, cx),
            Wants::Play(title, from) => {
                self.open(title.clone(), from.clone(), window, cx);
                if let Some(page) = &self.title {
                    page.update(cx, |page, cx| page.play(None, window, cx));
                }
            }
            Wants::Instead(title) => {
                self.title = None;
                // They may have gone on to something else by now.
                if self.page() == Page::Title {
                    self.open(title.clone(), None, window, cx);
                }
            }
            Wants::Follow(lead) => self.follow(lead.clone(), window, cx),
            Wants::LookAt(place) => {
                self.discover
                    .update(cx, |page, cx| page.look_at(place.clone(), cx));
                self.go(Page::Discover, window, cx);
            }
            Wants::Watch(asked) => self.watch_this((**asked).clone(), window, cx),
            Wants::Read => self.read_titles(window, cx),
            Wants::Search => {
                if self.page() != Page::Search {
                    self.go(Page::Search, window, cx);
                }
            }
            Wants::Pasted(link) => self.go_to_pasted(link.clone(), window, cx),
            Wants::Keys => self.focus.focus(window, cx),
            Wants::Zoom(percent) => self.set_zoom(*percent, cx),
            Wants::AskWho => self.ask_who(true, window, cx),
            Wants::Arrived { other } => {
                if *other {
                    self.go(Page::Board, window, cx);
                } else {
                    self.back_from_who(window, cx);
                }
                self.open_waiting_link(window, cx);
            }
        }
        cx.notify();
    }

    fn hear_finder(
        &mut self,
        _: &Entity<Finder>,
        says: &Says,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match says {
            Says::Found(video, streams) => {
                self.found_episode(video, streams.clone(), window, cx);
            }
            Says::Cached(..) => {}
            Says::Took(took) => self.speed.update(cx, |page, _| page.speed.searched(*took)),
            Says::News => self.tell_of_caching(window, cx),
        }
        cx.notify();
    }

    /// Reads Board again once the news has settled.
    fn refresh_soon(&mut self, window: &Window, cx: &Context<Self>) {
        self.refresh = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                this.refresh = None;
                let wanted = this.board.read(cx).board.wanted();
                this.shared.bridge.reload_board(wanted);
            });
        }));
    }

    fn read_profile(&mut self, cx: &mut Context<Self>) {
        let (addons, email) = self
            .shared
            .bridge
            .read(|model| (model.addons(), model.email().map(str::to_owned)));
        let now = self.shared.now.clone();
        if addons != now.account().addons {
            let finder = &self.shared.finder;
            finder.update(cx, |finder, _| finder.forget_found());
            let account = aiostreams_of(&addons);
            let had = now.aiostreams();
            if account.as_ref() != had.as_ref().map(|client| client.account()) {
                let client = account.and_then(|account| aiostreams::Client::new(account).ok());
                now.change_account(|account| account.aiostreams = client);
            }
        }
        now.change_account(|account| (account.addons, account.email) = (addons, email));
        self.shared.trakt.update(cx, |trakt, _| trakt.tell());
    }

    fn read_board(&mut self, cx: &mut Context<Self>) {
        self.shared.titles.read(cx).forget_marks();
        self.board.update(cx, |page, cx| page.read(cx));
        let board = &self.board.read(cx).board;
        let many = board.rows.iter().find_map(|row| match &row.state {
            RowState::Ready(titles) if titles.len() > 3 => Some(titles),
            _ => None,
        });
        let some = many.into_iter().flatten().take(6);
        let of_board = OfBoard {
            posters: some.map(|title| title.poster.clone()).collect(),
            no_pictures: board.spotlight.has_none(),
        };
        self.settings.update(cx, |page, _| page.of_board = of_board);
    }

    fn read_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(page) = &self.title {
            page.update(cx, |page, cx| page.read(window, cx));
        }
    }

    /// Board and the title's page, wherever they are, and Library while it shows.
    pub fn read_titles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_board(cx);
        if self.page() == Page::Library {
            self.read_page(cx);
        }
        self.read_title(window, cx);
    }

    pub fn refresh_trakt(&self, rest: Duration, cx: &mut Context<Self>) {
        self.shared
            .trakt
            .update(cx, |trakt, cx| trakt.refresh(rest, cx));
    }

    pub fn busy(&self, cx: &App) -> bool {
        let page = match self.page() {
            Page::Board => self.board.read(cx).board.loading(),
            Page::Discover => self.discover.read(cx).discover.loading(),
            Page::Calendar => self.calendar.read(cx).loading(),
            Page::Search => self.search.read(cx).search.waiting() > 0,
            _ => false,
        };
        page || self.who.read(cx).is_going()
    }

    pub fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.who.read(cx).is_locked() {
            return;
        }
        let was = self.page();
        if page != Page::Settings {
            self.settings.update(cx, |settings, cx| settings.leave(cx));
        }
        if !page.has_a_way_back() {
            self.before.clear();
        } else if was != page && !(was.is_in_the_menu() && page.is_in_the_menu()) {
            self.before.push(match was {
                // Asked for from the page that was there before.
                Page::Who => Step::Page(Page::Board),
                Page::Search => Step::Search(self.search.read(cx).search.typed().to_owned()),
                page => Step::Page(page),
            });
            let far = self.before.len().saturating_sub(STEPS);
            self.before.drain(..far);
        }
        if !page.is_in_the_menu() {
            self.places.update(cx, |places, _| places.forget());
        }
        if page == Page::Search {
            self.search_box(cx).focus(window, cx);
        } else {
            // What was pressed has gone with its page, and the keys would go nowhere.
            self.focus.focus(window, cx);
        }
        self.show(page, cx);
        self.read_page(cx);
        if page == Page::Account {
            self.account
                .update(cx, |page, cx| page.check_aiostreams(cx));
        }
        cx.notify();
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        // What was searched for stays with the page that answers it.
        if !matches!(page, Page::Search | Page::Title) {
            self.search.update(cx, |search, cx| {
                if !search.search.typed().is_empty() {
                    search.fill("", cx);
                }
            });
        }
        self.shared.now.set_page(page);
    }

    /// What's read only while it's looked at.
    fn read_page(&mut self, cx: &mut Context<Self>) {
        match self.page() {
            Page::Discover => self.discover.update(cx, |page, _| page.read()),
            Page::Library => self.library.update(cx, |page, cx| page.read(cx)),
            Page::Settings => self.settings.update(cx, |page, _| page.read()),
            Page::Addons => self.addons.update(cx, |page, _| page.read()),
            Page::Updates => self
                .updates
                .update(cx, |page, _| page.updates.find_source()),
            Page::Calendar => self.calendar.update(cx, |page, _| page.open()),
            _ => {}
        }
    }

    pub fn open_settings(
        &mut self,
        section: Option<Section>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(section) = section {
            self.settings
                .update(cx, |settings, cx| settings.show(section, window, cx));
        }
        self.go(Page::Settings, window, cx);
    }

    /// The addon at `link`, to be installed or not.
    pub fn offer_addon(&mut self, link: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go(Page::Addons, window, cx);
        self.addons
            .update(cx, |addons, cx| addons.look_at(link, window, cx));
    }

    /// Goes where a pasted link leads.
    fn go_to_pasted(&mut self, link: Pasted, window: &mut Window, cx: &mut Context<Self>) {
        match link {
            Pasted::Imdb(id) => {
                let title = Title::unknown("movie".into(), id);
                self.open_title(title, None, true, window, cx);
            }
            Pasted::Lead(lead) => self.follow(lead, window, cx),
            Pasted::Addon(link) => self.offer_addon(link.to_string(), window, cx),
            Pasted::Video(link) => self.play_link(link, window, cx),
        }
    }

    /// Where a name on a title's page or beside a film leads.
    pub fn follow(&mut self, lead: Lead, window: &mut Window, cx: &mut Context<Self>) {
        match lead {
            Lead::Search(text) => {
                self.set_out(Page::Search, window, cx);
                self.search.update(cx, |search, cx| search.fill(&text, cx));
            }
            Lead::Catalog(place) => {
                self.set_out(Page::Discover, window, cx);
                self.discover.update(cx, |page, cx| page.look_at(place, cx));
            }
            Lead::Title(kind, id) => {
                self.open(Title::unknown(kind, id), None, window, cx);
            }
            Lead::Web(url) => cx.open_url(url.as_str()),
        }
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.page();
        if was == Page::Who {
            return self.back_from_who(window, cx);
        }
        let title = self.title.clone().filter(|_| was == Page::Title);
        let to_episodes =
            title.is_some_and(|page| page.update(cx, |page, cx| page.back_to_episodes(cx)));
        if !self.has_a_way_back() || to_episodes {
            return;
        }
        if was.is_in_the_menu() && self.places.update(cx, |places, _| places.forget()) {
            cx.notify();
            return;
        }
        if was == Page::Title {
            self.title = None;
        }
        let page = match self.before.pop().unwrap_or(Step::Page(Page::Board)) {
            Step::Page(page) => page,
            Step::Search(text) => {
                self.search.update(cx, |search, cx| {
                    if text != search.search.typed() {
                        search.fill(&text, cx);
                    }
                });
                Page::Search
            }
            Step::Title(page) => {
                page.update(cx, |page, cx| page.come_back(window, cx));
                self.title = Some(page);
                Page::Title
            }
        };
        self.show(page, cx);
        self.read_page(cx);
        self.focus.focus(window, cx);
        // To the poster it was opened from.
        match page {
            Page::Board => self
                .board
                .update(cx, |page, cx| page.board.come_back(window, cx)),
            _ => {
                if let Some(grid) = self.grid(cx) {
                    grid.come_back(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// The page that asks who's watching. Without an answer it stays, if it's `locked`.
    fn ask_who(&mut self, locked: bool, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.page();
        self.who.update(cx, |who, _| who.ask(locked, was));
        self.shared.now.set_page(Page::Who);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Back to where it was before it was asked.
    pub fn back_from_who(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let behind = self.who.read(cx).behind();
        let Some(behind) = behind.filter(|_| self.page() == Page::Who) else {
            return;
        };
        self.shared.now.set_page(behind);
        self.read_page(cx);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Reads all of it again if somebody else is signed in than a moment ago.
    fn follow_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shared = self.shared.clone();
        let bridge = &shared.bridge;
        let followed = bridge.follow_account();
        if followed == Followed::Same {
            return;
        }
        if followed == Followed::First {
            change_habits(bridge, |habits| habits.knows_spotlight = false);
        }
        if followed == Followed::New {
            // A new one begins with what the app looks like now, as with core's own settings.
            let now = self.settings.read(cx).settings.habits().clone();
            change_habits(bridge, |habits| {
                (habits.posters, habits.colour) = (now.posters, now.colour);
                habits.lines = now.lines;
            });
        }
        shared.now.begin_again();
        self.begin_spotlight();
        shared.trakt.update(cx, |trakt, _| trakt.begin_again());
        self.library.update(cx, |page, _| page.begin_again());
        self.discover.update(cx, |page, _| page.begin_again());
        self.calendar.update(cx, |page, _| page.begin_again());
        self.addons.update(cx, |page, _| page.begin_again());
        self.account
            .update(cx, |page, _| page.account.begin_again());
        self.search.update(cx, |search, cx| search.fill("", cx));
        // Of where it was nothing is left.
        (self.title, self.awaits) = (None, None);
        self.before.clear();
        shared.titles.read(cx).forget_marks();
        self.board.update(cx, |page, _| page.begin_again());
        shared
            .finder
            .update(cx, |finder, cx| finder.begin_again(cx));
        let sources = self.settings.update(cx, |page, cx| {
            page.read();
            wear(page.settings.habits(), cx);
            page.sources.clone()
        });
        sources.update(cx, |sources, cx| sources.begin_again(cx));
        self.zoom = zoom::of(bridge);
        self.read_profile(cx);
        self.refresh_trakt(Duration::ZERO, cx);
        self.who.update(cx, |who, _| who.is_another());
        if !shared.now.is_signed_in() && self.page() == Page::Who {
            self.go(Page::Account, window, cx);
        }
        if !matches!(self.page(), Page::Who) && !self.page().is_in_the_menu() {
            self.go(Page::Board, window, cx);
        }
    }

    /// Opens a title's page, on the episode `from` or where it was left.
    pub fn open(
        &mut self,
        title: Title,
        from: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_title(title, from, false, window, cx);
    }

    /// `guessed` if only its id is known, and it may be a series.
    fn open_title(
        &mut self,
        title: Title,
        from: Option<String>,
        guessed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.who.read(cx).is_locked() {
            return;
        }
        let shared = self.shared.clone();
        let page = cx.new(|cx| TitlePage::new(&shared, title, from, guessed, window, cx));
        if let Some(last) = self.title.replace(heard(page, window, cx))
            && self.page() == Page::Title
        {
            last.update(cx, |page, _| page.leave());
            self.before.push(Step::Title(last));
        }
        self.go(Page::Title, window, cx);
    }

    /// Search and Discover have one only if a title's page led there.
    pub fn has_a_way_back(&self) -> bool {
        let page = self.page();
        page.has_a_way_back()
            || page == Page::Who
            || matches!(page, Page::Search | Page::Discover) && !self.before.is_empty()
    }

    /// Goes to a place that something on a title's page leads to, with a way back to it.
    fn set_out(&mut self, to: Page, window: &mut Window, cx: &mut Context<Self>) {
        let mut before = std::mem::take(&mut self.before);
        before.push(match (self.page(), self.title.take()) {
            (Page::Title, Some(title)) => {
                title.update(cx, |page, _| page.leave());
                Step::Title(title)
            }
            (page, _) => Step::Page(page),
        });
        self.go(to, window, cx);
        // The keys are for the titles found, not for more typing.
        self.focus.focus(window, cx);
        self.before = before;
    }

    /// Something was watched to its end, and nothing plays after it: the title's page shows it as
    /// watched, with `video` as the one picked.
    pub fn back_to_title(
        &mut self,
        title: Title,
        video: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_here = |page: &&Entity<TitlePage>| page.read(cx).title().key() == title.key();
        let here = self.title.as_ref().filter(is_here).cloned();
        let Some(page) = here.filter(|_| self.page() == Page::Title) else {
            return self.open(title, Some(video), window, cx);
        };
        page.update(cx, |page, cx| {
            page.back_to_episodes(cx);
            if page.page.video() != Some(&video) {
                page.choose(video, window, cx);
            }
            page.read(window, cx);
        });
    }

    /// Says what's new of what's being cached, unless a film is on.
    pub fn tell_of_caching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.title.as_ref().filter(|_| self.page() == Page::Title);
        let here = title.and_then(|page| page.read(cx).page.video().cloned());
        self.shared
            .finder
            .update(cx, |finder, cx| finder.tell(here.as_deref(), window, cx));
    }

    fn set_zoom(&mut self, percent: u8, cx: &mut Context<Self>) {
        self.zoom = f32::from(percent) / 100.0;
        self.shared.bridge.set_zoom(percent);
        cx.notify();
    }

    fn zoom_by(&mut self, steps: isize, cx: &mut Context<Self>) {
        self.set_zoom(zoom::step(self.zoom, steps), cx);
    }

    /// The last chance to write down what's still to be.
    fn finish(&mut self, cx: &mut App) {
        if let Some(watch) = self.shared.now.watch() {
            watch.update(cx, |watch, _| watch.save());
        }
        let titles = &self.shared.titles;
        titles.update(cx, |titles, cx| titles.change_all_now(cx));
        self.who.read(cx).note_active();
        tray::note(&self.shared.bridge);
        if self.updates.read(cx).updates.goes_on() && tray::comes() {
            update::hand_over(self.shared.now.folder());
        }
        self.shared.bridge.finish();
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

    fn search_box(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).search.focus.clone()
    }

    /// Of the page that shows, if it's one of posters.
    fn grid(&self, cx: &App) -> Option<crate::grid::Grid> {
        Some(match self.page() {
            Page::Discover => self.discover.read(cx).discover.grid.clone(),
            Page::Library => self.library.read(cx).library.grid.clone(),
            Page::Search => self.search.read(cx).search.grid.clone(),
            _ => return None,
        })
    }

    /// The search box, over what was searched for before.
    fn start_searching(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page() != Page::Search {
            self.go(Page::Search, window, cx);
        }
        self.search_box(cx).focus(window, cx);
    }

    /// Where an arrow leads that nothing on the page had a use for: from what's chosen to what's
    /// nearest that way, and from nothing to what the page is for.
    fn arrow(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        // Under a film there's nothing to go to, and neither from a dialog nor from the search box
        // to what's beside it.
        let typing = self.search_box(cx).is_focused(window);
        let watch = self.shared.now.watch();
        let covered = watch.is_some_and(|watch| !watch.read(cx).is_small());
        if covered || self.shared.now.is_asking() || typing && way != Way::Down {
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
        if self.grid(cx).is_some_and(|grid| grid.enter(window, cx)) {
            return true;
        }
        let main = match self.page() {
            Page::Board => self.board.read(cx).board.spotlight.main(),
            Page::Title => {
                let page = self.title.as_ref();
                page.and_then(|page| page.read(cx).page.play.clone())
            }
            _ => None,
        };
        // It may not be there, or can't be pressed yet.
        if let Some(main) = main.filter(|main| main.is_rendered(window)) {
            main.focus(window, cx);
            return true;
        }
        arrows::enter(window, cx)
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.who.read(cx).is_locked() && key.key != "f11" {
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
                let Some(watch) = self.shared.now.watch() else {
                    return;
                };
                watch.update(cx, |watch, cx| match key.key.as_str() {
                    "space" => watch.pause(cx),
                    _ => watch.grow(window, cx),
                });
            }
            digit if key.modifiers.control && place(digit).is_some() => {
                self.focus.focus(window, cx);
                self.go(place(digit).unwrap_or(self.page()), window, cx);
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

/// `entity`, whose wishes are done from now on.
pub fn heard<E: EventEmitter<Wants>>(
    entity: Entity<E>,
    window: &Window,
    cx: &mut Context<Root>,
) -> Entity<E> {
    cx.subscribe_in(&entity, window, |this, _, wants: &Wants, window, cx| {
        this.does(wants, window, cx);
    })
    .detach();
    entity
}

/// The account of the AIOStreams that's among them.
fn aiostreams_of(addons: &[Addon]) -> Option<aiostreams::Account> {
    let mut links = addons.iter().map(|addon| &addon.link);
    links
        .find_map(aiostreams::Account::from_manifest)
        .or_else(from_environment)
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
        let (page, watch) = (self.page(), self.shared.now.watch());
        let covered = watch.as_ref().map(|watch| watch.read(cx).covers(window));
        self.shared.now.draw(covered.unwrap_or_default());
        self.speed.update(cx, |speed, cx| {
            speed.speed.drawn(&self.board.read(cx).board);
        });
        tracing::trace!("drawing {page:?}");
        // What had it may have gone, and the keys would go nowhere.
        let on_a_page = watch.as_ref().is_none_or(|watch| watch.read(cx).is_small());
        if window.focused(cx).is_none() && on_a_page {
            self.focus.focus(window, cx);
        }
        let t = cx.theme().tokens;
        let here = |this: &mut Self| this.shared.now.touch();
        let whole = words(div())
            .relative()
            .size_full()
            .on_mouse_move(cx.listener(move |this, _, _, _| here(this)))
            .capture_any_mouse_down(cx.listener(move |this, _, _, _| here(this)))
            .capture_key_down(cx.listener(move |this, _, _, _| here(this)))
            .text_color(t.foreground.color(1.0));
        if let Some(watch) = &watch
            && !watch.read(cx).is_small()
        {
            return whole.child(watch.clone()).child(Toaster::new());
        }
        let hole = watch.as_ref().and_then(|watch| watch.read(cx).hole(window));
        let which = match (page, &self.title) {
            (Page::Title, Some(title)) => format!("title {}", title.read(cx).title().id),
            // One place: what's round its pages stays as one follows another.
            (page, _) if page.is_in_the_menu() => "place".to_owned(),
            (page, _) => format!("{page:?}"),
        };
        let page = self.draw_page(page, window, cx);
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
            .child(self.shared.trakt.update(cx, |trakt, cx| {
                trakt.rating_dialog(window, cx).into_any_element()
            }))
            .children(self.title.as_ref().map(|page| {
                page.update(cx, |page, cx| {
                    page.about_dialog(window, cx).into_any_element()
                })
            }))
            .child(self.who.update(cx, |who, cx| who.pin_dialog(window, cx)))
            .into_any_element();
        let whole = whole
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.back(window, cx)),
            );
        match (hole, &watch) {
            (Some(hole), Some(watch)) => whole
                .child(with_hole(pages, hole))
                .child(watch.clone())
                // Clear of it, wherever it is.
                .child(Toaster::new().bottom(f32::from(hole.size.height) + 24.0)),
            _ => whole.child(pages).child(Toaster::new()),
        }
    }

    fn draw_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (spot, sheet) = match page {
            Page::Board => return drawn(&self.board, window, cx),
            Page::Discover => return drawn(&self.discover, window, cx),
            Page::Library => return drawn(&self.library, window, cx),
            Page::Calendar => return drawn(&self.calendar, window, cx),
            Page::Search => return drawn(&self.search, window, cx),
            Page::Who => return drawn(&self.who, window, cx),
            Page::Title => {
                return match &self.title {
                    Some(page) => drawn(page, window, cx),
                    None => div().into_any_element(),
                };
            }
            Page::Speed => (Spot::Speed, sheet(&self.speed, window, cx)),
            Page::Updates => (Spot::Updates, sheet(&self.updates, window, cx)),
            Page::Account => (Spot::Account, sheet(&self.account, window, cx)),
            Page::Addons => (Spot::Addons, sheet(&self.addons, window, cx)),
            Page::Settings => {
                let section = self.settings.read(cx).section();
                (Spot::Settings(section), sheet(&self.settings, window, cx))
            }
        };
        let news = self.updates.read(cx).updates.waiting();
        self.places.update(cx, |places, cx| {
            places.news = news;
            places.draw(spot, sheet, window, cx)
        })
    }
}
