//! Subtitles without a player or an interface: the lines in a file ([`read`]), languages by name
//! ([`language`]), the number a video file goes by ([`hash`]), and where a file's lines fit the
//! speech that's heard ([`fit`]). See `specs/player.md`, "Subtitles and audio".

mod cues;
mod fit;
pub mod hash;
pub mod language;

pub use cues::{Cue, read};
pub use fit::{Fit, Levels, STEP, fit};
