//! stremio-core on the desktop. Core does the thinking; this gives it a network, a disk and a
//! clock ([`DesktopEnv`]), starts it ([`Bridge`]), and turns its state into what the screens draw
//! ([`Title`], [`Row`]). See `specs/architecture.md`.

mod addons;
mod alerts;
mod arrange;
mod cache;
mod calendar;
mod choices;
mod credits;
mod env;
mod explore;
mod kept;
mod library;
mod marking;
mod marks;
mod merge;
mod model;
mod offered;
mod opinion;
mod plain;
mod profiles;
mod runtime;
mod searches;
mod settings;
mod skip;
mod spotlight;
mod store;
mod timing;
mod trakt_link;
mod views;
mod watching;

pub use addons::{Plugin, PluginList, addon_link, look_at};
pub use alerts::Fresh;
pub use arrange::{Arranged, Rows};
pub use calendar::{Calendar, Coming};
pub use choices::{Followed, ForRelease, ForTitle, Ours, Picked, Subtitles, Timing};
pub use credits::{Credits, Lead, Named, Person, link_to};
pub use env::{DesktopEnv, Sending};
pub use explore::{Choice, Explore, Filling, Filter, Place, Spot};
pub use kept::{Kept, Order};
pub use library::Standing;
pub use marking::{Scope, Show};
pub use marks::{Marks, Seen};
pub use merge::{Merged, merge, plain as plain_name};
pub use model::{AppModel, AppModelField as Field};
pub use offered::{Offered, Short, StremioSays, body_within};
pub use opinion::Opinion;
pub use plain::{Leads, PlainStream};
pub use profiles::{Edit, Member, PICTURES, PIN, face};
pub use runtime::{Bridge, Change, StartError, error_text};
pub use searches::{Called, Pasted};
pub use settings::{Autoplay, Playback, Tastes};
pub use skip::SkipTimes;
pub use spotlight::{FROM, Highlight, Highlights, Lacks, Source};
pub use stremio_core::runtime::msg::Event;
pub use timing::HostTiming;
pub use trakt_link::TraktLink;
pub use views::{
    Addon, Cast, Details, Episode, Resume, Row, RowState, Shape, Teller, Title, keep_ready,
    kind_name, kind_of_one,
};
pub use watching::{Left, Moment, ToWatch, Watching};
