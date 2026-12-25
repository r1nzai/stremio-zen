//! AIOStreams' own HTTP API: streams with everything it parsed, which the Stremio addon protocol
//! has no room for. See `specs/aiostreams.md`.

mod cache;
mod client;
mod config;
mod pick;
mod plain;
mod types;

pub use cache::{Caching, is_its_own, start_caching};
pub use client::{Account, Client, Error, Health};
pub use config::{Config, Posters, RESOLUTIONS, Source, Switches, spelt};
pub use pick::{Again, Known, play_best};
pub use plain::Said;
pub use types::{MediaTrack, Note, ParsedFile, SearchData, Stream, SubtitleFile, Unplayable};
