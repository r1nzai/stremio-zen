//! An mpv that's stuck is left behind, and another goes on with the film where it stood.
//! `player::Stuck` says how that's found out, and `specs/player.md` what it comes from. Here's also
//! when the graphics card is asked to decode again, once mpv has given up on it.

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
/// The card has had this long to get over it.
const RESTED: Duration = Duration::from_secs(60);

/// What was done about it so far.
#[derive(Default)]
pub(super) struct Anew {
    /// How often in a row, and when last.
    tries: u32,
    last: Option<Instant>,
    /// Since then the processor decodes, though the card was to.
    fell_back: Option<Instant>,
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
    /// What decoded until now and what does from now on.
    pub(super) fn decodes(&mut self, before: Option<&str>, now: Option<&str>) {
        if now.is_some() {
            self.fell_back = None;
        } else if before.is_some() {
            self.fell_back = Some(Instant::now());
        }
    }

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
    /// At a moment that nobody sees it by: a seek, or a pause.
    pub(super) fn may_use_the_card(&mut self) {
        let rested = |since: &mut Instant| since.elapsed() > RESTED;
        if self.playback.hardware
            && self.anew.fell_back.take_if(rested).is_some()
            && let Some(player) = &self.player
        {
            tracing::info!("the graphics card may decode again");
            player.decode_on_card_again();
        }
    }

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
        self.anew.fell_back = None;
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

    #[test]
    fn knows_when_the_card_gave_up() {
        let mut anew = Anew::default();
        // A film that it never decoded.
        anew.decodes(None, None);
        assert!(anew.fell_back.is_none());
        anew.decodes(Some("d3d11va"), None);
        let since = anew.fell_back;
        assert!(since.is_some());
        // Later news doesn't count anew.
        anew.decodes(None, None);
        assert_eq!(anew.fell_back, since);
        anew.decodes(None, Some("d3d11va"));
        assert!(anew.fell_back.is_none());
    }
}
