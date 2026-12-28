//! Posters in lines that fill the width, however many there are: only those in view are drawn.
//! Search, Library and Discover are one each.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    rc::Rc,
};

use bridge::Shape;
use gpui::{
    AnyElement, App, Div, FocusHandle, IntoElement, KeyDownEvent, Pixels, ScrollHandle,
    SharedString, Window, div, point, prelude::*, px,
};
use zen::{ScrollArea, VirtualList, virtual_rows};

use crate::{
    card,
    look::{MARGIN, TOP},
    shelf::GAP,
    waits,
};

/// Under a line of posters.
const UNDER: f32 = 20.0;
/// From the title bar to what's first on the page.
const ABOVE: f32 = 24.0;

/// Where a grid is, kept from one frame to the next.
#[derive(Clone, Default)]
pub struct Grid {
    scroll: ScrollHandle,
    /// Of the posters that had one, by their place.
    focus: Rc<RefCell<HashMap<usize, FocusHandle>>>,
    laid: Rc<Cell<Laid>>,
    /// The poster that had the focus as it was drawn last.
    had: Rc<Cell<Option<usize>>>,
}

/// How it was laid out last.
#[derive(Clone, Copy, Default)]
struct Laid {
    count: usize,
    columns: usize,
    /// A line's height, and what's above the first.
    line: f32,
    head: f32,
}

/// What's above the posters of Library and Discover: their choices, in one line or two.
pub fn head_height(one_line: bool) -> f32 {
    if one_line { 100.0 } else { 152.0 }
}

/// [`virtual_rows`] of a list that starts lower on its page, at most `above`: so much more is
/// drawn over those in view.
pub fn rows_below(
    above: Pixels,
    scroll: &ScrollHandle,
    count: usize,
    height: Pixels,
    window: &Window,
) -> VirtualList {
    let mut rows = virtual_rows(scroll, count, height, window);
    let more = (above / height).ceil() as usize;
    rows.range.start = rows.range.start.saturating_sub(more);
    rows.before = height * rows.range.start as f32;
    rows
}

/// How many posters fit in `room`, and how wide and high each is: a little wider than a poster
/// anywhere else, to fill the line.
fn lay(room: f32) -> (usize, f32, f32) {
    let least = card::width(Shape::Poster);
    let columns = (((room + GAP) / (least + GAP)) as usize).max(1);
    let w = ((room + GAP) / columns as f32 - GAP).floor();
    (columns, w, (w * 1.5).floor())
}

/// Where a key goes from `at`. None where there's nowhere to go.
fn onward(key: &str, at: usize, columns: usize, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let to = match key {
        "left" => at.checked_sub(1)?,
        "right" => at + 1,
        "up" => at.checked_sub(columns)?,
        // The last line may not reach as far.
        "down" if at / columns < last / columns => (at + columns).min(last),
        "home" => 0,
        "end" => last,
        _ => return None,
    };
    (to <= last && to != at).then_some(to)
}

impl Grid {
    /// `count` posters under `head`, which is `head_height` tall; `poster` makes the one at a place,
    /// of a size, with the focus it's to take; `tail` follows the last. Also says which were drawn.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        id: &'static str,
        count: usize,
        (head, head_height): (Div, f32),
        tail: Option<AnyElement>,
        foot: Pixels,
        mut poster: impl FnMut(usize, (f32, f32), FocusHandle, &mut Window, &mut App) -> AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> (AnyElement, Range<usize>) {
        let room = f32::from(window.viewport_size().width) - 2.0 * MARGIN;
        let (columns, w, h) = lay(room);
        let line = h + UNDER;
        self.laid.set(Laid {
            count,
            columns,
            line,
            head: TOP + ABOVE + head_height,
        });
        let shown = virtual_rows(&self.scroll, count.div_ceil(columns), px(line), window);
        let drawn = shown.range.start * columns..(shown.range.end * columns).min(count);
        // Those far away are made again when they're needed.
        let kept =
            |at: &usize, focus: &mut FocusHandle| drawn.contains(at) || focus.is_focused(window);
        self.focus.borrow_mut().retain(kept);
        self.had.set(self.focused(window));
        // One that was scrolled away still hears the keys, for itself and for the window.
        let away = self.had.get().filter(|at| !drawn.contains(at));
        let away = away.map(|at| div().track_focus(&self.handle(at, cx)));
        let lines: Vec<_> = shown
            .range
            .clone()
            .map(|at| {
                let from = at * columns;
                let to = (from + columns).min(count);
                div()
                    .h(px(line))
                    .flex()
                    .items_start()
                    .gap(px(GAP))
                    .children(
                        (from..to)
                            .map(|at| poster(at, (w, h), self.handle(at, cx), window, cx))
                            .collect::<Vec<_>>(),
                    )
            })
            .collect();
        let keys = self.clone();
        let whole = ScrollArea::new(SharedString::from(id))
            .track_scroll(&self.scroll)
            .size_full()
            .child(
                div()
                    .px(px(MARGIN))
                    .pt(px(TOP + ABOVE))
                    .pb(foot)
                    .child(head.h(px(head_height)))
                    .child(
                        div()
                            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                                if !event.keystroke.modifiers.modified()
                                    && keys.go(&event.keystroke.key, window, cx)
                                {
                                    cx.stop_propagation();
                                }
                            })
                            .children(away)
                            .child(div().h(shown.before))
                            .children(lines)
                            .child(div().h(shown.after)),
                    )
                    .children(tail),
            )
            .into_any_element();
        (whole, drawn)
    }

    /// The same page while its posters are on their way.
    pub fn waiting(
        &self,
        id: &'static str,
        (head, head_height): (Div, f32),
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let room = window.viewport_size();
        let (columns, w, h) = lay(f32::from(room.width) - 2.0 * MARGIN);
        let lines = (f32::from(room.height) / (h + UNDER)).ceil() as usize;
        let poster = |line: usize| {
            move |at: usize| {
                let name = SharedString::from(format!("{id}-{line}-{at}"));
                waits::poster(name, (w, h), cx)
            }
        };
        let line = |at: usize| {
            div()
                .flex_none()
                .h(px(h + UNDER))
                .flex()
                .gap(px(GAP))
                .children((0..columns).map(poster(at)))
        };
        let inside = div()
            .px(px(MARGIN))
            .pt(px(TOP + ABOVE))
            .child(head.h(px(head_height)))
            .children((0..lines).map(line));
        // In the same place as with posters, or what's in the head would lose the focus and what
        // it keeps.
        div()
            .size_full()
            .overflow_hidden()
            .child(
                ScrollArea::new(SharedString::from(id))
                    .size_full()
                    .child(inside),
            )
            .into_any_element()
    }

    fn handle(&self, at: usize, cx: &App) -> FocusHandle {
        let mut all = self.focus.borrow_mut();
        all.entry(at)
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn focused(&self, window: &Window) -> Option<usize> {
        let all = self.focus.borrow();
        let mut all = all.iter();
        Some(*all.find(|(_, focus)| focus.is_focused(window))?.0)
    }

    /// Moves the focus by an arrow, Home or End. Whether there was anywhere to go.
    fn go(&self, key: &str, window: &mut Window, cx: &mut App) -> bool {
        let at = self.focused(window);
        let laid = self.laid.get();
        let Some(to) = at.and_then(|at| onward(key, at, laid.columns, laid.count)) else {
            return false;
        };
        self.focus_on(to, window, cx);
        true
    }

    /// Goes to the first poster, from what's above them. Whether there is one.
    pub fn enter(&self, window: &mut Window, cx: &mut App) -> bool {
        if self.focused(window).is_some() || self.laid.get().count == 0 {
            return false;
        }
        self.focus_on(0, window, cx);
        true
    }

    /// Gives the focus back to the poster that had it when the page was left.
    pub fn come_back(&self, window: &mut Window, cx: &mut App) {
        let all = self.focus.borrow();
        if let Some(focus) = self.had.get().and_then(|at| all.get(&at)) {
            focus.focus(window, cx);
        }
    }

    /// Takes the focus to a poster, and it into view.
    pub fn focus_on(&self, at: usize, window: &mut Window, cx: &mut App) {
        let laid = self.laid.get();
        if at >= laid.count {
            return;
        }
        let top = laid.head + (at / laid.columns) as f32 * laid.line;
        let view = f32::from(self.scroll.bounds().size.height);
        let now = -f32::from(self.scroll.offset().y);
        let to = now
            .max(top + laid.line - view)
            // The title bar is over it.
            .min(top - TOP - ABOVE)
            .max(0.0);
        self.scroll.set_offset(point(px(0.0), px(-to)));
        self.handle(at, cx).focus(window, cx);
        window.refresh();
    }

    /// For other posters than those it had.
    pub fn begin_again(&self) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.focus.borrow_mut().clear();
        self.had.take();
    }
}

/// `page`, which has no posters, with why in the middle of it. What's chosen stays in reach.
pub fn over(page: AnyElement, why: impl IntoElement) -> AnyElement {
    div()
        .relative()
        .size_full()
        .child(page)
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(300.0))
                .flex()
                .justify_center()
                .child(why),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::{self, Only, Stage};

    #[test]
    fn fills_the_line() {
        for room in [656.0, 1256.0, 2496.0] {
            let (columns, w, _) = lay(room);
            let left = room - (columns as f32 * (w + GAP) - GAP);
            assert!((0.0..columns as f32).contains(&left), "{room}: {left}");
            assert!((168.0..260.0).contains(&w), "{room}: {w}");
        }
        assert_eq!(lay(50.0).0, 1);
    }

    #[test]
    fn arrows_go_where_theres_a_poster() {
        // Three lines of five, the last with two.
        let go = |key, at| onward(key, at, 5, 12);
        assert_eq!(go("right", 4), Some(5));
        assert_eq!(go("left", 0), None);
        assert_eq!(go("down", 1), Some(6));
        assert_eq!(go("down", 9), Some(11));
        assert_eq!(go("down", 10), None);
        assert_eq!(go("right", 11), None);
        assert_eq!(go("up", 3), None);
        assert_eq!(go("up", 11), Some(6));
        assert_eq!((go("home", 7), go("end", 7)), (Some(0), Some(11)));
        assert_eq!(onward("right", 0, 5, 0), None);
    }

    #[gpui::test]
    fn posters_come_where_something_stood_for_them(cx: &mut gpui::TestAppContext) {
        let waits = Rc::new(Cell::new(true));
        let asked = waits.clone();
        let mut stage = Stage::new(cx, move |shared, _, _| {
            let (grid, shared) = (Grid::default(), shared.clone());
            Only(Box::new(move |window, cx| {
                let head = (div(), head_height(true));
                if asked.get() {
                    return grid.waiting("wait", head, window, cx);
                }
                let title = stage::title("tt1", "movie", "Paper Harbour");
                let poster = |at: usize, size, focus, window: &mut Window, cx: &mut App| {
                    let card = shared.grid_card(&format!("at{at}"), &title, size, focus, cx);
                    shared.with_title_menu(card, &title, None, window, cx)
                };
                grid.draw("there", 60, head, None, px(0.0), poster, window, cx)
                    .0
            }))
        });
        for scale in [70, 100, 130] {
            card::set_scale(scale);
            for wide in [2560.0, 1600.0, 720.0] {
                stage.resize(wide);
                waits.set(true);
                stage.change(|_, _, cx| cx.notify());
                let before = stage.places(&["wait-0-0", "wait-0-1", "wait-1-0"]);
                waits.set(false);
                stage.change(|_, _, cx| cx.notify());
                let there = stage.places(&["at0-movie-tt1", "at1-movie-tt1"]);
                assert_eq!(before[..2], there, "{scale} at {wide}");
                let columns = lay(wide - 2.0 * MARGIN).0;
                let under = &*format!("at{columns}-movie-tt1").leak();
                assert_eq!(before[2..], stage.places(&[under]), "{scale} at {wide}");
            }
        }
        card::set_scale(100);
    }
}
