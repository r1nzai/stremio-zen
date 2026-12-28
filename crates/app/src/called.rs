//! Stremio's links, which a browser or another program hands over (`door.rs`).

use bridge::Called;
use futures::StreamExt;
use gpui::{Context, Window};

use crate::{
    door::{Door, Knock},
    root::Root,
    shared::Page,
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
        if self.who.read(cx).is_locked() {
            self.called = Some(link);
            return;
        }
        let called = self.shared.bridge.read(|model| model.called(&link));
        let Some(called) = called else {
            tracing::info!("a link that leads nowhere");
            return;
        };
        if let Some(watch) = self.shared.now.watch() {
            watch.update(cx, |watch, cx| watch.leave(window, cx));
        }
        match called {
            Called::Addon(link) => self.offer_addon(link.to_string(), window, cx),
            Called::Title(kind, id, video) => {
                let title = bridge::Title::unknown(kind, id);
                self.open(title, video, window, cx);
            }
            Called::Lead(lead) => self.follow(lead, window, cx),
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
}
