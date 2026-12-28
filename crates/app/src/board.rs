//! The first page: what was left halfway, then a row for each catalog.

use std::{collections::HashMap, ops::Range};

use bridge::{Field, Lead, Resume, Row, RowState, Rows, Shape, Title, keep_ready};
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FontWeight, IntoElement, Pixels, ScrollHandle,
    SharedString, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, Icon, ScrollArea, Skeleton,
    TextSize, ZenTextExt, virtual_rows,
};

use crate::{
    art::Art,
    buttons::alone,
    card::{self, Card, episode, still},
    look::{MARGIN, TOP, round},
    menus::What,
    people::Follows,
    shared::{Drawn, Page, Section, Shared, Wants},
    shelf::{GAP, Shelf},
    spotlight::{Spotlight, height},
};

const HEAD: f32 = 44.0;
/// How high it stands, that some of the addons had trouble.
const NOTE: f32 = 56.0;

fn row_height() -> f32 {
    HEAD + card::height() + 32.0
}
/// Rows asked for beyond those in view, so that scrolling down finds them filled.
const AHEAD: usize = 5;
/// Rows asked for at the start.
pub const FIRST: usize = 2 + AHEAD;
const STILL: (f32, f32) = (320.0, 180.0);

#[derive(Default)]
pub struct Board {
    pub rows: Vec<Row>,
    resumes: Vec<Resume>,
    scroll: ScrollHandle,
    shelves: HashMap<String, Shelf>,
    /// The last row in view, of `rows`.
    seen_to: usize,
    pub spotlight: Spotlight,
    /// The catalogs that the spotlight is from have their row too.
    repeats: bool,
    /// It says over the rows that some didn't come.
    noted: bool,
}

/// A row of Board: one of Trakt's, which come first, or an addon's.
#[derive(Clone, Copy)]
enum Which {
    Trakt(usize),
    Addon(usize),
}

impl Board {
    /// The rows that should be filled by now.
    pub fn wanted(&self) -> Range<usize> {
        0..(self.seen_to.max(2) + AHEAD).min(self.rows.len().max(1))
    }

    pub fn scroll_offset(&self) -> Pixels {
        self.scroll.offset().y
    }

    pub fn scroll_width(&self) -> Pixels {
        self.scroll.bounds().size.width
    }

    /// Whether the title bar is over the spotlight's picture alone.
    pub fn is_bare(&self) -> bool {
        self.spotlight.is_there() && self.scroll_offset() > px(-8.0)
    }

    pub fn loading(&self) -> bool {
        self.rows
            .iter()
            .any(|row| matches!(row.state, RowState::Loading))
    }

    /// Gives the focus back to the poster that something was opened from.
    pub fn come_back(&self, window: &mut Window, cx: &mut gpui::App) {
        // At most one of them had it.
        let mut shelves = self.shelves.values();
        shelves.any(|shelf| shelf.come_back(window, cx));
    }

    /// The addons whose rows didn't come, and what the first said.
    fn silent(&self) -> Option<(Vec<&str>, &str)> {
        let said = self.rows.iter().find_map(|row| match &row.state {
            RowState::Failed(why) => Some(why.as_str()),
            _ => None,
        });
        Some((troubled(&self.rows), said?))
    }

    /// Rows with something to show, by their place in `rows`.
    fn shown(&self) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|&at| match &self.rows[at].state {
                RowState::Ready(titles) => !titles.is_empty(),
                RowState::Failed(_) => false,
                RowState::Waiting | RowState::Loading => true,
            })
            .filter(|&at| self.repeats || !self.spotlight.is_from(&self.rows[at].key))
            .collect()
    }
}

/// What an empty Board is without.
#[derive(Debug, PartialEq)]
enum Lacks {
    Account,
    /// Of any addon.
    Catalogs,
    /// All of them are hidden.
    Rows,
    Titles,
}

impl Lacks {
    /// By whether each catalog that could have a row is hidden.
    fn of(hidden: &[bool], signed_in: bool) -> Self {
        match hidden {
            [] if signed_in => Self::Catalogs,
            [] => Self::Account,
            _ if hidden.iter().all(|hidden| *hidden) => Self::Rows,
            _ => Self::Titles,
        }
    }
}

/// The page of it.
pub struct BoardPage {
    pub(crate) shared: Shared,
    pub board: Board,
    /// Trakt's rows, which come first.
    trakts: Vec<Row>,
}

impl EventEmitter<Wants> for BoardPage {}

impl Follows for BoardPage {
    fn art(&self) -> &Entity<Art> {
        &self.shared.art
    }

    fn follow(&mut self, lead: &Lead, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(Wants::Follow(lead.clone()));
    }
}

impl BoardPage {
    pub fn new(shared: &Shared) -> Self {
        Self {
            shared: shared.clone(),
            board: Board::default(),
            trakts: vec![],
        }
    }

    /// For somebody else's rows.
    pub fn begin_again(&mut self) {
        self.board = Board::default();
    }

    pub fn read(&mut self, cx: &App) {
        let (rows, resumes, repeats) = self.shared.bridge.read(|model| {
            (
                model.board_rows(),
                model.resumes(),
                model.repeats_spotlight(),
            )
        });
        self.board.repeats = repeats;
        self.board.spotlight.read(&self.shared.bridge);
        self.board.rows = keep_ready(&self.board.rows, rows);
        let seen = |title: &Title| {
            let left = self.shared.bridge.read(|model| model.left(title));
            left.and_then(|left| left.when)
        };
        let trakt = self.shared.trakt.read(cx);
        let later = &self.shared.titles.read(cx).later;
        let mut resumes = trakt.resumes(resumes, seen);
        resumes.retain(|resume| !later.hides(&resume.title));
        self.board.resumes = resumes;
        self.trakts = trakt.rows.clone();
        tracing::debug!(
            "read Board: {} of {} rows are ready",
            self.board
                .rows
                .iter()
                .filter(|row| matches!(row.state, RowState::Ready(_)))
                .count(),
            self.board.rows.len(),
        );
        self.fill_board();
    }

    /// Asks for the rows that are wanted and that nobody has asked for.
    fn fill_board(&mut self) {
        let wanted = self.board.wanted();
        let waiting = |row: &Row| matches!(row.state, RowState::Waiting);
        if self
            .board
            .rows
            .get(wanted.clone())
            .is_some_and(|rows| rows.iter().any(waiting))
        {
            self.shared.bridge.load_rows(Field::Board, wanted.clone());
        }
        for at in wanted {
            if self.board.rows.get(at).is_some_and(|row| row.short) {
                self.shared.bridge.load_more(at);
            }
        }
    }

    fn key_of(&self, which: Which) -> &str {
        match which {
            Which::Trakt(at) => &self.trakts[at].key,
            Which::Addon(at) => &self.board.rows[at].key,
        }
    }

    /// What's missing where nothing is, and the way to it.
    fn nothing(&self, cx: &mut Context<Self>) -> AnyElement {
        let catalogs = self.shared.bridge.read(|model| model.arranged(Rows::Board));
        let hidden: Vec<bool> = catalogs.iter().map(|row| row.hidden).collect();
        let lacks = Lacks::of(&hidden, self.shared.now.is_signed_in());
        let to = |name: &'static str, wants: Wants, cx: &mut Context<Self>| {
            Button::new("board-lacks")
                .child(name)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(wants.clone())))
        };
        let (title, about, button) = match lacks {
            Lacks::Account => (
                "Nothing on Board yet",
                "Sign in to bring your addons and library here.",
                to("Sign in", Wants::Go(Page::Account), cx),
            ),
            Lacks::Catalogs => (
                "Nothing on Board yet",
                "Its rows come from addons with catalogs, and you have none of those.",
                to("Open Addons", Wants::Go(Page::Addons), cx),
            ),
            Lacks::Rows => (
                "Every row is off",
                "Your addons have catalogs, and none of them is to be on Board.",
                to("Choose rows", Wants::Settings(Section::Rows), cx),
            ),
            Lacks::Titles => (
                "Your addons sent no titles",
                "All of their catalogs came back empty.",
                self.board_again(cx),
            ),
        };
        let empty = EmptyState::new(title).icon(Icon::path("home.svg"));
        alone(empty.description(about).child(button))
    }

    fn board_again(&self, cx: &mut Context<Self>) -> Button {
        Button::new("board-again")
            .variant(ButtonVariant::Outline)
            .size(ButtonSize::Sm)
            .child("Try again")
            .on_click(cx.listener(|this, _, _, cx| {
                this.shared.bridge.reload_board(this.board.wanted());
                cx.notify();
            }))
    }

    fn resume_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.board.resumes.is_empty() {
            return None;
        }
        let shelf = self.board.shelves.entry(String::new()).or_default().clone();
        let shared = self.shared.clone();
        let resumes = &self.board.resumes;
        let row = shelf.draw(
            "resume",
            resumes.len(),
            STILL,
            MARGIN,
            |at, focus, window, cx| {
                let resume = &resumes[at];
                let mut card =
                    Card::poster(format!("resume-{at}"), &resume.title, resume.title.shape);
                card.size = STILL;
                card.picture = still(&resume.title);
                card.progress = Some(resume.progress).filter(|progress| *progress > 0.0);
                card.named = true;
                card.focus = Some(focus);
                card.note = Some(left(resume)).filter(|note| !note.is_empty());
                let (titles, gone) = (shared.titles.clone(), resume.title.clone());
                card.remove = Some(Box::new(move |window, cx| {
                    titles.update(cx, |titles, cx| {
                        titles.change_later(What::StopResuming, gone.clone(), window, cx);
                    });
                }));
                let from = Some(resume.video.clone());
                shared.with_title_menu(card, &resume.title, from, window, cx)
            },
            window,
            cx,
        );
        Some(
            div()
                .pb(px(32.0))
                .child(head("Continue watching", "", cx))
                .child(row)
                .into_any_element(),
        )
    }

    fn board_row(
        &mut self,
        which: Which,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (row, at) = match which {
            Which::Trakt(at) => (&self.trakts[at], format!("trakt-{at}")),
            Which::Addon(at) => (&self.board.rows[at], at.to_string()),
        };
        let shelves = &mut self.board.shelves;
        let shelf = shelves.entry(row.key.clone()).or_default().clone();
        let key = row.key.clone();
        let body = match &row.state {
            RowState::Ready(titles) => {
                // The next page comes before the end of this one is in view.
                if let Which::Addon(at) = which
                    && row.more
                    && shelf.is_near_the_end()
                {
                    self.shared.bridge.load_more(at);
                }
                let shape = titles.first().map(|title| title.shape).unwrap_or_default();
                let shared = &self.shared;
                shelf
                    .draw(
                        format!("row-{at}"),
                        titles.len(),
                        (card::width(shape), card::height()),
                        MARGIN,
                        |n, focus, window, cx| {
                            let title = &titles[n];
                            let mut card = Card::poster(format!("{at}-{n}"), title, shape);
                            card.marks = shared.titles.read(cx).marks(title);
                            card.focus = Some(focus);
                            shared.with_title_menu(card, title, None, window, cx)
                        },
                        window,
                        cx,
                    )
                    .into_any_element()
            }
            RowState::Failed(_) | RowState::Waiting | RowState::Loading => {
                waiting(&format!("wait-{at}"), cx)
            }
        };
        div()
            .h(px(row_height()))
            .child(head(row.name.clone(), row.addon.clone(), cx).children(
                // Only an addon's has more than the row does.
                matches!(which, Which::Addon(_)).then(|| {
                    // Its words end where the row does.
                    div().flex_1().mr(px(-12.0)).flex().justify_end().child(
                        Button::new(SharedString::from(format!("see-all-{at}")))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .label(format!("See all of {}", row.name))
                            .child("See all")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let bridge = &this.shared.bridge;
                                let place = bridge.read(|model| model.place_of_row(&key));
                                if let Some(place) = place {
                                    cx.emit(Wants::LookAt(place));
                                }
                            })),
                    )
                }),
            ))
            .child(body)
            .into_any_element()
    }
}

impl Drawn for BoardPage {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown: Vec<_> = (0..self.trakts.len())
            .map(Which::Trakt)
            .chain(self.board.shown().into_iter().map(Which::Addon))
            .collect();
        let spotlight = self.spotlight(window, cx);
        if shown.is_empty() && self.board.resumes.is_empty() && spotlight.is_none() {
            if let Some((names, why)) = self.board.silent() {
                return alone(
                    EmptyState::new(silence(&names))
                        .icon(Icon::path("home.svg"))
                        .description(why.to_owned())
                        .child(self.board_again(cx)),
                );
            }
            return self.nothing(cx);
        }
        let resumes = self.resume_row(window, cx);
        let silent = self.board.silent().map(|(names, why)| {
            div()
                .h(px(NOTE))
                .px(px(MARGIN))
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .min_w_0()
                        .pt(px(6.0))
                        .truncate()
                        .text(TextSize::Sm)
                        .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                        .child(format!("{}. {why}", silence(&names))),
                )
                .child(self.board_again(cx))
        });
        // It comes and goes over what's being looked at, which stays where it is.
        if self.board.noted != silent.is_some() {
            self.board.noted = silent.is_some();
            let mut to = self.board.scroll.offset();
            if to.y < -window.viewport_size().height {
                to.y += px(if self.board.noted { -NOTE } else { NOTE });
                self.board.scroll.set_offset(to);
            }
        }
        let rows = virtual_rows(&self.board.scroll, shown.len(), px(row_height()), window);
        // They begin under the spotlight, so some more of those that have just gone still show.
        let over = spotlight.as_ref().map_or(px(0.0), |_| height(window));
        let over = (over / px(row_height())).ceil() as usize;
        let range = rows.range.start.saturating_sub(over)..rows.range.end;
        let (before, after) = (range.start, shown.len() - range.end);
        if let Some(&Which::Addon(last)) = shown.get(range.end.saturating_sub(1))
            && last > self.board.seen_to
        {
            // `virtual_rows` goes some rows past those in view already.
            self.board.seen_to = last.saturating_sub(AHEAD);
            self.fill_board();
        }
        // Of those out of view too, or two of them would seem to have the focus.
        for shelf in self.board.shelves.values() {
            shelf.note(window);
        }
        let near: Vec<_> = range.clone().map(|at| self.key_of(shown[at])).collect();
        let shelves = self.board.shelves.iter();
        let mut far =
            shelves.filter(|(key, _)| !key.is_empty() && !near.iter().any(|near| near == key));
        let away = far.find_map(|(_, shelf)| shelf.away(window));
        let drawn: Vec<_> = range
            .map(|at| self.board_row(shown[at], window, cx))
            .collect();
        let edge = self.spotlight_edge(window, cx);
        let page = ScrollArea::new("board")
            .track_scroll(&self.board.scroll)
            .size_full()
            .child(
                div()
                    .when(spotlight.is_none(), |page| page.pt(px(TOP + 24.0)))
                    .pb(self.shared.now.foot())
                    .children(spotlight.map(|spotlight| div().pb(px(20.0)).child(spotlight)))
                    .children(resumes)
                    .children(silent)
                    .children(away)
                    .child(div().h(px(row_height()) * before as f32))
                    .children(drawn)
                    .child(div().h(px(row_height()) * after as f32)),
            );
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .children(edge)
            .child(page)
            .into_any_element()
    }
}

/// The addons of `rows` that had trouble, each once.
pub fn troubled(rows: &[Row]) -> Vec<&str> {
    let mut names: Vec<&str> = vec![];
    for row in rows {
        if matches!(row.state, RowState::Failed(_)) && !names.contains(&&*row.addon) {
            names.push(&row.addon);
        }
    }
    names
}

/// `Cinemeta had trouble`.
pub fn silence(names: &[&str]) -> String {
    match names {
        [one] => format!("{one} had trouble"),
        [one, other] => format!("{one} and {other} had trouble"),
        all => format!("{} addons had trouble", all.len()),
    }
}

/// Where it was left, as far as that's known.
fn left(resume: &Resume) -> String {
    let mut parts = vec![];
    if resume.at > 0.0 {
        parts.extend(episode(&resume.video).map(|(season, number)| format!("S{season} E{number}")));
        parts.extend(
            resume
                .minutes_left
                .map(|minutes| format!("{minutes} min left")),
        );
    }
    parts.extend(match resume.new_episodes {
        // Trakt knows of what's next too, before any of it was played.
        0 if resume.at == 0.0 => {
            episode(&resume.video).map(|(season, number)| format!("Next: S{season} E{number}"))
        }
        0 => None,
        1 => Some("New episode".into()),
        n => Some(format!("{n} new episodes")),
    });
    parts.join(" · ")
}

/// A row of nothing yet, in the shape of what's coming.
fn waiting(id: &str, cx: &gpui::App) -> AnyElement {
    div()
        .px(px(MARGIN))
        .flex()
        .gap(px(GAP))
        .overflow_hidden()
        .children((0..12).map(|n| {
            Skeleton::new(SharedString::from(format!("{id}-{n}")))
                .flex_none()
                .w(px(card::width(Shape::Poster)))
                .h(px(card::height()))
                .rounded(round(cx))
        }))
        .into_any_element()
}

pub fn head(
    name: impl Into<SharedString>,
    from: impl Into<SharedString>,
    cx: &gpui::App,
) -> gpui::Div {
    div()
        .h(px(HEAD))
        .px(px(MARGIN))
        .flex()
        .items_baseline()
        .gap(px(10.0))
        .child(
            div()
                .text(TextSize::Lg)
                .font_weight(FontWeight::SEMIBOLD)
                .tracking_tight()
                .child(name.into()),
        )
        .child(
            div()
                .text(TextSize::Xs)
                .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                .child(from.into()),
        )
}

#[cfg(test)]
mod tests {
    use bridge::Resume;
    use gpui::TestAppContext;

    use super::{BoardPage, Lacks};
    use crate::{
        shared::{Page, Wants},
        stage::Stage,
    };

    #[test]
    fn an_empty_board_says_what_is_missing() {
        assert_eq!(Lacks::of(&[], false), Lacks::Account);
        assert_eq!(Lacks::of(&[], true), Lacks::Catalogs);
        // Addons can be there without an account too.
        for signed_in in [true, false] {
            assert_eq!(Lacks::of(&[true, true], signed_in), Lacks::Rows);
            assert_eq!(Lacks::of(&[true, false], signed_in), Lacks::Titles);
        }
    }

    #[gpui::test]
    fn an_empty_board_leads_to_what_is_missing(cx: &mut TestAppContext) {
        let mut stage = Stage::new(cx, |shared, _, _| BoardPage::new(shared));
        let wants = stage.press("board-lacks");
        assert!(matches!(wants[..], [Wants::Go(Page::Account)]));
    }

    #[test]
    fn says_only_what_is_known_of_where_it_was_left() {
        let resume = |at, minutes_left, new_episodes| Resume {
            title: Default::default(),
            video: "tt0903747:2:5".into(),
            progress: 0.0,
            minutes_left,
            new_episodes,
            at,
            when: None,
        };
        assert_eq!(
            super::left(&resume(600.0, Some(21), 0)),
            "S2 E5 · 21 min left"
        );
        assert_eq!(super::left(&resume(600.0, None, 0)), "S2 E5");
        // There for a new episode alone.
        assert_eq!(super::left(&resume(0.0, None, 1)), "New episode");
        assert_eq!(super::left(&resume(0.0, None, 0)), "Next: S2 E5");
    }
}
