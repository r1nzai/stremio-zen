//! What the app does on this PC beyond its own window: the icon beside the clock, and Stremio's
//! links from a browser.

use gpui::{Context, Window, div, prelude::*, px};
use zen::{Button, ButtonVariant, Toast, Tone};

use crate::{
    links::{self, Opens},
    place::{Block, part},
    remembered,
    settings::SettingsPage,
    tastes::{Setting, toggle},
    tray, update,
};

impl SettingsPage {
    pub fn this_pc_settings(&self, cx: &mut Context<Self>) -> Vec<Block> {
        let stays = tray::stays(&remembered::looks(&self.shared.bridge));
        let icon = Setting::new(
            "Stay beside the clock",
            toggle(
                "stays",
                "Stay beside the clock",
                stays,
                cx,
                |this, on, _| {
                    remembered::change(&this.shared.bridge, |looks| looks.stays = Some(on));
                },
            ),
        )
        .says(
            "A small icon that tells you when a series in your library has a new episode. Its \
             menu quits the app. Without it, closing the window does.",
        );
        vec![
            part("When you close the window", vec![icon], cx),
            part("Stremio links", vec![self.links_setting(cx)], cx),
        ]
    }

    fn links_setting(&self, cx: &mut Context<Self>) -> Setting {
        let opens = update::exe().map_or(Opens::NotUs, links::opens);
        let pick = || {
            Button::new("pick-app")
                .variant(ButtonVariant::Outline)
                .child("Choose in Windows")
                .on_click(|_, _, cx| cx.open_url(links::PICK))
        };
        let take = || {
            Button::new("take-links")
                .variant(ButtonVariant::Outline)
                .child("Open them here")
                .on_click(cx.listener(|this, _, window, cx| this.take_links(window, cx)))
        };
        let give = || {
            Button::new("give-links")
                .variant(ButtonVariant::Outline)
                .child("Stop")
                .on_click(cx.listener(|_, _, window, cx| {
                    if let Some(Err(why)) = update::exe().map(links::give_back) {
                        didnt_work(why, window, cx);
                    }
                    cx.notify();
                }))
        };
        let name = "Links from your browser";
        match opens {
            Opens::NotUs => Setting::new(name, take()).says(
                "Those of Stremio's site and of addons, which begin with stremio. They don't \
                 open here now.",
            ),
            Opens::Another => {
                Setting::new(name, div().flex().gap(px(8.0)).child(give()).child(pick()))
                    .says("Windows still opens them with another app. Choose Stremio Zen there.")
            }
            Opens::Us => Setting::new(name, give()).says("They open here."),
        }
    }

    fn take_links(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(exe) = update::exe() else { return };
        match links::take(exe) {
            Err(why) => didnt_work(why, window, cx),
            // Only whoever uses the PC can take them from another app.
            Ok(()) if links::opens(exe) == Opens::Another => cx.open_url(links::PICK),
            Ok(()) => {}
        }
        cx.notify();
    }
}

fn didnt_work(why: String, window: &mut Window, cx: &mut Context<SettingsPage>) {
    Toast::new("Windows didn't change it")
        .description(why)
        .tone(Tone::Negative)
        .show(window, cx);
}
