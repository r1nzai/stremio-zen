//! The first page: what was left halfway, then a row for each catalog.

use std::{collections::HashMap, ops::Range};

use bridge::{Field, Resume, Row, RowState, Title, keep_ready};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ScrollHandle, SharedString, Window, div,
    prelude::*, px,
};
use url::Url;
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, Icon, ScrollArea, Skeleton,
    TextSize, ZenTextExt, virtual_rows,
};

use crate::{
    card::{self, Card},
    frame::{MARGIN, TOP},
    look::round,
    menus::{What, title_menu, with_menu},
    root::{Page, Root},
    shelf::{GAP, Shelf},
};

const HEAD: f32 = 44.0;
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

    pub fn loading(&self) -> bool {
        self.rows
            .iter()
            .any(|row| matches!(row.state, RowState::Loading))
    }

    /// Rows with something to show or to say, by their place in `rows`.
    fn shown(&self) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|&at| !matches!(&self.rows[at].state, RowState::Ready(none) if none.is_empty()))
            .collect()
    }
}

/// A wide picture of a title. Cinemeta serves one for every IMDb id, and it's Stremio's own.
pub fn still(title: &Title) -> Option<Url> {
    let id = title.imdb.as_ref()?;
    format!("https://images.metahub.space/background/small/{id}/img")
        .parse()
        .ok()
}

impl Root {
    pub fn read_board(&mut self, cx: &mut Context<Self>) {
        self.marks.borrow_mut().clear();
        let (rows, resumes) = self
            .bridge
            .read(|model| (model.board_rows(), model.resumes()));
        self.board.rows = keep_ready(&self.board.rows, rows);
        let seen = |title: &Title| {
            let left = self.bridge.read(|model| model.left(title));
            left.and_then(|left| left.when)
        };
        self.board.resumes = self
            .trakt
            .resumes(resumes, seen)
            .into_iter()
            .filter(|resume| !self.later.hides(&resume.title))
            .collect();
        tracing::debug!(
            "read Board: {} of {} rows are ready",
            self.board
                .rows
                .iter()
                .filter(|row| matches!(row.state, RowState::Ready(_)))
                .count(),
            self.board.rows.len(),
        );
        self.fill_board(cx);
    }

    /// Asks for the rows that are wanted and that nobody has asked for.
    fn fill_board(&mut self, _: &mut Context<Self>) {
        let wanted = self.board.wanted();
        let waiting = |row: &Row| matches!(row.state, RowState::Waiting);
        if self
            .board
            .rows
            .get(wanted.clone())
            .is_some_and(|rows| rows.iter().any(waiting))
        {
            self.bridge.load_rows(Field::Board, wanted.clone());
        }
        for at in wanted {
            if self.board.rows.get(at).is_some_and(|row| row.short) {
                self.bridge.load_more(at);
            }
        }
    }

    pub fn board_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let shown: Vec<_> = (0..self.trakt.rows.len())
            .map(Which::Trakt)
            .chain(self.board.shown().into_iter().map(Which::Addon))
            .collect();
        if shown.is_empty() && self.board.resumes.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new("Nothing on Board yet")
                        .icon(Icon::path("home.svg"))
                        .description("Sign in to bring your addons and library here.")
                        .child(Button::new("sign-in").child("Sign in").on_click(
                            cx.listener(|this, _, window, cx| this.go(Page::Account, window, cx)),
                        )),
                )
                .into_any_element();
        }
        let resumes = self.resume_row(window, cx);
        let rows = virtual_rows(&self.board.scroll, shown.len(), px(row_height()), window);
        if let Some(&Which::Addon(last)) = shown.get(rows.range.end.saturating_sub(1))
            && last > self.board.seen_to
        {
            // `virtual_rows` goes some rows past those in view already.
            self.board.seen_to = last.saturating_sub(AHEAD);
            self.fill_board(cx);
        }
        let drawn: Vec<_> = rows
            .range
            .clone()
            .map(|at| self.board_row(shown[at], window, cx))
            .collect();
        ScrollArea::new("board")
            .track_scroll(&self.board.scroll)
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .pb(self.foot(window, cx))
                    .children(resumes)
                    .child(div().h(rows.before))
                    .children(drawn)
                    .child(div().h(rows.after)),
            )
            .into_any_element()
    }

    fn resume_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.board.resumes.is_empty() {
            return None;
        }
        let shelf = self.board.shelves.entry(String::new()).or_default().clone();
        let (this, art) = (cx.weak_entity(), self.art.clone());
        let resumes = &self.board.resumes;
        let row = shelf.draw(
            "resume",
            resumes.len(),
            STILL,
            MARGIN,
            |at, window, cx| {
                let resume = &resumes[at];
                let mut card =
                    Card::poster(format!("resume-{at}"), &resume.title, resume.title.shape);
                card.size = STILL;
                card.picture = still(&resume.title);
                card.progress = Some(resume.progress).filter(|progress| *progress > 0.0);
                card.named = true;
                card.note = Some(left(resume)).filter(|note| !note.is_empty());
                let (this, title) = (this.clone(), resume.title.clone());
                let from = Some(resume.video.clone());
                let menu = title_menu(&this, &title, from.clone());
                let (gone, removed) = (this.clone(), title.clone());
                card.remove = Some(Box::new(move |window, cx| {
                    let _ = gone.update(cx, |this, cx| {
                        this.change_later(What::StopResuming, removed.clone(), window, cx);
                    });
                }));
                let card = card.draw(
                    &art,
                    move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.open(title.clone(), from.clone(), window, cx);
                        });
                    },
                    window,
                    cx,
                );
                with_menu(("resume-menu", at), round(cx), false, card, menu, cx)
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
            Which::Trakt(at) => (&self.trakt.rows[at], format!("trakt-{at}")),
            Which::Addon(at) => (&self.board.rows[at], at.to_string()),
        };
        let shelves = &mut self.board.shelves;
        let shelf = shelves.entry(row.key.clone()).or_default().clone();
        let key = row.key.clone();
        let body = match &row.state {
            RowState::Ready(titles) => {
                let shape = titles.first().map(|title| title.shape).unwrap_or_default();
                let (this, art) = (cx.weak_entity(), self.art.clone());
                shelf
                    .draw(
                        format!("row-{at}"),
                        titles.len(),
                        (card::width(shape), card::height()),
                        MARGIN,
                        |n, window, cx| {
                            let title = &titles[n];
                            let (this, opens) = (this.clone(), title.clone());
                            let menu = title_menu(&this, title, None);
                            let mut card = Card::poster(format!("{at}-{n}"), title, shape);
                            card.marks = self.marks(title);
                            let card = card.draw(
                                &art,
                                move |window, cx| {
                                    let _ = this.update(cx, |this, cx| {
                                        this.open(opens.clone(), None, window, cx);
                                    });
                                },
                                window,
                                cx,
                            );
                            let id = SharedString::from(format!("menu {at}-{n}"));
                            with_menu(id, round(cx), false, card, menu, cx)
                        },
                        window,
                        cx,
                    )
                    .into_any_element()
            }
            RowState::Failed(why) => div()
                .px(px(MARGIN))
                .text(TextSize::Sm)
                .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                .child(format!("{} didn't answer: {why}", row.addon))
                .into_any_element(),
            RowState::Waiting | RowState::Loading => waiting(&format!("wait-{at}"), cx),
        };
        div()
            .h(px(row_height()))
            .child(head(row.name.clone(), row.addon.clone(), cx).children(
                // Only an addon's has more than the row does.
                matches!(which, Which::Addon(_)).then(|| {
                    div().flex_1().flex().justify_end().child(
                        Button::new(SharedString::from(format!("see-all-{at}")))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .label(format!("See all of {}", row.name))
                            .child("See all")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.see_all(&key, window, cx);
                            })),
                    )
                }),
            ))
            .child(body)
            .into_any_element()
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
pub fn waiting(id: &str, cx: &gpui::App) -> AnyElement {
    div()
        .px(px(MARGIN))
        .flex()
        .gap(px(GAP))
        .overflow_hidden()
        .children((0..12).map(|n| {
            Skeleton::new(SharedString::from(format!("{id}-{n}")))
                .flex_none()
                .w(px(168.0))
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

/// The season and number in an episode's IMDb id: `tt0903747:2:5`. Others count in ways of their
/// own.
pub fn episode(id: &str) -> Option<(u32, u32)> {
    let mut parts = id.strip_prefix("tt")?.split(':').skip(1);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use bridge::Resume;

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

    #[test]
    fn reads_an_episode_out_of_its_id() {
        assert_eq!(super::episode("tt0903747:2:5"), Some((2, 5)));
        assert_eq!(super::episode("kitsu:123:5"), None);
        assert_eq!(super::episode("tt0111161"), None);
    }
}
