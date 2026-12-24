//! The keys there are, to be read on the Settings page and in the player.

use gpui::{AnyElement, IntoElement, div, prelude::*, px};
use zen::Kbd;

type Keys = [(&'static str, &'static [&'static str])];

pub const APP: &Keys = &[
    ("Search", &["Ctrl", "K"]),
    ("Board, Discover, Library, Calendar", &["Ctrl", "1 2 3 4"]),
    ("From poster to poster", &["Arrows"]),
    ("Open", &["Enter"]),
    ("Menu of a poster or a release", &["Shift", "F10"]),
    ("Back", &["Esc"]),
    ("Pause the small player", &["Ctrl", "Space"]),
    ("Make it large again", &["Ctrl", "Enter"]),
    ("Settings", &["Ctrl", ","]),
    ("This list", &["Ctrl", "/"]),
    ("Fullscreen", &["F11"]),
];

pub const PLAYER: &Keys = &[
    ("Pause and go on", &["Space"]),
    ("Twice as fast, while it's held", &["Space"]),
    ("Back and on", &["←", "→"]),
    ("Back and on, a little", &["Shift", "← →"]),
    ("Louder and quieter", &["↑", "↓"]),
    ("Mute", &["M"]),
    ("Fullscreen", &["F"]),
    ("Picture in picture, and back", &["W"]),
    ("Next and previous episode", &["N", "P"]),
    ("Skip what's offered", &["Enter"]),
    ("Episodes", &["E"]),
    ("Subtitles on and off", &["C"]),
    ("Choose subtitles", &["S"]),
    ("Subtitles earlier and later", &["G", "H"]),
    ("Fit subtitles by ear", &["T"]),
    ("Subtitles smaller and larger", &["-", "="]),
    ("Choose the sound", &["A"]),
    ("Playback", &["D"]),
    ("Slower, faster, normal", &["[", "]", "R"]),
    ("Fit, fill or stretch the picture", &["V"]),
    ("Close", &["Esc"]),
];

/// One line of a list: what it does, and the keys for it.
pub fn line((does, keys): &(&'static str, &'static [&'static str])) -> AnyElement {
    div()
        .min_h(px(32.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(div().min_w_0().child(*does))
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(4.0))
                .children(keys.iter().map(|key| Kbd::new(*key))),
        )
        .into_any_element()
}
