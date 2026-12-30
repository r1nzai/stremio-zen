//! Posters and backdrops: fetched once, kept on disk, decoded at the size they're shown, and only
//! so many of them in memory (specs/00-bar.md, B5).

use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

use aiostreams::Posters;
use bridge::{Shape, Title, body_within};
use gpui::{Context, ImageFrame, Pixels, RenderImage, Size, Window};
use tokio::{runtime::Handle, sync::Semaphore};
use url::Url;

/// Decoded, in bytes. A 168 px poster at 150% is 0.4 MB.
const IN_MEMORY: usize = 64 << 20;
const ON_DISK: u64 = 300 << 20;
/// Shown less than this long ago, it's likely still on screen.
const IN_USE: Duration = Duration::from_secs(3);
/// Not shown for this long, it isn't fetched or decoded when its turn comes.
const PASSED: Duration = Duration::from_secs(1);
const FADE: f32 = 0.18;
/// How high a blurred one is. It's stretched to where it's shown, and nothing in it is so small that
/// this can be seen.
const SOFT: u32 = 48;
/// How far it's blurred, as a share of its height: no face is left, and no word.
const BLUR: f32 = 1.0 / 9.0;
/// Larger than any poster or backdrop.
const LARGEST: usize = 40 << 20;
/// One that couldn't be had is asked for again after this long, then after twice as long, and so on
/// up to the other.
const AGAIN: Duration = Duration::from_secs(20);
const RARELY: Duration = Duration::from_secs(30 * 60);

pub struct Art {
    pictures: HashMap<Key, Picture>,
    bytes: usize,
    loader: Loader,
    /// Who puts ratings on them, for the user.
    rated: Option<Posters>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    link: Url,
    /// Device pixels.
    width: u32,
    height: u32,
    form: Form,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Form {
    /// Cut to that shape.
    Cut,
    /// All of it, as large as fits.
    Whole,
    /// Cut to that shape, and blurred.
    Soft,
}

struct Picture {
    state: State,
    used: Used,
}

/// When it was last shown, or would have been. Whoever fetches it looks at this too.
#[derive(Clone)]
struct Used(Arc<Mutex<Instant>>);

impl Used {
    fn now() -> Self {
        Self(Arc::new(Mutex::new(Instant::now())))
    }

    fn again(&self) {
        *self.0.lock().expect("used") = Instant::now();
    }

    fn last(&self) -> Instant {
        *self.0.lock().expect("used")
    }
}

/// What came of asking for one.
enum Came {
    Picture(ImageFrame),
    Nothing,
    /// It had gone from the screen before its turn came.
    Passed,
}

enum State {
    Loading,
    Ready(Arc<RenderImage>, usize, Instant),
    Missing {
        since: Instant,
        /// Until it's asked for again.
        rest: Duration,
    },
}

/// What there is to draw now.
pub enum Look {
    Loading,
    /// With how far it has faded in, from 0 to 1.
    Ready(Arc<RenderImage>, f32),
    Missing,
}

#[derive(Clone)]
struct Loader {
    http: reqwest::Client,
    tokio: Handle,
    folder: PathBuf,
    /// How many are fetched, and how many decoded, at once.
    fetching: Arc<Semaphore>,
    decoding: Arc<Semaphore>,
}

impl Art {
    pub fn new(folder: PathBuf, tokio: Handle) -> Self {
        let _ = fs::create_dir_all(&folder);
        tokio.spawn_blocking({
            let folder = folder.clone();
            move || prune(&folder, ON_DISK)
        });
        Self {
            pictures: HashMap::new(),
            bytes: 0,
            rated: None,
            loader: Loader {
                http: reqwest::Client::builder()
                    .user_agent(concat!("stremio-zen/", env!("CARGO_PKG_VERSION")))
                    .connect_timeout(Duration::from_secs(8))
                    .timeout(Duration::from_secs(30))
                    .build()
                    .unwrap_or_default(),
                tokio,
                folder,
                fetching: Arc::new(Semaphore::new(16)),
                decoding: Arc::new(Semaphore::new(3)),
            },
        }
    }

    /// The picture at `link`, to fill `size`; asks for it if it isn't here.
    pub fn get(
        &mut self,
        link: &Url,
        size: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Look {
        self.get_as(link, size, Form::Cut, window, cx)
    }

    /// All of it, as large as fits into `size`.
    pub fn get_whole(
        &mut self,
        link: &Url,
        size: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Look {
        self.get_as(link, size, Form::Whole, window, cx)
    }

    /// Too blurred to give anything away. The same one serves every size of that shape.
    pub fn get_soft(
        &mut self,
        link: &Url,
        size: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Look {
        self.get_as(link, size, Form::Soft, window, cx)
    }

    fn get_as(
        &mut self,
        link: &Url,
        size: Size<Pixels>,
        form: Form,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Look {
        let dots = match form {
            Form::Soft => SOFT as f32 / f32::from(size.height),
            Form::Cut | Form::Whole => window.scale_factor(),
        };
        let device = |length: Pixels| (f32::from(length) * dots).ceil() as u32;
        let key = Key {
            link: link.clone(),
            width: device(size.width).max(1),
            height: device(size.height).max(1),
            form,
        };
        if let Some(picture) = self.pictures.get_mut(&key) {
            picture.used.again();
            return match &mut picture.state {
                State::Loading => Look::Loading,
                State::Missing { since, rest } => {
                    if since.elapsed() > *rest {
                        *since = Instant::now();
                        *rest = (*rest * 2).min(RARELY);
                        let used = picture.used.clone();
                        self.ask(key, used, cx);
                    }
                    Look::Missing
                }
                State::Ready(image, _, since) => {
                    let faded = (since.elapsed().as_secs_f32() / FADE).min(1.0);
                    if faded < 1.0 {
                        window.request_animation_frame();
                    }
                    Look::Ready(image.clone(), faded)
                }
            };
        }
        let used = Used::now();
        self.pictures.insert(
            key.clone(),
            Picture {
                state: State::Loading,
                used: used.clone(),
            },
        );
        self.ask(key, used, cx);
        Look::Loading
    }

    fn ask(&self, key: Key, used: Used, cx: &mut Context<Self>) {
        // A page on its stage has no server to ask, and what came would come at any time.
        if cfg!(test) {
            return;
        }
        let loader = self.loader.clone();
        let job = loader.tokio.clone().spawn({
            let key = key.clone();
            async move { loader.load(&key, &used).await }
        });
        cx.spawn(async move |this, cx| {
            let came = job.await.unwrap_or(Came::Nothing);
            let _ = this.update(cx, |this, cx| this.arrived(key, came, cx));
        })
        .detach();
    }

    pub fn rate(&mut self, by: Option<Posters>) {
        self.rated = by;
    }

    /// The title's poster with ratings on it, if there's somebody for that. With one that isn't
    /// upright nobody has any.
    pub fn rated(&self, title: &Title) -> Option<Url> {
        let imdb = title.imdb.as_deref()?;
        let rated = self
            .rated
            .as_ref()
            .filter(|_| title.shape == Shape::Poster)?;
        Some(rated.poster(&title.kind, imdb, title.poster.as_ref()))
    }

    /// Decoded pictures in memory, in bytes.
    pub fn held(&self) -> usize {
        self.bytes
    }

    fn arrived(&mut self, key: Key, came: Came, cx: &mut Context<Self>) {
        let before = self.pictures.get(&key);
        let used = before.map_or_else(Used::now, |picture| picture.used.clone());
        let was_missing = before.is_some_and(|p| matches!(p.state, State::Missing { .. }));
        let state = match came {
            // It rests for longer already.
            Came::Nothing | Came::Passed if was_missing => return,
            Came::Passed => {
                // If it's back by now, it's asked for again as it's drawn.
                self.pictures.remove(&key);
                return cx.notify();
            }
            Came::Nothing => State::Missing {
                since: Instant::now(),
                rest: AGAIN,
            },
            Came::Picture(frame) => {
                let bytes = frame.as_bytes().len();
                self.bytes += bytes;
                let image = Arc::new(RenderImage::from_frames([frame]));
                State::Ready(image, bytes, Instant::now())
            }
        };
        self.pictures.insert(key, Picture { state, used });
        self.make_room(cx);
        cx.notify();
    }

    /// Lets go of what was shown longest ago, here and on the graphics card.
    fn make_room(&mut self, cx: &mut Context<Self>) {
        if self.bytes <= IN_MEMORY {
            return;
        }
        let mut idle: Vec<_> = self
            .pictures
            .iter()
            .filter(|(_, picture)| {
                matches!(picture.state, State::Ready(..)) && picture.used.last().elapsed() > IN_USE
            })
            .map(|(key, picture)| (picture.used.last(), key.clone()))
            .collect();
        idle.sort_by_key(|(used, _)| *used);
        for (_, key) in idle {
            // A little further than it must, so that not every new one comes here.
            if self.bytes <= IN_MEMORY / 4 * 3 {
                break;
            }
            if let Some(Picture {
                state: State::Ready(image, bytes, _),
                ..
            }) = self.pictures.remove(&key)
            {
                self.bytes -= bytes;
                cx.drop_image(image, None);
            }
        }
    }
}

impl Loader {
    async fn load(self, key: &Key, used: &Used) -> Came {
        // Scrolled past, others come first: those that are in view.
        let passed = || used.last().elapsed() > PASSED;
        match self.found(key, passed).await {
            Some(frame) => Came::Picture(frame),
            None if passed() => Came::Passed,
            None => Came::Nothing,
        }
    }

    async fn found(self, key: &Key, passed: impl Fn() -> bool) -> Option<ImageFrame> {
        let mut hasher = DefaultHasher::new();
        key.link.hash(&mut hasher);
        let file = self.folder.join(format!("{:016x}", hasher.finish()));
        let bytes = match tokio::fs::read(&file).await {
            Ok(bytes) => bytes,
            Err(_) => {
                let bytes = {
                    let _turn = self.fetching.acquire().await.ok()?;
                    if passed() {
                        return None;
                    }
                    self.fetch(&key.link).await?
                };
                // Beside it first: cut off, it would be there for good. Two sizes may come at once.
                let new = file.with_extension(key.width.to_string());
                if tokio::fs::write(&new, &bytes).await.is_ok() {
                    let _ = tokio::fs::rename(&new, &file).await;
                }
                bytes
            }
        };
        let _turn = self.decoding.acquire().await.ok()?;
        if passed() {
            return None;
        }
        let (width, height, form) = (key.width, key.height, key.form);
        let decoding = move || decode(&bytes, width, height, form);
        let frame = self.tokio.spawn_blocking(decoding).await.ok().flatten();
        if frame.is_none() {
            // Not a picture, or not all of one: the next time it comes from its server again.
            let _ = tokio::fs::remove_file(&file).await;
        }
        frame
    }

    async fn fetch(&self, link: &Url) -> Option<Vec<u8>> {
        let answer = self.http.get(link.clone()).send().await.ok()?;
        let answer = answer.error_for_status().ok()?;
        body_within(answer, LARGEST).await.ok()
    }
}

/// Cut to fill `width` by `height`, the middle kept, and no larger than it is; or the whole
/// picture, as large as fits.
fn decode(bytes: &[u8], width: u32, height: u32, form: Form) -> Option<ImageFrame> {
    let picture = image::load_from_memory(bytes).ok()?;
    let filter = image::imageops::FilterType::CatmullRom;
    let picture = match form {
        Form::Cut => cut(&picture, width, height, filter),
        Form::Soft => {
            let small = cut(&picture, width, height, filter);
            small.blur(small.height() as f32 * BLUR)
        }
        Form::Whole if picture.width() > width || picture.height() > height => {
            picture.resize(width, height, filter)
        }
        Form::Whole => picture,
    };
    let mut pixels = picture.into_rgba8();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let (width, height) = pixels.dimensions();
    ImageFrame::from_bgra(width, height, pixels.into_raw(), Duration::ZERO).ok()
}

fn cut(
    picture: &image::DynamicImage,
    width: u32,
    height: u32,
    filter: image::imageops::FilterType,
) -> image::DynamicImage {
    let grow = (width as f32 / picture.width() as f32).max(height as f32 / picture.height() as f32);
    let shrink = 1.0 / grow.max(1.0);
    picture.resize_to_fill(
        ((width as f32 * shrink) as u32).max(1),
        ((height as f32 * shrink) as u32).max(1),
        filter,
    )
}

/// Deletes the files read longest ago until what's left is within `limit`.
fn prune(folder: &Path, limit: u64) {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let file = file.ok()?;
            let about = file.metadata().ok()?;
            let used = about.accessed().or_else(|_| about.modified()).ok()?;
            about.is_file().then(|| (used, about.len(), file.path()))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut file = std::io::Cursor::new(vec![]);
        image::RgbImage::from_pixel(width, height, image::Rgb([200, 100, 50]))
            .write_to(&mut file, image::ImageFormat::Png)
            .unwrap();
        file.into_inner()
    }

    #[test]
    fn decodes_to_the_size_shown_and_never_larger() {
        let size = |bytes: &[u8], w, h| {
            let size = decode(bytes, w, h, Form::Cut).unwrap().size();
            (size.width.0, size.height.0)
        };
        assert_eq!(size(&png(600, 900), 168, 252), (168, 252));
        assert_eq!(size(&png(900, 900), 168, 252), (168, 252));
        // A small one keeps its pixels, in the shape asked for.
        assert_eq!(size(&png(84, 126), 168, 252), (84, 126));
        let whole = |w, h| decode(&png(800, 310), w, h, Form::Whole).unwrap().size();
        assert_eq!(whole(400, 100).height.0, 100);
        assert_eq!(whole(1000, 400).width.0, 800);
        assert!(decode(b"<html>", 10, 10, Form::Cut).is_none());
        let frame = decode(&png(2, 2), 2, 2, Form::Cut).unwrap();
        assert_eq!(&frame.as_bytes()[..4], [50, 100, 200, 255]);
    }

    #[test]
    fn a_soft_one_has_no_edges_left() {
        // Black and white in stripes as wide as an eye in a still, and black beside white.
        let striped = |x: u32| if x < 320 { x / 20 % 2 } else { x / 480 };
        let drawn =
            image::RgbImage::from_fn(640, 360, |x, _| image::Rgb([striped(x) as u8 * 255; 3]));
        let mut file = std::io::Cursor::new(vec![]);
        drawn.write_to(&mut file, image::ImageFormat::Png).unwrap();
        let frame = decode(&file.into_inner(), 86, 48, Form::Soft).unwrap();
        let row: Vec<i32> = frame
            .as_bytes()
            .chunks(4)
            .take(86)
            .map(|p| p[0].into())
            .collect();
        let stripes = &row[10..30];
        let (low, high) = (stripes.iter().min().unwrap(), stripes.iter().max().unwrap());
        assert!(high - low < 12, "{row:?}");
        assert!(
            row.windows(2).all(|two| (two[0] - two[1]).abs() < 24),
            "{row:?}"
        );
        assert!(row[85] > 200 && row[50] < 40, "{row:?}");
    }

    #[test]
    fn keeps_the_disk_within_its_limit() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a", "b", "c"] {
            fs::write(folder.path().join(name), [0; 100]).unwrap();
        }
        prune(folder.path(), 250);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
        prune(folder.path(), 250);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn what_isnt_a_picture_isnt_kept() {
        let folder = tempfile::tempdir().unwrap();
        let tokio = tokio::runtime::Runtime::new().unwrap();
        let art = Art::new(folder.path().into(), tokio.handle().clone());
        let key = Key {
            // Nobody answers there.
            link: "http://127.0.0.1:9/poster.png".parse().unwrap(),
            width: 10,
            height: 10,
            form: Form::Cut,
        };
        let mut hasher = DefaultHasher::new();
        key.link.hash(&mut hasher);
        let file = folder.path().join(format!("{:016x}", hasher.finish()));
        let load = |used| tokio.block_on(art.loader.clone().load(&key, &used));
        let load = |used| match load(used) {
            Came::Picture(_) => "picture",
            Came::Nothing => "nothing",
            Came::Passed => "passed",
        };
        // Cut off as it was written, or a page that says something went wrong.
        fs::write(&file, &png(60, 60)[..40]).unwrap();
        assert!(load(Used::now()) == "nothing" && !file.exists());
        assert!(load(Used::now()) == "nothing" && !file.exists());
        fs::write(&file, png(60, 60)).unwrap();
        assert!(load(Used::now()) == "picture" && file.exists());
        let long_ago = Used(Arc::new(Mutex::new(Instant::now() - PASSED * 2)));
        assert!(load(long_ago) == "passed" && file.exists());
    }
}
