//! An mpv that's stuck is left behind, and another goes on with the film where it stood.
//! `player::Stuck` says how that's found out, and `specs/player.md` what it comes from.

use std::time::{Duration, Instant};

use gpui::{Context, Window};
use player::{Player, State};
use zen::{Icon, IconName};

use super::{Watch, end, run};

const LOOKS: Duration = Duration::from_secs(1);
/// As often in a row, and then it's no use.
const TRIES: u32 = 3;
/// One that has played this long since isn't the same trouble any more.
const WELL: Duration = Duration::from_secs(120);

/// What was done about it so far.
#[derive(Default)]
pub(super) struct Anew {
    /// How often in a row, and when last.
    tries: u32,
    last: Option<Instant>,
}

/// What to do about one that's stuck.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Again,
    /// And without the graphics card's decoder, which could be what it waits for.
    Plainly,
    GiveUp,
}

impl Anew {
    fn next(&mut self, now: Instant) -> Next {
        if self.last.is_none_or(|last| now - last > WELL) {
            self.tries = 0;
        }
        self.tries += 1;
        self.last = Some(now);
        match self.tries {
            1 => Next::Again,
            tries if tries <= TRIES => Next::Plainly,
            _ => {
                // Whoever asks for it by hand gets as many again.
                self.last = None;
                Next::GiveUp
            }
        }
    }
}

impl Watch {
    /// Looks once a second whether mpv goes on, for as long as there is one.
    pub(super) fn look_after(window: &Window, cx: &Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOKS).await;
                let goes_on = this.update_in(cx, |this, window, cx| {
                    let failed = this.has_failed();
                    let stuck = this.player.as_mut().filter(|_| !failed);
                    if stuck.and_then(Player::check).is_some() {
                        this.go_on_anew(window, cx);
                    }
                    this.player.is_some()
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn go_on_anew(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.anew.next(Instant::now());
        if next == Next::GiveUp || !self.another_mpv(window, cx) {
            tracing::warn!("mpv got stuck too often; it stays so");
            if let Some(player) = &self.player {
                player.give_up();
            }
            return self.changed(window, cx);
        }
        let mut media = self.asked.media.clone();
        self.goes_on_in(&mut media);
        self.asked.media = media;
        self.choose_again();
        let Some(player) = &self.player else {
            return;
        };
        player.load(&self.asked.media);
        if self.state.paused {
            player.set_paused(true);
        }
        if next == Next::Plainly {
            player.set_decoding(false, self.playback.passthrough);
        }
        tracing::info!("another mpv goes on ({next:?})");
        // Until it says so itself.
        self.state = State {
            time: self.state.time,
            duration: self.state.duration,
            paused: self.state.paused,
            speed: self.state.speed,
            muted: self.state.muted,
            size: self.state.size,
            ..player.state()
        };
        self.going_to = None;
        self.first_picture = None;
        self.waiting_since = Some(Instant::now());
        let text = "The picture stopped. Starting it again".to_owned();
        self.tell(text, Icon::new(IconName::ArrowPath), 0.0, cx);
        self.wake(cx);
    }

    /// Puts another mpv in the place of the one there is, set as that was and with nothing to play
    /// yet. False if there's none to be had.
    pub(super) fn another_mpv(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        #[cfg(windows)]
        let within = {
            let made = match self.video.take() {
                Some(video) => video.another().map_err(|error| error.to_string()),
                None => super::picture_in(window).map_err(|error| error.0),
            };
            match made {
                Ok(video) => Some(self.video.insert(video).handle()),
                Err(error) => {
                    tracing::warn!("no other window for the picture: {error}");
                    return false;
                }
            }
        };
        #[cfg(not(windows))]
        let within = None;
        let (player, changes) = match run(&self.folder, within) {
            Ok(runs) => runs,
            Err(error) => {
                tracing::warn!("no other mpv: {}", error.0);
                return false;
            }
        };
        player.set_volume(self.state.volume);
        player.set_muted(self.state.muted);
        player.set_speed(self.state.speed);
        player.set_scale(self.scale);
        player.set_decoding(self.playback.hardware, self.playback.passthrough);
        if let Some(stuck) = self.player.replace(player) {
            // Nothing of it is to be heard, if it goes on after all.
            stuck.set_muted(true);
            drop(end(stuck));
        }
        self._changes = Self::listen(changes, window, cx);
        // It knows nothing yet of what the other was told.
        (self.details, self.upscaled) = (false, None);
        self.glass.forget();
        self.look();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_up_only_on_one_that_never_plays() {
        let mut anew = Anew::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(anew.next(after(0)), Next::Again);
        // Stuck again the next evening.
        assert_eq!(anew.next(after(9000)), Next::Again);
        assert_eq!(anew.next(after(9010)), Next::Plainly);
        assert_eq!(anew.next(after(9020)), Next::Plainly);
        assert_eq!(anew.next(after(9030)), Next::GiveUp);
        // By hand.
        assert_eq!(anew.next(after(9040)), Next::Again);
    }
}
