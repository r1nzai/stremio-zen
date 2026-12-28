//! Search: every addon's results as one list, each title once.

use std::time::Duration;

use bridge::{Field, Merged, Pasted, Row, RowState, Title, kind_of_one, merge};
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, EventEmitter, FocusHandle, IntoElement, Task,
    Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconName, ScrollArea,
    TextSize, Toast, ToastId, ZenTextExt,
};

use crate::{
    board::{silence, troubled},
    buttons::alone,
    grid::Grid,
    look::{MARGIN, TOP},
    menus::WAITS,
    shared::{Drawn, Shared, Wants},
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
    /// Those searched for before are out of sight, and forgotten when this ends.
    clearing: Option<Clearing>,
}

struct Clearing {
    /// Which offers to undo it, and where.
    toast: ToastId,
    window: AnyWindowHandle,
    _ends: Task<()>,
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
            clearing: None,
        }
    }

    pub fn typed(&self) -> &str {
        &self.typed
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

/// The page of it, and what the box in the title bar has.
pub struct SearchPage {
    shared: Shared,
    pub search: Search,
}

impl EventEmitter<Wants> for SearchPage {}

impl SearchPage {
    pub fn new(shared: &Shared, cx: &App) -> Self {
        Self {
            shared: shared.clone(),
            search: Search::new(cx),
        }
    }

    pub fn typed(&mut self, text: String, cx: &mut Context<Self>) {
        let pasted = self.shared.bridge.read(|model| model.pasted(&text));
        // What's typed isn't the whole link yet, and goes nowhere so far.
        let grows = text.starts_with(&self.search.typed) && !self.search.typed.is_empty();
        if let Some(link) = pasted.filter(|to| !(grows && matches!(to, Pasted::Video(_)))) {
            self.fill("", cx);
            cx.emit(Wants::Pasted(link));
            return;
        }
        self.search.typed = text.trim().to_owned();
        cx.emit(Wants::Search);
        self.search.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| this.search_now(cx));
        }));
        cx.notify();
    }

    /// Puts `text` into the box, as if it had been typed, and searches for it.
    pub fn fill(&mut self, text: &str, cx: &mut Context<Self>) {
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
        if !search.asked.is_empty()
            && let Some(Clearing { toast, window, .. }) = search.clearing.take()
        {
            // The others are forgotten with this one, and nothing brings them back.
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| Toast::dismiss(toast, window, cx));
            });
        }
        self.shared.bridge.search(&search.asked);
        if search.asked.is_empty() {
            search.rows.clear();
            search.results.clear();
            search.shown_for.clear();
        } else {
            self.shared.bridge.load_rows(Field::Search, 0..ALL);
        }
        cx.notify();
    }

    pub fn read(&mut self) {
        let search = &mut self.search;
        if search.asked.is_empty() {
            return;
        }
        search.rows = self.shared.bridge.read(|model| model.search_rows());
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

    fn clear_searches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bridge = self.shared.bridge.clone();
        bridge.hide_searches(true);
        let this = cx.entity();
        let toast = Toast::new("Searches cleared")
            .action("Undo", move |_, cx| {
                this.update(cx, |this, cx| this.show_searches_again(cx));
            })
            .show(window, cx);
        self.search.clearing = Some(Clearing {
            toast,
            window: window.window_handle(),
            _ends: cx.spawn(async move |_, cx| {
                cx.background_executor().timer(WAITS).await;
                bridge.forget_searches();
            }),
        });
        // The button that had them is gone.
        cx.emit(Wants::Keys);
        cx.notify();
    }

    fn show_searches_again(&mut self, cx: &mut Context<Self>) {
        self.search.clearing = None;
        self.shared.bridge.hide_searches(false);
        cx.notify();
    }

    /// What was searched for before, to search for again.
    fn searched(&self, all: Vec<String>, cx: &mut Context<Self>) -> AnyElement {
        let again = all.into_iter().enumerate().map(|(at, text)| {
            Button::new(("again", at))
                .variant(ButtonVariant::Outline)
                .max_w_full()
                .child(div().truncate().child(text.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.emit(Wants::Keys);
                    this.fill(&text, cx);
                }))
        });
        let again: Vec<_> = again.collect();
        ScrollArea::new("searched")
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .px(px(MARGIN))
                    .pb(self.shared.now.foot())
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
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.clear_searches(window, cx);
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
                this.shared.bridge.search("");
                this.search.asked.clear();
                this.search_now(cx);
            }))
    }
}

impl Drawn for SearchPage {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let search = &self.search;
        let empty = |title: String, about: &'static str| {
            alone(
                EmptyState::new(title)
                    .icon(Icon::new(IconName::Search))
                    .description(about),
            )
        };
        if search.typed.is_empty() {
            let before = self.shared.bridge.searched();
            if before.is_empty() {
                return empty(
                    "Search every addon at once".into(),
                    "By name or by who's in it. Each film and series shows once, however many \
                     addons have it.",
                );
            }
            return self.searched(before, cx);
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
            let silent = troubled(&search.rows);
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
        let silent = troubled(&search.rows);
        let count = match &silent[..] {
            [] => count,
            names => format!("{count}. {}", silence(names)),
        };
        let head = head(count)
            .children((!silent.is_empty()).then(|| self.search_again(ButtonSize::Xs, cx)));
        let foot = self.shared.now.foot();
        let (page, _) = search.grid.draw(
            "search-page",
            search.results.len(),
            (head, 44.0),
            None,
            foot,
            |at, size, focus, window, cx| {
                let title = &search.results[at].title;
                let mut card = self.shared.grid_card("found", title, size, focus, cx);
                card.note = Some(kind_and_year(title));
                self.shared.with_title_menu(card, title, None, window, cx)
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
    use std::{cell::RefCell, rc::Rc};

    use super::*;
    use crate::stage::Stage;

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

    #[gpui::test]
    fn tells_a_link_from_words(cx: &mut gpui::TestAppContext) {
        let mut stage = Stage::new(cx, |shared, _, cx| SearchPage::new(shared, cx));
        let mut types = |text: &str| {
            let text = text.to_owned();
            stage.change(move |page, _, cx| page.typed(text, cx))
        };
        assert!(matches!(types("velvet")[..], [Wants::Search]));
        let link = "stremio:///detail/movie/tt0000001";
        assert!(matches!(types(link)[..], [Wants::Pasted(_)]));
        stage.change(|page, _, _| assert_eq!(page.search.typed(), ""));
    }

    #[gpui::test]
    fn cleared_searches_come_back_until_the_next_one(cx: &mut gpui::TestAppContext) {
        let mut stage = Stage::new(cx, |shared, _, cx| SearchPage::new(shared, cx));
        let mut searched = |text: &str| {
            let text = text.to_owned();
            stage.change(move |page, _, cx| {
                page.fill(&text, cx);
                page.fill("", cx);
            });
        };
        searched("velvet");
        searched("amber");
        let before = |stage: &mut Stage<SearchPage>| {
            let all = Rc::new(RefCell::new(vec![]));
            let told = all.clone();
            stage.change(move |page, _, _| *told.borrow_mut() = page.shared.bridge.searched());
            all.take()
        };
        assert_eq!(before(&mut stage), ["amber", "velvet"]);
        stage.press("forget-searches");
        assert!(before(&mut stage).is_empty());
        // As Undo does.
        stage.change(|page, _, cx| page.show_searches_again(cx));
        assert_eq!(before(&mut stage), ["amber", "velvet"]);

        stage.press("forget-searches");
        stage.change(|page, _, cx| {
            page.fill("silent", cx);
            assert!(page.search.clearing.is_none(), "it still offers to undo it");
            page.fill("", cx);
        });
        assert_eq!(before(&mut stage), ["silent"]);
    }
}
