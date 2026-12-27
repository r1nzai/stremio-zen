//! The coloured parts of the bar light the glass round them: the play button, and what's filled of
//! the timeline and the volume. Faint, in Zen's glow, and it moves with them.

use std::cell::Cell;

use gpui::{
    Bounds, ContentMask, Hsla, IntoElement, Pixels, Point, Window, canvas, point, prelude::*, px,
    size,
};
use player::LOUDEST;
use zen::{ActiveTheme, css_shadow};

use super::Watch;

/// Between the times at a timeline's ends and its track, and what a track leaves free at its ends
/// for half a handle. As Zen has them.
const GAP: f32 = 12.0;
const END: f32 = 8.0;

/// Where they are in the window.
#[derive(Default)]
pub(super) struct Lights {
    timeline: Cell<Bounds<Pixels>>,
    /// The timeline without the times at its ends.
    track: Cell<Bounds<Pixels>>,
    volume: Cell<Bounds<Pixels>>,
    play: Cell<Bounds<Pixels>>,
}

#[derive(Clone, Copy)]
pub(super) enum Lit {
    Timeline,
    Volume,
    Play,
}

impl Lights {
    fn of(&self, lit: Lit) -> &Cell<Bounds<Pixels>> {
        match lit {
            Lit::Timeline => &self.timeline,
            Lit::Volume => &self.volume,
            Lit::Play => &self.play,
        }
    }

    pub(super) fn on_track(&self, at: Point<Pixels>) -> bool {
        self.track.get().contains(&at)
    }
}

impl Watch {
    /// In what gives the light: remembers where that is.
    pub(super) fn gives_light(&self, lit: Lit) -> impl IntoElement + use<> {
        let glass = self.glass.clone();
        canvas(
            move |bounds, _, _| glass.lights.of(lit).set(bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Their light, under them in the glass.
    pub(super) fn light(&self, cx: &gpui::App) -> impl IntoElement + use<> {
        let state = &self.state;
        let (time, whole) = (state.time, state.duration.unwrap_or(0.0));
        // The timeline tells where it's dragged to only once it's let go.
        let dragged = self.pointer.filter(|_| self.drags_time).map(|at| at.x);
        let loud = if state.muted {
            0.0
        } else {
            (state.volume / LOUDEST) as f32
        };
        let length = zen::format_duration(whole).chars().count() as f32;
        let t = cx.theme().tokens;
        let (glow, much) = (t.glow, t.glow_k());
        let glass = self.glass.clone();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                // GPUI draws what can't be seen too, and soft light takes long.
                if glass.seen() == 0.0 {
                    return;
                }
                let (lights, color) = (&glass.lights, |alpha: f32| glow.color(alpha * much));
                let inside = Some(ContentMask { bounds });
                window.with_content_mask(inside, |window| {
                    let play = lights.play.get();
                    window.paint_drop_shadows(
                        play,
                        px(t.radius).into(),
                        &[
                            css_shadow(color(0.14), 0.0, 0.0, 28.0, 0.0, false),
                            css_shadow(color(0.22), 0.0, 0.0, 72.0, 6.0, false),
                        ],
                    );
                    if whole > 0.0 {
                        let font = window
                            .text_system()
                            .resolve_font(&window.text_style().font());
                        let digit = window.text_system().ch_advance(font, px(12.0));
                        let aside = digit.unwrap_or(px(8.0)) * length + px(GAP);
                        let mut track = lights.timeline.get();
                        track.origin.x += aside;
                        track.size.width -= aside * 2.0;
                        lights.track.set(track);
                        let share = match dragged {
                            Some(x) => (x - track.left()) / track.size.width,
                            None => (time / whole) as f32,
                        };
                        along(track, share, &color, window);
                    }
                    along(lights.volume.get(), loud, &color, window);
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

/// Under so much of `track`.
fn along(track: Bounds<Pixels>, share: f32, color: &impl Fn(f32) -> Hsla, window: &mut Window) {
    let run = track.size.width - px(END * 2.0);
    let share = share.clamp(0.0, 1.0);
    if share == 0.0 || run <= px(0.0) {
        return;
    }
    // As thick as the track is: a shadow is left out under what casts it.
    let half = px(2.0);
    let filled = Bounds::new(
        point(track.left(), track.center().y - half),
        size(px(END) + run * share, half * 2.0),
    );
    window.paint_drop_shadows(
        filled,
        half.into(),
        &[css_shadow(color(0.36), 0.0, 0.0, 44.0, 5.0, false)],
    );
}
