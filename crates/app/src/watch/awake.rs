//! When the controls and the pointer show, and when they go.

use std::time::Duration;

use gpui::{
    Context, DispatchPhase, IntoElement, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, canvas, prelude::*, px,
};
use player::Phase;

use super::{Watch, bar::bar_place};
use crate::frame::TOP;

/// The controls go this long after the pointer stops.
const LINGER: Duration = Duration::from_millis(2500);

/// Whether the controls show after something was done. `quietly` is a seek or another volume,
/// mostly by the arrow keys.
fn shows_after(before: bool, quietly: bool) -> bool {
    before || !quietly
}

impl Watch {
    /// Shows the controls, and has them go again.
    pub(super) fn wake(&mut self, cx: &mut Context<Self>) {
        self.controls = shows_after(self.controls, false);
        self.show_pointer(true);
        self.linger(cx);
        cx.notify();
    }

    /// After something was changed that says itself what it did, in a line of its own. Then they
    /// only stay longer if they show, and aren't brought back if they don't.
    pub(super) fn stay_awake(&mut self, cx: &mut Context<Self>) {
        if shows_after(self.controls, true) {
            self.wake(cx);
        }
        cx.notify();
    }

    /// Hides them once nobody has done anything for a while, and the pointer with them.
    pub(super) fn linger(&mut self, cx: &mut Context<Self>) {
        self.hide = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LINGER).await;
                let used = this.update(cx, |this, cx| {
                    if this.in_use() {
                        return true;
                    }
                    let still = this.state.phase == Phase::Showing && !this.state.paused;
                    if still && !this.is_small() {
                        this.controls = false;
                        this.show_pointer(false);
                        cx.notify();
                    }
                    false
                });
                if !used.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// Whether the controls are being used, or could be at any moment.
    pub(super) fn in_use(&self) -> bool {
        self.side.is_some() || self.pressed || self.on_controls || self.tabbed_to
    }

    /// The one place that says whether the pointer shows.
    pub(super) fn show_pointer(&self, show: bool) {
        #[cfg(windows)]
        if let Some(video) = &self.video {
            video.hide_pointer(!show);
        }
        #[cfg(not(windows))]
        let _ = show;
    }

    /// Hears the pointer over everything: the picture hears nothing of it while it's on the bar.
    pub(super) fn hear_pointer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let (moves, presses, lets_go) = (this.clone(), this.clone(), this.clone());
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moves.update(cx, |this, cx| {
                            // Windows also tells of moves that weren't any.
                            if this.pointer.replace(event.position) == Some(event.position) {
                                return;
                            }
                            let at = event.position;
                            this.on_controls = at.y < px(TOP) || bar_place(window).contains(&at);
                            this.pressed = event.pressed_button.is_some();
                            this.wake(cx);
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = presses.update(cx, |this, cx| {
                            this.pressed = true;
                            this.drags_time = this.glass.lights.on_track(event.position);
                            // A press on one says so after this.
                            this.choosing = false;
                            this.wake(cx);
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = lets_go.update(cx, |this, cx| {
                            this.pressed = false;
                            this.drags_time = false;
                            this.wake(cx);
                            // What was clicked doesn't keep the keys: after a click on the volume
                            // the arrows would be the slider's.
                            cx.defer_in(window, |this, window, cx| {
                                if !this.is_small() && !this.choosing {
                                    this.focus.focus(window, cx);
                                }
                            });
                        });
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = this.update(cx, |this, _| {
                            this.pointer = None;
                            this.on_controls = false;
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_keys_dont_bring_the_bar_back() {
        assert!(!shows_after(false, true));
        assert!(shows_after(true, true));
        assert!(shows_after(false, false));
    }
}
