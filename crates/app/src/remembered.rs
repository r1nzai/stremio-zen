//! What's as it was left the next time the app starts, beyond what's chosen for one title. Which
//! things are, and which aren't, is in `specs/design.md`.

use bridge::Bridge;
use gpui::{
    App, Bounds, Context, DisplayId, Pixels, Size, Window, WindowBounds, bounds, point, px, size,
};
use serde::{Deserialize, Serialize};

use crate::{library::Which, mini, root::Root, title::Showing, watch::outside};

/// A window is moved and sized in many steps. The last one is enough.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(800);
const USUAL: Size<Pixels> = size(px(1320.0), px(840.0));
pub const LEAST: Size<Pixels> = size(px(720.0), px(480.0));

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Looks {
    pub window: Option<Place>,
    /// In percent, 100 at most.
    pub volume: Option<f64>,
    pub mini: mini::Place,
    /// Where picture in picture was.
    pub outside: Option<outside::Place>,
    /// Whether an icon beside the clock stays when the window is closed. It does until it's said.
    pub stays: Option<bool>,
    /// It was said once where the app went.
    pub knows_tray: bool,
}

/// What's as whoever is here left it, and as they like it to look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habits {
    /// Which releases are listed, of any title.
    pub releases: Showing,
    /// Which kind of title is shown in the library: a [`bridge::Title`]'s, or None for all.
    pub library_kind: Option<String>,
    pub library_which: Which,
    /// The catalog last looked through in Discover.
    pub discover: Option<bridge::Spot>,
    /// How large posters are, in percent of the usual.
    pub posters: Option<u32>,
    /// One of Zen's presets.
    pub colour: Option<String>,
    /// How clear the lines behind the pages are, by Zen's name for it.
    pub lines: Option<String>,
    /// The spotlight was put on Board once. From then on it's as they leave it.
    pub knows_spotlight: bool,
}

pub fn habits(bridge: &Bridge) -> Habits {
    bridge.habits().unwrap_or_default()
}

pub fn change_habits(bridge: &Bridge, change: impl FnOnce(&mut Habits)) {
    let before = habits(bridge);
    let mut now = before.clone();
    change(&mut now);
    if now != before {
        bridge.keep_habits(&now);
    }
}

/// Where the window is when it isn't maximized, and whether it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}

pub fn looks(bridge: &Bridge) -> Looks {
    bridge.looks().unwrap_or_default()
}

pub fn change(bridge: &Bridge, change: impl FnOnce(&mut Looks)) {
    let before = looks(bridge);
    let mut now = before.clone();
    change(&mut now);
    if now != before {
        bridge.keep_looks(&now);
    }
}

impl Place {
    fn of(window: &Window) -> Self {
        let now = window.window_bounds();
        let at = now.get_bounds();
        Self {
            x: at.origin.x.into(),
            y: at.origin.y.into(),
            width: at.size.width.into(),
            height: at.size.height.into(),
            // From fullscreen it comes back as a window: it was that for a film.
            maximized: matches!(now, WindowBounds::Maximized(_)),
        }
    }

    fn bounds(self) -> Bounds<Pixels> {
        let least = |given: f32, least: Pixels| px(given).max(least);
        bounds(
            point(px(self.x), px(self.y)),
            size(
                least(self.width, LEAST.width),
                least(self.height, LEAST.height),
            ),
        )
    }

    /// The one of `displays` that has the middle of its title bar, by which it can be moved.
    fn on<T: Copy>(self, displays: &[(T, Bounds<Pixels>)]) -> Option<T> {
        let bar = point(px(self.x + self.width / 2.0), px(self.y + 20.0));
        let on = displays.iter().find(|(_, display)| display.contains(&bar));
        on.map(|(id, _)| *id)
    }
}

/// Where the window opens: where it was, if a display is still there.
pub fn window(place: Option<Place>, cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let displays: Vec<_> = cx.displays().iter().map(|d| (d.id(), d.bounds())).collect();
    let usual = || {
        (
            WindowBounds::Windowed(Bounds::centered(None, USUAL, cx)),
            None,
        )
    };
    let Some(place) = place else { return usual() };
    match place.on(&displays) {
        Some(id) if place.maximized => (WindowBounds::Maximized(place.bounds()), Some(id)),
        Some(id) => (WindowBounds::Windowed(place.bounds()), Some(id)),
        None => usual(),
    }
}

impl Root {
    /// Remembers where the window is, whenever it has been moved.
    pub fn follow_window(window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_bounds(window, |this, window, cx| {
            this.moved = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                let _ = this.update_in(cx, |this, window, _| {
                    let place = Place::of(window);
                    change(&this.bridge, |looks| looks.window = Some(place));
                });
            }));
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_where_theres_a_display() {
        let display = |x: f32| bounds(point(px(x), px(0.0)), size(px(1920.0), px(1080.0)));
        let both = [(1, display(0.0)), (2, display(1920.0))];
        let at = |x, y| Place {
            x,
            y,
            width: 1320.0,
            height: 840.0,
            maximized: false,
        };
        assert_eq!(at(100.0, 50.0).on(&both), Some(1));
        assert_eq!(at(2000.0, 50.0).on(&both), Some(2));
        // Mostly off the edge, but there to be taken hold of.
        assert_eq!(at(-600.0, 900.0).on(&both), Some(1));
        // The second display is gone.
        assert_eq!(at(2000.0, 50.0).on(&both[..1]), None);
        assert_eq!(at(100.0, -500.0).on(&both), None);
    }

    #[test]
    fn reads_what_an_older_version_wrote() {
        let old = r#"{"volume":70.0,"gone":1,"posters":120}"#;
        // They were one until there were profiles.
        let habits: Habits = serde_json::from_str(old).unwrap();
        assert_eq!((habits.posters, habits.releases), (Some(120), Showing::All));
        let old: Looks = serde_json::from_str(old).unwrap();
        assert_eq!(old.volume, Some(70.0));
        let now = serde_json::to_string(&old).unwrap();
        assert_eq!(serde_json::from_str::<Looks>(&now).unwrap(), old);
    }
}
