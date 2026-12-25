//! What stays once the window is closed, if that's wanted: an icon beside the clock, and a look
//! now and then for new episodes. It's a process of its own without a window, so that the memory
//! that pages, pictures and the graphics card take is given back. See `specs/tray.md`.

use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};

use bridge::{Bridge, Change, Field, Fresh, Lead, link_to};
use futures::{
    Stream, StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
    executor::block_on,
};

use crate::{
    desktop,
    door::{Behind, Door, HAS_ICON, Knock},
    remembered::{self, Looks},
    update::{self, Outcome, Told},
};

/// Started with this, there's no window.
pub const ALONE: &str = "--tray";

/// The account and what's out are looked at this often. Core asks the addons every six hours.
const EACH: Duration = Duration::from_secs(60 * 60);
/// What core hears comes in many pieces.
const SETTLES: Duration = Duration::from_secs(2);

/// The window has closed for good, and not only to the icon.
static QUITS: AtomicBool = AtomicBool::new(false);
static STAYS: AtomicBool = AtomicBool::new(false);

/// Whether closing the window leaves the icon.
pub fn stays(looks: &Looks) -> bool {
    HAS_ICON && looks.stays.unwrap_or(true)
}

/// Closing the window now ends everything.
pub fn quit() {
    QUITS.store(true, Ordering::SeqCst);
}

/// As the window closes, while there's still somebody to ask.
pub fn note(bridge: &Bridge) {
    STAYS.store(stays(&remembered::looks(bridge)), Ordering::SeqCst);
}

/// Whether to start what stays, once everything is written down.
pub fn comes() -> bool {
    STAYS.load(Ordering::SeqCst) && !QUITS.load(Ordering::SeqCst)
}

enum Heard {
    Core(Change),
    Knock(Knock),
    Update(Told),
    /// Something may have come out.
    Settled,
    Hour,
}

/// How it ends.
enum Then {
    Quit,
    /// The app is on its way.
    GiveWay,
    Open(Option<String>),
    /// This is an old version of what's in place by now.
    Again,
}

struct Tray {
    bridge: Bridge,
    door: Door,
    heard: UnboundedSender<Heard>,
    settles: bool,
    /// What was told of last, for when that's pressed.
    about: Option<Lead>,
    updates: bool,
    /// When the last hour was over.
    hour: SystemTime,
}

pub fn run(folder: &Path, bridge: Bridge, changes: UnboundedReceiver<Change>) {
    let (door, knocks) = Door::open(Behind::Tray);
    let (heard, mut hears) = unbounded();
    let mut tray = Tray {
        door,
        heard,
        settles: false,
        about: None,
        updates: false,
        hour: SystemTime::now(),
        bridge,
    };
    tray.pass_on(changes, Heard::Core);
    tray.pass_on(knocks, Heard::Knock);
    if update::take_over(folder) {
        match update::go_on(folder) {
            Some(told) => {
                tray.updates = true;
                tray.pass_on(told, Heard::Update);
            }
            None => tracing::warn!("the update can't go on"),
        }
    }
    tray.greet();
    tray.bridge.told_of_episodes();
    tray.look();
    tray.after(EACH, Heard::Hour);
    let then = loop {
        let Some(heard) = block_on(hears.next()) else {
            break Then::Quit;
        };
        if let Some(then) = tray.hear(heard) {
            break then;
        }
    };
    let Tray {
        bridge,
        door,
        updates,
        ..
    } = tray;
    // The icon first: that's what is looked at.
    drop(door);
    if updates {
        update::close();
        if !matches!(then, Then::Quit) {
            update::hand_over(folder);
        }
    }
    bridge.finish();
    match then {
        Then::Quit | Then::GiveWay => {}
        Then::Open(link) => update::start(link.as_deref()),
        Then::Again => update::start(Some(ALONE)),
    }
}

impl Tray {
    fn pass_on<T: Send + 'static>(
        &self,
        mut from: impl Stream<Item = T> + Unpin + Send + 'static,
        what: fn(T) -> Heard,
    ) {
        let heard = self.heard.clone();
        self.bridge.tokio().spawn(async move {
            while let Some(one) = from.next().await {
                if heard.unbounded_send(what(one)).is_err() {
                    return;
                }
            }
        });
    }

    fn after(&self, wait: Duration, what: Heard) {
        let heard = self.heard.clone();
        self.bridge.tokio().spawn(async move {
            tokio::time::sleep(wait).await;
            let _ = heard.unbounded_send(what);
        });
    }

    /// Says once where the app went.
    fn greet(&self) {
        if remembered::looks(&self.bridge).knows_tray {
            return;
        }
        remembered::change(&self.bridge, |looks| looks.knows_tray = true);
        self.door.say(
            "Stremio Zen is still here",
            "It tells you when a new episode is out. Right-click this icon to quit. Settings has \
             a switch for it, under This PC.",
        );
    }

    fn look(&self) {
        self.bridge.sync();
        self.bridge.look_for_episodes();
    }

    fn hear(&mut self, heard: Heard) -> Option<Then> {
        match heard {
            Heard::Core(Change::State(fields)) if fields.contains(&Field::Ctx) => {
                if !self.settles {
                    self.settles = true;
                    self.after(SETTLES, Heard::Settled);
                }
            }
            Heard::Core(_) => {}
            Heard::Settled => {
                self.settles = false;
                let fresh = self.bridge.fresh_episodes();
                self.tell(&fresh);
            }
            Heard::Hour => {
                // After sleep the network takes a moment, and core wouldn't ask again for hours.
                let slept = self.hour.elapsed().unwrap_or_default() > EACH * 3 / 2;
                self.hour = SystemTime::now();
                if slept {
                    self.after(Duration::from_secs(60), Heard::Hour);
                } else {
                    self.look();
                    self.after(EACH, Heard::Hour);
                }
            }
            Heard::Knock(Knock::Open(link)) => return Some(Then::Open(link)),
            Heard::Knock(Knock::Said) => {
                return Some(Then::Open(self.about.take().as_ref().and_then(link_to)));
            }
            Heard::Knock(Knock::GiveWay) => return Some(Then::GiveWay),
            Heard::Knock(Knock::Quit) => return Some(Then::Quit),
            Heard::Update(Told::Progress(_)) => {}
            Heard::Update(Told::End(outcome)) => {
                self.updates = false;
                self.about = None;
                match outcome {
                    Outcome::Updated => return Some(Then::Again),
                    Outcome::Failed(_) => self.door.say(
                        "Stremio Zen didn't update",
                        "You still have the version you had. Open it to try again.",
                    ),
                    Outcome::Stopped | Outcome::Nothing => {}
                }
            }
        }
        None
    }

    fn tell(&mut self, fresh: &[Fresh]) {
        // Somebody with a PIN has it so that others don't see what they watch.
        let secret = self
            .bridge
            .read(|model| model.member().is_some_and(|member| member.has_pin));
        let Some((title, text)) = words(fresh, secret) else {
            return;
        };
        self.about = match fresh {
            [one] => Some(one.to.clone()),
            _ => None,
        };
        self.door.say(&title, &text);
    }
}

/// What's said of `fresh`.
fn words(fresh: &[Fresh], secret: bool) -> Option<(String, String)> {
    let count: usize = fresh.iter().map(|one| one.count).sum();
    let episodes = |count: usize| match count {
        1 => "A new episode is out".to_owned(),
        _ => format!("{count} new episodes are out"),
    };
    match fresh {
        [] => None,
        _ if secret => Some((desktop::NAME.to_owned(), episodes(count))),
        [one] => {
            let text = match &one.episode {
                Some(episode) => format!("{episode} is out"),
                None => episodes(one.count),
            };
            Some((one.name.clone(), text))
        }
        _ => {
            let names: Vec<_> = fresh.iter().take(4).map(|one| &*one.name).collect();
            let more = fresh.len() - names.len();
            let mut text = names.join(", ");
            if more > 0 {
                text += &format!(" and {more} more");
            }
            Some((episodes(count), text))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_came_out_and_names_nothing_that_is_secret() {
        let one = |name: &str, episode: Option<&str>, count| Fresh {
            name: name.into(),
            episode: episode.map(Into::into),
            count,
            to: Lead::Title("series".into(), name.into()),
        };
        let said = |fresh: &[Fresh], secret| {
            words(fresh, secret).map(|(title, text)| format!("{title}: {text}"))
        };
        let river = one("River", Some("S2 E3"), 1);
        assert_eq!(said(&[], false), None);
        assert_eq!(
            said(std::slice::from_ref(&river), false).unwrap(),
            "River: S2 E3 is out"
        );
        let harbour = one("Harbour", None, 3);
        assert_eq!(
            said(std::slice::from_ref(&harbour), false).unwrap(),
            "Harbour: 3 new episodes are out"
        );
        let both = [river, harbour];
        assert_eq!(
            said(&both, false).unwrap(),
            "4 new episodes are out: River, Harbour"
        );
        assert_eq!(
            said(&both, true).unwrap(),
            "Stremio Zen: 4 new episodes are out"
        );
        let many: Vec<_> = (0..6).map(|n| one(&format!("N{n}"), None, 1)).collect();
        assert!(said(&many, false).unwrap().ends_with("N3 and 2 more"));
    }
}
