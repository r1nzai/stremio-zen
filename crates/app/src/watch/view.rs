//! The player as it has the whole window: the picture, and the controls over it.

use gpui::{
    Context, ExternalPaths, FontWeight, IntoElement, MouseButton, Point, Render, ScrollDelta,
    ScrollEvent, Window, WindowControlArea, black, div, linear_color_stop, linear_gradient,
    prelude::*, px, white,
};
use player::{Failure, Phase};
use zen::{Button, ButtonVariant, Icon, IconName, TextSize, ZenTextExt};

use super::{BAR, FADE, Happened, PATIENCE, Watch, bar::ROUND_IT, small::turning};
use crate::{
    buttons::{hint, icon_button, window_buttons},
    card::{look, picture},
    desktop::time_of_day,
    look::{TOP, ink, on_film, round},
};

impl Watch {
    /// What can be done about one that doesn't play, the likeliest to help first.
    fn ways_on(&self, failure: &Failure, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // It isn't this release that's at fault.
        let broke = matches!(failure, Failure::Broke | Failure::Stuck);
        let again = Button::new("again")
            .child(if *failure == Failure::Broke {
                "Go on"
            } else {
                "Try again"
            })
            .when(!broke, |b| b.variant(ButtonVariant::Outline))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Happened::Again)));
        let another = Button::new("another")
            .child("Choose another")
            .when(broke, |b| b.variant(ButtonVariant::Outline))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.asked.title.is_pasted() {
                    this.close(window, cx);
                } else {
                    this.toggle_releases(cx);
                }
            }));
        let ways = match failure {
            Failure::Broke | Failure::Stuck => vec![again, another],
            // The same notice would come again.
            Failure::Notice => vec![another],
            _ => vec![another, again],
        };
        div().flex().gap(px(8.0)).children(ways)
    }

    /// How fast it comes, while it's being waited for.
    fn loads_at(&self) -> Option<String> {
        if !self.playback.tells_loading {
            return None;
        }
        let bytes: f64 = self.state.details.get("cache-speed")?.parse().ok()?;
        (bytes > 0.0).then(|| format!("{:.1} Mb/s", bytes * 8.0 / 1e6))
    }

    /// The time of day, and when this is over at the speed it plays at.
    fn clock(&self) -> Option<impl IntoElement + use<>> {
        if !self.playback.clock {
            return None;
        }
        let now = chrono::Local::now();
        let left = self.state.duration.map(|whole| whole - self.state.time);
        let ends = left.filter(|left| *left > 0.0).map(|left| {
            let left = chrono::Duration::seconds((left / self.state.speed.max(0.1)) as i64);
            format!("Ends at {}", time_of_day((now + left).time()))
        });
        Some(
            div()
                .flex_none()
                .text_right()
                .tabular_nums()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(time_of_day(now.time())),
                )
                .children(ends.map(|ends| {
                    div()
                        .text(TextSize::Xs)
                        .text_color(white().opacity(0.82))
                        .child(ends)
                })),
        )
    }
}

impl Render for Watch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.upscale(window.viewport_size(), window.scale_factor());
        if self.is_out_in(window) {
            return self.alone(window, cx);
        }
        if self.mini.is_some() {
            return self.small(window, cx);
        }
        #[cfg(windows)]
        if let Some(video) = &self.video {
            video.place(None);
        }
        self.tabbed_to = window.last_input_was_keyboard() && !self.focus.is_focused(window);
        let view = window.viewport_size();
        let state = &self.state;
        // Until there's a picture, the title's own; once there is, nothing in front of it.
        let covered = self.player.is_none() || matches!(state.phase, Phase::Idle | Phase::Loading);
        let failed = match &state.phase {
            Phase::Failed(failure) => Some(failure),
            _ => None,
        };
        let still = (covered || failed.is_some())
            .then_some(self.asked.backdrop.as_ref())
            .flatten()
            .map(|link| look(&self.art, link, view, window, cx))
            .and_then(|look| picture(look, view, px(0.0)));
        let waits = self.waiting_since.is_some_and(|since| {
            let long = since.elapsed() > PATIENCE;
            if !long {
                window.request_animation_frame();
            }
            long
        }) && self.player.is_some()
            && failed.is_none();
        let controls = self.controls || covered || failed.is_some();
        let seen = if controls { 1.0 } else { 0.0 };
        self.new_glass(controls, window, cx);
        let lifted = if controls && !covered {
            (f64::from(BAR) + 12.0) / f64::from(view.height) * 100.0
        } else {
            0.0
        };
        if lifted != self.lifted {
            self.lifted = lifted;
            self.look();
        }
        let top = div()
            .id("above")
            // What's under a bar isn't pressed with it.
            .occlude()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOP * 3.0))
            .flex()
            .items_start()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(black().opacity(0.85), 0.0),
                linear_color_stop(black().opacity(0.0), 1.0),
            ))
            .transition(FADE, zen::ease::out())
            .opacity(seen)
            .child(
                div()
                    .w_full()
                    .h(px(TOP))
                    .pl(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .window_control_area(WindowControlArea::Drag)
                    .child({
                        let button = icon_button("leave", "Back", Icon::new(IconName::ArrowLeft))
                            .color(ink())
                            .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx)));
                        hint("leave", "Back", button)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.asked.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text(TextSize::Xs)
                                    .text_color(white().opacity(0.82))
                                    .child(self.asked.about.clone()),
                            ),
                    )
                    .children((!self.asked.title.is_pasted()).then(|| {
                        let icon = Icon::path("releases.svg");
                        let button = icon_button("others", "Other releases", icon)
                            .color(ink())
                            .focusable(false)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_releases(cx)));
                        hint("others", "Other releases (O)", button)
                    }))
                    .children(self.series.is_some().then(|| {
                        let button = icon_button("about", "About it", Icon::path("info.svg"))
                            .color(ink())
                            .focusable(false)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_about(cx)));
                        hint("about", "About it (I)", button)
                    }))
                    .children(self.clock())
                    .child(window_buttons(white(), window)),
            );
        div()
            .id("watch")
            .relative()
            .size_full()
            .text_color(white())
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::arrow))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::key_up))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.open_file(path.clone(), cx);
                }
            }))
            .when(covered || failed.is_some(), |whole| whole.bg(black()))
            .children(still.map(|still| {
                div()
                    .absolute()
                    .inset_0()
                    .child(still)
                    .child(div().absolute().inset_0().bg(black().opacity(0.55)))
            }))
            .child(
                div()
                    .id("picture")
                    .absolute()
                    .inset_0()
                    // What's said stands in the middle of what isn't covered.
                    .pr(px(self.aside()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                        let lines = event.delta.pixel_delta(px(1.0), window.viewport_size()).y;
                        // A wheel's notch is three lines or so, and a touchpad tells of pixels.
                        let by = match event.delta {
                            ScrollDelta::Lines(_) | ScrollDelta::Pages(_) => {
                                f64::from(lines).signum() * 5.0
                            }
                            ScrollDelta::Pixels(_) => f64::from(lines) / 10.0,
                        };
                        if lines != px(0.0) {
                            this.volume_by(by, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.hold(false, cx)),
                    )
                    // Let go somewhere else, it's no click.
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.let_go(cx);
                        }),
                    )
                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                        if !this.let_go(cx) {
                            return;
                        }
                        // The second click of two takes back what the first did.
                        this.pause(cx);
                        if event.click_count() == 2 {
                            window.toggle_fullscreen();
                        }
                    }))
                    .children(waits.then(|| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(14.0))
                            .child(turning(44.0))
                            .children(self.loads_at().map(|rate| {
                                div()
                                    .text(TextSize::Sm)
                                    .tabular_nums()
                                    .text_color(white().opacity(0.8))
                                    .child(rate)
                            }))
                    }))
                    .children(failed.map(|failure| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(16.0))
                            .child(div().text(TextSize::Xl).child(match failure {
                                Failure::Broke => "The stream broke off",
                                Failure::Stuck => "The picture stopped",
                                _ => "This one doesn't play",
                            }))
                            .child(
                                div()
                                    .text_color(white().opacity(0.7))
                                    .child(failure.reason()),
                            )
                            .child(self.ways_on(failure, cx))
                    })),
            )
            .child(top)
            .child(self.hear_pointer(cx))
            .children(self.waiting_for(cx))
            .children(self.side_panel(window, cx))
            .children(self.up_next_card(window, cx))
            .children(self.skip_button(cx))
            .children(self.did.as_ref().map(|did| {
                div()
                    .absolute()
                    .top(px(TOP + 36.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .h(px(40.0))
                            .px(px(16.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .tabular_nums()
                            .font_weight(FontWeight::MEDIUM)
                            .child(did.icon.clone().size(px(18.0)))
                            .child(did.text.clone())
                            .map(|line| self.on_film(line, round(cx), false, cx)),
                    )
            }))
            .when(
                !covered && !matches!(self.state.phase, Phase::Failed(_)),
                |whole| {
                    whole.child(
                        div()
                            .id("below")
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(ROUND_IT))
                            .flex()
                            .justify_center()
                            .transition(FADE, zen::ease::out())
                            .opacity(seen)
                            .child(on_film(self.bar(window, cx), cx)),
                    )
                },
            )
            .child(self.tell_glass(Point::default(), view, cx))
            .into_any_element()
    }
}
