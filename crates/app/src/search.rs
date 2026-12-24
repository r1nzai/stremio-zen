//! Search: every addon's results as one list, each title once.

use std::time::Duration;

use bridge::{Field, Merged, Row, RowState, Title, merge};
use gpui::{AnyElement, Context, FocusHandle, IntoElement, Task, Window, div, prelude::*, px};
use zen::{ActiveTheme, EmptyState, Icon, IconName, TextSize, ZenTextExt};

use crate::{
    board::waiting,
    frame::TOP,
    grid::Grid,
    root::{Page, Root},
};

/// Typing pauses this long before anyone is asked.
const PAUSE: Duration = Duration::from_millis(250);
/// More rows than anyone has search catalogs.
const ALL: usize = 500;

pub struct Search {
    pub focus: FocusHandle,
    typed: String,
    /// What the results are for.
    asked: String,
    /// And whose results are on screen: the search before this one's, until this one has some.
    shown_for: String,
    rows: Vec<Row>,
    results: Vec<Merged>,
    pub grid: Grid,
    typing: Option<Task<()>>,
}

impl Search {
    pub fn new(cx: &gpui::App) -> Self {
        Self {
            focus: cx.focus_handle(),
            typed: String::new(),
            asked: String::new(),
            shown_for: String::new(),
            rows: vec![],
            results: vec![],
            grid: Grid::default(),
            typing: None,
        }
    }

    /// How many addons haven't answered.
    pub fn waiting(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| matches!(row.state, RowState::Loading))
            .count()
    }
}

/// `found` with what's on screen where it is, and the rest after it. A slow addon's answer adds
/// titles; it mustn't move the one that's about to be clicked.
fn in_place(shown: &[Merged], mut found: Vec<Merged>) -> Vec<Merged> {
    let place = |title: &Merged| {
        shown
            .iter()
            .position(|before| before.ids.iter().any(|id| title.ids.contains(id)))
            .unwrap_or(usize::MAX)
    };
    found.sort_by_key(place);
    found
}

impl Root {
    pub fn typed(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.search.typed = text.trim().to_owned();
        if self.page != Page::Search {
            self.go(Page::Search, window, cx);
        }
        self.search.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| this.search_now(cx));
        }));
        cx.notify();
    }

    fn search_now(&mut self, cx: &mut Context<Self>) {
        let search = &mut self.search;
        if search.typed == search.asked {
            return;
        }
        search.asked = search.typed.clone();
        self.bridge.search(&search.asked);
        if search.asked.is_empty() {
            search.rows.clear();
            search.results.clear();
            search.shown_for.clear();
        } else {
            self.bridge.load_rows(Field::Search, 0..ALL);
        }
        cx.notify();
    }

    pub fn read_search(&mut self) {
        let search = &mut self.search;
        if search.asked.is_empty() {
            return;
        }
        search.rows = self.bridge.read(|model| model.search_rows());
        let answers: Vec<_> = search
            .rows
            .iter()
            .filter_map(|row| match &row.state {
                RowState::Ready(titles) => Some(titles.clone()),
                _ => None,
            })
            .collect();
        // The last search's results stay until this one has some, or has none for certain.
        if answers.iter().any(|titles| !titles.is_empty()) || search.waiting() == 0 {
            let found = merge(&search.asked, &answers);
            let shown = if search.shown_for == search.asked {
                std::mem::take(&mut search.results)
            } else {
                search.shown_for = search.asked.clone();
                search.grid.begin_again();
                vec![]
            };
            search.results = in_place(&shown, found);
        }
    }

    pub fn search_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = &self.search;
        let empty = |title: String, about: &'static str| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(title)
                        .icon(Icon::new(IconName::Search))
                        .description(about),
                )
                .into_any_element()
        };
        if search.typed.is_empty() {
            return empty(
                "Search every addon at once".into(),
                "Each film and series shows once, however many addons have it.",
            );
        }
        if search.results.is_empty() {
            let answered = search.typed == search.asked && search.waiting() == 0;
            if answered && !search.rows.is_empty() {
                return empty(
                    format!("Nothing called “{}”", search.asked),
                    "Try fewer letters, or its original name.",
                );
            }
            return div()
                .pt(px(TOP + 24.0 + 44.0))
                .child(waiting("search-wait", cx))
                .into_any_element();
        }
        let count = match (search.results.len(), search.waiting()) {
            (1, 0) => "1 title".to_owned(),
            (n, 0) => format!("{n} titles"),
            (n, 1) => format!("{n} so far, 1 catalog still answering"),
            (n, more) => format!("{n} so far, {more} catalogs still answering"),
        };
        let head = div()
            .flex()
            .items_baseline()
            .gap(px(10.0))
            .child(
                div()
                    .text(TextSize::Lg)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Best matches"),
            )
            .child(
                div()
                    .text(TextSize::Xs)
                    .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                    .child(count),
            );
        let foot = self.foot(window, cx);
        let (page, _) = search.grid.draw(
            "search-page",
            search.results.len(),
            (head, 44.0),
            None,
            foot,
            |at, size, focus, window, cx| {
                let title = &search.results[at].title;
                let mut card = self.grid_card("found", title, size, focus);
                card.note = Some(kind_and_year(title));
                self.with_title_menu(card, title, window, cx)
            },
            window,
            cx,
        );
        page
    }
}

/// "Series · 2008".
fn kind_and_year(title: &Title) -> String {
    let kind = if title.kind == "movie" {
        "Film"
    } else {
        "Series"
    };
    match title.year {
        Some(year) => format!("{kind} · {year}"),
        None => kind.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(ids: &[&str]) -> Merged {
        Merged {
            title: Title {
                id: ids[0].into(),
                ..Title::default()
            },
            ids: ids.iter().map(|id| (*id).to_owned()).collect(),
            found_in: 1,
        }
    }

    #[test]
    fn late_answers_dont_move_what_is_shown() {
        let shown = [found(&["a"]), found(&["b"]), found(&["c"])];
        // The late addon has c under another id, and says it's the better match.
        let now = in_place(
            &shown,
            vec![
                found(&["new"]),
                found(&["x:c", "c"]),
                found(&["a"]),
                found(&["b"]),
            ],
        );
        let order: Vec<_> = now.iter().map(|m| &*m.title.id).collect();
        assert_eq!(order, ["a", "b", "x:c", "new"]);
    }
}
