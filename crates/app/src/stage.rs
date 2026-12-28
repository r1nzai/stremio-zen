//! A page in a window of its own, to be tried without the app round it: what it says, what's
//! pressed, and what it wants then. On a made-up account that's signed out and has no addons, so
//! nothing leaves the machine.

use std::{
    cell::RefCell,
    fs,
    rc::Rc,
    sync::{Mutex, OnceLock},
    time::Duration,
};

use bridge::{Bridge, Change, Title};
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, EventEmitter, IntoElement, KeyUpEvent,
    Keystroke, ParentElement, Pixels, Render, Styled, TestAppContext, VisualTestContext, Window,
    div, px, size,
};
use serde_json::{Value, json};

use crate::{
    art::Art,
    shared::{Drawn, Shared, Wants, drawn},
};

/// Core can be started once in a process: all the tests have the same one.
fn bridge() -> Bridge {
    // With the end that core tells its news to: it must not find that gone.
    static BRIDGE: OnceLock<(Bridge, Mutex<UnboundedReceiver<Change>>)> = OnceLock::new();
    let start = || {
        let folder = tempfile::tempdir().unwrap().keep();
        let core = folder.join("core");
        fs::create_dir_all(&core).unwrap();
        let mut profile =
            serde_json::to_value(stremio_core::types::profile::Profile::default()).unwrap();
        profile["addons"] = json!([]);
        let schema = stremio_core::constants::SCHEMA_VERSION;
        fs::write(core.join("profile.json"), profile.to_string()).unwrap();
        fs::write(core.join("schema_version.json"), schema.to_string()).unwrap();
        let (bridge, news) = Bridge::start(&folder).unwrap();
        (bridge, Mutex::new(news))
    };
    BRIDGE.get_or_init(start).0.clone()
}

pub fn title(id: &str, kind: &str, name: &str) -> Title {
    Title {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        ..Title::default()
    }
}

/// What the pages have in hand, on the made-up account.
pub fn shared(cx: &mut TestAppContext) -> Shared {
    cx.update(|cx| {
        zen::init(cx);
        cx.set_reduce_motion(true);
        let bridge = bridge();
        let folder = tempfile::tempdir().unwrap().keep();
        let art = cx.new(|_| Art::new(folder.join("art"), bridge.tokio()));
        Shared::new(bridge, art, &folder, cx)
    })
}

struct Alone<P>(Entity<P>);

impl<P: Drawn> Render for Alone<P> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(drawn(&self.0, window, cx))
    }
}

type Draws = dyn FnMut(&mut Window, &mut App) -> AnyElement;

/// For what's part of several pages: a page with nothing else on it.
pub struct Only(pub Box<Draws>);

impl EventEmitter<Wants> for Only {}

impl Drawn for Only {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        (self.0)(window, cx)
    }
}

/// A page on its stage.
pub struct Stage<P> {
    pub page: Entity<P>,
    cx: VisualTestContext,
    wants: Rc<RefCell<Vec<Wants>>>,
}

impl<P: Drawn + EventEmitter<Wants>> Stage<P> {
    pub fn new(
        cx: &mut TestAppContext,
        make: impl FnOnce(&Shared, &mut Window, &mut Context<P>) -> P + 'static,
    ) -> Self {
        let shared = shared(cx);
        let wants: Rc<RefCell<Vec<Wants>>> = Rc::default();
        let heard = wants.clone();
        let (stage, cx) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|cx| make(&shared, window, cx));
            let by_page = heard.clone();
            cx.subscribe(&page, move |_, _, wants: &Wants, _| {
                by_page.borrow_mut().push(wants.clone());
            })
            .detach();
            cx.subscribe(&shared.titles, move |_, _, wants: &Wants, _| {
                heard.borrow_mut().push(wants.clone());
            })
            .detach();
            Alone(page)
        });
        let page = stage.read_with(&cx, |stage, _| stage.0.clone());
        cx.simulate_resize(size(px(1600.0), px(1000.0)));
        cx.simulate_accessibility_activation();
        let mut this = Self { page, cx, wants };
        this.draw();
        this
    }

    /// Does something with the page, and answers what it wants then.
    pub fn change(
        &mut self,
        change: impl FnOnce(&mut P, &mut Window, &mut Context<P>),
    ) -> Vec<Wants> {
        self.wants.borrow_mut().clear();
        let page = self.page.clone();
        self.cx
            .update(|window, cx| page.update(cx, |page, cx| change(page, window, cx)));
        self.draw();
        self.wants.take()
    }

    /// Where the button with this id is.
    pub fn place(&mut self, id: &'static str) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds(id)
    }

    /// Where each of these is, all of which have to be there.
    pub fn places(&mut self, ids: &[&'static str]) -> Vec<Bounds<Pixels>> {
        let place = |id| self.place(id).unwrap_or_else(|| panic!("{id} isn't there"));
        ids.iter().copied().map(place).collect()
    }

    pub fn resize(&mut self, wide: f32) {
        self.cx.simulate_resize(size(px(wide), px(1000.0)));
        self.draw();
    }

    fn draw(&mut self) {
        self.cx.advance_clock(Duration::from_millis(16));
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked_with_frame();
    }

    /// Goes to what has this id with Tab, as somebody without a mouse would, and presses it. What
    /// can't be reached so isn't found here either. Answers what the page wants then.
    pub fn press(&mut self, id: &str) -> Vec<Wants> {
        let mut passed = vec![];
        for _ in 0..80 {
            self.key("tab");
            let at = self.focused();
            if at == id {
                self.wants.borrow_mut().clear();
                self.key("enter");
                return self.wants.take();
            }
            passed.push(at);
        }
        panic!("Tab doesn't come to {id}, only to {passed:?}");
    }

    fn key(&mut self, key: &'static str) {
        self.cx.simulate_keystrokes(key);
        // Buttons are pressed as Enter comes up again.
        let keystroke = Keystroke::parse(key).unwrap();
        self.cx.simulate_event(KeyUpEvent { keystroke });
        self.draw();
    }

    /// The id of what has the keys.
    fn focused(&mut self) -> String {
        let tree = self.cx.update(|window, _| window.debug_a11y_tree_json());
        let tree: Value = serde_json::from_str(&tree.unwrap()).unwrap();
        let node = tree["gpui_focus"].as_str().unwrap_or_default();
        let id = tree["nodes"][node]["element_id"].as_str();
        let id = id.unwrap_or_default();
        let bare = id
            .strip_prefix("Name(\"")
            .and_then(|id| id.strip_suffix("\")"));
        bare.unwrap_or(id).to_owned()
    }
}
