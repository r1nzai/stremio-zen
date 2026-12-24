//! Picture in picture: what plays in a small window of its own, over those of other apps too,
//! while the app shows its pages or is minimized. mpv's window moves under this one, and back.

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, ClickEvent, Context, CursorStyle, DispatchPhase,
    DisplayId, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    Pixels, Point, ResizeEdge, Role, Size, TitlebarOptions, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, black, bounds, canvas, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, size, white,
};
use player::Phase;
use serde::{Deserialize, Serialize};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, Icon, IconName, Spinner, TextSize, Toast, Tone,
    ZenTextExt,
};

use super::{FADE, Happened, PATIENCE, Watch};
use crate::{
    look::{round, words},
    remembered::change,
};

const USUAL: f32 = 420.0;
const LEAST: f32 = 240.0;
const MOST: f32 = 1600.0;
/// From the edges of the screen, the first time.
const APART: f32 = 24.0;
/// The window is taken by its edges this far in.
const EDGE: f32 = 8.0;
/// The pointer goes this far before a press moves the window.
const SLACK: f64 = 4.0;

/// Where it was, and how wide.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    x: f32,
    y: f32,
    width: f32,
}

impl Place {
    fn bounds(self, aspect: f32) -> Bounds<Pixels> {
        let width = self.width.clamp(LEAST, MOST);
        bounds(point(px(self.x), px(self.y)), shape(width, aspect))
    }
}

fn shape(width: f32, aspect: f32) -> Size<Pixels> {
    size(px(width.round()), px((width / aspect).round()))
}

/// Where it opens: where it was, if all of it is still on a display, and else at the bottom right
/// of `home`, which is the app's.
fn opens_at<T: Copy>(
    place: Option<Place>,
    aspect: f32,
    displays: &[(T, Bounds<Pixels>)],
    home: Option<(T, Bounds<Pixels>)>,
) -> (Bounds<Pixels>, Option<T>) {
    let was = place.map(|place| place.bounds(aspect));
    let on = was.and_then(|was| {
        let whole = |display: &Bounds<Pixels>| {
            display.contains(&was.origin) && display.contains(&was.bottom_right())
        };
        displays.iter().find(|(_, display)| whole(display))
    });
    if let (Some(was), Some((id, _))) = (was, on) {
        return (was, Some(*id));
    }
    let width = place.map_or(USUAL, |place| place.width.clamp(LEAST, MOST));
    let Some((id, home)) = home.or(displays.first().copied()) else {
        return (bounds(point(px(0.0), px(0.0)), shape(width, aspect)), None);
    };
    // Never most of a small screen.
    let widest = f32::from(home.size.width) * 0.5;
    let size = shape(width.min(widest.max(LEAST)), aspect);
    let corner = home.bottom_right() - point(px(APART), px(APART));
    (
        bounds(corner - point(size.width, size.height), size),
        Some(id),
    )
}

/// Its window, while it's out.
pub(super) struct Outside {
    window: AnyWindowHandle,
    pointed_at: bool,
    /// Pressed here, and neither moved nor let go since.
    pressed: Option<Point<Pixels>>,
    aspect: f32,
}

impl Watch {
    pub fn is_outside(&self) -> bool {
        self.outside.is_some()
    }

    /// Whether `window` is the small one, or was.
    pub(super) fn is_out_in(&self, window: &Window) -> bool {
        window.window_handle().window_id() != self.home.window_id()
    }

    /// Out of the app's window, into one of its own.
    pub(super) fn go_outside(&mut self, cx: &mut Context<Self>) {
        if self.outside.is_some() || self.player.is_none() || self.state.phase != Phase::Showing {
            return;
        }
        let aspect = self.aspect();
        let displays: Vec<_> = cx.displays();
        let displays: Vec<_> = displays
            .iter()
            .map(|display| (display.id(), display.visible_bounds()))
            .collect();
        let (watch, home) = (cx.entity(), self.home);
        let place = crate::remembered::looks(&self.bridge).outside;
        // The app's window is being drawn or pressed right now.
        cx.defer(move |cx| {
            let on = home.update(cx, |_, window, cx| {
                watch.update(cx, |this, _| this.leave_fullscreen(window));
                let display = window.display(cx)?;
                Some((display.id(), display.visible_bounds()))
            });
            let (at, display) = opens_at(place, aspect, &displays, on.ok().flatten());
            open(watch, home, at, display, cx);
        });
    }

    /// The window is there: the picture goes to it.
    fn went_outside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let aspect = self.aspect();
        #[cfg(windows)]
        if let Some(under) = &self.under {
            let moved = super::handle(window)
                .map_err(|error| error.0)
                .and_then(|small| {
                    let moved = under.move_under(small, Some(aspect));
                    moved.map_err(|error| error.to_string())
                });
            if let Err(error) = moved {
                tracing::error!("the picture stays in the app's window: {error}");
            }
        }
        self.keep();
        self.close_side(cx);
        self.lifted = 0.0;
        self.look();
        self.hide = None;
        self.show_pointer(true);
        if let Some(mini) = self.mini.take() {
            self.place = mini.place;
        }
        self.outside = Some(Outside {
            window: window.window_handle(),
            pointed_at: false,
            pressed: None,
            aspect,
        });
        window.on_window_should_close(cx, {
            let this = cx.weak_entity();
            move |_, cx| {
                let _ = this.update(cx, |this, cx| this.stop(cx));
                false
            }
        });
        self.outside_focus.focus(window, cx);
        cx.observe_window_bounds(window, |this, window, _| {
            if this.outside.is_none() || !this.is_out_in(window) {
                return;
            }
            let at = window.bounds();
            let place = Place {
                x: at.origin.x.into(),
                y: at.origin.y.into(),
                width: at.size.width.into(),
            };
            change(&this.bridge, |looks| looks.outside = Some(place));
        })
        .detach();
        cx.emit(Happened::Shrunk);
        cx.notify();
    }

    /// Back into the app's window, all of it, and that to the front.
    pub(super) fn come_inside(&mut self, cx: &mut Context<Self>) {
        let (this, home) = (cx.weak_entity(), self.home);
        cx.defer(move |cx| {
            let _ = home.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    let Some(outside) = this.outside.take() else {
                        return;
                    };
                    #[cfg(windows)]
                    if let (Some(under), Ok(app)) = (&this.under, super::handle(window))
                        && let Err(error) = under.move_under(app, None)
                    {
                        tracing::error!("the picture didn't come back: {error}");
                    }
                    window.set_background_appearance(WindowBackgroundAppearance::Transparent);
                    window.activate_window();
                    shut(outside.window, cx);
                    this.fill(window, cx);
                });
            });
        });
    }

    /// Stops it from the small window.
    fn stop(&mut self, cx: &mut Context<Self>) {
        let (this, home) = (cx.weak_entity(), self.home);
        cx.defer(move |cx| {
            let _ = home.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.close(window, cx));
            });
        });
    }

    /// Its window goes, once the picture's has.
    pub(super) fn shut_outside(&mut self, cx: &mut Context<Self>) {
        if let Some(outside) = &self.outside {
            shut(outside.window, cx);
        }
    }

    /// The next one may be wider or narrower.
    pub(super) fn keep_shape(&mut self, cx: &mut Context<Self>) {
        let aspect = self.aspect();
        let Some(outside) = &mut self.outside else {
            return;
        };
        if self.state.size.is_none() || (outside.aspect - aspect).abs() < 0.01 {
            return;
        }
        outside.aspect = aspect;
        #[cfg(windows)]
        if let Some(under) = &self.under {
            under.keep_shape(Some(aspect));
        }
        let small = outside.window;
        cx.defer(move |cx| {
            let _ = small.update(cx, |_, window, _| {
                window.resize(shape(window.viewport_size().width.into(), aspect));
            });
        });
    }

    fn outside_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let step = f64::from(self.playback.step);
        match event.keystroke.key.as_str() {
            "space" | "k" if !event.is_held => self.pause(cx),
            "left" | "j" => self.seek(-step, cx),
            "right" | "l" => self.seek(step, cx),
            "up" => self.volume_by(5.0, cx),
            "down" => self.volume_by(-5.0, cx),
            "m" => self.mute(cx),
            "n" => self.go_next(cx),
            "p" => self.go_back_one(cx),
            "enter" | "escape" | "w" => self.come_inside(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// All there is in the small window: the picture, and over it a few buttons while it's
    /// pointed at.
    pub(super) fn alone(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(outside) = &self.outside else {
            return div().into_any_element();
        };
        let t = cx.theme().tokens;
        let state = &self.state;
        let playing = state.phase == Phase::Showing && !state.paused;
        let waits = state.phase == Phase::Loading
            || self.waiting_since.is_some_and(|s| s.elapsed() > PATIENCE);
        let failed = matches!(state.phase, Phase::Failed(_));
        let seen = if outside.pointed_at || state.paused || failed {
            1.0
        } else {
            0.0
        };
        let button = |id: &'static str, label: &'static str, icon: Icon| {
            Button::new(id)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::IconSm)
                .focusable(false)
                .label(label)
                .child(icon.size(px(18.0)))
        };
        // Its buttons are pressed without taking hold of the window.
        let apart = || div().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let done = state
            .duration
            .filter(|whole| *whole > 0.0)
            .map_or(0.0, |whole| (state.time / whole) as f32);
        let step = f64::from(self.playback.step);
        let title = if failed {
            "This one stopped".to_owned()
        } else {
            self.asked.name.clone()
        };
        let above = div()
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
                    .child(title),
            )
            .child(
                apart()
                    .flex()
                    .child(
                        button("inside", "Back to the app", Icon::path("fullscreen.svg"))
                            .on_click(cx.listener(|this, _, _, cx| this.come_inside(cx))),
                    )
                    .child(
                        button("stop", "Stop", Icon::new(IconName::XMark))
                            .on_click(cx.listener(|this, _, _, cx| this.stop(cx))),
                    ),
            );
        let (says, icon) = if playing {
            ("Pause", IconName::Pause)
        } else {
            ("Play", IconName::Play)
        };
        let middle = div()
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
                    .children(self.episode_button(false, ButtonSize::IconSm, cx))
                    .child(
                        button("behind", "Back a little", Icon::new(IconName::Backward))
                            .on_click(cx.listener(move |this, _, _, cx| this.seek(-step, cx))),
                    )
                    .child(
                        Button::new("small-pause")
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::IconLg)
                            .focusable(false)
                            .label(says)
                            .child(Icon::new(icon).size(px(22.0)))
                            .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
                    )
                    .child(
                        button("ahead", "On a little", Icon::new(IconName::Forward))
                            .on_click(cx.listener(move |this, _, _, cx| this.seek(step, cx))),
                    )
                    .children(self.episode_button(true, ButtonSize::IconSm, cx)),
            );
        words(div())
            .id("outside")
            .role(Role::Region)
            .aria_label(format!("Playing: {}", self.asked.name))
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(white())
            .track_focus(&self.outside_focus)
            .on_key_down(cx.listener(Self::outside_key))
            .when(failed || state.phase == Phase::Loading, |all| {
                all.bg(black())
            })
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if let Some(outside) = &mut this.outside {
                    outside.pointed_at = *over;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.outside_focus.focus(window, cx);
                    if let Some(outside) = &mut this.outside {
                        outside.pressed = Some(event.position);
                    }
                }),
            )
            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                // Space and Enter are `outside_key`'s.
                if matches!(event, ClickEvent::Keyboard(_)) {
                    return;
                }
                if let Some(outside) = &mut this.outside {
                    outside.pressed = None;
                }
                // The second click of two takes back what the first did.
                this.pause(cx);
                if event.click_count() == 2 {
                    this.come_inside(cx);
                }
            }))
            .child(
                div()
                    .id("outside-controls")
                    .absolute()
                    .inset_0()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(black().opacity(0.72), 0.0),
                        linear_color_stop(black().opacity(0.2), 0.6),
                    ))
                    .transition(FADE, zen::ease::out())
                    .opacity(seen)
                    .child(above)
                    .when(!failed && !waits, |over| over.child(middle)),
            )
            .children((waits && !failed).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Spinner::new().size(px(28.0)).color(white()))
            }))
            .child(
                div()
                    .absolute()
                    .left(px(12.0))
                    .right(px(12.0))
                    .bottom(px(8.0))
                    .h(px(3.0))
                    .rounded_full()
                    .bg(white().opacity(0.3))
                    .opacity(seen)
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(done.clamp(0.0, 1.0)))
                            .rounded_full()
                            .bg(t.primary.color(1.0)),
                    ),
            )
            .children(self.small_skip(seen > 0.0, cx).map(|skip| {
                apart()
                    .absolute()
                    .right(px(12.0))
                    .bottom(px(20.0))
                    .rounded(round(cx))
                    .bg(black().opacity(0.8))
                    .child(skip)
            }))
            .children(edges(window))
            .child(self.follow_outside(cx))
            .into_any_element()
    }

    /// A press that goes somewhere takes the window along.
    fn follow_outside(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let moves = this.update(cx, |this, _| {
                        let Some(outside) = &mut this.outside else {
                            return false;
                        };
                        if event.pressed_button != Some(MouseButton::Left) {
                            outside.pressed = None;
                        }
                        let far = |from: Point<Pixels>| (event.position - from).magnitude() > SLACK;
                        let far = outside.pressed.is_some_and(far);
                        if far {
                            outside.pressed = None;
                        }
                        far
                    });
                    if moves.unwrap_or(false) {
                        window.start_window_move();
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

/// What the window is sized by.
fn edges(window: &Window) -> Vec<AnyElement> {
    let all = window.viewport_size();
    let (w, h) = (f32::from(all.width), f32::from(all.height));
    let corner = EDGE * 2.0;
    let (l, t, r, b) = (0.0, 0.0, w - EDGE, h - EDGE);
    let edge = |id: &'static str, x: f32, y: f32, w: f32, h: f32, edge: ResizeEdge| {
        let cursor = match edge {
            ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
            ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
            ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
            ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
        };
        div()
            .id(id)
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            })
            .into_any_element()
    };
    vec![
        edge("left", l, t, EDGE, h, ResizeEdge::Left),
        edge("right", r, t, EDGE, h, ResizeEdge::Right),
        edge("top", l, t, w, EDGE, ResizeEdge::Top),
        edge("bottom", l, b, w, EDGE, ResizeEdge::Bottom),
        edge("top-left", l, t, corner, corner, ResizeEdge::TopLeft),
        edge(
            "top-right",
            w - corner,
            t,
            corner,
            EDGE,
            ResizeEdge::TopRight,
        ),
        edge(
            "bottom-left",
            l,
            h - corner,
            corner,
            corner,
            ResizeEdge::BottomLeft,
        ),
        edge(
            "bottom-right",
            w - corner,
            h - corner,
            corner,
            corner,
            ResizeEdge::BottomRight,
        ),
    ]
}

fn open(
    watch: gpui::Entity<Watch>,
    home: AnyWindowHandle,
    at: Bounds<Pixels>,
    display_id: Option<DisplayId>,
    cx: &mut App,
) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(at)),
        display_id,
        // Over all others, and not in the taskbar.
        kind: WindowKind::PopUp,
        titlebar: Some(TitlebarOptions {
            title: Some("Stremio Zen, picture in picture".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        focus: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(LEAST), px(LEAST / 3.0))),
        window_decorations: Some(gpui::WindowDecorations::Client),
        // It plays whether the app is the one that's used or not.
        inactive_frame_interval: None,
        app_id: Some("stremio-zen".into()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        watch.update(cx, |this, cx| this.went_outside(window, cx));
        watch
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            tracing::error!("picture in picture didn't open: {error:#}");
            cx.update(|cx| {
                let _ = home.update(cx, |_, window, cx| {
                    Toast::new("Picture in picture didn't open")
                        .tone(Tone::Negative)
                        .show(window, cx);
                });
            });
        }
    })
    .detach();
}

fn shut(window: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_where_it_was_if_thats_still_there() {
        let display = |x: f32| bounds(point(px(x), px(0.0)), size(px(1920.0), px(1040.0)));
        let both = [(1, display(0.0)), (2, display(1920.0))];
        let wide = 16.0 / 9.0;
        let at = |x, y, width| Some(Place { x, y, width });
        let opens = |place, displays| {
            let (at, on) = opens_at(place, wide, displays, Some(both[0]));
            let part = |x: Pixels| f32::from(x);
            (
                (part(at.origin.x), part(at.origin.y)),
                part(at.size.width),
                on,
            )
        };
        assert_eq!(
            opens(at(2100.0, 30.0, 640.0), &both),
            ((2100.0, 30.0), 640.0, Some(2))
        );
        // Its display is gone, or it hung over the edge: the corner, as wide as it was.
        assert_eq!(
            opens(at(2100.0, 30.0, 640.0), &both[..1]),
            ((1256.0, 656.0), 640.0, Some(1))
        );
        assert_eq!(
            opens(at(1800.0, 30.0, 640.0), &both[..1]).0,
            (1256.0, 656.0)
        );
        assert_eq!(opens(None, &both), ((1476.0, 780.0), 420.0, Some(1)));
    }
}
