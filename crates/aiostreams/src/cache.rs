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

/// So often a link may lead on within the addon's own server before it says anything.
const HOPS: usize = 5;
/// Notices are a few MB at most, and most far less. What's larger is the release.
const A_NOTICE: u64 = 30 << 20;

/// What came of asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caching {
    /// The addon says it's on its way. It says so of what the service queued or lost, too: only
    /// the service's own list is proof.
    Started,
    /// It was there after all.
    Ready,
    /// The addon took it, and said nothing that's understood here.
    Unsaid,
}

/// Opens `link` as a player would and reads only where it leads: nothing of the film is taken.
/// The error is why it won't be cached, for people. With it what the addon said and how many
/// steps that took, for the log: no part of a link that isn't a notice's name.
pub async fn start_caching(
    link: Url,
    headers: &HashMap<String, String>,
) -> (Result<Caching, String>, String) {
    let mut steps = vec![];
    let answer = follow(alone(link), headers, &mut steps).await;
    (answer, steps.join(", then "))
}

/// Whether AIOStreams itself opens `link`. The addons in it can have links of their own, which
/// never come past it.
pub fn is_its_own(link: &Url) -> bool {
    link.path().contains("/api/v1/debrid/playback/")
}

async fn follow(
    mut asked: Url,
    headers: &HashMap<String, String>,
    steps: &mut Vec<String>,
) -> Result<Caching, String> {
    let http = reqwest::Client::builder()
        .user_agent(concat!("stremio-zen/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(TIMEOUT)
        .redirect(Policy::none())
        .build()
        .map_err(|error| error.without_url().to_string())?;
    for _ in 0..HOPS {
        let mut request = http.get(asked.clone()).header(header::RANGE, "bytes=0-0");
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let answer = request.send().await.map_err(|error| {
            let why = match transport(error) {
                Error::Unreachable => "The addon can't be reached.".to_owned(),
                Error::Timeout => {
                    "The addon took too long to answer. It may have started all the same.".into()
                }
                other => format!("{other}."),
            };
            steps.push("no answer".into());
            why
        })?;
        match read(&asked, &answer, steps) {
            Next::Said(said) => return said,
            Next::On(to) => asked = to,
        }
    }
    Ok(Caching::Unsaid)
}

/// What an answer comes to.
#[derive(Debug, PartialEq)]
enum Next {
    Said(Result<Caching, String>),
    /// It leads on, to somewhere that's no film and no notice yet: a cleaned up address, or the
    /// same one over HTTPS.
    On(Url),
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

fn read(asked: &Url, answer: &Response, steps: &mut Vec<String>) -> Next {
    let status = answer.status();
    let code = status.as_u16();
    if status.is_redirection() {
        let to = answer.headers().get(header::LOCATION);
        let Some(to) = to.and_then(|to| asked.join(to.to_str().ok()?).ok()) else {
            steps.push(format!("{code} to nowhere"));
            return Next::Said(Ok(Caching::Unsaid));
        };
        let next = leads(asked, &to);
        steps.push(match &next {
            Next::Said(Ok(Caching::Ready)) => format!("{code} to the film"),
            Next::Said(_) => format!("{code} to the notice {}", last_of(&to)),
            Next::On(_) => format!("{code} on to{}", a_name(&to)),
        });
        return next;
    }
    if !status.is_success() {
        steps.push(format!("refused with {code}"));
        return Next::Said(Err(refused(status)));
    }
    // It answers with a film right away: the release itself, or a notice to be watched.
    let number = |name| answer.headers().get(name)?.to_str().ok();
    let whole = match number(header::CONTENT_RANGE) {
        Some(range) => range.rsplit('/').next().and_then(|all| all.parse().ok()),
        None => number(header::CONTENT_LENGTH).and_then(|all| all.parse().ok()),
    };
    let whole: Option<u64> = whole;
    let size = whole.map_or("of no known size".into(), |bytes| {
        format!("of {bytes} bytes")
    });
    steps.push(format!("{code} with a file {size}"));
    Next::Said(Ok(if whole.is_some_and(|bytes| bytes > A_NOTICE) {
        Caching::Ready
    } else {
        Caching::Unsaid
    }))
}

/// The name of what may be a notice that isn't known here. Nothing that could be a key.
fn a_name(link: &Url) -> String {
    let name = last_of(link);
    let plain = |c: char| c.is_ascii_alphabetic() || c == '_';
    match name.strip_suffix(".mp4") {
        Some(plainly) if plainly.len() < 40 && plainly.chars().all(plain) => format!(" {name}"),
        _ => " another address on the same server".into(),
    }
}

fn last_of(link: &Url) -> String {
    let name = link.path_segments().and_then(|mut parts| parts.next_back());
    name.unwrap_or_default().to_lowercase()
}

/// Where a link leads says how it went. To the film, on the service's own servers; or to a
/// notice, a short film with what it says in its name.
fn leads(asked: &Url, to: &Url) -> Next {
    let name = last_of(to);
    let (name, kind) = name.rsplit_once('.').unwrap_or((&name, ""));
    let own = asked.host_str() == to.host_str();
    // From the service, or through the addon's own server, which passes it on. Notices are MP4.
    if !own || to.path().contains("/proxy/") || matches!(kind, "mkv" | "avi" | "ts" | "m2ts") {
        return Next::Said(Ok(Caching::Ready));
    }
    if kind != "mp4" {
        return Next::On(to.clone());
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
        return Next::Said(Ok(Caching::Started));
    } else {
        // A film or a notice: its size tells.
        return Next::On(to.clone());
    };
    Next::Said(Err(why.to_owned()))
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
        match leads(&asked, &asked.join(to).unwrap()) {
            Next::Said(said) => said,
            Next::On(to) => panic!("goes on to {to}"),
        }
    }

    #[test]
    fn follows_a_link_until_it_says_something() {
        let asked = Url::parse("http://torz.example/stremio//strem/hash/-1/A.Season").unwrap();
        for on in [
            "https://torz.example/stremio//strem/hash/-1/A.Season",
            "/stremio/strem/hash/-1/A.Season",
            "/stremio/strem/hash/-1/A.WEB-DL.AAC.x264",
            // Whether that's a film is told by its size.
            "/static/something.mp4",
        ] {
            let to = asked.join(on).unwrap();
            assert_eq!(leads(&asked, &to), Next::On(to.clone()), "{on}");
        }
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
