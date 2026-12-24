//! stremio-core on the desktop. Core does the thinking; this gives it a network, a disk and a
//! clock ([`DesktopEnv`]), starts it ([`Bridge`]), and turns its state into what the screens draw
//! ([`Title`], [`Row`]). See `specs/architecture.md`.

mod cache;
mod choices;
mod env;
mod kept;
mod library;
mod marks;
mod merge;
mod model;
mod offered;
mod runtime;
mod settings;
mod skip;
mod store;
mod timing;
mod views;
mod watching;

pub use choices::{ForRelease, ForTitle, Ours, Picked, Subtitles, Timing};
pub use env::DesktopEnv;
pub use kept::{Kept, Order, plain_name};
pub use library::Standing;
pub use marks::{Marks, Seen};
pub use merge::{Merged, merge};
pub use model::{AppModel, AppModelField as Field};
pub use offered::{Offered, StremioSays};
pub use runtime::{Bridge, Change, StartError, error_text};
pub use settings::{Autoplay, Tastes};
pub use skip::SkipTimes;
pub use stremio_core::runtime::msg::Event;
pub use timing::HostTiming;
pub use views::{
    Addon, Details, Episode, Resume, Row, RowState, Shape, Title, keep_ready, kind_name,
};
pub use watching::{Left, Moment, ToWatch, Watching};
