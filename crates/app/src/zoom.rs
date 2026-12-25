//! The whole app, larger or smaller than the system has it.

use bridge::Bridge;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Style, Window, point, px, relative,
};

use crate::root::Root;

/// In percent, as the official app has them.
pub const STEPS: [u8; 5] = [75, 100, 125, 150, 175];

pub fn of(bridge: &Bridge) -> f32 {
    let percent = bridge.read(|model| model.zoom());
    // Another app may have written anything.
    f32::from(if STEPS.contains(&percent) {
        percent
    } else {
        100
    }) / 100.0
}

/// The step that's `by` from the one nearest to `now`.
fn step(now: f32, by: isize) -> u8 {
    let near = |percent: &u8| ((f32::from(*percent) / 100.0 - now).abs() * 1000.0) as u32;
    let at = (0..STEPS.len())
        .min_by_key(|at| near(&STEPS[*at]))
        .unwrap_or(1);
    STEPS[at.saturating_add_signed(by).min(STEPS.len() - 1)]
}

/// What `draw` makes, over the whole window and `zoom` times as large. It's made in there too, so
/// that it measures the window in its own sizes.
pub fn zoomed(
    zoom: f32,
    draw: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
) -> Zoomed {
    Zoomed {
        zoom,
        draw: Some(Box::new(draw)),
    }
}

type Draw = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

pub struct Zoomed {
    zoom: f32,
    draw: Option<Draw>,
}

impl Element for Zoomed {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let draw = self.draw.take()?;
        let room = bounds
            .size
            .map(|side| AvailableSpace::Definite(side / self.zoom));
        Some(window.with_zoom(self.zoom, |window| {
            let mut drawn = draw(window, cx);
            drawn.prepaint_as_root(point(px(0.0), px(0.0)), room, window, cx);
            drawn
        }))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        drawn: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(drawn) = drawn {
            window.with_zoom(self.zoom, |window| drawn.paint(window, cx));
        }
    }
}

impl Root {
    pub fn zoom_by(&mut self, steps: isize, cx: &mut Context<Self>) {
        self.set_zoom(step(self.zoom, steps), cx);
    }

    pub fn set_zoom(&mut self, percent: u8, cx: &mut Context<Self>) {
        self.zoom = f32::from(percent) / 100.0;
        self.bridge.set_zoom(percent);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_within_what_there_is() {
        assert_eq!(step(1.0, 1), 125);
        assert_eq!(step(1.0, -1), 75);
        assert_eq!(step(0.75, -1), 75);
        assert_eq!(step(1.75, 1), 175);
    }
}
