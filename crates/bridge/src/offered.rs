//! Subtitles from addons, and what Stremio knows of how they fit.

use reqwest::{
    StatusCode,
    header::{CONTENT_RANGE, RANGE},
};
use stremio_core::{
    constants::OPEN_SUBTITLES_ADDON_ID,
    models::common::Loadable,
    runtime::msg::{ActionPlayer, SupporterSubtitlesAutoSyncArgs},
};
use subtitles::hash;
use url::Url;

use crate::{AppModel, Bridge, DesktopEnv, ToWatch};

/// Larger than any subtitle file.
const LARGEST: usize = 20 << 20;

/// A subtitle file an addon has.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    /// The addon's name.
    pub from: String,
    /// As the addon wrote it.
    pub lang: String,
    pub label: Option<String>,
    pub link: Url,
    /// Stremio knows how it goes with this very file: this many seconds later, often 0.
    pub fits: Option<f64>,
    addon: Url,
    id: String,
    /// Stremio can say how those of its own addon fit.
    pub known_to_stremio: bool,
}

/// What came of asking Stremio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StremioSays {
    Nothing,
    Waiting,
    /// It's in [`Offered::fits`], of those it knows.
    Known,
}

impl AppModel {
    /// What the addons have for what's playing, and whether some are still being asked.
    pub fn offered(&self) -> (Vec<Offered>, bool) {
        let mut waiting = self.player.selected.is_some() && self.player.video_params.is_none();
        let mut offered: Vec<Offered> = vec![];
        for answer in &self.player.subtitles {
            let files = match &answer.content {
                Some(Loadable::Ready(files)) => files,
                Some(Loadable::Err(_)) => continue,
                _ => {
                    waiting = true;
                    continue;
                }
            };
            let base = &answer.request.base;
            let mut addons = self.ctx.profile.addons.iter();
            let addon = addons.find(|addon| &addon.transport_url == base);
            let from = addon.map_or_else(String::new, |addon| addon.manifest.name.clone());
            let known = addon.is_some_and(|addon| addon.manifest.id == OPEN_SUBTITLES_ADDON_ID);
            for file in files {
                if offered.iter().any(|other| other.link == file.url) {
                    continue;
                }
                offered.push(Offered {
                    from: from.clone(),
                    lang: file.lang.clone(),
                    label: file.label.clone().filter(|label| !label.trim().is_empty()),
                    link: file.url.clone(),
                    fits: match (file.sub_group, file.sub_group_offset) {
                        (_, Some(ms)) => Some(ms as f64 / 1000.0),
                        (Some(0), None) => Some(0.0),
                        _ => None,
                    },
                    addon: base.clone(),
                    id: file.id.clone(),
                    known_to_stremio: known,
                });
            }
        }
        (offered, waiting)
    }

    pub fn has_premium(&self) -> bool {
        self.ctx.profile.has_premium::<DesktopEnv>()
    }

    pub fn stremio_says(&self) -> StremioSays {
        match &self.player.supporter_subtitles.auto_sync {
            Some(sync) => match &sync.result {
                Loadable::Loading => StremioSays::Waiting,
                Loadable::Ready(known) if known.matched_count > 0 => StremioSays::Known,
                _ => StremioSays::Nothing,
            },
            None => StremioSays::Nothing,
        }
    }
}

impl Bridge {
    /// Asks Stremio how its own addon's files go with this one. For accounts with premium: core
    /// asks nothing for another.
    pub fn ask_how_it_fits(&self, file: &Offered) {
        self.tell(ActionPlayer::SupporterSubtitlesAutoSync(Some(
            SupporterSubtitlesAutoSyncArgs {
                subtitles_language: Some(file.lang.clone()),
                addon_transport_url: Some(file.addon.clone()),
                subtitle_id: Some(file.id.clone()),
                subtitle_url: Some(file.link.clone()),
                ..SupporterSubtitlesAutoSyncArgs::default()
            },
        )));
    }

    /// What's in a file on the web, or in a few words why it can't be had. Await it in [`Bridge::tokio`].
    pub async fn fetch(link: Url) -> Result<Vec<u8>, String> {
        let answer = DesktopEnv::shared().http.get(link).send().await;
        let answer = answer.map_err(|_| "Its server can't be reached")?;
        if !answer.status().is_success() {
            return Err(format!("Its server said no ({})", answer.status().as_u16()));
        }
        let body = answer.bytes().await.map_err(|_| "The connection broke")?;
        if body.len() > LARGEST {
            return Err("It's too large to be subtitles".into());
        }
        Ok(body.to_vec())
    }
}

/// The hash of the file `what` links to, from its two ends.
pub(crate) async fn hash_of(what: &ToWatch) -> Option<String> {
    let (first, size) = part(what, 0..hash::END).await?;
    if size < hash::END * 2 {
        return None;
    }
    let (last, _) = part(what, size - hash::END..size).await?;
    hash::of(size, &first, &last)
}

/// A part of the file, and the size of all of it.
async fn part(what: &ToWatch, bytes: std::ops::Range<u64>) -> Option<(Vec<u8>, u64)> {
    let mut asks = DesktopEnv::shared().http.get(what.link.clone());
    for (name, value) in &what.headers {
        asks = asks.header(name, value);
    }
    let range = format!("bytes={}-{}", bytes.start, bytes.end - 1);
    let answer = asks.header(RANGE, range).send().await.ok()?;
    // Anything else would be the whole film.
    if answer.status() != StatusCode::PARTIAL_CONTENT {
        return None;
    }
    let size = answer.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    let size = size.rsplit('/').next()?.parse().ok()?;
    // Nor all the rest of it.
    if answer.content_length()? > bytes.end - bytes.start {
        return None;
    }
    let body = answer.bytes().await.ok()?;
    Some((body.to_vec(), size))
}
