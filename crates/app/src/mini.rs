//! The small player that floats in a corner while its owner looks around: where it is, and the
//! hole in the page that the picture shows through.
//!
//! The picture lies below what the app draws (see `player::window`), so a page over it would hide
//! it. Rather than draw the picture in the page, the page isn't drawn where the picture is.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayerEffects, LayoutId, Pixels, Point, Size, Window, black, bounds, point, px, quad, size,
    transparent_black,
};
use serde::{Deserialize, Serialize};
use zen::ease;

use crate::frame::TOP;
use crate::look::round_card;

/// From the window's edges, and from the bars.
const MARGIN: f32 = 20.0;
const NARROWEST: f32 = 240.0;
const WIDEST: f32 = 720.0;
/// Never more than this much of the room, however small the window gets.
const SHARE: f32 = 0.6;
const GLIDE: Duration = Duration::from_millis(220);
/// The pointer goes this far before a press is a drag.
const SLACK: f32 = 5.0;

/// Which corner it's in, and how wide it was made.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    right: bool,
    bottom: bool,
    width: f32,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            right: true,
            bottom: true,
            width: 380.0,
        }
    }
}

impl Place {
    /// Where that is in a window of `view`, for a picture `aspect` times as wide as it's tall.
    pub fn bounds(&self, view: Size<Pixels>, aspect: f32) -> Bounds<Pixels> {
        let room = room(view);
        let widest = WIDEST
            .min(f32::from(room.size.width) * SHARE)
            .min(f32::from(room.size.height) * SHARE * aspect);
        let width = px(self.width.max(NARROWEST).min(widest).round());
        let height = px((f32::from(width) / aspect).round());
        let x = if self.right {
            room.right() - width
        } else {
            room.left()
        };
        let y = if self.bottom {
            room.bottom() - height
        } else {
            room.top()
        };
        bounds(point(x, y), size(width, height))
    }

    /// The corner nearest to where it was let go.
    fn nearest(&mut self, dropped: Bounds<Pixels>, view: Size<Pixels>) {
        let (middle, room) = (dropped.center(), room(view).center());
        self.right = middle.x > room.x;
        self.bottom = middle.y > room.y;
    }

    /// How much of the bottom of a page it covers, at rest.
    pub fn covers(&self, view: Size<Pixels>, aspect: f32) -> Pixels {
        if self.bottom {
            view.height - self.bounds(view, aspect).top()
        } else {
            px(0.0)
        }
    }

    /// Whether the corner it's sized by is at its right, and at its bottom: the one across from
    /// the corner it's in.
    pub fn grip(&self) -> (bool, bool) {
        (!self.right, !self.bottom)
    }
}

fn room(view: Size<Pixels>) -> Bounds<Pixels> {
    Bounds::from_corners(
        point(px(MARGIN), px(TOP + MARGIN)),
        point(view.width - px(MARGIN), view.height - px(MARGIN)),
    )
}

/// What the pointer is doing with it.
#[derive(Clone, Copy)]
struct Held {
    from: Point<Pixels>,
    was: Bounds<Pixels>,
    now: Point<Pixels>,
    /// By its corner, to size it.
    sizing: bool,
    moved: bool,
}

/// Its place, and it on its way there.
#[derive(Default)]
pub struct Mini {
    pub place: Place,
    held: Option<Held>,
    /// Let go here, at this time.
    left: Option<(Bounds<Pixels>, Instant)>,
}

impl Mini {
    pub fn at(place: Place) -> Self {
        Self {
            place,
            ..Self::default()
        }
    }

    /// Where to draw it now; asks for another frame while it's on its way.
    pub fn now(&self, aspect: f32, window: &Window) -> Bounds<Pixels> {
        let view = window.viewport_size();
        let home = self.place.bounds(view, aspect);
        if let Some(held) = self.held.filter(|held| held.moved && !held.sizing) {
            return Bounds {
                origin: held.was.origin + (held.now - held.from),
                size: held.was.size,
            };
        }
        let Some((from, since)) = self.left else {
            return home;
        };
        let t = (since.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.0);
        if t < 1.0 {
            window.request_animation_frame();
        }
        let t = ease::out()(t);
        Bounds {
            origin: from.origin + (home.origin - from.origin) * t,
            size: home.size,
        }
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn hold(&mut self, at: Point<Pixels>, was: Bounds<Pixels>, sizing: bool) {
        self.held = Some(Held {
            from: at,
            was,
            now: at,
            sizing,
            moved: false,
        });
        self.left = None;
    }

    /// The pointer went to `at`, still holding it. Whether that changes anything.
    pub fn drag(&mut self, at: Point<Pixels>, aspect: f32) -> bool {
        let Some(held) = &mut self.held else {
            return false;
        };
        held.now = at;
        let by = at - held.from;
        held.moved |= by.magnitude() as f32 > SLACK;
        if held.sizing && held.moved {
            // By whichever way it was pulled more.
            let (right, bottom) = self.place.grip();
            let across = f32::from(by.x) * if right { 1.0 } else { -1.0 };
            let down = f32::from(by.y) * if bottom { 1.0 } else { -1.0 } * aspect;
            let by = if across.abs() > down.abs() {
                across
            } else {
                down
            };
            self.place.width = (f32::from(held.was.size.width) + by).clamp(NARROWEST, WIDEST);
        }
        held.moved
    }

    /// Lets go. Whether it was only pressed, and not dragged anywhere.
    pub fn release(&mut self, aspect: f32, window: &Window) -> bool {
        let here = self.now(aspect, window);
        let Some(held) = self.held.take() else {
            return false;
        };
        if held.moved && !held.sizing {
            self.place.nearest(here, window.viewport_size());
            self.left = Some((here, Instant::now()));
        }
        !held.moved && !held.sizing
    }
}

/// `child` with nothing of it drawn inside `hole`, whose corners are rounded.
pub fn with_hole(child: impl IntoElement, hole: Bounds<Pixels>) -> WithHole {
    WithHole {
        child: child.into_any_element(),
        hole,
    }
}

pub struct WithHole {
    child: AnyElement,
    hole: Bounds<Pixels>,
}

impl Element for WithHole {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        whole: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let hole = self.hole;
        let round = round_card(cx);
        window.paint_masked_effects(
            LayerEffects::default(),
            |window| self.child.paint(window, cx),
            // What shows is a frame round the hole, so thick that it covers all the rest. The
            // corners inside a frame are as round as those outside, less its thickness.
            |window| {
                let thick = (whole.size.width + whole.size.height) * 2.0;
                window.paint_quad(quad(
                    hole.dilate(thick),
                    thick + round,
                    transparent_black(),
                    thick,
                    black(),
                    gpui::BorderStyle::Solid,
                ));
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 16.0 / 9.0;

    fn view(width: f32, height: f32) -> Size<Pixels> {
        size(px(width), px(height))
    }

    #[test]
    fn stays_in_its_corner_as_the_window_changes() {
        let place = Place::default();
        for view in [
            view(1320.0, 840.0),
            view(2560.0, 1440.0),
            view(720.0, 480.0),
        ] {
            let at = place.bounds(view, WIDE);
            assert_eq!(at.right(), view.width - px(MARGIN));
            assert_eq!(at.bottom(), view.height - px(MARGIN));
            assert!(at.left() >= px(MARGIN) && at.top() >= px(TOP), "{at:?}");
        }
    }

    #[test]
    fn keeps_the_pictures_shape_and_leaves_room() {
        let tall = Place::default().bounds(view(1320.0, 840.0), 9.0 / 16.0);
        let shape = f32::from(tall.size.width) / f32::from(tall.size.height);
        assert!((shape - 9.0 / 16.0).abs() < 0.01, "{tall:?}");
        let covered = Place::default().covers(view(1320.0, 840.0), 9.0 / 16.0);
        assert_eq!(covered, tall.size.height + px(MARGIN));
        assert!(tall.size.height <= room(view(1320.0, 840.0)).size.height * SHARE + px(1.0));
    }

    #[test]
    fn goes_to_the_corner_its_let_go_near() {
        let view = view(1320.0, 840.0);
        let mut mini = Mini::default();
        let home = mini.place.bounds(view, WIDE);
        let left_top = bounds(point(px(120.0), px(90.0)), home.size);
        mini.place.nearest(left_top, view);
        let now = mini.place.bounds(view, WIDE);
        assert_eq!((now.left(), now.top()), (px(MARGIN), px(TOP + MARGIN)));
    }

    #[test]
    fn a_press_isnt_a_drag_and_the_grip_sizes_it() {
        let view = view(1320.0, 840.0);
        let mut mini = Mini::default();
        let home = mini.place.bounds(view, WIDE);
        let at = home.center();
        mini.hold(at, home, false);
        assert!(!mini.drag(at + point(px(2.0), px(1.0)), WIDE));
        assert!(mini.drag(at + point(px(-40.0), px(0.0)), WIDE));

        // In the bottom right corner it's sized by its top left one: pulled out, it grows.
        mini.hold(home.origin, home, true);
        mini.drag(home.origin - point(px(100.0), px(10.0)), WIDE);
        let larger = mini.place.bounds(view, WIDE);
        assert_eq!(larger.size.width, home.size.width + px(100.0));
        assert_eq!(larger.right(), home.right());
        // And no smaller than can be used.
        mini.drag(home.origin + point(px(900.0), px(0.0)), WIDE);
        assert_eq!(mini.place.bounds(view, WIDE).size.width, px(NARROWEST));
    }
}
