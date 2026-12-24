//! Trakt's API, as far as the app uses it. No UI and nothing of Stremio's.
//!
//! What it's written from: <https://developer.trakt.tv/docs>, as it was in December 2026. See
//! `specs/trakt.md` for what of it nobody has seen yet.

mod client;
mod follow;
mod sign_in;
mod types;

pub use client::{Client, Error, Kept};
pub use follow::{Act, Follow};
pub use sign_in::{REDIRECT, SignIn, Tokens};
pub use types::{About, Ids, Listed, Paused, Rated, UpNext, What};
