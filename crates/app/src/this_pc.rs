//! What the app does on this PC beyond its own window: the icon beside the clock, and Stremio's
//! links from a browser.

use bridge::Called;
use futures::StreamExt;
use gpui::{Context, Window, div, prelude::*, px};
use zen::{Button, ButtonVariant, Toast, Tone};

use crate::{
    door::{Door, Knock},
    links::{self, Opens},
    people::Follows,
    place::{Block, part},
    remembered,
    root::{Page, Root},
    settings::toggle,
    tastes::Setting,
    tray, update,
};

impl Root {
    /// Opens the links that other programs hand over, for as long as the window is there.
    pub fn listen_at(
        (door, mut knocks): (Door, futures::channel::mpsc::UnboundedReceiver<Knock>),
        window: &Window,
        cx: &Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let _door = door;
            while let Some(knock) = knocks.next().await {
                let Knock::Open(Some(link)) = knock else {
                    continue;
                };
                let went = this.update_in(cx, |this, window, cx| this.open_link(link, window, cx));
                if went.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Goes where a link of Stremio's leads. It came from anywhere: a page is all it opens, and
    /// an addon in it is only offered. While it's asked who's watching, it waits.
    pub fn open_link(&mut self, link: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.who.is_locked() {
            self.called = Some(link);
            return;
        }
        let called = self.bridge.read(|model| model.called(&link));
        let Some(called) = called else {
            tracing::info!("a link that leads nowhere");
            return;
        };
        if let Some(watch) = self.watch.clone() {
            watch.update(cx, |watch, cx| watch.leave(window, cx));
        }
        match called {
            Called::Addon(link) => self.look_at_addon(link.to_string(), window, cx),
            Called::Title(kind, id, video) => {
                let title = bridge::Title::unknown(kind, id);
                self.open(title, video, window, cx);
            }
            Called::Lead(lead) => self.follow(&lead, window, cx),
            Called::Page(name) => {
                let page = match &*name {
                    "discover" => Page::Discover,
                    "library" | "continuewatching" => Page::Library,
                    "calendar" => Page::Calendar,
                    "search" => Page::Search,
                    "addons" => Page::Addons,
                    "settings" => Page::Settings,
                    _ => Page::Board,
                };
                self.go(page, window, cx);
            }
        }
    }

    /// The one that came while nobody had said who's watching.
    pub fn open_waiting_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(link) = self.called.take() {
            self.open_link(link, window, cx);
        }
    }

    pub fn this_pc_settings(&self, cx: &mut Context<Self>) -> Vec<Block> {
        let stays = tray::stays(&remembered::looks(&self.bridge));
        let icon = Setting::new(
            "Stay beside the clock",
            toggle(
                "stays",
                "Stay beside the clock",
                stays,
                cx,
                |this, on, _| {
                    remembered::change(&this.bridge, |looks| looks.stays = Some(on));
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

fn didnt_work(why: String, window: &mut Window, cx: &mut Context<Root>) {
    Toast::new("Windows didn't change it")
        .description(why)
        .tone(Tone::Negative)
        .show(window, cx);
}
