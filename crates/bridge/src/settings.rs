//! What the user has chosen, in core's own settings where core has a place for it.

use stremio_core::{runtime::msg::ActionCtx, types::profile::Settings};

use crate::{AppModel, Bridge};

/// How one episode leads to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Autoplay {
    pub on: bool,
    /// The next one is announced so many seconds before the end.
    pub notice: f64,
}

/// How everything plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    /// Seconds before the end at which the next episode is announced.
    pub notice: u32,
    /// Seconds that an arrow key goes on or back, and with Shift.
    pub step: u32,
    pub short_step: u32,
    pub pause_minimized: bool,
    /// The graphics card decodes, where it can.
    pub hardware: bool,
    /// Dolby and DTS go to the receiver as they are.
    pub passthrough: bool,
}

/// Which languages, and how subtitles look: the same for everything that's watched.
#[derive(Clone, Debug, PartialEq)]
pub struct Tastes {
    /// In order. As core has them, `eng`.
    pub audio: [Option<String>; 2],
    pub subtitles: [Option<String>; 2],
    /// Subtitles show by themselves, in one of those languages.
    pub show_subtitles: bool,
    /// In percent of the usual.
    pub size: u8,
    /// In percent of the picture's height, from its bottom.
    pub up: u8,
    /// Colours as `#RRGGBBAA`.
    pub text: String,
    pub outline: String,
    pub behind: String,
    pub bold: bool,
    /// Also for subtitles that have a look of their own.
    pub over_theirs: bool,
}

impl AppModel {
    pub fn tastes(&self) -> Tastes {
        let settings = self.ctx.profile.settings.clone();
        Tastes {
            audio: [settings.audio_language, settings.secondary_audio_language],
            subtitles: [
                settings.subtitles_language,
                settings.secondary_subtitles_language,
            ],
            show_subtitles: settings.subtitles_auto_select,
            size: settings.subtitles_size,
            up: settings.subtitles_offset,
            text: settings.subtitles_text_color,
            outline: settings.subtitles_outline_color,
            behind: settings.subtitles_background_color,
            bold: settings.subtitles_bold,
            over_theirs: settings.ass_subtitles_styling,
        }
    }

    pub fn playback(&self) -> Playback {
        let settings = &self.ctx.profile.settings;
        Playback {
            notice: settings.next_video_notification_duration / 1000,
            step: settings.seek_time_duration / 1000,
            short_step: settings.seek_short_time_duration / 1000,
            pause_minimized: settings.pause_on_minimize,
            hardware: settings.hardware_decoding,
            passthrough: settings.audio_passthrough,
        }
    }

    pub fn autoplay(&self) -> Autoplay {
        let settings = &self.ctx.profile.settings;
        Autoplay {
            on: settings.binge_watching,
            notice: f64::from(settings.next_video_notification_duration) / 1000.0,
        }
    }
}

impl Bridge {
    pub fn set_autoplay(&self, on: bool) {
        self.change_settings(|settings| settings.binge_watching = on);
    }

    pub fn set_playback(&self, playback: Playback) {
        self.change_settings(|settings| {
            settings.next_video_notification_duration = playback.notice * 1000;
            settings.seek_time_duration = playback.step * 1000;
            settings.seek_short_time_duration = playback.short_step * 1000;
            settings.pause_on_minimize = playback.pause_minimized;
            settings.hardware_decoding = playback.hardware;
            settings.audio_passthrough = playback.passthrough;
        });
    }

    pub fn set_tastes(&self, tastes: Tastes) {
        self.change_settings(|settings| {
            [settings.audio_language, settings.secondary_audio_language] = tastes.audio;
            [
                settings.subtitles_language,
                settings.secondary_subtitles_language,
            ] = tastes.subtitles;
            settings.subtitles_auto_select = tastes.show_subtitles;
            settings.subtitles_size = tastes.size;
            settings.subtitles_offset = tastes.up;
            settings.subtitles_text_color = tastes.text;
            settings.subtitles_outline_color = tastes.outline;
            settings.subtitles_background_color = tastes.behind;
            settings.subtitles_bold = tastes.bold;
            settings.ass_subtitles_styling = tastes.over_theirs;
        });
    }

    pub(crate) fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.read(|model| model.ctx.profile.settings.clone());
        change(&mut settings);
        self.act(ActionCtx::UpdateSettings(settings));
    }
}
