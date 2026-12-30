//! Whether mpv still goes on with a film. It draws on a thread of its own, and that can come to
//! wait for something in Windows or in the graphics card's driver that never happens, or find the
//! card gone. mpv says nothing of the first and only a word of the second: the last picture stays
//! where it is, and before long mpv takes no commands either.

use crate::{Phase, State};

/// What's wrong with it. It won't go on by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// It should play, and the time stands still.
    Still,
    /// It doesn't answer.
    Silent,
    /// The graphics card isn't there any more, for what it was drawing with.
    Card,
}

/// So many looks in a row, a second apart. Counted, and not timed: a computer that was asleep
/// hasn't been stuck.
const STILL: u32 = 4;
/// The same where mpv may be busy: starting to draw, or decoding on its way to another time.
const BUSY: u32 = 8;
/// The card needs a moment to come back.
const CARD: u32 = 2;

#[derive(Default)]
pub(crate) struct Pulse {
    time: f64,
    still: u32,
    silent: u32,
    lost: u32,
}

impl Pulse {
    /// Looks once more. `answers` is whether mpv has answered what it was asked at the last look,
    /// and `lost` whether it has said that the card is gone.
    pub(crate) fn look(&mut self, state: &State, answers: bool, lost: bool) -> Option<Stuck> {
        // On its way to a time, it may wait for the server. Not if it's read ahead from there.
        let loading = state.phase == Phase::Loading;
        let on_its_way = loading || state.seeking;
        let has_it = state.buffered > state.time + 5.0;
        let waits = state.paused || state.buffering || on_its_way && !has_it;
        let has_one = loading || state.phase == Phase::Showing;
        let stands = has_one && !waits && state.time == self.time;
        self.time = state.time;
        let count = |so_far: &mut u32, on: bool| {
            *so_far = if on { *so_far + 1 } else { 0 };
            *so_far
        };
        let (still, silent, lost) = (
            count(&mut self.still, stands),
            count(&mut self.silent, !answers),
            count(&mut self.lost, lost),
        );
        if lost >= CARD {
            Some(Stuck::Card)
        } else if silent >= BUSY {
            Some(Stuck::Silent)
        } else {
            let enough = if on_its_way { BUSY } else { STILL };
            (still >= enough).then_some(Stuck::Still)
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

    #[test]
    fn finds_one_that_stands_still() {
        let mut pulse = Pulse::default();
        for second in 1..60 {
            assert_eq!(pulse.look(&at(f64::from(second)), true, false), None);
        }
        for _ in 1..STILL {
            assert_eq!(pulse.look(&at(59.0), true, false), None);
        }
        assert_eq!(pulse.look(&at(59.0), true, false), Some(Stuck::Still));
        // It went on after all.
        assert_eq!(pulse.look(&at(60.0), true, false), None);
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
                assert_eq!(pulse.look(&state, true, false), None);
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
            for _ in 0..BUSY {
                assert_eq!(pulse.look(&state, true, false), None);
            }
            assert_eq!(pulse.look(&state, true, false), Some(Stuck::Still));
            state.buffered = 61.0;
            assert_eq!(pulse.look(&state, true, false), None);
        }
    }

    #[test]
    fn finds_one_that_doesnt_answer_whatever_it_does() {
        let mut pulse = Pulse::default();
        let paused = State {
            paused: true,
            ..at(10.0)
        };
        for _ in 1..BUSY {
            assert_eq!(pulse.look(&paused, false, false), None);
        }
        assert_eq!(pulse.look(&paused, false, false), Some(Stuck::Silent));
        assert_eq!(pulse.look(&paused, true, false), None);
    }

    #[test]
    fn gives_the_card_a_moment() {
        let mut pulse = Pulse::default();
        assert_eq!(pulse.look(&at(1.0), true, false), None);
        assert_eq!(pulse.look(&at(2.0), true, true), None);
        assert_eq!(pulse.look(&at(3.0), true, true), Some(Stuck::Card));
    }
}
