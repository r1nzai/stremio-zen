//! mpv as this app uses it. [`Player`] takes commands and tells its [`State`]; on Windows,
//! [`window::VideoWindow`] is where its picture goes. No interface in here. See `specs/player.md`.

mod ffi;
mod player;
mod state;
#[cfg(windows)]
pub mod window;

pub use ffi::{Library, MissingLibrary};
pub use player::{LOUDEST, Media, Options, Player};
pub use state::{Failure, Phase, State, Track, TrackKind};
