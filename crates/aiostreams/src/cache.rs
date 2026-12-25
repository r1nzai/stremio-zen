//! Asking for a release that isn't cached, without playing it: an addon's link tells the debrid
//! service to get it as soon as it's opened. See `specs/aiostreams.md`.

use std::{collections::HashMap, time::Duration};

use reqwest::{Response, StatusCode, header, redirect::Policy};
use url::Url;

use crate::{Error, client::transport};

/// AIOStreams can wait for the service for up to two minutes, in case it's done by then.
const TIMEOUT: Duration = Duration::from_secs(150);
/// What stands in AIOStreams' own links in the place of what to try instead, when that's nothing.
const NOTHING_INSTEAD: &str = "-";

/// What came of asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caching {
    Started,
    /// It was there after all.
    Ready,
    /// The addon took it, and said nothing that's understood here.
    Unsaid,
}

/// Opens `link` as a player would and reads only where it leads: nothing of the film is taken.
/// The error is why it won't be cached, for people.
pub async fn start_caching(
    link: Url,
    headers: &HashMap<String, String>,
) -> Result<Caching, String> {
    let asked = alone(link);
    let http = reqwest::Client::builder()
        .user_agent(concat!("stremio-zen/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(TIMEOUT)
        .redirect(Policy::none())
        .build()
        .map_err(|error| error.without_url().to_string())?;
    let mut request = http.get(asked.clone()).header(header::RANGE, "bytes=0-0");
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let answer = request
        .send()
        .await
        .map_err(|error| match transport(error) {
            Error::Unreachable => "The addon can't be reached.".to_owned(),
            Error::Timeout => {
                "The addon took too long to answer. It may have started all the same.".into()
            }
            other => format!("{other}."),
        })?;
    read(&asked, &answer)
}

/// `link`, with no other release to try in its place. AIOStreams' own links name a list of them,
/// and it would start or play one of those when this isn't cached.
fn alone(mut link: Url) -> Url {
    let parts: Vec<String> = link
        .path_segments()
        .map(|parts| parts.map(str::to_owned).collect())
        .unwrap_or_default();
    let ours = |four: &[String]| four == ["api", "v1", "debrid", "playback"];
    // {who}/{instead}/{file}/{title}/{name} after it. An older version has no {instead}.
    if let Some(at) = parts.windows(4).position(ours)
        && parts.len() == at + 9
    {
        let mut path = parts;
        NOTHING_INSTEAD.clone_into(&mut path[at + 5]);
        // Taken as they stand: they're escaped already.
        link.set_path(&path.join("/"));
    }
    link
}

fn read(asked: &Url, answer: &Response) -> Result<Caching, String> {
    let status = answer.status();
    if status.is_redirection() {
        let to = answer.headers().get(header::LOCATION);
        let to = to.and_then(|to| asked.join(to.to_str().ok()?).ok());
        return to.map_or(Ok(Caching::Unsaid), |to| leads(asked, &to));
    }
    if !status.is_success() {
        return Err(refused(status));
    }
    // It answers with a film right away: the release itself, or a notice to be watched.
    Ok(Caching::Unsaid)
}

/// Where a link leads says how it went. To the film, on the service's own servers; or to a
/// notice, a short film with what it says in its name.
fn leads(asked: &Url, to: &Url) -> Result<Caching, String> {
    let name = to.path_segments().and_then(|mut parts| parts.next_back());
    let name = name.unwrap_or_default().to_lowercase();
    let (name, kind) = name.rsplit_once('.').unwrap_or((&name, ""));
    let own = asked.host_str() == to.host_str();
    // From the service, or through the addon's own server, which passes it on. Notices are MP4.
    if !own || to.path().contains("/proxy/") || matches!(kind, "mkv" | "avi" | "ts" | "m2ts") {
        return Ok(Caching::Ready);
    }
    let says = |words: &[&str]| words.iter().any(|word| name.contains(word));
    // Before "download", as it's in one of these too.
    let why = if says(&["store_limit", "limits_exceeded", "limit_exceeded"]) {
        "The debrid service takes no more now: its queue or its limit is full."
    } else if says(&["payment_required", "failed_access"]) || name == "403" {
        "The debrid service doesn't allow it with this account."
    } else if name == "429" {
        "The debrid service is getting too many requests. Try again in a minute."
    } else if name == "401" {
        "The debrid service doesn't accept the key in this addon."
    } else if says(&["legal_reasons", "infring"]) {
        "The debrid service doesn't offer this release, for legal reasons."
    } else if says(&["no_matching_file"]) {
        "The release has no file of this film or episode."
    } else if says(&["proxy_limit"]) {
        "The addon's server plays as much as it may already."
    } else if says(&["download_failed", "failed_download", "failed_opening"]) {
        "The debrid service couldn't get it."
    } else if name == "500" || says(&["fail", "error"]) {
        "The addon couldn't do it, and gave no reason."
    } else if says(&["downloading", "caching", "queued"]) {
        return Ok(Caching::Started);
    } else {
        return Ok(Caching::Unsaid);
    };
    Err(why.to_owned())
}

fn refused(status: StatusCode) -> String {
    match status.as_u16() {
        401 | 403 => "The addon doesn't allow it.".into(),
        404 | 410 => "The addon doesn't have it any more. Search again.".into(),
        429 => "The addon is getting too many requests. Try again in a minute.".into(),
        502..=504 | 520..=530 => "The addon's server isn't there now.".into(),
        other => format!("The addon refused it ({other})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYBACK: &str = "https://aio.example/some/api/v1/debrid/playback";

    fn led(to: &str) -> Result<Caching, String> {
        let asked = Url::parse(&format!("{PLAYBACK}/who/-/file/title/A%20Film.mkv")).unwrap();
        leads(&asked, &asked.join(to).unwrap())
    }

    #[test]
    fn asks_for_this_release_alone() {
        let link = |instead: &str| {
            let link = format!("{PLAYBACK}/who/{instead}/fi%2Fle/tt1%3A1%3A2/A%20Film.mkv?x=1");
            Url::parse(&link).unwrap()
        };
        assert_eq!(alone(link("0.12.abc")), link("-"));
        // An older AIOStreams, and any other addon.
        for other in [
            &format!("{PLAYBACK}/who/file/title/A%20Film.mkv"),
            "https://addon.example/resolve/torbox/key/hash/null/0/A%20Film.mkv",
            "https://addon.example",
        ] {
            let other = Url::parse(other).unwrap();
            assert_eq!(alone(other.clone()), other);
        }
    }

    #[test]
    fn a_notice_says_how_it_went() {
        for started in [
            "/static/downloading.mp4",
            "/videos/downloading_v2.mp4",
            "https://aio.example/static/downloading.mp4",
        ] {
            assert_eq!(led(started), Ok(Caching::Started), "{started}");
        }
        for (notice, why) in [
            ("/static/store_limit_exceeded.mp4", "queue"),
            ("/static/payment_required.mp4", "account"),
            ("/static/download_failed.mp4", "couldn't get it"),
            ("/static/500.mp4", "no reason"),
            ("/static/429.mp4", "minute"),
            ("/static/unavailable_for_legal_reasons.mp4", "legal"),
            ("/videos/limits_exceeded_v1.mp4", "queue"),
            ("/videos/failed_infringement_v2.mp4", "legal"),
            ("/videos/failed_access_v2.mp4", "account"),
            ("/videos/failed_rar_v2.mp4", "no reason"),
        ] {
            let said = led(notice).unwrap_err();
            assert!(said.contains(why), "{notice}: {said}");
        }
        assert_eq!(led("/static/something.mp4"), Ok(Caching::Unsaid));
    }

    #[test]
    fn the_film_itself_is_ready_whatever_its_called() {
        for film in [
            "https://cdn.service.example/dl/Download.Failed.2026.mkv",
            "/api/v1/proxy/abc/Downloading.2026.mp4",
            "/files/Error.2026.mkv",
        ] {
            assert_eq!(led(film), Ok(Caching::Ready), "{film}");
        }
    }
}
