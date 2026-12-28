//! How things stand outside of a page, and what a page can ask of the window. `root.rs` changes the
//! one and does the other.

use std::{
    cell::{Cell, Ref, RefCell},
    path::{Path, PathBuf},
};

use bridge::{Addon, Lead, Pasted, Place, Title};
use chrono::{DateTime, Utc};
use gpui::{Entity, Pixels};

use crate::{
    look::MARGIN,
    watch::{Asked, Watch},
};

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

/// Of Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Playback,
    Subtitles,
    Look,
    Rows,
    Sources,
    Trakt,
    Profiles,
    Keys,
    ThisPc,
    About,
}

/// What a page can't do by itself, because it's about another page or the whole window.
#[derive(Clone)]
pub enum Wants {
    Go(Page),
    Settings(Section),
    /// A title's page, on this episode or where it was left.
    Open(Title, Option<String>),
    /// The same, and it plays as soon as there's something to play.
    Play(Title, Option<String>),
    /// What was opened by its id alone is this. It takes that page's place.
    Instead(Title),
    /// Where a name on a page leads.
    Follow(Lead),
    /// A catalog, in Discover.
    LookAt(Place),
    /// The player, on this release.
    Watch(Box<Asked>),
    /// What Board and the title's page are drawn from has changed.
    Read,
    /// Something was typed into the search box, and its page answers it.
    Search,
    /// Where a link leads that was pasted into it.
    Pasted(Pasted),
    /// The keys were for something that has gone from the page.
    Keys,
    /// The whole app this large, in percent.
    Zoom(u8),
    /// Nobody has been there for a while: it's asked who's watching.
    AskWho,
    /// Whoever is there has said so, and it's somebody `other` than before.
    Arrived {
        other: bool,
    },
}

/// Tells whoever is here from whoever was before them. An answer that comes for somebody who has
/// left isn't for the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Since(usize);

/// How things stand outside of a page. Only the window changes it, and draws everything again.
pub struct Now {
    /// Where everything this app keeps is.
    folder: PathBuf,
    since: Cell<Since>,
    page: Cell<Page>,
    /// So much of the window's foot is under the small player.
    covered: Cell<Pixels>,
    /// Whether a dialog is open, of those drawn so far.
    asks: Cell<bool>,
    account: RefCell<Account>,
    watch: RefCell<Option<Entity<Watch>>>,
    /// To play as soon as the one before has let go.
    next: RefCell<Option<Asked>>,
    /// When somebody was last here.
    touched: Cell<DateTime<Utc>>,
}

/// The account's, as far as pages show it.
#[derive(Default)]
pub struct Account {
    pub addons: Vec<Addon>,
    pub email: Option<String>,
    /// From the installed AIOStreams addon.
    pub aiostreams: Option<aiostreams::Client>,
}

impl Now {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            since: Cell::default(),
            page: Cell::new(Page::Board),
            covered: Cell::default(),
            asks: Cell::default(),
            account: RefCell::default(),
            watch: RefCell::default(),
            next: RefCell::default(),
            touched: Cell::new(Utc::now()),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn since(&self) -> Since {
        self.since.get()
    }

    /// Somebody else is here.
    pub fn begin_again(&self) {
        self.since.set(Since(self.since.get().0 + 1));
    }

    /// The one that shows, or waits behind the player.
    pub fn page(&self) -> Page {
        self.page.get()
    }

    pub fn set_page(&self, page: Page) {
        self.page.set(page);
    }

    pub fn touched(&self) -> DateTime<Utc> {
        self.touched.get()
    }

    pub fn touch(&self) {
        self.touched.set(Utc::now());
    }

    /// The room below what a page has, so that its end can be scrolled clear of the small player.
    pub fn foot(&self) -> Pixels {
        self.covered.get() + gpui::px(MARGIN)
    }

    /// The window is drawn from the start: `covered` is what the small player lies over, and no
    /// dialog has been drawn yet.
    pub fn draw(&self, covered: Pixels) {
        self.covered.set(covered);
        self.asks.set(false);
    }

    /// `open`, of a dialog: the page under it leaves the keys alone while it is.
    pub fn asks(&self, open: bool) -> bool {
        self.asks.set(self.asks.get() || open);
        open
    }

    pub fn is_asking(&self) -> bool {
        self.asks.get()
    }

    pub fn account(&self) -> Ref<'_, Account> {
        self.account.borrow()
    }

    pub fn change_account(&self, change: impl FnOnce(&mut Account)) {
        change(&mut self.account.borrow_mut());
    }

    pub fn aiostreams(&self) -> Option<aiostreams::Client> {
        self.account.borrow().aiostreams.clone()
    }

    pub fn is_signed_in(&self) -> bool {
        self.account.borrow().email.is_some()
    }

    /// The player, large or in its corner.
    pub fn watch(&self) -> Option<Entity<Watch>> {
        self.watch.borrow().clone()
    }

    pub fn set_watch(&self, watch: Option<Entity<Watch>>) {
        *self.watch.borrow_mut() = watch;
    }

    pub fn play_next(&self, asked: Asked) {
        *self.next.borrow_mut() = Some(asked);
    }

    pub fn take_next(&self) -> Option<Asked> {
        self.next.borrow_mut().take()
    }
}
