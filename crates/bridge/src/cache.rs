//! Addons' answers kept on disk, so a screen is there before the network is (specs/00-bar.md, B1).

use std::{
    collections::HashSet,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, SystemTime},
};

use url::Url;

use crate::store::{Care, replace};

/// Shown however stale it is, up to this.
const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Not even asked about again within this.
const FRESH: Duration = Duration::from_secs(5 * 60);

pub struct AddonCache {
    folder: PathBuf,
    /// What's being refreshed, so that nothing is asked for twice at once.
    refreshing: Mutex<HashSet<String>>,
}

pub struct Kept {
    pub body: Vec<u8>,
    pub fresh: bool,
}

impl AddonCache {
    pub fn new(folder: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        // What was asked for once and never again would stay for good.
        for file in fs::read_dir(&folder)?.flatten() {
            if file.metadata().is_ok_and(|metadata| age(&metadata) > KEPT) {
                let _ = fs::remove_file(file.path());
            }
        }
        Ok(Self {
            folder,
            refreshing: Mutex::default(),
        })
    }

    /// Whether an address is something to keep: catalogs, metadata and manifests. Not streams or
    /// subtitles, whose links die; not searches, which would only pile up; not Stremio's own API.
    pub fn keeps(url: &Url) -> bool {
        if matches!(
            url.host_str(),
            None | Some("api.strem.io" | "link.stremio.com")
        ) {
            return false;
        }
        let has = |parts: &[&str]| parts.iter().any(|part| url.path().contains(part));
        !has(&["/search=", "&search=", "VideosIds="])
            && (url.path().ends_with("/manifest.json")
                || has(&["/catalog/", "/meta/", "/addon_catalog/"]))
    }

    pub fn get(&self, url: &str) -> Option<Kept> {
        let path = self.path(url);
        let age = age(&fs::metadata(&path).ok()?);
        if age > KEPT {
            return None;
        }
        // The address stands first in the file: two addresses may share a hash.
        let file = fs::read(path).ok()?;
        let body = file.strip_prefix(url.as_bytes())?.strip_prefix(b"\n")?;
        Some(Kept {
            body: body.to_vec(),
            fresh: age <= FRESH,
        })
    }

    /// Keeps an answer, and says whether it differs from the last.
    pub fn put(&self, url: &str, body: &[u8]) -> io::Result<bool> {
        let path = self.path(url);
        if self.get(url).is_some_and(|kept| kept.body == body) {
            // Only its age is news.
            fs::File::options()
                .write(true)
                .open(path)?
                .set_modified(SystemTime::now())?;
            return Ok(false);
        }
        let file = [url.as_bytes(), b"\n", body].concat();
        replace(&path, &file, Care::Kept)?;
        Ok(true)
    }

    /// Claims the refresh of an address; false if someone is at it.
    pub fn begin(&self, url: &str) -> bool {
        self.refreshing
            .lock()
            .expect("cache")
            .insert(url.to_owned())
    }

    pub fn end(&self, url: &str) {
        self.refreshing.lock().expect("cache").remove(url);
    }

    fn path(&self, url: &str) -> PathBuf {
        // The same between runs of one build. A new Rust may change it, which only starts afresh.
        let mut hasher = DefaultHasher::new();
        url.hash(&mut hasher);
        self.folder.join(format!("{:016x}.json", hasher.finish()))
    }
}

fn age(metadata: &fs::Metadata) -> Duration {
    metadata
        .modified()
        .ok()
        .and_then(|at| SystemTime::now().duration_since(at).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_lasts() {
        let keeps = |path: &str| {
            AddonCache::keeps(&Url::parse(&format!("https://a.example{path}")).unwrap())
        };
        assert!(keeps("/catalog/movie/top.json"));
        assert!(keeps("/catalog/movie/top/skip=100.json"));
        assert!(keeps("/meta/movie/tt0111161.json"));
        assert!(keeps("/stremio/u/p/manifest.json"));
        assert!(!keeps("/catalog/movie/top/search=dune.json"));
        assert!(!keeps("/catalog/movie/top/genre=x&search=dune.json"));
        assert!(!keeps("/catalog/series/last/lastVideosIds=tt1.json"));
        assert!(!keeps("/stream/movie/tt0111161.json"));
        assert!(!keeps("/subtitles/movie/tt0111161.json"));
        let api = Url::parse("https://api.strem.io/catalog/x.json").unwrap();
        assert!(!AddonCache::keeps(&api));
    }

    #[test]
    fn says_when_an_answer_changed() {
        let folder = tempfile::tempdir().unwrap();
        let cache = AddonCache::new(folder.path().into()).unwrap();
        let url = "https://a.example/1";
        assert!(cache.get(url).is_none());
        assert!(cache.put(url, b"{}").unwrap());
        assert!(!cache.put(url, b"{}").unwrap());
        assert!(cache.put(url, b"[]").unwrap());
        let kept = cache.get(url).unwrap();
        assert!(kept.fresh && kept.body == b"[]");
        assert!(cache.begin(url) && !cache.begin(url));
        cache.end(url);
        assert!(cache.begin(url));
    }

    #[test]
    fn grows_stale_and_then_goes() {
        let folder = tempfile::tempdir().unwrap();
        let cache = AddonCache::new(folder.path().into()).unwrap();
        let url = "https://a.example/1";
        cache.put(url, b"{}").unwrap();
        let aged = |by: Duration| {
            let file = fs::File::options()
                .write(true)
                .open(cache.path(url))
                .unwrap();
            file.set_modified(SystemTime::now() - by).unwrap();
        };
        aged(FRESH * 2);
        assert!(!cache.get(url).unwrap().fresh);
        assert!(!cache.put(url, b"{}").unwrap());
        assert!(cache.get(url).unwrap().fresh);
        aged(KEPT + FRESH);
        assert!(cache.get(url).is_none());
        AddonCache::new(folder.path().into()).unwrap();
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
