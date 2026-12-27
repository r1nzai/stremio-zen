//! The black beside a picture of another shape than the window's. There's nothing there for glass to
//! be seen by, and on a wide film that's where the bar lies. A newer mpv can put its picture there
//! too, enlarged and soft. It does while the bar shows, and what isn't behind the bar is covered
//! with black again here, so that it's only seen through the glass.

use std::time::{Duration, Instant};

use gpui::{
    Bounds, ContentMask, IntoElement, Pixels, Size, Window, black, canvas, fill,
    linear_color_stop as stop, linear_gradient, point, prelude::*, px, quad, size,
};
use player::{BESIDE, Scale};

use super::{Watch, bar::bar_place, glass::BLUR};
use crate::look::round_card;

/// The cover is on the screen this long before mpv puts anything under it, and this long after mpv
/// was told to take it away.
const BEFORE: Duration = Duration::from_millis(50);
const AFTER: Duration = Duration::from_millis(200);
/// It gets this much darker towards the window's edge: light goes only so far.
const FALLS: f32 = 0.1;

/// How wide the black is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Beside {
    /// It's above and below, not left and right.
    above: bool,
    first: Pixels,
    /// Below, or right. A pixel more than the other can be.
    last: Pixels,
}

impl Beside {
    /// Beside a picture so large, with all of it shown in `view`: to the pixel as mpv works it out.
    /// None if there's hardly any.
    fn of(picture: (u32, u32), view: Size<Pixels>, scale: f32) -> Option<Self> {
        let device = |side: Pixels| (f32::from(side) * scale).round();
        let (across, down) = (device(view.width), device(view.height));
        let (width, height) = (picture.0.max(1) as f32, picture.1.max(1) as f32);
        let as_high = (across / width * height).floor();
        let above = as_high <= down;
        let left = if above {
            down - as_high
        } else {
            across - (down / height * width).floor()
        };
        let first = (left / 2.0).floor();
        (first >= 2.0).then_some(Self {
            above,
            first: px(first / scale),
            last: px((left - first) / scale),
        })
    }

    /// The two strips, and so much `more` of the picture beside each.
    fn strips(self, view: Size<Pixels>, more: Pixels) -> [Bounds<Pixels>; 2] {
        let Size { width, height } = view;
        let (first, last) = (self.first + more, self.last + more);
        if self.above {
            [
                Bounds::new(Default::default(), size(width, first)),
                Bounds::new(point(px(0.0), height - last), size(width, last)),
            ]
        } else {
            [
                Bounds::new(Default::default(), size(first, height)),
                Bounds::new(point(width - last, px(0.0)), size(last, height)),
            ]
        }
    }
}

/// Where that is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Fill {
    #[default]
    Black,
    /// Covered since then, and mpv isn't told yet.
    Covered(Beside, Instant),
    There(Beside),
    /// mpv was told then to make it black.
    Going(Beside, Instant),
}

impl Fill {
    pub(super) fn is_there(self) -> bool {
        self != Self::Black
    }

    fn beside(self) -> Option<Beside> {
        match self {
            Self::Black => None,
            Self::Covered(beside, _) | Self::There(beside) | Self::Going(beside, _) => Some(beside),
        }
    }

    /// What's next, with `wanted` to be there.
    fn next(self, wanted: Option<Beside>, now: Instant) -> Self {
        match (self, wanted) {
            (Self::Black | Self::Going(..), Some(beside)) => Self::Covered(beside, now),
            (Self::Covered(_, since), Some(beside)) if now - since < BEFORE => {
                Self::Covered(beside, since)
            }
            (Self::Covered(..) | Self::There(_), Some(beside)) => Self::There(beside),
            (Self::There(beside), None) => Self::Going(beside, now),
            (Self::Going(beside, since), None) if now - since < AFTER => Self::Going(beside, since),
            (_, None) => Self::Black,
        }
    }
}

impl Watch {
    /// The black that the bar lies on, if mpv can put something else there.
    pub(super) fn under_the_bar(&self, window: &Window) -> Option<Beside> {
        let state = &self.state;
        if !state.has_glass || !state.fills_beside || self.scale != Scale::Fit {
            return None;
        }
        let view = window.viewport_size();
        let beside = Beside::of(state.size?, view, window.scale_factor())?;
        let bar = bar_place(window);
        let strips = beside.strips(view, px(0.0));
        strips
            .iter()
            .any(|strip| strip.intersects(&bar))
            .then_some(beside)
    }

    /// How far up subtitles go to be on the picture, in pixels: the cover would be over them.
    pub(super) fn above_the_black(&self, window: &Window) -> Pixels {
        self.under_the_bar(window).map_or(
            px(0.0),
            |beside| if beside.above { beside.last } else { px(0.0) },
        )
    }

    /// Has mpv fill `wanted`, or make it black again. Says whether there's more to do soon.
    pub(super) fn fill_beside(&self, wanted: Option<Beside>, scale: f32) -> bool {
        let mut fill = self.glass.fill.borrow_mut();
        let next = fill.next(wanted, Instant::now());
        let (was, is) = (
            matches!(*fill, Fill::There(_)),
            matches!(next, Fill::There(_)),
        );
        if was != is
            && let Some(player) = &self.player
        {
            player.fill_beside(is.then_some(BLUR * scale));
        }
        *fill = next;
        matches!(next, Fill::Covered(..) | Fill::Going(..))
    }

    /// Black over what mpv fills, but for the glass of the bar.
    pub(super) fn cover_beside(&self, cx: &gpui::App) -> Option<impl IntoElement + use<>> {
        let beside = self.glass.fill.borrow().beside()?;
        let (glass, round) = (self.glass.clone(), round_card(cx));
        Some(
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let view = window.viewport_size();
                    let (bar, seen) = (glass.bar.get(), glass.seen());
                    let strips = beside.strips(view, px(0.0));
                    // A pixel of the picture is covered too, in case mpv sees its edge there. Under
                    // the glass that would be seen.
                    let covers = beside.strips(view, px(1.0));
                    for (at, (strip, cover)) in strips.into_iter().zip(covers).enumerate() {
                        if !strip.intersects(&bar) {
                            window.paint_quad(fill(cover, black()));
                            continue;
                        }
                        let mask = Some(ContentMask { bounds: cover });
                        window.with_content_mask(mask, |window| around(bar, round, cover, window));
                        let mask = Some(ContentMask { bounds: strip });
                        window.with_content_mask(mask, |window| {
                            // From the picture's edge outwards.
                            let (from, over, inner, angle) = match (beside.above, at) {
                                (true, 0) => {
                                    let inner = strip.bottom() - bar.bottom();
                                    (strip.size.height, bar.size.height, inner, 0.0)
                                }
                                (true, _) => {
                                    let inner = bar.top() - strip.top();
                                    (strip.size.height, bar.size.height, inner, 180.0)
                                }
                                (false, 0) => {
                                    let inner = strip.right() - bar.right();
                                    (strip.size.width, bar.size.width, inner, 270.0)
                                }
                                (false, _) => {
                                    let inner = bar.left() - strip.left();
                                    (strip.size.width, bar.size.width, inner, 90.0)
                                }
                            };
                            let dark = |share: f32| {
                                let far = (inner + over * share) / from;
                                let kept = BESIDE - FALLS * far.clamp(0.0, 1.0);
                                stop(black().opacity(1.0 - seen * kept), share)
                            };
                            let edge = (-inner / over).clamp(0.0, 1.0);
                            window.paint_quad(quad(
                                bar,
                                round,
                                linear_gradient(angle, dark(edge), dark(1.0)),
                                px(0.0),
                                black(),
                                gpui::BorderStyle::Solid,
                            ));
                        });
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

/// Black over all of `all` but `hole`, which has round corners.
fn around(hole: Bounds<Pixels>, round: Pixels, all: Bounds<Pixels>, window: &mut Window) {
    let far = all.union(&hole.dilate(round));
    let mut black_from = |from: gpui::Point<Pixels>, to: gpui::Point<Pixels>| {
        window.paint_quad(fill(Bounds::from_corners(from, to), black()));
    };
    black_from(far.origin, point(far.right(), hole.top()));
    black_from(point(far.left(), hole.bottom()), far.bottom_right());
    black_from(
        point(far.left(), hole.top()),
        point(hole.left(), hole.bottom()),
    );
    black_from(
        point(hole.right(), hole.top()),
        point(far.right(), hole.bottom()),
    );
    // What's left are its corners: inside a border as thick as they're round, they're round too.
    window.paint_quad(quad(
        hole.dilate(round),
        round * 2.0,
        gpui::transparent_black(),
        round,
        black(),
        gpui::BorderStyle::Solid,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_black() {
        let view = size(px(2560.0), px(1440.0));
        let wide = Beside::of((1920, 804), view, 1.0).unwrap();
        assert_eq!((wide.first, wide.last), (px(184.0), px(184.0)));
        let [above, below] = wide.strips(view, px(1.0));
        assert_eq!(above.bottom(), px(185.0));
        assert_eq!((below.top(), below.bottom()), (px(1255.0), px(1440.0)));
        let tall = Beside::of((1440, 1080), view, 1.0).unwrap();
        assert!(!tall.above);
        assert_eq!(tall.strips(view, px(0.0))[1].left(), px(2240.0));
        assert_eq!(Beside::of((1920, 1080), view, 1.0), None);
        // An odd one is below, as mpv has it.
        let odd = Beside::of((1920, 803), view, 1.0).unwrap();
        assert_eq!((odd.first, odd.last), (px(185.0), px(185.0)));
        let odd = Beside::of((1920, 801), view, 1.0).unwrap();
        assert_eq!(odd.first + odd.last, px(372.0));
        let odd = Beside::of((1280, 535), size(px(1280.0), px(720.0)), 1.0).unwrap();
        assert_eq!((odd.first, odd.last), (px(92.0), px(93.0)));
        // 1920 x 1078 is as good as that.
        assert_eq!(Beside::of((1920, 1078), view, 1.0), None);
    }

    #[test]
    fn is_covered_before_and_after() {
        let beside = Beside::of((1920, 804), size(px(2560.0), px(1440.0)), 1.0);
        let start = Instant::now();
        let later = |ms| start + Duration::from_millis(ms);
        let covered = Fill::Black.next(beside, start);
        assert!(covered.is_there() && !matches!(covered, Fill::There(_)));
        assert_eq!(covered.next(beside, later(20)), covered);
        // Gone again before mpv heard of it.
        assert_eq!(covered.next(None, later(20)), Fill::Black);
        let there = covered.next(beside, later(60));
        assert!(matches!(there, Fill::There(_)));
        let going = there.next(None, later(100));
        assert!(matches!(going, Fill::Going(..)));
        assert_eq!(going.next(None, later(200)), going);
        assert!(matches!(going.next(beside, later(200)), Fill::Covered(..)));
        assert_eq!(going.next(None, later(400)), Fill::Black);
    }
}
