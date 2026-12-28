//! Search: every addon's results as one list, each title once.

use std::time::Duration;

use bridge::{Field, Merged, Pasted, Row, RowState, Title, kind_of_one, merge};
use gpui::{AnyElement, Context, FocusHandle, IntoElement, Task, Window, div, prelude::*, px};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconName, ScrollArea,
    TextSize, ZenTextExt,
};

use crate::{
    board::silence,
    frame::alone,
    grid::Grid,
    look::{MARGIN, TOP},
    people::Follows,
    root::{Page, Root},
};

/// Typing pauses this long before anyone is asked.
const PAUSE: Duration = Duration::from_millis(250);
/// More rows than anyone has search catalogs.
const ALL: usize = 500;

pub struct Search {
    pub focus: FocusHandle,
    typed: String,
    /// Goes up as something else than the keyboard fills its box.
    pub filled: usize,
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
            filled: 0,
            asked: String::new(),
            shown_for: String::new(),
            rows: vec![],
            results: vec![],
            grid: Grid::default(),
            typing: None,
        }
    }

    pub fn typed(&self) -> &str {
        &self.typed
    }

    /// The addons that said nothing at all, each once.
    fn silent(&self) -> Vec<&str> {
        let mut names: Vec<&str> = vec![];
        for row in &self.rows {
            if matches!(row.state, RowState::Failed(_)) && !names.contains(&&*row.addon) {
                names.push(&row.addon);
            }
        }
        names
    }

    /// Whether anyone had an answer, if only that there's nothing.
    fn answered(&self) -> bool {
        let mut rows = self.rows.iter();
        rows.any(|row| matches!(row.state, RowState::Ready(_)))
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
    /// Goes where a pasted link leads.
    fn go_to_pasted(&mut self, link: Pasted, window: &mut Window, cx: &mut Context<Self>) {
        self.search.typing = None;
        self.fill_search("", cx);
        match link {
            Pasted::Imdb(id) => {
                self.open(Title::unknown("movie".into(), id), None, window, cx);
                self.may_be_a_series();
            }
            Pasted::Lead(lead) => self.follow(&lead, window, cx),
            Pasted::Addon(link) => self.look_at_addon(link.to_string(), window, cx),
            Pasted::Video(link) => self.play_link(link, window, cx),
        }
    }

    pub fn typed(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let pasted = self.bridge.read(|model| model.pasted(&text));
        // What's typed isn't the whole link yet, and goes nowhere so far.
        let grows = text.starts_with(&self.search.typed) && !self.search.typed.is_empty();
        if let Some(link) = pasted.filter(|to| !(grows && matches!(to, Pasted::Video(_)))) {
            return self.go_to_pasted(link, window, cx);
        }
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

    /// Puts `text` into the box, as if it had been typed, and searches for it.
    pub fn fill_search(&mut self, text: &str, cx: &mut Context<Self>) {
        self.search.filled += 1;
        self.search.typed = text.trim().to_owned();
        self.search.typing = None;
        self.search_now(cx);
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
        let answers = search
            .rows
            .iter()
            .filter_map(|row| match &row.state {
                RowState::Ready(titles) => Some(titles),
                _ => None,
            })
            .collect::<Vec<_>>();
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

    /// What was searched for before, to search for again.
    fn searched(
        &self,
        all: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let again = all.into_iter().enumerate().map(|(at, text)| {
            Button::new(("again", at))
                .variant(ButtonVariant::Outline)
                .max_w_full()
                .child(div().truncate().child(text.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.fill_search(&text, cx);
                }))
        });
        let again: Vec<_> = again.collect();
        ScrollArea::new("searched")
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .px(px(MARGIN))
                    .pb(self.foot(window, cx))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .text(TextSize::Lg)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Searched before"),
                            )
                            .child(
                                Button::new("forget-searches")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .child("Clear")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.bridge.forget_searches();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().flex().flex_wrap().gap(px(8.0)).children(again)),
            )
            .into_any_element()
    }

    fn search_again(&self, size: ButtonSize, cx: &mut Context<Self>) -> Button {
        Button::new("search-again")
            .variant(ButtonVariant::Outline)
            .size(size)
            .child("Try again")
            .on_click(cx.listener(|this, _, _, cx| {
                // Core takes the same search as done, whatever came of it.
                this.bridge.search("");
                this.search.asked.clear();
                this.search_now(cx);
            }))
    }

    pub fn search_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = &self.search;
        let empty = |title: String, about: &'static str| {
            alone(
                EmptyState::new(title)
                    .icon(Icon::new(IconName::Search))
                    .description(about),
            )
        };
        if search.typed.is_empty() {
            let before = self.bridge.read(|model| model.searched());
            if before.is_empty() {
                return empty(
                    "Search every addon at once".into(),
                    "By name or by who's in it. Each film and series shows once, however many \
                     addons have it.",
                );
            }
            return self.searched(before, window, cx);
        }
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let head = |says: String| {
            let name = div()
                .text(TextSize::Lg)
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Best matches");
            let says = div().text(TextSize::Xs).text_color(muted).child(says);
            let row = div().flex().items_baseline().gap(px(10.0));
            row.child(name).child(says)
        };
        if search.results.is_empty() {
            let answered = search.typed == search.asked && search.waiting() == 0;
            let silent = search.silent();
            if answered && !silent.is_empty() && !search.answered() {
                return alone(
                    EmptyState::new("None of your addons could search")
                        .icon(Icon::new(IconName::Search))
                        .description(format!(
                            "{}. Check your connection, then try again.",
                            silence(&silent)
                        ))
                        .child(self.search_again(ButtonSize::Default, cx)),
                );
            }
            if answered && !search.rows.is_empty() {
                return empty(
                    format!("Nothing called “{}”", search.asked),
                    "Try fewer letters, or its original name.",
                );
            }
            let head = head("Searching".into());
            return search.grid.waiting("search-page", (head, 44.0), window, cx);
        }
        let count = match (search.results.len(), search.waiting()) {
            (1, 0) => "1 title".to_owned(),
            (n, 0) => format!("{n} titles"),
            (n, 1) => format!("{n} so far, 1 catalog still answering"),
            (n, more) => format!("{n} so far, {more} catalogs still answering"),
        };
        let silent = search.silent();
        let count = match &silent[..] {
            [] => count,
            names => format!("{count}. {}", silence(names)),
        };
        let head = head(count)
            .children((!silent.is_empty()).then(|| self.search_again(ButtonSize::Xs, cx)));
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
    let kind = kind_of_one(&title.kind);
    match title.year {
        Some(year) => format!("{kind} · {year}"),
        None => kind,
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
