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

impl AppModel {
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

    pub(crate) fn change_settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = self.read(|model| model.ctx.profile.settings.clone());
        change(&mut settings);
        self.act(ActionCtx::UpdateSettings(settings));
    }
}
