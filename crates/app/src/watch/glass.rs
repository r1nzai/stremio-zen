//! What lies over the film: glass, with the picture soft behind it and bent at its edges. The film
//! is what mpv draws, so mpv is told where the glass is and does that part
//! (`player/src/glass.rs`). Here's the rest: a little tint, the light on its edge, and Zen's own
//! light that follows the pointer along that. Without an mpv that can, it's darker instead.

use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, IntoElement, PathBuilder, Pixels, RenderOnce, Styled, Window, canvas,
    div, linear_color_stop as stop, linear_gradient_stops, point, prelude::*, px,
    transparent_black, white,
};
use player::Pane;
use zen::GlowEdgeExt;

use super::{FADE, Watch, light::Lights};
use crate::look::OnPicture;

/// As soft as Zen's own `glass_blur`.
const BLUR: f32 = 18.0;

/// The panes there are, from one frame to the next.
#[derive(Default)]
pub(super) struct Glass {
    /// Those of the frame that's being drawn.
    now: RefCell<Vec<Pane>>,
    told: RefCell<player::Glass>,
    fades: RefCell<Fade>,
    pub(super) lights: Lights,
}

impl Glass {
    /// How much of the controls is there.
    pub(super) fn seen(&self) -> f32 {
        self.fades.borrow_mut().now().0
    }

    /// Another mpv has to be told all of it.
    pub(super) fn forget(&self) {
        self.told.take();
    }
}

/// The controls come and go with GPUI's own transition. This is where that is now.
#[derive(Default)]
struct Fade {
    from: f32,
    to: f32,
    since: Option<Instant>,
}

impl Fade {
    /// How much is there after `passed`, as `zen::ease::out` has it.
    fn at(&self, passed: Duration) -> f32 {
        let way = (passed.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        self.from + (self.to - self.from) * zen::ease::out()(way)
    }

    fn turn(&mut self, to: f32) {
        if self.to != to {
            let at = self.since.map_or(self.to, |since| self.at(since.elapsed()));
            (self.from, self.to, self.since) = (at, to, Some(Instant::now()));
        }
    }

    /// Where it is, and whether it's still on its way.
    fn now(&mut self) -> (f32, bool) {
        let Some(since) = self.since else {
            return (self.to, false);
        };
        if since.elapsed() >= FADE {
            self.since = None;
            return (self.to, false);
        }
        (self.at(since.elapsed()), true)
    }
}

impl Watch {
    /// Begins a frame. `seen` is whether the controls are to show.
    pub(super) fn new_glass(&self, seen: bool, window: &Window, cx: &Context<Self>) {
        self.glass.now.borrow_mut().clear();
        let mut fades = self.glass.fades.borrow_mut();
        fades.turn(if seen { 1.0 } else { 0.0 });
        if cx.reduce_motion() {
            fades.since = None;
        }
        if fades.now().1 {
            window.request_animation_frame();
        }
    }

    /// Glass round `element`, over the film. What `fades` goes with the controls.
    pub(super) fn on_film<E>(&self, element: E, round: Pixels, fades: bool, cx: &gpui::App) -> E
    where
        E: Styled + ParentElement,
    {
        let element = element.rounded(round);
        let element = if self.state.has_glass {
            element.on_glass(cx)
        } else {
            element.on_picture(cx)
        };
        element.child(self.pane(round, fades))
    }

    /// Has the film soft behind what this is put in, and Zen's light on its edge.
    pub(super) fn pane(&self, round: Pixels, fades: bool) -> impl IntoElement + use<> {
        let (glass, has_glass) = (self.glass.clone(), self.state.has_glass);
        let is_seen = !fades || glass.seen() > 0.0;
        let soft = canvas(
            move |bounds, window, _| {
                let scale = window.scale_factor();
                let device = |length: Pixels| f32::from(length) * scale;
                let seen = if fades { glass.seen() } else { 1.0 };
                glass.now.borrow_mut().push(Pane {
                    x: device(bounds.left()),
                    y: device(bounds.top()),
                    width: device(bounds.size.width),
                    height: device(bounds.size.height),
                    round: device(round),
                    seen,
                });
            },
            move |bounds, _, window, _| {
                if has_glass {
                    edge(bounds, round, window);
                }
            },
        )
        .absolute()
        .inset_0();
        let light = (has_glass && is_seen).then_some(EdgeLight { round });
        div().absolute().inset_0().child(soft).children(light)
    }

    /// Tells mpv of the panes in this frame, if they've changed. `corner` is where its window
    /// begins in this one, and `size` how large it is.
    pub(super) fn tell_glass(
        &self,
        corner: gpui::Point<Pixels>,
        size: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                let scale = window.scale_factor();
                let device = |length: Pixels| f32::from(length) * scale;
                let _ = this.update(cx, |this, _| {
                    let mut panes = this.glass.now.take();
                    for pane in &mut panes {
                        pane.x -= device(corner.x);
                        pane.y -= device(corner.y);
                    }
                    panes.retain(|pane| pane.seen > 0.0);
                    let now = player::Glass {
                        panes,
                        window: (device(size.width), device(size.height)),
                        blur: BLUR * scale,
                        scale,
                    };
                    let mut told = this.glass.told.borrow_mut();
                    let changed = *told != now && !(told.panes.is_empty() && now.panes.is_empty());
                    // The last step of a fade is drawn once that's over.
                    let fades = || this.glass.fades.borrow_mut().now().1;
                    if changed
                        && let Some(player) = &this.player
                        && !(player.is_slow() && fades())
                    {
                        player.set_glass(&now);
                        *told = now;
                    }
                });
            },
        )
        .absolute()
        .size(px(0.0))
    }
}

/// Zen's light near the pointer, along the edge of a pane. Zen draws it in a part's border, and
/// clear glass has none of its own: this is one that can't be seen, for the light alone. Zen
/// lights what's just inside the border, so this one lies just outside the pane.
#[derive(IntoElement)]
struct EdgeLight {
    round: Pixels,
}

impl RenderOnce for EdgeLight {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .absolute()
            .inset(px(-1.0))
            .rounded(self.round)
            .border_1()
            .border_color(transparent_black())
            .glow_edge(window)
    }
}

/// The light on the edge of a pane: most of it from above.
fn edge(bounds: Bounds<Pixels>, round: Pixels, window: &mut Window) {
    let b = bounds.inset(px(0.5));
    let r = (round - px(0.5)).max(px(0.0));
    let corner = point(r, r);
    let mut line = PathBuilder::stroke(px(1.0));
    line.move_to(point(b.left() + r, b.top()));
    for (to, end) in [
        (point(b.right() - r, b.top()), point(b.right(), b.top() + r)),
        (
            point(b.right(), b.bottom() - r),
            point(b.right() - r, b.bottom()),
        ),
        (
            point(b.left() + r, b.bottom()),
            point(b.left(), b.bottom() - r),
        ),
        (point(b.left(), b.top() + r), point(b.left() + r, b.top())),
    ] {
        line.line_to(to);
        line.arc_to(corner, px(0.0), false, true, end);
    }
    line.close();
    if let Ok(line) = line.build() {
        let light = |at, much| stop(white().opacity(much), at);
        window.paint_path(
            line,
            linear_gradient_stops(
                180.0,
                &[light(0.0, 0.26), light(0.5, 0.1), light(1.0, 0.12)],
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_round_from_where_it_is() {
        let mut fade = Fade::default();
        assert_eq!(fade.now(), (0.0, false));
        fade.turn(1.0);
        assert!(fade.now().1);
        assert_eq!(fade.at(FADE), 1.0);
        let half = fade.at(FADE / 2);
        assert!(half > 0.2 && half < 1.0);
        fade.since = Some(Instant::now() - FADE);
        assert_eq!(fade.now(), (1.0, false));
        // Back again before it had come at all.
        fade.turn(0.0);
        assert_eq!((fade.from, fade.to), (1.0, 0.0));
    }
}
