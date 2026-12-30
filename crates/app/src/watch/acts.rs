//! What the keys do, and what they and the buttons change: where it is, how loud, how fast.

use std::time::{Duration, Instant};

use gpui::{Context, KeyDownEvent, KeyUpEvent, Pixels, Size, Window, div, prelude::*};
use player::{LOUDEST, Phase, Player, Scale, State};
use zen::{Icon, IconName, Select};

use super::{Did, GoingTo, Held, Watch, playback::SPEEDS, side::Side};
use crate::tastes::HasTastes;

/// Space held this long plays faster, and let go before that pauses.
const HOLD: Duration = Duration::from_millis(350);
/// What a key did is shown this long.
const TOLD: Duration = Duration::from_millis(1000);

impl Watch {
    /// Changes something and shows it at once, without waiting to hear it back.
    pub(super) fn with(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&Player, &mut State)) {
        self.change(act);
        self.wake(cx);
    }

    /// The same, without bringing the controls back if they're hidden.
    fn with_quietly(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&Player, &mut State)) {
        self.change(act);
        self.stay_awake(cx);
    }

    fn change(&mut self, act: impl FnOnce(&Player, &mut State)) {
        if let Some(player) = &self.player {
            act(player, &mut self.state);
        }
    }

    /// Space, or the mouse on the picture: pauses when it's let go, unless it's held. Then it plays
    /// at twice the speed until that.
    pub(super) fn hold(&mut self, again: bool, cx: &mut Context<Self>) {
        if again || self.held.is_some() {
            return;
        }
        let waits = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |this, cx| {
                let playing = this.state.phase == Phase::Showing && !this.state.paused;
                if let (Some(held), Some(player), true) = (&mut this.held, &this.player, playing) {
                    held.fast = true;
                    player.set_speed(2.0);
                    this.tell("Twice the speed".into(), Icon::path("gauge.svg"), 0.0, cx);
                }
            });
        });
        self.held = Some(Held {
            speed: self.state.speed,
            fast: false,
            _waits: waits,
        });
    }

    pub(super) fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "space" {
            return;
        }
        if self.let_go(cx) {
            self.pause(cx);
        }
    }

    /// It isn't held any more: back to the speed from before. Says whether it was only tapped.
    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) -> bool {
        match self.held.take() {
            Some(held) if held.fast => {
                self.with(cx, |player, state| {
                    state.speed = held.speed;
                    player.set_speed(held.speed);
                });
                false
            }
            held => held.is_some(),
        }
    }

    /// For the rest of the series too.
    pub(super) fn set_speed(&mut self, to: f64, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            state.speed = to;
            player.set_speed(to);
        });
        self.tracks.title.speed = Some(to).filter(|to| *to != 1.0);
        self.keep_choice();
        let text = if to == 1.0 {
            "Usual speed".to_owned()
        } else {
            format!("Speed {to}")
        };
        self.tell(text, Icon::path("gauge.svg"), 0.0, cx);
    }

    pub(super) fn speed_by(&mut self, steps: isize, cx: &mut Context<Self>) {
        let now = self.state.speed;
        let near = |a: &f64, b: &f64| (a - now).abs().total_cmp(&(b - now).abs());
        let at = SPEEDS
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| near(a, b))
            .map_or(0, |(at, _)| at);
        let to = at.saturating_add_signed(steps).min(SPEEDS.len() - 1);
        self.set_speed(SPEEDS[to], cx);
    }

    pub(super) fn set_scale(&mut self, scale: Scale, cx: &mut Context<Self>) {
        self.scale = scale;
        self.with(cx, |player, _| player.set_scale(scale));
    }

    /// Has the card make the picture as large as it's shown in `view`, if that's wanted.
    pub(super) fn upscale(&mut self, view: Size<Pixels>, scale: f32) {
        let size = self.state.size.filter(|_| {
            self.playback.upscales && self.state.phase == Phase::Showing && !self.is_small()
        });
        let times = size.and_then(|(wide, high)| {
            let fits = |shown: Pixels, own| f64::from(f32::from(shown) * scale) / f64::from(own);
            let times = fits(view.width, wide).min(fits(view.height, high)).min(4.0);
            // In quarters: a window that's being resized doesn't ask each time.
            Some((times * 4.0).floor() / 4.0).filter(|times| *times > 1.0)
        });
        if times != self.upscaled {
            self.upscaled = times;
            if let Some(player) = &self.player {
                player.set_upscaling(times);
            }
        }
    }

    pub(super) fn next_scale(&mut self, cx: &mut Context<Self>) {
        let (to, text) = match self.scale {
            Scale::Fit => (Scale::Fill, "Picture fills, edges cut"),
            Scale::Fill => (Scale::Stretch, "Picture stretched"),
            Scale::Stretch => (Scale::Fit, "All of the picture"),
        };
        self.set_scale(to, cx);
        self.tell(text.into(), Icon::path("fullscreen.svg"), 0.0, cx);
    }

    pub(super) fn size_by(&mut self, by: i16, cx: &mut Context<Self>) {
        self.taste(cx, |tastes| {
            tastes.size = (i16::from(tastes.size) + by).clamp(50, 250) as u8;
        });
        let text = format!("Subtitles {}%", self.tracks.tastes.size);
        self.tell(text, Icon::path("subtitles.svg"), 0.0, cx);
    }

    /// Auto sync, with what comes of it to be seen.
    pub(super) fn fit_by_key(&mut self, cx: &mut Context<Self>) {
        if self.tracks.shown.is_none() {
            return self.tell(
                "Subtitles are off".into(),
                Icon::path("subtitles.svg"),
                0.0,
                cx,
            );
        }
        if !matches!(self.side, Some(Side::Subtitles)) {
            self.toggle_side(Side::Subtitles, cx);
        }
        self.fit(cx);
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) {
        if !self.state.paused {
            self.may_use_the_card();
        }
        self.with(cx, |player, state| {
            if state.phase == Phase::Ended {
                player.seek_to(0.0);
                player.set_paused(false);
            } else {
                state.paused = !state.paused;
                player.set_paused(state.paused);
            }
        });
    }

    /// Goes there. What's asked while it's still on its way elsewhere counts from there.
    pub(super) fn seek_to(&mut self, to: f64, cx: &mut Context<Self>) {
        let to = to.clamp(0.0, self.state.duration.unwrap_or(f64::MAX));
        self.may_use_the_card();
        self.going_to = Some(GoingTo {
            time: to,
            asked: Instant::now(),
        });
        self.with_quietly(cx, |player, state| {
            player.seek_to(to);
            state.time = to;
        });
    }

    pub(super) fn seek(&mut self, by: f64, cx: &mut Context<Self>) {
        self.seek_to(self.state.time + by, cx);
        let before = self.did.as_ref().map_or(0.0, |did| did.by);
        let by = if before * by > 0.0 { before + by } else { by };
        let (icon, way) = if by < 0.0 {
            (IconName::Backward, "back")
        } else {
            (IconName::Forward, "on")
        };
        let to = zen::format_duration(self.state.time);
        self.tell(
            format!("{} s {way}  ·  {to}", by.abs()),
            Icon::new(icon),
            by,
            cx,
        );
    }

    pub(super) fn tell(&mut self, text: String, icon: Icon, by: f64, cx: &mut Context<Self>) {
        let goes = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOLD).await;
            let _ = this.update(cx, |this, cx| {
                this.did = None;
                cx.notify();
            });
        });
        self.did = Some(Did {
            text,
            icon,
            by,
            _goes: goes,
        });
        cx.notify();
    }

    pub(super) fn volume_by(&mut self, by: f64, cx: &mut Context<Self>) {
        self.volume_to(self.state.volume + by, cx);
    }

    pub(super) fn volume_to(&mut self, to: f64, cx: &mut Context<Self>) {
        self.volume(to, cx);
        self.tell(
            format!("Volume {:.0}%", self.state.volume),
            Icon::new(IconName::SpeakerWave),
            0.0,
            cx,
        );
    }

    pub(super) fn volume(&mut self, to: f64, cx: &mut Context<Self>) {
        self.with_quietly(cx, |player, state| {
            state.volume = to.clamp(0.0, LOUDEST);
            player.set_volume(state.volume);
            if state.muted {
                state.muted = false;
                player.set_muted(false);
            }
        });
    }

    pub(super) fn mute(&mut self, cx: &mut Context<Self>) {
        self.with(cx, |player, state| {
            state.muted = !state.muted;
            player.set_muted(state.muted);
        });
    }

    /// The arrows seek and set the volume whatever was clicked last. The bar's own controls would
    /// take them: after a click on the volume, left would turn it down.
    pub(super) fn arrow(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let arrow = matches!(
            event.keystroke.key.as_str(),
            "left" | "right" | "up" | "down"
        );
        // Whoever went to a control with Tab wants to use it with the keys.
        if arrow && !self.tabbed_to && !self.choosing {
            self.key(event, window, cx);
        }
    }

    /// `list` with the keys to itself while it's open.
    pub(super) fn list(&self, list: Select, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.choosing = true))
            .child(list)
    }

    /// It's closed.
    pub(super) fn chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing = false;
        cx.defer_in(window, |this, window, cx| this.focus.focus(window, cx));
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = event.keystroke.modifiers;
        if held.control || held.alt || held.platform || held.function {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.choosing {
            if key == "escape" {
                self.chosen(window, cx);
            }
            return;
        }
        if held.shift {
            match key {
                "=" | "+" => self.size_by(10, cx),
                "left" => self.seek(-f64::from(self.playback.short_step), cx),
                "right" => self.seek(f64::from(self.playback.short_step), cx),
                "n" => self.go_next(cx),
                "p" => self.go_back_one(cx),
                _ => return,
            }
            return cx.stop_propagation();
        }
        match key {
            "space" => self.hold(event.is_held, cx),
            "k" => self.pause(cx),
            "left" | "j" => self.seek(-f64::from(self.playback.step), cx),
            "right" | "l" => self.seek(f64::from(self.playback.step), cx),
            "up" => self.volume_by(5.0, cx),
            "down" => self.volume_by(-5.0, cx),
            "m" => self.mute(cx),
            "f" | "f11" => window.toggle_fullscreen(),
            "enter" if self.offered_skip().is_some() => {
                if let Some(part) = self.offered_skip() {
                    self.skip(part, cx);
                }
            }
            "enter" if self.up_next().is_some() => self.go_next(cx),
            "n" => self.go_next(cx),
            "p" => self.go_back_one(cx),
            "e" => self.toggle_episodes(cx),
            "o" => self.toggle_releases(cx),
            "i" => self.toggle_about(cx),
            "s" => self.toggle_side(Side::Subtitles, cx),
            "a" => self.toggle_side(Side::Sound, cx),
            "d" => self.toggle_side(Side::Playback, cx),
            "c" => self.toggle_subtitles(cx),
            "g" => self.move_subtitles(-0.1, cx),
            "h" => self.move_subtitles(0.1, cx),
            "t" => self.fit_by_key(cx),
            "-" => self.size_by(-10, cx),
            "=" | "+" => self.size_by(10, cx),
            "[" => self.speed_by(-1, cx),
            "]" => self.speed_by(1, cx),
            "r" => self.set_speed(1.0, cx),
            "v" => self.next_scale(cx),
            "w" => self.go_outside(cx),
            "escape" if self.side.is_some() => self.close_side(cx),
            "escape" if self.up_next().is_some() && self.state.phase != Phase::Ended => {
                self.stay(cx);
            }
            "escape" if window.is_fullscreen() => window.toggle_fullscreen(),
            "escape" | "backspace" => self.leave(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}
