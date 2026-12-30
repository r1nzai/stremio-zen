//! mpv as this app uses it. [`Player`] takes commands and tells its [`State`]; on Windows,
//! [`window::VideoWindow`] is where its picture goes. No interface in here. See `specs/player.md`.

#[cfg(windows)]
pub mod card;
mod ffi;
mod glass;
mod hear;
mod player;
mod pulse;
mod state;
#[cfg(windows)]
pub mod window;

pub use ffi::{Library, MissingLibrary};
pub use glass::{Glass, PANES, Pane};
pub use hear::{Ear, LEVEL_EACH};
pub use player::{LOUDEST, Look, Media, Options, Player, Scale};
pub use pulse::Stuck;
pub use state::{Chapter, Failure, Phase, State, Track, TrackKind};
