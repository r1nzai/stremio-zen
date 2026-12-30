//! Whether mpv still goes on with a film. When the graphics card or Windows holds it up, it says
//! little or nothing: the picture stands still or creeps, and mpv takes no commands meanwhile.
//! Mostly that passes within seconds, and starting anew would take longer than waiting. Where it
//! doesn't pass, only that helps.

use crate::{Phase, State};

/// What's wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// It should play, and the time stands still, or nearly.
    Still,
    /// It doesn't answer.
    Silent,
    /// The graphics card isn't there any more, for what it was drawing with.
    Card,
}

/// So many looks in a row, a second apart, and it counts as stuck. Counted, and not timed: a
/// computer that was asleep hasn't been stuck. The longest that's known to have passed by itself
/// took 5.
const STILL: u32 = 10;
/// The same where mpv may be busy: starting to draw, or decoding on its way to another time.
const BUSY: u32 = 15;
/// The card needs a moment to come back.
const CARD: u32 = 2;
/// Slower than this share of what it should be isn't playing.
const CREEPS: f64 = 0.25;
/// Held up for so many looks, it's worth a line in the log.
const WORTH: u32 = 2;

#[derive(Default)]
pub(crate) struct Pulse {
    time: f64,
    still: u32,
    silent: u32,
    lost: u32,
}

/// What a look came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Well,
    /// Held up, since this look.
    HeldUp,
    /// It goes on again, after so many.
    Again(u32),
    Stuck(Stuck),
}

impl Pulse {
    /// Looks once more, a second after the last. `answers` is whether mpv has answered what it was
    /// asked at the last look, and `lost` whether it has said that the card is gone.
    pub(crate) fn look(&mut self, state: &State, answers: bool, lost: bool) -> Look {
        // On its way to a time, it may wait for the server. Not if it's read ahead from there.
        let loading = state.phase == Phase::Loading;
        let on_its_way = loading || state.seeking;
        let has_it = state.buffered > state.time + 5.0;
        let waits = state.paused || state.buffering || on_its_way && !has_it;
        let has_one = loading || state.phase == Phase::Showing;
        let went = (state.time - self.time).abs();
        let stands = has_one && !waits && went < state.speed * CREEPS;
        self.time = state.time;
        let before = self.still.max(self.silent);
        let count = |so_far: &mut u32, on: bool| {
            *so_far = if on { *so_far + 1 } else { 0 };
            *so_far
        };
        let (still, silent, lost) = (
            count(&mut self.still, stands),
            count(&mut self.silent, !answers),
            count(&mut self.lost, lost),
        );
        let enough = if on_its_way { BUSY } else { STILL };
        if lost >= CARD {
            Look::Stuck(Stuck::Card)
        } else if silent >= BUSY {
            Look::Stuck(Stuck::Silent)
        } else if still >= enough {
            Look::Stuck(Stuck::Still)
        } else {
            match still.max(silent) {
                WORTH if before < WORTH => Look::HeldUp,
                0 if before >= WORTH => Look::Again(before),
                _ => Look::Well,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: f64) -> State {
        State {
            phase: Phase::Showing,
            time,
            ..State::default()
        }
    }

    /// Looks at `state` until something comes of it, and says after how many.
    fn until(pulse: &mut Pulse, state: &State, answers: bool, what: Look) -> u32 {
        let looks = (1..100).find(|_| pulse.look(state, answers, false) == what);
        looks.unwrap_or_else(|| panic!("never {what:?}"))
    }

    #[test]
    fn finds_one_that_stands_still() {
        let mut pulse = Pulse::default();
        for second in 1..60 {
            assert_eq!(pulse.look(&at(f64::from(second)), true, false), Look::Well);
        }
        let there = at(59.0);
        assert_eq!(until(&mut pulse, &there, true, Look::HeldUp), WORTH);
        let stuck = Look::Stuck(Stuck::Still);
        assert_eq!(until(&mut pulse, &there, true, stuck), STILL - WORTH);
    }

    #[test]
    fn waits_for_one_that_comes_back() {
        let mut pulse = Pulse::default();
        for _ in 0..5 {
            pulse.look(&at(0.0), true, false);
        }
        assert_eq!(pulse.look(&at(1.0), true, false), Look::Again(5));
        assert_eq!(pulse.look(&at(2.0), true, false), Look::Well);
        // One late second is nothing to tell.
        assert_eq!(pulse.look(&at(2.0), true, false), Look::Well);
        assert_eq!(pulse.look(&at(3.0), true, false), Look::Well);
    }

    /// As on the PC: a frame every 0.8 s, so that the time does move.
    #[test]
    fn finds_one_that_creeps() {
        let mut pulse = Pulse::default();
        let mut time = 2500.0;
        let stuck = (0..60).find(|look| {
            time += if look % 2 == 0 { 0.1 } else { 0.0 };
            pulse.look(&at(time), true, false) == Look::Stuck(Stuck::Still)
        });
        // The first look only learns where it is.
        assert_eq!(stuck, Some(STILL));
        // Slowly by one's own wish is another thing.
        let mut pulse = Pulse::default();
        for look in 1..60 {
            let slow = State {
                speed: 0.25,
                ..at(f64::from(look) * 0.25)
            };
            assert_eq!(pulse.look(&slow, true, false), Look::Well);
        }
    }

    #[test]
    fn leaves_one_alone_that_has_a_reason() {
        let mut pulse = Pulse::default();
        let paused = |s: &mut State| s.paused = true;
        let buffering = |s: &mut State| s.buffering = true;
        let seeking = |s: &mut State| s.seeking = true;
        let loading = |s: &mut State| s.phase = Phase::Loading;
        let ended = |s: &mut State| s.phase = Phase::Ended;
        let why: [fn(&mut State); 5] = [paused, buffering, seeking, loading, ended];
        for why in why {
            let mut state = at(10.0);
            why(&mut state);
            for _ in 0..60 {
                assert_eq!(pulse.look(&state, true, false), Look::Well);
            }
        }
    }

    #[test]
    fn starts_and_seeks_wait_for_the_server_alone() {
        let ways = [(Phase::Showing, true), (Phase::Loading, false)];
        for (phase, seeking) in ways {
            let mut pulse = Pulse::default();
            let mut state = State {
                phase,
                seeking,
                buffered: 90.0,
                ..at(60.0)
            };
            // It has just got there.
            assert_eq!(pulse.look(&state, true, false), Look::Well);
            let stuck = Look::Stuck(Stuck::Still);
            assert_eq!(until(&mut pulse, &state, true, stuck), BUSY);
            state.buffered = 61.0;
            assert_eq!(pulse.look(&state, true, false), Look::Again(BUSY));
        }
    }

    #[test]
    fn finds_one_that_doesnt_answer_whatever_it_does() {
        let mut pulse = Pulse::default();
        let paused = State {
            paused: true,
            ..at(10.0)
        };
        let stuck = Look::Stuck(Stuck::Silent);
        assert_eq!(until(&mut pulse, &paused, false, stuck), BUSY);
        assert_eq!(pulse.look(&paused, true, false), Look::Again(BUSY));
    }

    #[test]
    fn gives_the_card_a_moment() {
        let mut pulse = Pulse::default();
        assert_eq!(pulse.look(&at(1.0), true, false), Look::Well);
        assert_eq!(pulse.look(&at(2.0), true, true), Look::Well);
        let stuck = Look::Stuck(Stuck::Card);
        assert_eq!(pulse.look(&at(3.0), true, true), stuck);
    }
}
