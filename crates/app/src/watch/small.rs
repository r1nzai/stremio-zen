//! The small player: what plays in a corner of the pages, into it and out of it again. Where it is
//! and how it's dragged is in `mini.rs`.

use gpui::{
    AnyElement, Background, Bounds, Context, CursorStyle, DispatchPhase, Div, FontWeight,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, Window,
    black, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, white,
};
use player::Phase;
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, Icon, IconName, Spinner, TextSize, ZenTextExt,
};

use super::{FADE, Happened, PATIENCE, Watch};
use crate::{
    look::{ink, round, round_card},
    mini::Mini,
};

impl Watch {
    /// How much of the bottom of a page the small one covers.
    pub fn covers(&self, window: &Window) -> Pixels {
        self.mini.as_ref().map_or(px(0.0), |mini| {
            mini.place.covers(window.viewport_size(), self.aspect())
        })
    }

    /// What Back does. What's playing plays on in a corner; what isn't, goes.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() || self.is_small() {
            return;
        }
        // mpv doesn't always call a seek to the very end the end.
        let over = |whole| self.state.time > whole - 1.0;
        if self.state.phase != Phase::Showing || self.state.duration.is_some_and(over) {
            return self.close(window, cx);
        }
        self.keep();
        self.let_go(cx);
        self.leave_fullscreen(window);
        self.close_side(cx);
        // There's no bar for the subtitles to be clear of.
        self.lifted = 0.0;
        self.look();
        self.mini = Some(Mini::at(self.place));
        self.hide = None;
        self.pointed_at = false;
        self.show_pointer(true);
        cx.emit(Happened::Shrunk);
        cx.notify();
    }

    /// Gives it the whole window again.
    pub fn grow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.player.is_none() {
            return;
        }
        if self.outside.is_some() {
            return self.come_inside(cx);
        }
        self.fill(window, cx);
    }

    /// All of the app's window is its own.
    pub(super) fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mini) = self.mini.take() {
            self.place = mini.place;
            self.was_fullscreen = window.is_fullscreen();
        }
        self.controls = true;
        self.focus.focus(window, cx);
        self.linger(cx);
        cx.emit(Happened::Grown);
        cx.notify();
    }

    /// Where the pages mustn't be drawn, and puts the picture there.
    pub fn hole(&self, window: &Window) -> Option<Bounds<Pixels>> {
        self.player.as_ref()?;
        let at = self.mini.as_ref()?.now(self.aspect(), window);
        #[cfg(windows)]
        if let Some(under) = &self.under {
            // The page round it is there to be seen.
            under.stands_in(None);
            let device =
                |length: Pixels| (f32::from(length) * window.scale_factor()).round() as i32;
            under.place(Some(player::window::Part {
                x: device(at.left()),
                y: device(at.top()),
                width: device(at.size.width),
                height: device(at.size.height),
            }));
        }
        Some(at)
    }

    /// In its corner: the picture, and over it a few buttons while it's pointed at.
    pub(super) fn small(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (Some(at), Some(mini)) = (self.hole(window), &self.mini) else {
            return div().into_any_element();
        };
        let t = cx.theme().tokens;
        let state = &self.state;
        let playing = state.phase == Phase::Showing && !state.paused;
        let waits = state.buffering && self.waiting_since.is_some_and(|s| s.elapsed() > PATIENCE);
        let failed = matches!(state.phase, Phase::Failed(_));
        let held = mini.is_held();
        let busy = self.pointed_at || held || self.mini_focus.contains_focused(window, cx);
        let seen = if busy || state.paused || failed {
            1.0
        } else {
            0.0
        };
        self.new_glass(seen > 0.0, window, cx);
        let button = |id: &'static str, label: &'static str, icon: Icon| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .color(ink())
                .size(ButtonSize::IconSm)
                .label(label)
                .child(icon.size(px(18.0)))
        };
        // Its buttons are pressed without taking hold of it.
        let apart = || div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let (grip_right, grip_bottom) = mini.place.grip();
        let grip = div()
            .id("size")
            .absolute()
            .size(px(18.0))
            .map(|g| if grip_right { g.right_0() } else { g.left_0() })
            .map(|g| if grip_bottom { g.bottom_0() } else { g.top_0() })
            .cursor(if grip_right == grip_bottom {
                CursorStyle::ResizeUpLeftDownRight
            } else {
                CursorStyle::ResizeUpRightDownLeft
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(mini) = &mut this.mini {
                        mini.hold(event.position, at, true);
                    }
                }),
            );
        div()
            .id("mini")
            .role(Role::Region)
            .aria_label(format!("Playing: {}", self.asked.name))
            .track_focus(&self.mini_focus)
            .absolute()
            .left(at.left())
            .top(at.top())
            .w(at.size.width)
            .h(at.size.height)
            .rounded(round_card(cx))
            .text_color(white())
            // The page behind still scrolls.
            .block_mouse_except_scroll()
            .cursor(CursorStyle::PointingHand)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.pointed_at = *over;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if let Some(mini) = &mut this.mini {
                        mini.hold(event.position, at, false);
                        cx.notify();
                    }
                }),
            )
            .when(failed, |whole| whole.bg(black()))
            .child(
                div()
                    .id("mini-controls")
                    .absolute()
                    .inset_0()
                    .rounded(round_card(cx))
                    .bg(shade())
                    .transition(FADE, zen::ease::out())
                    .opacity(seen)
                    .child(
                        div()
                            .absolute()
                            .top(px(6.0))
                            .left(px(14.0))
                            .right(px(6.0))
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text(TextSize::Sm)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(if failed {
                                        "This one stopped".to_owned()
                                    } else {
                                        self.asked.name.clone()
                                    }),
                            )
                            .child(
                                apart()
                                    .flex()
                                    .map(|under| self.on_film(under, round(cx), true, cx))
                                    .child(
                                        button(
                                            "outside",
                                            "Picture in picture",
                                            Icon::path("outside.svg"),
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.go_outside(cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        button(
                                            "grow",
                                            "Back to the player",
                                            Icon::path("fullscreen.svg"),
                                        )
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.grow(window, cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        button("stop", "Stop", Icon::new(IconName::XMark))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.close(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .when(!failed && !waits, |over| {
                        over.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    apart()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .p(px(4.0))
                                        .map(|under| self.on_film(under, round(cx), true, cx))
                                        .children(self.episode_button(
                                            false,
                                            ButtonSize::IconSm,
                                            cx,
                                        ))
                                        .child(
                                            Button::new("small-pause")
                                                .size(ButtonSize::IconLg)
                                                .label(if playing { "Pause" } else { "Play" })
                                                .child(
                                                    Icon::new(if playing {
                                                        IconName::Pause
                                                    } else {
                                                        IconName::Play
                                                    })
                                                    .size(px(22.0)),
                                                )
                                                .on_click(
                                                    cx.listener(|this, _, _, cx| this.pause(cx)),
                                                ),
                                        )
                                        .children(self.episode_button(
                                            true,
                                            ButtonSize::IconSm,
                                            cx,
                                        )),
                                ),
                        )
                    }),
            )
            .children(waits.then(waiting))
            .child(self.how_far(cx))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(round_card(cx))
                    .border_1()
                    .border_color(t.tint.color(0.16)),
            )
            .child(grip)
            .child(self.follow_pointer(cx))
            .child(self.tell_glass(at.origin, at.size, cx))
            .into_any_element()
    }

    /// A thin line at the foot of a small picture.
    pub(super) fn how_far(&self, cx: &mut Context<Self>) -> Div {
        let done = (self.share() as f32).clamp(0.0, 1.0);
        div()
            .absolute()
            .left(px(12.0))
            .right(px(12.0))
            .bottom(px(8.0))
            .h(px(3.0))
            .rounded_full()
            // Seen on a white picture and on a black one.
            .bg(rgb(0x5c5c5c))
            .child(
                div().h_full().w(relative(done)).rounded_full().bg(cx
                    .theme()
                    .tokens
                    .primary
                    .color(1.0)),
            )
    }

    /// While it's held, hears the pointer wherever that goes. It listens before that too: a tap
    /// can let go before the next frame is drawn.
    pub(super) fn follow_pointer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let moves = this.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moves.update(cx, |this, cx| {
                            let aspect = this.aspect();
                            if let Some(mini) = &mut this.mini
                                && mini.drag(event.position, aspect)
                            {
                                cx.notify();
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = this.update(cx, |this, cx| {
                            if !this.mini.as_ref().is_some_and(Mini::is_held) {
                                return;
                            }
                            let aspect = this.aspect();
                            let pressed = this
                                .mini
                                .as_mut()
                                .is_some_and(|mini| mini.release(aspect, window));
                            if pressed {
                                this.grow(window, cx);
                            }
                            cx.notify();
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

/// Behind the buttons on a small picture: darkest where its name is.
pub(super) fn shade() -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(black().opacity(0.72), 0.0),
        linear_color_stop(black().opacity(0.2), 0.6),
    )
}

/// A spinner that's seen on a white picture too.
pub(super) fn turning(size: f32) -> Div {
    div()
        .p(px(size / 4.0))
        .rounded_full()
        .bg(black().opacity(0.6))
        .child(Spinner::new().size(px(size)).color(white()))
}

/// In the middle of a small picture that waits for more.
pub(super) fn waiting() -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(turning(28.0))
}
