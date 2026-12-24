//! What Windows shows of the player in Alt+Tab, the taskbar and docks. The app's window is
//! see-through while a film plays, so its own small picture would be an empty one: Windows is given
//! stills of the film instead, made when it asks for one.

use std::{path::PathBuf, time::Duration};

use futures::{
    StreamExt,
    channel::{mpsc::unbounded, oneshot},
};
use gpui::{AsyncApp, Context, WeakEntity};
use image::{RgbaImage, imageops};
use player::window::Still;

use super::Watch;

/// A film goes on, and the still that Windows has is from before: after this long it's old.
pub const OLD: Duration = Duration::from_secs(5);

impl Watch {
    /// Whether there's a film to see through the app's window, and not a page of the app's own.
    pub(super) fn stand_in(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(under) = self.under.as_ref().filter(|under| under.has_stills() != on) else {
            return;
        };
        if !on {
            under.stands_in(None);
            self.stills = None;
            return;
        }
        let (asks, mut asked) = unbounded();
        under.stands_in(Some(Box::new(move || {
            let _ = asks.unbounded_send(());
        })));
        self.stills = Some(cx.spawn(async move |this, cx| {
            while asked.next().await.is_some() {
                while asked.try_recv().is_ok() {}
                if bring(&this, cx).await.is_none() {
                    tracing::info!("no still for Windows");
                }
            }
        }));
    }
}

async fn bring(this: &WeakEntity<Watch>, cx: &mut AsyncApp) -> Option<()> {
    let file = file();
    let (made, comes) = oneshot::channel();
    let asks = this.update(cx, |this, _| {
        let wanted = this.under.as_ref()?.wanted();
        let done = |could| {
            let _ = made.send(could);
        };
        this.player.as_ref()?.still(&file.to_string_lossy(), done);
        Some(wanted)
    });
    let (small, whole) = asks.ok()??;
    let could = comes.await.unwrap_or(false);
    let stills = cx.background_executor().spawn(async move {
        let bytes = std::fs::read(&file).ok().filter(|_| could);
        let _ = std::fs::remove_file(&file);
        let picture = image::load_from_memory(&bytes?).ok()?.into_rgba8();
        let small = small.map(|(width, height)| still(&picture, width, height, false));
        let whole = whole.map(|(width, height)| still(&picture, width, height, true));
        Some((small, whole))
    });
    let (small, whole) = stills.await?;
    let gives = this.update(cx, |this, _| {
        let under = this.under.as_ref()?;
        under.give(small.as_ref(), whole.as_ref());
        Some(())
    });
    gives.ok()?
}

/// Of this copy of the app alone.
fn file() -> PathBuf {
    std::env::temp_dir().join(format!("stremio-zen-{}.jpg", std::process::id()))
}

/// `picture` with no more than this size, or with `all` of it and black where it isn't.
fn still(picture: &RgbaImage, width: i32, height: i32, all: bool) -> Still {
    let (most_wide, most_high) = (width.max(1) as u32, height.max(1) as u32);
    let (wide, high) = picture.dimensions();
    let share = f64::min(
        f64::from(most_wide) / f64::from(wide.max(1)),
        f64::from(most_high) / f64::from(high.max(1)),
    );
    let sized = |length: u32, most: u32| ((f64::from(length) * share) as u32).clamp(1, most);
    let (wide, high) = (sized(wide, most_wide), sized(high, most_high));
    let mut made = imageops::thumbnail(picture, wide, high);
    if all && (wide, high) != (most_wide, most_high) {
        let mut whole = RgbaImage::from_pixel(most_wide, most_high, image::Rgba([0, 0, 0, 255]));
        let at = |all: u32, part: u32| i64::from((all - part) / 2);
        let (x, y) = (at(most_wide, wide), at(most_high, high));
        imageops::replace(&mut whole, &made, x, y);
        made = whole;
    }
    let (width, height) = (made.width() as i32, made.height() as i32);
    let mut pixels = made.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Still {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_keeps_its_shape_and_fits() {
        let film = RgbaImage::from_pixel(1920, 800, image::Rgba([200, 100, 50, 255]));
        let small = still(&film, 300, 200, false);
        assert_eq!((small.width, small.height), (300, 125));
        assert_eq!(small.pixels.len(), 300 * 125 * 4);
        // Blue first, as Windows has it.
        assert_eq!(small.pixels[..4], [50, 100, 200, 255]);
        let whole = still(&film, 960, 600, true);
        assert_eq!((whole.width, whole.height), (960, 600));
        assert_eq!(whole.pixels[..4], [0, 0, 0, 255]);
    }
}
