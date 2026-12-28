//! The pages behind the account menu: account, addons, settings, updates and speed. They're one
//! place, laid out in one way: where to go at the left, and beside it a heading, one line on what
//! the page is for, and cards in as many columns as there's room for. See `specs/design.md`.

mod finding;

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FontWeight, IntoElement, ScrollHandle,
    SharedString, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Card, CardHeader, CardTitle, Icon, IconName, Input, PageHeader, PageTransition,
    Pill, Pills, ScrollArea, SideNav, SideNavGroup, SideNavLink, Skeleton, TextSize, ZenTextExt,
};

use crate::{
    look::{MARGIN, TOP},
    now::{Now, Page, Section, Wants},
    tastes::Setting,
    waits,
};

/// With this much width the ways stand beside the page; with less, over it.
const BESIDE: f32 = 1000.0;
const WAYS: f32 = 216.0;
/// Between the ways and the page.
const APART: f32 = 40.0;
/// Between cards, across and down.
pub const GAP: f32 = 20.0;
/// A column with less would push a setting's words onto too many lines, and in one with more the
/// eye loses the line from a name to its switch.
const LEAST: f32 = 460.0;
const MOST: f32 = 780.0;
const COLUMNS: usize = 3;

/// Somewhere to be in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Account,
    Addons,
    Settings(Section),
    Updates,
    Speed,
}

const SPOTS: [(&str, &[Spot]); 3] = [
    (
        "Your account",
        &[
            Spot::Account,
            Spot::Settings(Section::Profiles),
            Spot::Addons,
            Spot::Settings(Section::Sources),
            Spot::Settings(Section::Trakt),
        ],
    ),
    (
        "Preferences",
        &[
            Spot::Settings(Section::Playback),
            Spot::Settings(Section::Subtitles),
            Spot::Settings(Section::Look),
            Spot::Settings(Section::Rows),
            Spot::Settings(Section::Keys),
            Spot::Settings(Section::ThisPc),
        ],
    ),
    (
        "Stremio Zen",
        &[Spot::Updates, Spot::Speed, Spot::Settings(Section::About)],
    ),
];

impl Spot {
    fn name(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Addons => "Addons",
            Self::Settings(Section::Sources) => "AIOStreams",
            Self::Settings(Section::Trakt) => "Trakt",
            Self::Settings(Section::Profiles) => "Profiles",
            Self::Settings(Section::Playback) => "Playback",
            Self::Settings(Section::Subtitles) => "Subtitles",
            Self::Settings(Section::Look) => "Appearance",
            Self::Settings(Section::Rows) => "Rows",
            Self::Settings(Section::Keys) => "Shortcuts",
            Self::Settings(Section::ThisPc) => "This PC",
            Self::Settings(Section::About) => "About",
            Self::Updates => "Updates",
            Self::Speed => "Speed",
        }
    }

    fn wanted(self) -> Wants {
        match self {
            Self::Account => Wants::Go(Page::Account),
            Self::Addons => Wants::Go(Page::Addons),
            Self::Updates => Wants::Go(Page::Updates),
            Self::Speed => Wants::Go(Page::Speed),
            Self::Settings(section) => Wants::Settings(section),
        }
    }

    /// What the page is for, in a line.
    fn says(self) -> &'static str {
        match self {
            Self::Account => "Your Stremio account, and what's connected to it.",
            Self::Addons => "Where catalogs, streams and subtitles come from.",
            Self::Settings(Section::Sources) => {
                "Which sources and debrids are searched, and what's left out."
            }
            Self::Settings(Section::Trakt) => "Keeps your watch history in one place.",
            Self::Settings(Section::Profiles) => "Who watches with this account.",
            Self::Settings(Section::Playback) => "How films and episodes play and sound.",
            Self::Settings(Section::Subtitles) => "Your languages, and how subtitles look.",
            Self::Settings(Section::Look) => "The colour, and how large posters are.",
            Self::Settings(Section::Rows) => {
                "What's on Board and in which order, and what's searched."
            }
            Self::Settings(Section::Keys) => "What the keyboard does, here and in the player.",
            Self::Settings(Section::ThisPc) => {
                "The icon beside the clock, and links from your browser."
            }
            Self::Settings(Section::About) => "The version you have, and its files on this PC.",
            Self::Updates => "New versions, built on this PC from the source.",
            Self::Speed => "What the app uses and how fast it is, measured as it runs.",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Account => Icon::path("person.svg"),
            Self::Addons => Icon::path("addons.svg"),
            Self::Settings(Section::Sources) => Icon::new(IconName::QueueList),
            Self::Settings(Section::Trakt) => Icon::new(IconName::ArrowsRightLeft),
            Self::Settings(Section::Profiles) => Icon::path("people.svg"),
            Self::Settings(Section::Playback) => Icon::new(IconName::Play),
            Self::Settings(Section::Subtitles) => Icon::path("subtitles.svg"),
            Self::Settings(Section::Look) => Icon::new(IconName::Squares),
            Self::Settings(Section::Rows) => Icon::path("list.svg"),
            Self::Settings(Section::Keys) => Icon::path("keyboard.svg"),
            Self::Settings(Section::ThisPc) => Icon::path("pc.svg"),
            Self::Settings(Section::About) => Icon::path("info.svg"),
            Self::Updates => Icon::new(IconName::ArrowPath),
            Self::Speed => Icon::path("gauge.svg"),
        }
    }
}

/// What's looked for among the settings.
#[derive(Default)]
struct Looking {
    text: String,
    /// Goes up as something else than the keyboard empties its box.
    emptied: usize,
}

impl Looking {
    /// Whether there was something to forget.
    fn forget(&mut self) -> bool {
        let had = !self.text.is_empty();
        if had {
            self.text.clear();
            self.emptied += 1;
        }
        had
    }
}

/// What one of its pages has beside its name.
pub struct Sheet {
    body: AnyElement,
    scroll: ScrollHandle,
    actions: Option<AnyElement>,
    foot: Option<AnyElement>,
}

impl Sheet {
    /// Its scrolling is kept in `scroll`.
    pub fn new(body: impl IntoElement, scroll: &ScrollHandle) -> Self {
        Self {
            body: body.into_any_element(),
            scroll: scroll.clone(),
            actions: None,
            foot: None,
        }
    }

    /// At the right of its name.
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }

    /// Under the page, and there however far it's scrolled.
    pub fn foot(mut self, foot: Option<AnyElement>) -> Self {
        self.foot = foot;
        self
    }
}

/// One of its pages, or a part of one.
pub trait HasSheet: Sized + 'static {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet;
}

pub fn sheet<P: HasSheet>(page: &Entity<P>, window: &mut Window, cx: &mut App) -> Sheet {
    page.update(cx, |page, cx| page.sheet(window, cx))
}

/// A card in a page's columns, and about how tall it is.
pub struct Block {
    tall: f32,
    card: AnyElement,
}

impl Block {
    pub fn new(tall: f32, card: impl IntoElement) -> Self {
        Self {
            tall,
            card: card.into_any_element(),
        }
    }
}

/// How wide a page's content is.
pub fn room(window: &Window) -> f32 {
    let whole = f32::from(window.viewport_size().width);
    let ways = if whole >= BESIDE { WAYS + APART } else { 0.0 };
    whole - 2.0 * MARGIN - ways
}

/// A card with a list in it that may be long, `whole` tall if all of it were there: it scrolls in
/// the card then, which is no taller than there's room for in the window.
pub fn listed(
    name: impl Into<SharedString>,
    whole: f32,
    scroll: &ScrollHandle,
    list: impl IntoElement,
    window: &Window,
) -> Block {
    let name = name.into();
    let room = f32::from(window.viewport_size().height) - TOP - 280.0;
    let tall = room.max(260.0);
    if whole <= tall {
        return Block::new(whole + 76.0, titled(name).child(list));
    }
    let list = ScrollArea::new(SharedString::from(format!("{name}, scrolled")))
        .track_scroll(scroll)
        .h(px(tall))
        // Beside its scroll bar.
        .child(div().pr(px(12.0)).child(list));
    Block::new(tall + 76.0, titled(name).child(list))
}

fn fits(room: f32, blocks: usize) -> usize {
    let fits = ((room + GAP) / (LEAST + GAP)).floor() as usize;
    fits.min(COLUMNS).min(blocks).max(1)
}

/// Which column each goes in: the one that's shortest so far, the first of them if they're even.
fn share(tall: &[f32], columns: usize) -> Vec<usize> {
    let mut heights = vec![0.0; columns];
    tall.iter()
        .map(|tall| {
            let mut to = 0;
            for column in 1..columns {
                if heights[column] < heights[to] {
                    to = column;
                }
            }
            heights[to] += tall + GAP;
            to
        })
        .collect()
}

/// The cards, side by side as far as there's room.
pub fn columns(blocks: Vec<Block>, window: &Window) -> gpui::Div {
    let room = room(window);
    let count = fits(room, blocks.len());
    let tall: Vec<_> = blocks.iter().map(|block| block.tall).collect();
    let mut columns: Vec<Vec<AnyElement>> = (0..count).map(|_| vec![]).collect();
    for (block, column) in blocks.into_iter().zip(share(&tall, count)) {
        columns[column].push(block.card);
    }
    div()
        .flex()
        .items_start()
        .gap(px(GAP))
        .children(columns.into_iter().map(|cards| {
            div()
                .flex_1()
                .min_w_0()
                .when(fits(room, COLUMNS) > 1, |column| column.max_w(px(MOST)))
                .flex()
                .flex_col()
                .gap(px(GAP))
                .children(cards)
        }))
}

/// Settings that go together, each on a line of its own.
pub fn part(name: impl Into<SharedString>, settings: Vec<Setting>, cx: &App) -> Block {
    let tall = settings
        .iter()
        .map(|setting| if setting.says.is_some() { 66.0 } else { 60.0 })
        .sum::<f32>();
    Block::new(tall + 76.0, titled(name).child(lines(settings, cx)))
}

/// A card with a name.
pub fn titled(name: impl Into<SharedString>) -> Card {
    Card::new().child(
        CardHeader::new()
            .mb(px(8.0))
            .child(CardTitle::new().child(name.into())),
    )
}

pub fn lines(settings: Vec<Setting>, cx: &App) -> gpui::Div {
    let muted = cx.theme().tokens.muted_foreground.color(1.0);
    let settings = settings.into_iter().map(|setting| {
        let words = div()
            .child(div().font_weight(FontWeight::MEDIUM).child(setting.name))
            .children(setting.says.map(|says| {
                div()
                    .pt(px(2.0))
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child(says)
            }));
        (words, setting.control)
    });
    laid(settings.collect(), cx)
}

/// In place of so many settings that are on or off, whose names aren't known yet.
pub fn waiting(id: &str, count: usize, cx: &App) -> gpui::Div {
    let settings = (0..count).map(|at| {
        let name = SharedString::from(format!("{id}-{at}"));
        let some = 90.0 + (at * 41 % 90) as f32;
        let words = waits::words(name.clone(), some, waits::BODY);
        (words, switch_waits(format!("{name}-switch")))
    });
    laid(settings.collect(), cx)
}

/// In place of what a setting is switched with.
pub fn switch_waits(id: impl Into<SharedString>) -> AnyElement {
    let switch = Skeleton::new(id.into()).rounded_full();
    switch.w(px(44.0)).h(px(24.0)).into_any_element()
}

/// Each with its words and what sets it.
fn laid(settings: Vec<(gpui::Div, AnyElement)>, cx: &App) -> gpui::Div {
    let line = cx.theme().tokens.tint.color(0.06);
    let last = settings.len().saturating_sub(1);
    let rows = settings.into_iter().enumerate();
    div().children(rows.map(|(at, (words, control))| {
        div()
            .debug_selector(|| "setting".into())
            .min_h(px(if at == last { 50.0 } else { 60.0 }))
            .py(px(10.0))
            .when(at == last, |row| row.pb_0())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .when(at > 0, |row| row.border_t_1().border_color(line))
            .child(words.min_w_0().flex_1())
            .child(div().flex_none().child(control))
    }))
}

/// What's round the page that shows.
pub struct Places {
    now: Rc<Now>,
    looking: Looking,
    /// There's a new version.
    pub news: bool,
}

impl EventEmitter<Wants> for Places {}

impl Places {
    pub fn new(now: &Rc<Now>) -> Self {
        Self {
            now: now.clone(),
            looking: Looking::default(),
            news: false,
        }
    }

    /// For whoever comes to another page. Whether there was something to forget.
    pub fn forget(&mut self) -> bool {
        self.looking.forget()
    }

    fn ways(&self, here: Spot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let new = self.news;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let groups = SPOTS.map(|(name, spots)| {
            SideNavGroup::new()
                .title(name)
                .children(spots.iter().map(|&spot| {
                    let icon = spot.icon().size(px(18.0));
                    SideNavLink::new(spot.name())
                        .active(spot == here)
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(if spot == here {
                            icon
                        } else {
                            icon.color(muted)
                        })
                        .child(spot.name())
                        .children((new && spot == Spot::Updates).then(|| {
                            div().size(px(8.0)).rounded_full().bg(cx
                                .theme()
                                .tokens
                                .primary
                                .color(1.0))
                        }))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(spot.wanted());
                        }))
                }))
        });
        SideNav::new("ways").aria_label("Settings").children(groups)
    }

    /// The same in a narrow window, over the page.
    fn pills(&self, here: Spot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let groups = SPOTS.map(|(name, spots)| {
            let pills = spots.iter().map(|&spot| {
                Pill::new(spot.name())
                    .active(spot == here)
                    .child(spot.name())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(spot.wanted());
                    }))
            });
            let pills: Vec<_> = pills.collect();
            div().flex_none().child(Pills::new(name, pills))
        });
        div().flex().flex_wrap().gap(px(8.0)).children(groups)
    }

    fn look_for(&self, cx: &mut Context<Self>) -> Input {
        Input::new(("find-setting", self.looking.emptied))
            .placeholder("Find a setting")
            .aria_label("Find a setting")
            .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                this.looking.text = text.to_string();
                cx.notify();
            }))
    }

    /// The settings that are looked for, in the place of the ways.
    fn found(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = finding::find(&self.looking.text)?;
        let t = cx.theme().tokens;
        if found.is_empty() {
            let says = "Nothing here is called that.";
            let says = div().px(px(12.0)).text(TextSize::Sm).child(says);
            return Some(
                says.text_color(t.muted_foreground.color(1.0))
                    .into_any_element(),
            );
        }
        let links = found.into_iter().enumerate().map(|(at, found)| {
            SideNavLink::new(("found", at))
                .flex()
                .flex_col()
                .child(div().text_color(t.foreground.color(1.0)).child(found.name))
                .child(div().text(TextSize::Xs).child(found.spot.name()))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(found.spot.wanted());
                }))
        });
        let group = SideNavGroup::new().title("Found").children(links);
        let found = SideNav::new("found").aria_label("Settings that were found");
        Some(found.child(group).into_any_element())
    }

    /// One of its pages.
    pub fn draw(
        &self,
        here: Spot,
        sheet: Sheet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let beside = f32::from(window.viewport_size().width) >= BESIDE;
        let under = self.now.foot();
        let head = div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(GAP))
            .child(PageHeader::new(here.name()).lead(here.says()))
            .children(sheet.actions);
        let ways = match self.found(cx) {
            Some(found) => found,
            None if beside => self.ways(here, cx).into_any_element(),
            None => self.pills(here, cx).into_any_element(),
        };
        let look_for = self.look_for(cx);
        let ways = if beside {
            div()
                .child(div().px(px(12.0)).pb(px(20.0)).child(look_for))
                .child(ways)
        } else {
            div()
                .child(div().pb(px(12.0)).child(look_for.w(px(260.0))))
                .child(ways)
        };
        let (at_the_left, over) = if beside {
            (Some(ways), None)
        } else {
            (None, Some(ways))
        };
        let foots = sheet.foot.is_some();
        let page = ScrollArea::new("place")
            .track_scroll(&sheet.scroll)
            .size_full()
            .child(
                div()
                    .pt(px(TOP + if beside { 32.0 } else { 20.0 }))
                    .pb(if foots { px(GAP) } else { under })
                    .pl(px(if beside { APART } else { MARGIN }))
                    .pr(px(MARGIN))
                    .flex()
                    .flex_col()
                    .gap(px(28.0))
                    .children(over)
                    .child(head)
                    .child(sheet.body),
            );
        let page = div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(page))
            .children(sheet.foot.map(|foot| {
                div()
                    .flex_none()
                    .pt(px(8.0))
                    .pb(under - px(12.0))
                    .pl(px(if beside { APART } else { MARGIN }))
                    .pr(px(MARGIN))
                    .child(foot)
            }));
        let page = PageTransition::new("spot", SharedString::from(here.name()))
            .size_full()
            .child(page);
        let at_the_left = at_the_left.map(|ways| {
            div().flex_none().h_full().w(px(MARGIN + WAYS)).child(
                ScrollArea::new("ways-down").size_full().child(
                    div()
                        .pt(px(TOP + 32.0))
                        .pb(px(MARGIN))
                        // The links' own words stand on the page's margin.
                        .pl(px(MARGIN - 12.0))
                        .pr(px(12.0))
                        .child(ways),
                ),
            )
        });
        div()
            .size_full()
            .flex()
            .children(at_the_left)
            .child(div().flex_1().min_w_0().h_full().child(page))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::{Only, Stage};

    #[test]
    fn as_many_columns_as_there_is_room_and_cards_for() {
        // A small window, the usual one, a full HD one, and a large one.
        assert_eq!(fits(656.0, 4), 1);
        assert_eq!(fits(1000.0, 4), 2);
        assert_eq!(fits(1600.0, 4), 3);
        assert_eq!(fits(2240.0, 9), 3);
        assert_eq!(fits(2240.0, 2), 2);
        assert_eq!(fits(100.0, 0), 1);
    }

    #[test]
    fn cards_fill_the_shortest_column() {
        assert_eq!(share(&[300.0, 100.0, 100.0, 100.0], 2), [0, 1, 1, 1]);
        assert_eq!(share(&[100.0, 100.0, 100.0, 100.0], 3), [0, 1, 2, 0]);
        assert_eq!(share(&[100.0, 100.0], 1), [0, 0]);
    }

    #[gpui::test]
    fn settings_come_where_something_stood_for_them(cx: &mut gpui::TestAppContext) {
        let waits = Rc::new(std::cell::Cell::new(true));
        let asked = waits.clone();
        let mut stage = Stage::new(cx, move |_, _, _| {
            Only(Box::new(move |_, cx| {
                let list = if asked.get() {
                    waiting("some", 7, cx)
                } else {
                    let one = |at: usize| {
                        let switch = zen::Toggle::new(("switch", at));
                        Setting::new(format!("Setting {at}"), switch)
                    };
                    lines((0..7).map(one).collect(), cx)
                };
                let list = list.debug_selector(|| "list".into());
                div().w(px(500.0)).child(list).into_any_element()
            }))
        });
        let before = stage.places(&["list", "setting"]);
        waits.set(false);
        stage.change(|_, _, cx| cx.notify());
        assert_eq!(stage.places(&["list", "setting"]), before);
    }
}
