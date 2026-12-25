//! What a search returns. Written to survive other versions of AIOStreams: anything may be null,
//! missing or new.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};
use url::Url;

/// Null reads as the default, as missing does.
fn null_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    d: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchData {
    /// In the order the user's own configuration ranks them: never sort these.
    #[serde(deserialize_with = "null_default")]
    pub results: Vec<Stream>,
    /// What went wrong at its sources.
    #[serde(deserialize_with = "null_default")]
    pub errors: Vec<Note>,
    #[serde(deserialize_with = "null_default")]
    pub statistics: Vec<Note>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Note {
    #[serde(deserialize_with = "null_default")]
    pub title: String,
    #[serde(deserialize_with = "null_default")]
    pub description: String,
}

#[derive(Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Stream {
    /// A debrid link: it's a credential, so `Debug` hides it.
    pub url: Option<String>,
    pub info_hash: Option<String>,
    pub nzb_url: Option<String>,
    pub external_url: Option<String>,
    pub yt_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,

    pub filename: Option<String>,
    /// What OpenSubtitles knows the file by, if its source said.
    pub video_hash: Option<String>,
    /// That came with it.
    #[serde(deserialize_with = "null_default")]
    pub subtitles: Vec<SubtitleFile>,
    pub folder_name: Option<String>,
    /// Bytes.
    pub size: Option<f64>,
    pub duration: Option<f64>,
    pub bitrate: Option<f64>,

    pub addon: Option<String>,
    pub indexer: Option<String>,
    pub service: Option<String>,
    pub cached: Option<bool>,
    #[serde(deserialize_with = "null_default")]
    pub library: bool,
    #[serde(deserialize_with = "null_default")]
    pub proxied: bool,
    pub seeders: Option<f64>,
    pub age: Option<f64>,
    pub message: Option<String>,

    /// The same for episodes of one release.
    pub binge_group: Option<String>,
    pub seadex: Option<bool>,
    pub seadex_best: Option<bool>,

    #[serde(deserialize_with = "null_default")]
    pub request_headers: HashMap<String, String>,
    /// How an addon other than AIOStreams describes it, in its own words.
    #[serde(skip)]
    pub said: Option<String>,
    /// And that addon's link: a credential like the stream's own.
    #[serde(skip)]
    pub from: Option<Url>,
    #[serde(deserialize_with = "null_default")]
    pub parsed_file: ParsedFile,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SubtitleFile {
    pub url: String,
    pub lang: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParsedFile {
    pub resolution: Option<String>,
    pub quality: Option<String>,
    pub encode: Option<String>,
    pub release_group: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub visual_tags: Vec<String>,
    #[serde(deserialize_with = "null_default")]
    pub audio_tags: Vec<String>,
    #[serde(deserialize_with = "null_default")]
    pub audio_channels: Vec<String>,
    #[serde(deserialize_with = "null_default")]
    pub languages: Vec<String>,
    /// Only there when AIOStreams has looked inside the file.
    #[serde(deserialize_with = "null_default")]
    pub audio_tracks: Vec<MediaTrack>,
    #[serde(deserialize_with = "null_default")]
    pub subtitle_tracks: Vec<MediaTrack>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaTrack {
    pub index: Option<u32>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub title: Option<String>,
    pub channels: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub default: bool,
    #[serde(deserialize_with = "null_default")]
    pub forced: bool,
    #[serde(deserialize_with = "null_default")]
    pub commentary: bool,
    #[serde(deserialize_with = "null_default")]
    pub original: bool,
    #[serde(deserialize_with = "null_default")]
    pub hearing_impaired: bool,
}

/// Why a result can't be played here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unplayable {
    /// A torrent nobody resolved: this app has no torrent engine.
    Torrent,
    /// A usenet file nobody resolved.
    Usenet,
    /// It opens somewhere else.
    External,
    NoLink,
}

impl Unplayable {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Torrent => "Needs a torrent engine",
            Self::Usenet => "Needs a usenet service",
            Self::External => "Opens in the browser",
            Self::NoLink => "No link was returned",
        }
    }
}

impl Stream {
    /// The link to play, or why there isn't one.
    pub fn playable(&self) -> Result<Url, Unplayable> {
        if let Some(url) = self.url.as_deref().and_then(|url| Url::parse(url).ok())
            && matches!(url.scheme(), "http" | "https")
        {
            return Ok(url);
        }
        Err(if self.info_hash.is_some() {
            Unplayable::Torrent
        } else if self.nzb_url.is_some() {
            Unplayable::Usenet
        } else if self.external_url.is_some() || self.yt_id.is_some() {
            Unplayable::External
        } else {
            Unplayable::NoLink
        })
    }

    /// The debrid service doesn't have it yet, and would get it only once it's asked for.
    pub fn is_to_be_cached(&self) -> bool {
        self.cached == Some(false) && self.playable().is_ok()
    }

    /// The page it opens in a browser, if that's what it does.
    pub fn page(&self) -> Option<Url> {
        let url = Url::parse(self.external_url.as_deref()?).ok()?;
        (self.playable() == Err(Unplayable::External) && matches!(url.scheme(), "http" | "https"))
            .then_some(url)
    }

    /// The size as people say it: `18.2 GB`.
    pub fn size_label(&self) -> Option<String> {
        let bytes = self.size.filter(|size| *size > 0.0)?;
        let (unit, scale) = [("GB", 1u64 << 30), ("MB", 1 << 20)]
            .into_iter()
            .find(|(_, scale)| bytes >= *scale as f64)
            .unwrap_or(("KB", 1 << 10));
        let value = bytes / scale as f64;
        Some(if unit == "GB" {
            format!("{value:.1} {unit}")
        } else {
            format!("{value:.0} {unit}")
        })
    }

    /// One line for what will play: `2160p · DV · Atmos 7.1 · 18.2 GB · cached`.
    pub fn summary(&self) -> String {
        let file = &self.parsed_file;
        let mut parts: Vec<String> = Vec::new();
        parts.extend(file.resolution.clone());
        parts.extend(file.quality.clone());
        parts.extend(file.visual_tags.iter().cloned());
        parts.extend(
            file.audio_tags
                .first()
                .map(|tag| match file.audio_channels.first() {
                    Some(channels) => format!("{tag} {channels}"),
                    None => tag.clone(),
                }),
        );
        parts.extend(self.size_label());
        parts.extend(
            self.cached
                .map(|cached| if cached { "cached" } else { "not cached" }.to_owned()),
        );
        if parts.is_empty() {
            parts.extend(self.filename.clone().or_else(|| self.said.clone()));
        }
        parts.join(" · ")
    }
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream")
            .field("summary", &self.summary())
            .field("filename", &self.filename)
            .field("addon", &self.addon)
            .field("service", &self.service)
            .field("playable", &self.playable().map(|_| "<link>"))
            .finish_non_exhaustive()
    }
}
