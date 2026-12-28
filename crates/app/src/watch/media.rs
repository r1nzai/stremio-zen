//! The keys for media on a keyboard or a headset, and Windows' own panel of what plays, which
//! shows with the volume and on the lock screen. Both go through one thing that Windows has for
//! each window. Without it, or where it's refused, the player just does without.

use bridge::Shape;
use player::Phase;

use super::Watch;

/// What was pressed there.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pressed {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    On,
    Back,
    /// To this second.
    To(f64),
}

/// What the panel says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Says {
    /// The film, or the series.
    name: String,
    /// The episode.
    under: String,
    picture: Option<String>,
    playing: bool,
    /// Whether there's an episode before and one after.
    around: (bool, bool),
}

impl Watch {
    #[cfg(windows)]
    pub(super) fn pressed(&mut self, what: Pressed, cx: &mut gpui::Context<Self>) {
        let step = f64::from(self.playback.step);
        match what {
            Pressed::Play if self.state.paused => self.pause(cx),
            Pressed::Pause | Pressed::Stop if !self.state.paused => self.pause(cx),
            Pressed::Play | Pressed::Pause | Pressed::Stop => {}
            Pressed::Next => self.go_next(cx),
            Pressed::Previous => self.go_back_one(cx),
            Pressed::On => self.seek(step, cx),
            Pressed::Back => self.seek(-step, cx),
            Pressed::To(second) => self.seek_to(second, cx),
        }
    }

    fn says(&self) -> Says {
        let title = &self.asked.title;
        // `One · S1 E2 · The second`
        let under = self.asked.name.strip_prefix(&title.name).unwrap_or("");
        let upright = title
            .poster
            .as_ref()
            .filter(|_| title.shape == Shape::Poster);
        let picture = upright.or(self.asked.backdrop.as_ref());
        let (before, after) = self.around();
        Says {
            name: title.name.clone(),
            under: under.trim_start_matches([' ', '·']).to_owned(),
            picture: picture.map(ToString::to_string),
            playing: !self.state.paused,
            around: (before.is_some(), after.is_some()),
        }
    }

    /// Keeps the panel up with what plays.
    pub(super) fn tell_the_panel(&mut self) {
        if !matches!(self.state.phase, Phase::Showing | Phase::Ended) {
            return;
        }
        let (says, time) = (self.says(), (self.state.time, self.state.duration));
        if let Some(panel) = &mut self.panel {
            panel.tell(says, time);
        }
    }
}

#[cfg(windows)]
pub use here::Panel;

#[cfg(windows)]
mod here {
    use futures::channel::mpsc::UnboundedSender;
    use windows::{
        Foundation::{TimeSpan, TypedEventHandler, Uri},
        Media::{
            MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
            SystemMediaTransportControlsButton as Key,
            SystemMediaTransportControlsTimelineProperties,
        },
        Storage::Streams::RandomAccessStreamReference,
        Win32::{Foundation::HWND, System::WinRT::ISystemMediaTransportControlsInterop},
        core::{HSTRING, Result, factory},
    };

    use super::{Pressed, Says};

    /// The panel goes on by itself while it plays, so it's told the time this seldom.
    const TOLD: f64 = 5.0;

    pub struct Panel {
        controls: SystemMediaTransportControls,
        says: Option<Says>,
        /// The second it was told last, and when.
        time: Option<(f64, std::time::Instant)>,
    }

    fn span(seconds: f64) -> TimeSpan {
        TimeSpan {
            Duration: (seconds * 1e7) as i64,
        }
    }

    impl Panel {
        /// `pressed` hears of it from a thread of Windows' own.
        pub fn of(window: isize, pressed: UnboundedSender<Pressed>) -> Option<Self> {
            let made = Self::made(HWND(window as *mut _), pressed);
            made.inspect_err(|error| tracing::warn!("no media keys: {error}"))
                .ok()
        }

        fn made(window: HWND, pressed: UnboundedSender<Pressed>) -> Result<Self> {
            let all =
                factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
            // SAFETY: the window is this app's own, and there as long as its player.
            let controls: SystemMediaTransportControls = unsafe { all.GetForWindow(window)? };
            controls.SetIsPlayEnabled(true)?;
            controls.SetIsPauseEnabled(true)?;
            controls.SetIsStopEnabled(true)?;
            controls.SetIsFastForwardEnabled(true)?;
            controls.SetIsRewindEnabled(true)?;
            let keys = pressed.clone();
            controls.ButtonPressed(&TypedEventHandler::new(
                move |_,
                      event: windows::core::Ref<
                    windows::Media::SystemMediaTransportControlsButtonPressedEventArgs,
                >| {
                    let what = match event.ok()?.Button()? {
                        Key::Play => Pressed::Play,
                        Key::Pause => Pressed::Pause,
                        Key::Stop => Pressed::Stop,
                        Key::Next => Pressed::Next,
                        Key::Previous => Pressed::Previous,
                        Key::FastForward => Pressed::On,
                        Key::Rewind => Pressed::Back,
                        _ => return Ok(()),
                    };
                    let _ = keys.unbounded_send(what);
                    Ok(())
                },
            ))?;
            controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
                move |_,
                      event: windows::core::Ref<
                    windows::Media::PlaybackPositionChangeRequestedEventArgs,
                >| {
                    let to = event.ok()?.RequestedPlaybackPosition()?;
                    let _ = pressed.unbounded_send(Pressed::To(to.Duration as f64 / 1e7));
                    Ok(())
                },
            ))?;
            controls.SetIsEnabled(true)?;
            Ok(Self {
                controls,
                says: None,
                time: None,
            })
        }

        pub fn tell(&mut self, says: Says, (time, whole): (f64, Option<f64>)) {
            let went = self.time.is_none_or(|(before, when)| {
                let passed = if says.playing {
                    when.elapsed().as_secs_f64()
                } else {
                    0.0
                };
                (time - before - passed).abs() > 1.5 || passed > TOLD
            });
            let new = self.says.as_ref() != Some(&says);
            if !new && !went {
                return;
            }
            // Its failures are nothing to anybody: the film plays on.
            if new && let Err(error) = self.show(&says) {
                tracing::debug!("the media panel: {error}");
            }
            if let Err(error) = self.place(time, whole) {
                tracing::debug!("the media panel: {error}");
            }
            self.time = Some((time, std::time::Instant::now()));
            self.says = Some(says);
        }

        fn show(&self, says: &Says) -> Result<()> {
            let controls = &self.controls;
            controls.SetPlaybackStatus(if says.playing {
                MediaPlaybackStatus::Playing
            } else {
                MediaPlaybackStatus::Paused
            })?;
            let (before, after) = says.around;
            controls.SetIsPreviousEnabled(before)?;
            controls.SetIsNextEnabled(after)?;
            let same = |last: &Says| {
                (&last.name, &last.under, &last.picture) == (&says.name, &says.under, &says.picture)
            };
            if self.says.as_ref().is_some_and(same) {
                return Ok(());
            }
            let shown = controls.DisplayUpdater()?;
            shown.SetType(MediaPlaybackType::Video)?;
            let words = shown.VideoProperties()?;
            words.SetTitle(&HSTRING::from(&says.name))?;
            words.SetSubtitle(&HSTRING::from(&says.under))?;
            if let Some(link) = &says.picture {
                let link = Uri::CreateUri(&HSTRING::from(link))?;
                shown.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&link)?)?;
            }
            shown.Update()
        }

        fn place(&self, time: f64, whole: Option<f64>) -> Result<()> {
            let Some(whole) = whole else {
                return Ok(());
            };
            let line = SystemMediaTransportControlsTimelineProperties::new()?;
            line.SetStartTime(span(0.0))?;
            line.SetMinSeekTime(span(0.0))?;
            line.SetEndTime(span(whole))?;
            line.SetMaxSeekTime(span(whole))?;
            line.SetPosition(span(time.clamp(0.0, whole)))?;
            self.controls.UpdateTimelineProperties(&line)
        }
    }

    impl Drop for Panel {
        fn drop(&mut self) {
            let _ = self.controls.SetPlaybackStatus(MediaPlaybackStatus::Closed);
            let _ = self.controls.SetIsEnabled(false);
        }
    }
}

/// Only Windows has one.
#[cfg(not(windows))]
pub enum Panel {}

#[cfg(not(windows))]
impl Panel {
    pub fn tell(&mut self, _: Says, _: (f64, Option<f64>)) {
        match *self {}
    }
}
