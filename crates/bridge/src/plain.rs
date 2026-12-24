//! Streams of any addon, as the protocol has them. AIOStreams has a way of its own, which says
//! more (`crates/aiostreams`).

use std::collections::HashMap;

use stremio_core::{
    constants::STREAM_RESOURCE_NAME,
    runtime::Env,
    types::{
        addon::{ResourcePath, ResourceResponse},
        resource::{Stream, StreamSource},
    },
};
use url::Url;

use crate::{Addon, AppModel, DesktopEnv, views::said};

#[derive(Clone, PartialEq)]
pub enum Leads {
    /// To the video. It's a credential: not for the log.
    Video(Url),
    /// To a page, for a browser.
    Page(Url),
    Torrent(String),
    Usenet,
    /// To nothing this app knows.
    Nowhere,
}

#[derive(Clone, PartialEq)]
pub struct PlainStream {
    pub name: String,
    pub about: String,
    pub leads: Leads,
    pub filename: Option<String>,
    pub video_hash: Option<String>,
    pub size: Option<u64>,
    pub binge_group: Option<String>,
    pub headers: HashMap<String, String>,
    /// Their links and languages.
    pub subtitles: Vec<(String, String)>,
}

impl From<Stream> for PlainStream {
    fn from(stream: Stream) -> Self {
        let web = |url: &Url| matches!(url.scheme(), "http" | "https");
        let leads = match &stream.source {
            StreamSource::Url { url } if web(url) => Leads::Video(url.clone()),
            StreamSource::Torrent { info_hash, .. } => {
                Leads::Torrent(info_hash.iter().map(|byte| format!("{byte:02x}")).collect())
            }
            StreamSource::Nzb { .. } => Leads::Usenet,
            StreamSource::External { external_url, .. } => match external_url {
                Some(url) if web(url) => Leads::Page(url.clone()),
                _ => Leads::Nowhere,
            },
            StreamSource::YouTube { .. } => {
                let page = stream.download_url().and_then(|url| Url::parse(&url).ok());
                page.map_or(Leads::Nowhere, Leads::Page)
            }
            _ => Leads::Nowhere,
        };
        let subtitles = stream.subtitles.iter();
        let hints = stream.behavior_hints;
        Self {
            leads,
            subtitles: subtitles
                .map(|file| (file.url.to_string(), file.lang.clone()))
                .collect(),
            name: stream.name.unwrap_or_default(),
            about: stream.description.unwrap_or_default(),
            filename: hints.filename,
            video_hash: hints.video_hash,
            size: hints.video_size,
            binge_group: hints.binge_group,
            headers: hints
                .proxy_headers
                .map(|own| own.request)
                .unwrap_or_default(),
        }
    }
}

impl AppModel {
    /// The addons that may have streams of a film or an episode.
    pub fn have_streams(&self, kind: &str, video: &str) -> Vec<Addon> {
        let path = ResourcePath::without_extra(STREAM_RESOURCE_NAME, kind, video);
        let addons = self.ctx.profile.addons.iter();
        addons
            .filter(|addon| addon.manifest.is_resource_supported(&path))
            .map(Addon::from)
            .collect()
    }
}

impl Addon {
    /// Asks it for streams. Nothing found isn't a failure.
    pub async fn streams(self, kind: String, video: String) -> Result<Vec<PlainStream>, String> {
        let path = ResourcePath::without_extra(STREAM_RESOURCE_NAME, &kind, &video);
        let answer = DesktopEnv::addon_transport(&self.link).resource(&path);
        match answer.await {
            Ok(ResourceResponse::Streams { streams }) => {
                Ok(streams.into_iter().map(PlainStream::from).collect())
            }
            Ok(_) => Err("It answered with something else.".to_owned()),
            Err(error) => Err(said(&error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_a_stream_leads() {
        let leads = |stream: serde_json::Value| {
            PlainStream::from(serde_json::from_value::<Stream>(stream).unwrap()).leads
        };
        let url = |url: &str| Url::parse(url).unwrap();
        assert!(
            leads(serde_json::json!({ "url": "https://x.example/a.mkv" }))
                == Leads::Video(url("https://x.example/a.mkv"))
        );
        assert!(
            leads(serde_json::json!({ "externalUrl": "https://shop.example/a" }))
                == Leads::Page(url("https://shop.example/a"))
        );
        // Nothing that would start another program.
        assert!(leads(serde_json::json!({ "externalUrl": "steam://run/1" })) == Leads::Nowhere);
        let hash = "0123456789abcdef0123456789abcdef01234567";
        assert!(leads(serde_json::json!({ "infoHash": hash })) == Leads::Torrent(hash.to_owned()));
        assert!(matches!(
            leads(serde_json::json!({ "ytId": "abc" })),
            Leads::Page(_)
        ));
    }
}
