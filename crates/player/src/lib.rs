//! mpv as this app uses it. [`Player`] takes commands and tells its [`State`]; on Windows,
//! [`window::VideoWindow`] is where its picture goes. No interface in here. See `specs/player.md`.

mod ffi;
mod hear;
mod player;
mod state;
#[cfg(windows)]
pub mod window;

pub use ffi::{Library, MissingLibrary};
pub use hear::{Ear, LEVEL_EACH};
pub use player::{LOUDEST, Look, Media, Options, Player, Scale};
pub use state::{Chapter, Failure, Phase, State, Track, TrackKind};
