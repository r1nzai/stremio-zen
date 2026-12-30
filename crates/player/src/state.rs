//! What the player is doing, as the controls need it.

use std::{collections::BTreeMap, sync::Arc};

use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub phase: Phase,
    pub paused: bool,
    /// Waiting for the network.
    pub buffering: bool,
    /// On its way to another time.
    pub seeking: bool,
    /// Seconds.
    pub time: f64,
    pub duration: Option<f64>,
    /// How far it's read ahead, in seconds from the start.
    pub buffered: f64,
    /// 0 to 100, and up to [`crate::LOUDEST`] to amplify.
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    /// These three are shared: they change seldom, and all of this is copied several times a second.
    pub tracks: Arc<Vec<Track>>,
    pub chapters: Arc<Vec<Chapter>>,
    /// The picture's shape as shown, in pixels.
    pub size: Option<(u32, u32)>,
    /// The hardware decoder in use: `d3d11va`. None is software.
    pub hardware: Option<String>,
    pub dropped_frames: i64,
    /// mpv can blur its picture where it's told to: [`crate::Player::set_glass`].
    pub has_glass: bool,
    /// From the last load to its first picture.
    pub first_frame_ms: Option<u64>,
    /// By mpv's own names, while [`crate::Player::tell_details`] is on.
    pub details: Arc<BTreeMap<String, String>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            paused: false,
            buffering: false,
            seeking: false,
            time: 0.0,
            duration: None,
            buffered: 0.0,
            volume: 100.0,
            muted: false,
            speed: 1.0,
            tracks: Arc::default(),
            chapters: Arc::default(),
            size: None,
            hardware: None,
            dropped_frames: 0,
            has_glass: false,
            first_frame_ms: None,
            details: Arc::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// Asked for, and no picture yet.
    Loading,
    /// There's a picture, playing or paused.
    Showing,
    /// Played to the end; the last picture stays.
    Ended,
    Failed(Failure),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The link didn't open: it has expired, or the server said no.
    Link,
    /// It opened, but there's nothing in it that plays.
    Format,
    /// No way to show pictures or make sound on this machine.
    Output,
    /// What came stopped coming, well before the end.
    Broke,
    /// A few seconds of notice came in the place of the file.
    Notice,
    /// It stood still, and did so again each time it was started anew.
    Stuck,
    Other(String),
}

impl Failure {
    pub(crate) fn from_code(code: i32, text: String) -> Self {
        match code {
            -13 => Self::Link,
            -17 | -16 => Self::Format,
            -14 | -15 => Self::Output,
            _ => Self::Other(text),
        }
    }

    pub fn reason(&self) -> String {
        match self {
            Self::Link => "The link didn't open. It may have expired.".into(),
            Self::Format => "There's nothing in this file that can be played.".into(),
            Self::Output => "The picture or the sound couldn't be started.".into(),
            Self::Broke => "The stream broke off before its end. It goes on from here if you play \
                            it again."
                .into(),
            Self::Notice => "A short notice came instead. The debrid service may still have to \
                             cache this release."
                .into(),
            Self::Stuck => {
                "Starting it again didn't help. It goes on from here if you try once more.".into()
            }
            Self::Other(text) => format!("The player stopped: {text}."),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    Video,
    Audio,
    #[serde(rename = "sub")]
    Subtitle,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Chapter {
    #[serde(default)]
    pub title: Option<String>,
    /// Seconds from the start.
    pub time: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Track {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: TrackKind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub codec: Option<String>,
    #[serde(default, rename = "demux-channel-count")]
    pub channels: Option<u32>,
    /// `Dolby TrueHD + Dolby Atmos`, in an mpv new enough to say.
    #[serde(default)]
    pub codec_profile: Option<String>,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub forced: bool,
    /// From another file than the video.
    #[serde(default)]
    pub external: bool,
    /// Which one.
    #[serde(default)]
    pub external_filename: Option<String>,
    /// It describes what's seen, or what's heard.
    #[serde(default)]
    pub visual_impaired: bool,
    #[serde(default)]
    pub hearing_impaired: bool,
}
