//! The other releases of what's playing, in a panel over the film: to change to one without going
//! back to the title's page. It's drawn by the player and knows nothing of how that plays: the
//! window has the player go on with what's picked here.

use aiostreams::{Again, Known, Stream};
use gpui::{
    App, Context, EventEmitter, Hsla, IntoElement, Render, Subscription, Window, div, prelude::*,
    px,
};
use zen::{Button, ButtonVariant, EmptyState, ScrollArea, Spinner, virtual_rows};

use crate::{
    look::quiet,
    releases::{Listing, Lists, RELEASE, Row, release, waits},
    remembered::habits,
    shared::{Shared, Wants},
    streams::{Says, Streams, take_over},
    title::{Played, cant_play},
    watch::{Asked, Asks},
};

/// As wide as the panel is.
pub const WIDE: f32 = 540.0;
const SIDES: f32 = 16.0;

pub struct Others {
    shared: Shared,
    /// What's playing, and the release of it.
    plays: Asked,
    streams: Streams,
    listing: Listing,
    _hears: Subscription,
}

impl EventEmitter<Wants> for Others {}

impl Others {
    pub fn new(shared: &Shared, plays: Asked, cx: &mut Context<Self>) -> Self {
        let hears = cx.subscribe(&shared.finder, |this, _, says, cx| this.hear(says, cx));
        let mut this = Self {
            shared: shared.clone(),
            plays,
            streams: Streams::None,
            listing: Listing::new(habits(&shared.bridge).releases),
            _hears: hears,
        };
        this.find(cx);
        this
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let keep = &self.plays.keep;
        let finder = &self.shared.finder;
        self.streams = finder.update(cx, |finder, cx| finder.ask(&keep.kind, &keep.video, cx));
        cx.notify();
    }

    fn hear(&mut self, says: &Says, cx: &mut Context<Self>) {
        match says {
            Says::Found(video, streams) if *video == self.plays.keep.video => {
                self.streams = streams.clone();
            }
            Says::Cached(video, both) if *video == self.plays.keep.video => {
                if let Streams::Ready(data) = &mut self.streams {
                    take_over(data, &both.0, &both.1);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    fn asks(&self) -> Asks {
        let Asked {
            title,
            keep,
            name,
            backdrop,
            ..
        } = self.plays.clone();
        Asks {
            title,
            video: keep.video,
            name,
            backdrop,
        }
    }

    fn at(&self, at: usize) -> Option<&Stream> {
        match &self.streams {
            Streams::Ready(data) => data.results.get(at),
            _ => None,
        }
    }
}

impl Lists for Others {
    fn shared(&self) -> &Shared {
        &self.shared
    }

    fn listing(&mut self) -> &mut Listing {
        &mut self.listing
    }

    /// Goes on with this one, from where the film is. It counts as chosen from then on.
    fn play_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(stream) = self.at(at).filter(|stream| !stream.is_to_be_cached()) else {
            return;
        };
        if let Some(page) = stream.page() {
            return cx.open_url(page.as_str());
        }
        match self.shared.finder.read(cx).made(self.asks(), stream) {
            Ok(mut asked) => {
                if let Some(watch) = self.shared.now.watch() {
                    watch.read(cx).goes_on_in(&mut asked.media);
                }
                Played::keep(&self.shared.bridge, &asked.keep.title, stream, true);
                cx.emit(Wants::Watch(Box::new(asked)));
            }
            Err(why) => cant_play(why, window, cx),
        }
    }

    fn cache_at(&mut self, at: usize, cx: &mut Context<Self>) {
        let Streams::Ready(data) = &self.streams else {
            return;
        };
        let (asks, data) = (self.asks(), data.clone());
        let finder = &self.shared.finder;
        finder.update(cx, |finder, cx| finder.start_caching(asks, at, &data, cx));
    }

    fn quiet(_: &App) -> Hsla {
        quiet()
    }
}

impl Render for Others {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let whole = div().flex_1().min_h_0().w_full().flex().flex_col();
        let notice = |says: &'static str, why: String| {
            let empty = EmptyState::new(says).description(why);
            div().flex_1().flex().items_center().child(empty)
        };
        let again = |cx: &mut Context<Self>| {
            Button::new("others-again")
                .variant(ButtonVariant::Outline)
                .child("Try again")
                .on_click(cx.listener(|this, _, _, cx| this.find(cx)))
        };
        let data = match &self.streams {
            Streams::None | Streams::Waiting => {
                return whole.child(
                    div()
                        .px(px(SIDES))
                        .pt(px(12.0))
                        .overflow_hidden()
                        .child(waits(cx)),
                );
            }
            Streams::Nobody => {
                let why = "None of your addons has releases.".to_owned();
                return whole.child(notice("There are no others", why));
            }
            Streams::Failed(why) => {
                return whole
                    .child(notice("The releases didn't load", why.clone()).child(again(cx)));
            }
            Streams::Ready(data) => data.clone(),
        };
        let playing = Known::from(&self.plays.release).find(&data.results);
        // The nearest to it isn't it.
        let playing = playing.filter(|(_, how)| *how != Again::Close);
        let playing = playing.map(|(at, _)| at);
        let watch = self.shared.now.watch();
        let fails = watch.is_some_and(|watch| watch.read(cx).has_failed());
        let says = if fails { "Didn't play" } else { "Playing now" };
        let shown = self.listing.of(&data, playing);
        let finder = &self.shared.finder;
        let more = finder.read(cx).still_asked(Some(&self.plays.keep.video));
        let rows = virtual_rows(&self.listing.scroll, shown.rows.len(), px(RELEASE), window);
        let room = px(WIDE - 2.0 * SIDES);
        let caching = |stream| {
            let caching = &finder.read(cx).caching;
            caching.state(&self.plays.keep.video, stream)
        };
        let each: Vec<_> = shown.rows[rows.range.clone()]
            .iter()
            .map(|&at| (at, caching(&data.results[at])))
            .collect();
        let each = each.into_iter().map(|(at, caching)| {
            let row = Row {
                at,
                marks: [None, None],
                caching,
                room,
                on: (playing == Some(at)).then_some(says),
            };
            let stream = &data.results[at];
            let row = release(row, stream, &self.plays.title.name, cx);
            div().h(px(RELEASE)).child(row)
        });
        let each: Vec<_> = each.collect();
        let head = div()
            .flex_none()
            .px(px(SIDES))
            .py(px(10.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(shown.pills(cx))
            .children((more > 0).then(|| Spinner::new().size(px(14.0))));
        whole.child(head).child(
            ScrollArea::new("others")
                .track_scroll(&self.listing.scroll)
                .flex_1()
                .min_h_0()
                .w_full()
                .child(
                    div()
                        .px(px(SIDES))
                        .pb(px(8.0))
                        .child(div().h(rows.before))
                        .children(each)
                        .child(div().h(rows.after)),
                ),
        )
    }
}
