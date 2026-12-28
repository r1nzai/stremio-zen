//! What's as it was left the next time the app starts, beyond what's chosen for one title. Which
//! things are, and which aren't, is in `specs/design.md`.

use std::collections::BTreeMap;

use bridge::{Bridge, Row, RowState, Shape};
use gpui::{App, Bounds, DisplayId, Pixels, Size, Window, WindowBounds, bounds, point, px, size};
use serde::{Deserialize, Serialize};

use crate::{mini, watch::outside};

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

/// How far it's watched, as the marks on the posters have it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Which {
    #[default]
    Any,
    Unwatched,
    Begun,
    Watched,
}

/// Which releases are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Showing {
    #[default]
    All,
    Cached,
    FourK,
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
    pub shapes: Shapes,
}

/// The rows of Board whose pictures aren't posters, by their names: what stands in for a row has
/// its shape before any of it is there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shapes(BTreeMap<String, Shape>);

impl Shapes {
    /// Not by its key, which can hold an addon's link, and that a password.
    fn name(row: &Row) -> String {
        format!("{} · {}", row.addon, row.name)
    }

    pub fn of(&self, row: &Row) -> Shape {
        self.0.get(&Self::name(row)).copied().unwrap_or_default()
    }

    /// Takes note of the shapes of those that are there. Whether any is another than it was.
    pub fn learn(&mut self, rows: &[Row]) -> bool {
        let before = self.0.clone();
        for row in rows {
            let RowState::Ready(titles) = &row.state else {
                continue;
            };
            match titles.first().map(|title| title.shape) {
                Some(Shape::Poster) => self.0.remove(&Self::name(row)),
                Some(shape) => self.0.insert(Self::name(row), shape),
                None => None,
            };
        }
        self.0 != before
    }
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
    pub fn of(window: &Window) -> Self {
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
