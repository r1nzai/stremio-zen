//! When to tell Trakt that something plays, was paused, or is over.

/// Trakt counts what's stopped past this as watched, and the rest as paused.
const WATCHED: f64 = 80.0;
/// A jump by less than this isn't worth telling.
const JUMP: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Start,
    Pause,
    Stop,
}

impl Act {
    pub(crate) fn path(self) -> &'static str {
        match self {
            Self::Start => "scrobble/start",
            Self::Pause => "scrobble/pause",
            Self::Stop => "scrobble/stop",
        }
    }

    /// Whether Trakt marks it as watched for that.
    pub fn counts_at(self, percent: f64) -> bool {
        self == Self::Stop && percent > WATCHED
    }
}

/// Watches the time of one film or episode, and says what of it Trakt should hear.
#[derive(Default)]
pub struct Follow {
    told: Option<Act>,
    /// The last time and length there were, in seconds.
    last: Option<(f64, f64)>,
}

impl Follow {
    /// What to tell, with how far it is in percent.
    pub fn moment(
        &mut self,
        time: f64,
        length: Option<f64>,
        paused: bool,
        ended: bool,
    ) -> Option<(Act, f64)> {
        let length = length.filter(|length| *length > 0.0)?;
        let before = self.last.replace((time, length));
        let jumped = before.is_some_and(|(last, _)| (time - last).abs() > JUMP);
        let act = match (ended, paused) {
            (true, _) => Act::Stop,
            (false, true) => Act::Pause,
            (false, false) => Act::Start,
        };
        // Paused before it ever played, or once it's over, there's nothing to say.
        let quiet = match self.told {
            None | Some(Act::Stop) => act != Act::Start,
            Some(told) => told == act && !(jumped && act == Act::Start),
        };
        if quiet {
            return None;
        }
        self.told = Some(act);
        Some((act, percent(time, length)))
    }

    /// Nobody watches it any more.
    pub fn over(&mut self) -> Option<(Act, f64)> {
        let (time, length) = self.last?;
        if matches!(self.told, None | Some(Act::Stop)) {
            return None;
        }
        self.told = Some(Act::Stop);
        Some((Act::Stop, percent(time, length)))
    }
}

fn percent(time: f64, length: f64) -> f64 {
    ((time / length * 100.0).clamp(0.0, 100.0) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_of_changes_and_not_of_time_going_by() {
        let mut follow = Follow::default();
        let hour = Some(3600.0);
        // How long it is isn't known at once, and it may begin paused.
        assert_eq!(follow.moment(0.0, None, false, false), None);
        assert_eq!(follow.moment(0.0, hour, true, false), None);
        assert_eq!(
            follow.moment(36.0, hour, false, false),
            Some((Act::Start, 1.0))
        );
        for second in 37..90 {
            assert_eq!(follow.moment(second.into(), hour, false, false), None);
        }
        assert_eq!(
            follow.moment(90.0, hour, true, false),
            Some((Act::Pause, 2.5))
        );
        assert_eq!(follow.moment(90.0, hour, true, false), None);
        // Going elsewhere while it's paused changes nothing for them yet.
        assert_eq!(follow.moment(1800.0, hour, true, false), None);
        assert_eq!(
            follow.moment(1800.0, hour, false, false),
            Some((Act::Start, 50.0))
        );
        assert_eq!(
            follow.moment(2700.0, hour, false, false),
            Some((Act::Start, 75.0))
        );
        assert_eq!(follow.over(), Some((Act::Stop, 75.0)));
        assert_eq!(follow.over(), None);
        assert!(!Act::Stop.counts_at(75.0) && Act::Stop.counts_at(80.1));
        assert!(!Act::Pause.counts_at(95.0));
    }

    #[test]
    fn counts_an_ending_once() {
        let mut follow = Follow::default();
        let length = Some(100.0);
        assert!(follow.moment(50.0, length, false, false).is_some());
        assert_eq!(
            follow.moment(100.0, length, true, true),
            Some((Act::Stop, 100.0))
        );
        assert_eq!(follow.moment(100.0, length, true, true), None);
        assert_eq!(follow.over(), None);
        // Played again from the start.
        assert_eq!(
            follow.moment(0.0, length, false, false),
            Some((Act::Start, 0.0))
        );
    }

    #[test]
    fn says_nothing_of_what_never_played() {
        assert_eq!(Follow::default().over(), None);
        let mut follow = Follow::default();
        follow.moment(5.0, Some(100.0), true, false);
        assert_eq!(follow.over(), None);
    }
}
