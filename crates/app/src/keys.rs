//! The keys there are, to be read on the Settings page and in the player.

use gpui::{AnyElement, IntoElement, div, prelude::*, px};
use zen::Kbd;

type Line = (&'static str, &'static [&'static str]);
/// Lists, each with its name.
type Keys = [(&'static str, &'static [Line])];

pub const APP: &Keys = &[(
    "Everywhere",
    &[
        ("Search", &["Ctrl", "K"]),
        ("Board, Discover, Library, Calendar", &["Ctrl", "1 2 3 4"]),
        ("Search, addons, settings", &["0", "5", "6"]),
        ("Move around", &["Arrows"]),
        ("Open", &["Enter"]),
        ("Menu of a poster or a release", &["Shift", "F10"]),
        ("Back", &["Esc", "Backspace"]),
        ("Pause the small player", &["Ctrl", "Space"]),
        ("Make the small player large again", &["Ctrl", "Enter"]),
        ("Settings", &["Ctrl", ","]),
        ("This list", &["Ctrl", "/"]),
        ("Everything larger or smaller", &["Ctrl", "+ -"]),
        ("As large as usual", &["Ctrl", "0"]),
        ("Fullscreen", &["F11"]),
    ],
)];

pub const PLAYER: &Keys = &[
    (
        "In the player",
        &[
            ("Pause and play", &["Space"]),
            ("Twice the speed, while held", &["Space", "Mouse"]),
            ("Back and forward", &["←", "→"]),
            ("Back and forward, a little", &["Shift", "← →"]),
            ("Next and previous episode", &["N", "P"]),
            ("Episode list", &["E"]),
            ("Other releases", &["O"]),
            ("What it's about, and who is in it", &["I"]),
            ("Skip the intro, or what's offered", &["Enter"]),
            ("Slower, faster, normal speed", &["[", "]", "R"]),
            ("Playback menu", &["D"]),
            ("Close", &["Esc"]),
        ],
    ),
    (
        "Sound and picture",
        &[
            ("Volume", &["↑", "↓"]),
            ("Mute", &["M"]),
            ("Choose the audio track", &["A"]),
            ("Fullscreen", &["F"]),
            ("Picture in picture, and back", &["W"]),
            ("Fit, fill or stretch the picture", &["V"]),
        ],
    ),
    (
        "Subtitles in the player",
        &[
            ("On and off", &["C"]),
            ("Choose subtitles", &["S"]),
            ("Earlier and later", &["G", "H"]),
            ("Match them to the sound", &["T"]),
            ("Smaller and larger", &["-", "="]),
        ],
    ),
];

/// One line of a list: what it does, and the keys for it.
pub fn line((does, keys): &Line) -> AnyElement {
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
