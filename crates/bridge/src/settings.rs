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
    /// The card's maker has its own way to make a small picture larger: that's used.
    pub upscales: bool,
    /// Dolby and DTS go to the receiver as they are.
    pub passthrough: bool,
    /// The time of day stands over the picture with the controls.
    pub clock: bool,
    /// How fast it's read shows while it's being waited for.
    pub tells_loading: bool,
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
    /// Subtitles in other languages than those two aren't listed.
    pub only_wanted: bool,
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
            only_wanted: settings.subtitles_hide_other_langs,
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
            upscales: settings.gpu_video_processing,
            passthrough: settings.audio_passthrough,
            clock: settings.show_clock_in_player,
            tells_loading: settings.player_loading_statistics,
        }
    }

    pub fn hides_unseen(&self) -> bool {
        self.ctx.profile.settings.hide_spoilers
    }

    /// How large everything is drawn, in percent.
    pub fn zoom(&self) -> u8 {
        self.ctx.profile.settings.interface_scale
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
            settings.gpu_video_processing = playback.upscales;
            settings.audio_passthrough = playback.passthrough;
            settings.show_clock_in_player = playback.clock;
            settings.player_loading_statistics = playback.tells_loading;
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
            settings.subtitles_hide_other_langs = tastes.only_wanted;
        });
    }

    /// Whether the pictures of episodes that weren't watched are blurred.
    pub fn set_hides_unseen(&self, hide: bool) {
        self.change_settings(|settings| settings.hide_spoilers = hide);
    }

    pub fn set_zoom(&self, percent: u8) {
        self.change_settings(|settings| settings.interface_scale = percent);
    }

    pub(crate) fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.read(|model| model.ctx.profile.settings.clone());
        change(&mut settings);
        self.act(ActionCtx::UpdateSettings(settings));
    }
}
