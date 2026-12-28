//! The arrow keys, on every page: from what has the focus to the nearest thing that way. What has
//! its own use for them (a grid of posters, a list, a slider, a text field) takes them first.

use gpui::{App, Bounds, FocusHandle, Pixels, Window, px};

use crate::look::TOP;

/// More stops than any page has.
const MOST: usize = 2000;
/// Two that stand together may share so much of their edges.
const EDGE: f32 = 4.0;
/// What holds so many others is a pane.
const PANE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    pub fn of(key: &str) -> Option<Self> {
        Some(match key {
            "left" => Self::Left,
            "right" => Self::Right,
            "up" => Self::Up,
            "down" => Self::Down,
            _ => return None,
        })
    }
}

/// Everything Tab goes to, and where it is.
fn stops(window: &mut Window, cx: &mut App) -> Vec<(FocusHandle, Bounds<Pixels>)> {
    let before = window.focused(cx);
    let mut all: Vec<(FocusHandle, Bounds<Pixels>)> = vec![];
    for _ in 0..MOST {
        // GPUI doesn't list them, but goes from each to the next.
        window.focus_next(cx);
        let Some(next) = window.focused(cx) else {
            break;
        };
        if all.iter().any(|(stop, _)| *stop == next) || before.as_ref() == Some(&next) {
            break;
        }
        if let Some(bounds) = window.focus_bounds(&next) {
            all.push((next, bounds));
        }
    }
    match before {
        Some(before) => before.focus(window, cx),
        None => window.blur(cx),
    }
    all
}

/// Takes the focus to the nearest thing that way. Whether there is one.
pub fn go(way: Way, window: &mut Window, cx: &mut App) -> bool {
    let from = window.focused(cx);
    let Some(from) = from.and_then(|focused| window.focus_bounds(&focused)) else {
        return false;
    };
    let all = stops(window, cx);
    let places: Vec<_> = all.iter().map(|(_, bounds)| *bounds).collect();
    let Some(to) = nearest(from, &places, way) else {
        return false;
    };
    all[to].0.focus(window, cx);
    true
}

/// Takes the focus to what's first on the page, under the title bar. Whether there is anything.
pub fn enter(window: &mut Window, cx: &mut App) -> bool {
    let view = window.viewport_size().height;
    let all = stops(window, cx);
    let counts = that_count(&all.iter().map(|(_, at)| *at).collect::<Vec<_>>());
    let first = all
        .into_iter()
        .zip(counts)
        .filter_map(|(stop, counts)| counts.then_some(stop))
        .filter(|(_, at)| at.top() >= px(TOP) && at.top() < view)
        .min_by_key(|(_, at)| (f32::from(at.top()) as i32 / 24, f32::from(at.left()) as i32));
    let Some((first, _)) = first else {
        return false;
    };
    first.focus(window, cx);
    true
}

/// Which of `all` is nearest to `from`, that `way`.
fn nearest(from: Bounds<Pixels>, all: &[Bounds<Pixels>], way: Way) -> Option<usize> {
    // The title bar lies over the page: from under it, it's for when nothing on the page is left.
    let in_bar = |at: &Bounds<Pixels>| at.top() >= px(0.0) && at.bottom() <= px(TOP);
    let counts = that_count(all);
    let best = |bar: bool| {
        all.iter()
            .enumerate()
            .filter(|(n, at)| in_bar(at) == bar && counts[*n])
            .filter_map(|(n, at)| Some((n, far(from, *at, way)?)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(n, _)| n)
    };
    if in_bar(&from) {
        best(true).or_else(|| best(false))
    } else {
        best(false).or_else(|| best(true))
    }
}

fn holds(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer != inner
        && outer.left() <= inner.left()
        && outer.top() <= inner.top()
        && outer.right() >= inner.right()
        && outer.bottom() >= inner.bottom()
}

/// Which of `all` the arrows go to at all. Not a whole pane of things, and not a button inside a
/// card or a row: that's Tab's, or somebody on their way along would press it.
fn that_count(all: &[Bounds<Pixels>]) -> Vec<bool> {
    let is_pane = |one| all.iter().filter(|other| holds(one, **other)).count() >= PANE;
    let things: Vec<_> = all.iter().filter(|one| !is_pane(**one)).collect();
    all.iter()
        .map(|one| things.contains(&one) && !things.iter().any(|thing| holds(**thing, *one)))
        .collect()
}

/// How far `to` is, that way: what's beside the way counts more than what's along it. None if it
/// isn't that way at all.
fn far(from: Bounds<Pixels>, to: Bounds<Pixels>, way: Way) -> Option<f32> {
    let n = f32::from;
    let sideways = matches!(way, Way::Left | Way::Right);
    // Along the way as if it went to the right, and across it.
    let span = |at: Bounds<Pixels>| match way {
        Way::Right => (n(at.left()), n(at.right())),
        Way::Left => (-n(at.right()), -n(at.left())),
        Way::Down => (n(at.top()), n(at.bottom())),
        Way::Up => (-n(at.bottom()), -n(at.top())),
    };
    let beside = |at: Bounds<Pixels>| match sideways {
        true => (n(at.top()), n(at.bottom())),
        false => (n(at.left()), n(at.right())),
    };
    let ((start, end), (to_start, to_end)) = (span(from), span(to));
    let ((low, high), (to_low, to_high)) = (beside(from), beside(to));
    let across = (to_low - high).max(low - to_high).max(0.0);
    let along = if to_start >= end - EDGE {
        (to_start - end).max(0.0)
    } else if sideways && holds(to, from) && to_start + to_end > start + end {
        // From a button in a row, back to the row.
        0.0
    } else {
        return None;
    };
    // Sideways it stays in its line.
    if sideways && across > 0.0 {
        return None;
    }
    let aside = (to_low - low)
        .abs()
        .min(((to_low + to_high) - (low + high)).abs() / 2.0);
    Some(along + 3.0 * across + 0.2 * aside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn at(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn goes_to_what_is_nearest_that_way() {
        let bar = at(20.0, 8.0, 90.0, 40.0);
        let above = at(32.0, 60.0, 168.0, 252.0);
        let row = [
            at(32.0, 380.0, 168.0, 252.0),
            at(216.0, 380.0, 168.0, 252.0),
            at(400.0, 380.0, 168.0, 252.0),
        ];
        let all = [bar, above, row[0], row[1], row[2]];
        assert_eq!(nearest(row[1], &all, Way::Right), Some(4));
        assert_eq!(nearest(row[1], &all, Way::Left), Some(2));
        assert_eq!(nearest(row[2], &all, Way::Right), None);
        // To what's over it, though it's further than the title bar when it's scrolled away.
        assert_eq!(nearest(row[0], &all, Way::Up), Some(1));
        let scrolled = at(32.0, -230.0, 168.0, 252.0);
        assert_eq!(nearest(above, &[bar, scrolled], Way::Up), Some(1));
        assert_eq!(nearest(above, &[bar], Way::Up), Some(0));
        assert_eq!(nearest(bar, &all, Way::Down), Some(1));
        // To the one that's under it, and not the nearest corner.
        assert_eq!(
            nearest(at(230.0, 60.0, 100.0, 40.0), &all, Way::Down),
            Some(3)
        );
    }

    #[test]
    fn goes_to_rows_and_not_to_the_buttons_in_them() {
        let rows = [at(20.0, 100.0, 700.0, 80.0), at(20.0, 190.0, 700.0, 80.0)];
        let marks = [at(660.0, 120.0, 40.0, 40.0), at(660.0, 210.0, 40.0, 40.0)];
        let pane = at(800.0, 90.0, 400.0, 70.0);
        let all = [rows[0], marks[0], rows[1], marks[1], pane];
        // Past its own button, which is for Tab.
        assert_eq!(nearest(rows[0], &all, Way::Right), Some(4));
        assert_eq!(nearest(marks[0], &all, Way::Right), Some(4));
        assert_eq!(nearest(marks[0], &all, Way::Left), Some(0));
        assert_eq!(nearest(rows[0], &all, Way::Down), Some(2));
        assert_eq!(nearest(pane, &all, Way::Left), Some(0));
        let around = at(10.0, 90.0, 720.0, 400.0);
        let all = [&all[..], &[around]].concat();
        assert_eq!(nearest(pane, &all, Way::Left), Some(0));
    }
}
