//! The spotlight over Board's rows: a few titles with large pictures, one after another. It turns
//! by itself, but not while its words or buttons are pointed at, has been stopped, or can't be seen.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use bridge::{Bridge, FROM, Highlight, Highlights, Lacks, Source};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, IntoElement, Pixels, SharedString,
    Task, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, size,
};
use zen::{
    ActiveTheme, Button, ButtonSize, ButtonVariant, Carousel, CarouselContent, CarouselControls,
    CarouselDots, CarouselItem, CarouselNext, CarouselPrevious, Icon, IconName, Select, SelectItem,
    Skeleton, TextSize, ZenTextExt, use_carousel,
};

use crate::{
    art::{Art, Look},
    card::{look, picture},
    frame::hint,
    look::{Lines, MARGIN, ink},
    menus::What,
    people::named,
    place::{Block, part},
    remembered::{change_habits, habits},
    root::{Page, Root},
    settings::toggle,
    tastes::Setting,
    title::lettering,
};

/// How long each is there.
const TURN: Duration = Duration::from_secs(8);
/// How soon it's looked at again if somebody was at it when its time was up.
const HELD: Duration = Duration::from_secs(2);
/// Longer isn't waited for all of its titles.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long one takes to make way for the next.
const FADE: Duration = Duration::from_millis(600);
/// For the next one's picture it's waited no longer.
const LATE: Duration = Duration::from_millis(800);
/// Of a fade, until the words before have gone. Then come the new ones: they'd be read through
/// each other.
const GONE: f32 = 0.35;
const SLIDE: f32 = 96.0;
const NAME: f32 = 88.0;
const WORDS: f32 = 560.0;

/// From one to the next.
#[derive(Clone, Copy)]
struct Fade {
    from: usize,
    asked: Instant,
    /// Once the next one's picture is there.
    begun: Option<Instant>,
}

impl Fade {
    fn new(from: usize) -> Self {
        Self {
            from,
            asked: Instant::now(),
            begun: None,
        }
    }

    /// How far it is, 0 to 1. `there` says whether the next picture is.
    fn step(&mut self, there: bool, now: Instant) -> f32 {
        if self.begun.is_none() && (there || now.duration_since(self.asked) > LATE) {
            self.begun = Some(now);
        }
        self.begun.map_or(0.0, |begun| {
            (now.duration_since(begun).as_secs_f32() / FADE.as_secs_f32()).min(1.0)
        })
    }
}

/// How much is seen of the words before and of the new ones, so far through a fade.
fn words_at(t: f32) -> (f32, f32) {
    (
        (1.0 - t / GONE).clamp(0.0, 1.0),
        ((t - GONE) / (1.0 - GONE)).clamp(0.0, 1.0),
    )
}

#[derive(Default)]
pub struct Spotlight {
    shown: Highlights,
    /// As it was drawn last.
    carousel: Option<Carousel>,
    at: usize,
    /// The one before, until it has made way.
    fade: Option<Fade>,
    /// It's on its way back to the first.
    back: bool,
    stopped: bool,
    /// Where it is, and what in it is read or pressed: what's pointed at there stays.
    whole: Place,
    words: Place,
    controls: Place,
    /// Of its first button.
    play: Option<FocusHandle>,
    turns: Option<Task<()>>,
    /// Until what's there by then has to do.
    patience: Option<Task<()>>,
    /// It has run out.
    hurries: bool,
}

/// Where something was drawn last.
type Place = Rc<Cell<Bounds<Pixels>>>;

/// Takes note of where what this is put in is.
fn noted(place: &Place) -> impl IntoElement + use<> {
    let place = place.clone();
    canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
        .absolute()
        .inset_0()
}

impl Spotlight {
    /// Whether somebody is at its words or buttons, with the pointer or the keyboard. Anywhere else
    /// on it the pointer only rests: it's as wide as the window.
    fn is_held(&self, window: &Window, cx: &App) -> bool {
        let pointer = window.mouse_position();
        let pointed = window.is_window_hovered()
            && [&self.words, &self.controls]
                .iter()
                .any(|place| place.get().contains(&pointer));
        let focused = window
            .focused(cx)
            .filter(|_| window.last_input_was_keyboard())
            .and_then(|focused| window.focus_bounds(&focused))
            .is_some_and(|at| at.is_contained_within(&self.whole.get()));
        pointed || focused
    }

    /// What's first on it for the keyboard: the button that plays.
    pub fn main(&self) -> Option<FocusHandle> {
        self.play.clone()
    }

    /// The one before the one that shows, while it makes way, and how far that is.
    fn making_way(&self) -> Option<(usize, f32)> {
        let fade = self.fade?;
        let t = fade.begun.map_or(0.0, |begun| {
            (begun.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.0)
        });
        Some((fade.from, t))
    }

    pub fn read(&mut self, bridge: &Bridge) {
        let now = bridge.highlights(!self.hurries);
        if now == Highlights::Waiting {
            // What's only being asked for again stays.
            if !matches!(self.shown, Highlights::Ready(..)) {
                self.shown = now;
            }
            return;
        }
        (self.patience, self.hurries) = (None, false);
        if now != self.shown {
            match &now {
                Highlights::Ready(all, why) if all.is_empty() => {
                    tracing::info!("no spotlight: {why}");
                }
                Highlights::Ready(all, _) => tracing::info!("spotlight: {} titles", all.len()),
                _ => tracing::info!("no spotlight: it's switched off"),
            }
            self.shown = now;
            // What was there isn't what's there now.
            self.fade = None;
        }
    }

    /// Whether any of its titles is from the row with this key.
    pub fn is_from(&self, row: &str) -> bool {
        matches!(&self.shown, Highlights::Ready(all, _) if all.iter().any(|one| one.row == row))
    }

    /// Whether no addon had anything for it.
    fn has_none(&self) -> bool {
        matches!(&self.shown, Highlights::Ready(all, _) if all.is_empty())
    }

    pub fn is_there(&self) -> bool {
        match &self.shown {
            Highlights::Off => false,
            Highlights::Waiting => true,
            Highlights::Ready(all, _) => !all.is_empty(),
        }
    }
}

/// How high it is.
pub fn height(window: &Window) -> Pixels {
    let view = window.viewport_size();
    (view.height * 0.56)
        .min(view.width * 0.42)
        .clamp(px(340.0), px(720.0))
}

/// Which comes after the one `at`, of `count`, and whether it goes `back` then: at the last it
/// turns round, rather than run past all of them to the first.
fn next(at: usize, count: usize, back: bool) -> (usize, bool) {
    let back = if at + 1 >= count {
        true
    } else {
        back && at > 0
    };
    (if back { at.saturating_sub(1) } else { at + 1 }, back)
}

/// Dark enough as far as the words go, also where they fill most of a small window.
fn under_the_words(width: Pixels, cx: &App) -> Div {
    let base = cx.theme().tokens.background;
    let end = (px(MARGIN + WORDS * 1.9) / width).max(0.7);
    div().absolute().inset_0().bg(linear_gradient(
        90.0,
        linear_color_stop(base.color(0.9), 0.0),
        linear_color_stop(base.color(0.0), end),
    ))
}

/// What lets the picture end in the dark, where the rows begin.
fn into_the_rows(cx: &App) -> Div {
    let base = cx.theme().tokens.background;
    div().absolute().inset_0().bg(linear_gradient(
        180.0,
        linear_color_stop(base.color(0.0), 0.3),
        linear_color_stop(base.color(1.0), 1.0),
    ))
}

/// Its place while addons are asked, so that the rows don't jump once it's here.
fn awaited(tall: Pixels) -> AnyElement {
    let line = |n: usize, wide: f32, high: f32| {
        Skeleton::new(("spotlight-awaited", n))
            .w(px(wide))
            .h(px(high))
    };
    div()
        .h(tall)
        .px(px(MARGIN))
        .pb(px(32.0))
        .flex()
        .flex_col()
        .justify_end()
        .gap(px(16.0))
        .child(line(0, 320.0, 48.0))
        .child(line(1, 220.0, 16.0))
        .child(line(2, 460.0, 16.0))
        .child(line(3, 240.0, 44.0))
        .into_any_element()
}

fn lettering_of(
    art: &Entity<Art>,
    one: &Highlight,
    window: &Window,
    cx: &mut Context<Root>,
) -> AnyElement {
    let area = size(px(380.0), px(NAME));
    lettering(art, one.logo.as_ref(), &one.title.name, area, window, cx)
}

impl Root {
    pub fn spotlight(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.board.spotlight.is_there() {
            return None;
        }
        let tall = height(window);
        let Highlights::Ready(all, _) = self.board.spotlight.shown.clone() else {
            self.wait_for_spotlight(window, cx);
            return Some(awaited(tall));
        };
        let carousel = use_carousel("spotlight", window, cx);
        let at = carousel.index().min(all.len() - 1);
        let spot = &mut self.board.spotlight;
        spot.play.get_or_insert_with(|| cx.focus_handle());
        if spot.at != at {
            // However it got there, it has its whole time.
            let was = std::mem::replace(&mut spot.at, at);
            spot.fade = (was < all.len() && !cx.reduce_motion()).then(|| Fade::new(was));
            spot.turns = None;
        }
        spot.carousel = Some(carousel.clone());
        if spot.turns.is_none() && all.len() > 1 {
            self.turn_later(window, cx);
        }
        self.fade(&all, window, cx);
        let spot = &self.board.spotlight;
        let (stopped, whole, buttons) = (spot.stopped, spot.whole.clone(), spot.controls.clone());
        let (says, icon) = if stopped {
            ("Turn by itself", IconName::Play)
        } else {
            ("Stop turning", IconName::Pause)
        };
        let stops = Button::new("spotlight-stops")
            .variant(ButtonVariant::Ghost)
            .color(ink())
            .size(ButtonSize::Icon)
            .label(says)
            .child(Icon::new(icon).size(px(16.0)))
            .on_click(cx.listener(|this, _, _, cx| {
                let spot = &mut this.board.spotlight;
                spot.stopped = !spot.stopped;
                spot.turns = None;
                cx.notify();
            }));
        let controls = CarouselControls::new()
            .child(hint("spotlight-stops", says, stops))
            .child(CarouselPrevious::new(&carousel))
            .child(CarouselDots::new(&carousel))
            .child(CarouselNext::new(&carousel));
        // Zen's slides pass from right to left, so they're empty: they hear the keys and the
        // swipes, and say which one it's at. What's seen lies over them and fades. All but the last
        // are narrow, as it's only at the next once it's halfway there.
        let slide = |n: usize| {
            let slide = CarouselItem::new().h(tall);
            match n + 1 == all.len() {
                true => slide,
                false => slide.w(px(SLIDE)),
            }
        };
        let slides = CarouselContent::new(&carousel)
            .label("Spotlight")
            .gap(px(0.0))
            .items((0..all.len()).map(slide));
        let words = self.highlight(&all, window, cx);
        Some(
            div()
                .id("spotlight")
                .relative()
                .h(tall)
                .overflow_hidden()
                .child(noted(&whole))
                .child(self.pictures(&all, window, cx))
                .child(slides)
                .child(words)
                .children((all.len() > 1).then(|| {
                    div()
                        .absolute()
                        .right(px(MARGIN))
                        .bottom(px(28.0))
                        .child(noted(&buttons))
                        .child(controls)
                }))
                .into_any_element(),
        )
    }

    fn wait_for_spotlight(&mut self, window: &Window, cx: &mut Context<Self>) {
        let spot = &mut self.board.spotlight;
        if spot.patience.is_some() {
            return;
        }
        spot.patience = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, cx| {
                this.board.spotlight.hurries = true;
                this.board.spotlight.read(&this.bridge);
                cx.notify();
            });
        }));
    }

    fn turn_later(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.board.spotlight.turns = Some(cx.spawn_in(window, async move |this, cx| {
            let mut wait = TURN;
            loop {
                cx.background_executor().timer(wait).await;
                let again = this.update_in(cx, |this, window, cx| this.turn(window, cx));
                let Ok(Some(after)) = again else {
                    return;
                };
                wait = after;
            }
        }));
    }

    /// Goes to the next one, if there's somebody to see it. How long until it's asked again.
    fn turn(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Duration> {
        let seen = -self.board.scroll_offset() < height(window) / 2.0;
        let on_board =
            self.page == Page::Board && self.watch.as_ref().is_none_or(|w| w.read(cx).is_small());
        let spot = &mut self.board.spotlight;
        if !on_board || spot.stopped || cx.reduce_motion() {
            // Drawn again, it begins again.
            spot.turns = None;
            return None;
        }
        // Behind another window, or beside it, it's still looked at.
        if !seen || !window.is_visible() {
            return Some(TURN);
        }
        if spot.is_held(window, cx) {
            return Some(HELD);
        }
        if let Some(carousel) = &spot.carousel {
            let (to, back) = next(spot.at, carousel.stops(), spot.back);
            spot.back = back;
            carousel.scroll_to(to, window, cx);
            cx.notify();
        }
        Some(TURN)
    }

    /// Goes on with the fade from one to the next, and has the pictures beside the one that shows
    /// ready: the others' aren't kept in memory for nothing.
    fn fade(&mut self, all: &[Highlight], window: &mut Window, cx: &mut Context<Self>) {
        let at = self.board.spotlight.at;
        let area = size(window.viewport_size().width, height(window));
        let mut there = false;
        for (n, one) in all.iter().enumerate().filter(|(n, _)| n.abs_diff(at) <= 1) {
            let look = look(&self.art, &one.backdrop, area, window, cx);
            if n == at {
                there = !matches!(look, Look::Loading);
            }
            lettering_of(&self.art, one, window, cx);
        }
        let Some(fade) = &mut self.board.spotlight.fade else {
            return;
        };
        if fade.step(there, Instant::now()) < 1.0 {
            window.request_animation_frame();
        } else {
            self.board.spotlight.fade = None;
        }
    }

    /// The picture, as wide as the window, over the one before while that makes way.
    fn pictures(&self, all: &[Highlight], window: &Window, cx: &mut Context<Self>) -> Div {
        let spot = &self.board.spotlight;
        let area = size(window.viewport_size().width, height(window));
        let mut of = |n: usize, seen: f32| {
            let look = look(&self.art, &all.get(n)?.backdrop, area, window, cx);
            let picture = picture(look, area, px(0.0))?;
            Some(div().absolute().inset_0().opacity(seen).child(picture))
        };
        let (under, over) = match spot.making_way() {
            Some((from, t)) => (of(from, 1.0), of(spot.at, zen::ease::standard()(t))),
            None => (None, of(spot.at, 1.0)),
        };
        div()
            .absolute()
            .top_0()
            .w(area.width)
            .h(area.height)
            .children(under)
            .children(over)
            .child(under_the_words(area.width, cx))
            .child(into_the_rows(cx))
    }

    /// The rest of the picture, behind the scrollbar: the page ends beside it, and a picture that
    /// did would seem cut off.
    pub fn spotlight_edge(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let Highlights::Ready(all, _) = &self.board.spotlight.shown else {
            return None;
        };
        let (view, page) = (window.viewport_size().width, self.board.scroll_width());
        let edge = div()
            .absolute()
            .top(self.board.scroll_offset())
            .right_0()
            .w(view - page)
            .h(height(window))
            .overflow_hidden()
            .child(self.pictures(all, window, cx).right_0());
        (!all.is_empty() && page > px(0.0) && page < view).then_some(edge)
    }

    /// What's said of the one that shows, over buttons that stay where they are.
    fn highlight(
        &self,
        all: &[Highlight],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let spot = &self.board.spotlight;
        let (before, seen) = match spot.making_way() {
            Some((from, t)) => {
                let (before, now) = words_at(t);
                (
                    all.get(from).filter(|_| before > 0.0).zip(Some(before)),
                    now,
                )
            }
            None => (None, 1.0),
        };
        let words = self.words(&all[spot.at], true, window, cx).opacity(seen);
        let before = before.map(|(one, seen)| self.words(one, false, window, cx).opacity(seen));
        div()
            .absolute()
            .left(px(MARGIN))
            .bottom(px(32.0))
            .w(px(WORDS))
            .max_w(gpui::relative(0.8))
            .child(noted(&spot.words))
            .child(
                div()
                    .relative()
                    .child(words)
                    .children(before.map(|words| words.absolute().left_0().right_0().bottom_0())),
            )
            .child(
                div()
                    .pt(px(16.0))
                    .child(self.spotlight_ways(&all[spot.at], cx)),
            )
    }

    /// The name, the facts and what it's about. While it makes way its genres lead nowhere.
    fn words(&self, one: &Highlight, leads: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().tokens;
        let title = &one.title;
        let facts = title.year.map(|year| year.to_string()).into_iter();
        let facts = facts.chain(one.runtime.clone());
        let facts = facts.chain(title.rating.as_ref().map(|rating| format!("IMDb {rating}")));
        let facts = facts.map(|fact| div().child(fact).into_any_element());
        let mut facts: Vec<_> = facts.collect();
        for (at, genre) in one.genres.iter().take(3).enumerate() {
            facts.push(if leads {
                named(format!("spotlight genre {at}"), genre, cx)
            } else {
                div().child(genre.name.clone()).into_any_element()
            });
        }
        let dot = || div().child("·").into_any_element();
        let facts = facts
            .into_iter()
            .enumerate()
            .flat_map(|(at, fact)| (at > 0).then(dot).into_iter().chain([fact]));
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .h(px(NAME))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .items_start()
                    .child(lettering_of(&self.art, one, window, cx)),
            )
            .child(
                div()
                    .h(px(20.0))
                    .flex()
                    .flex_wrap()
                    .overflow_hidden()
                    .gap_x(px(8.0))
                    .text(TextSize::Sm)
                    .text_color(t.muted_foreground.color(1.0))
                    .children(facts),
            )
            .children(title.about.clone().map(|about| {
                div()
                    .text(TextSize::Sm)
                    .line_height(px(22.0))
                    .text_color(t.foreground.color(0.82))
                    .lines(2)
                    .child(about)
            }))
    }

    fn spotlight_ways(&self, one: &Highlight, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (plays, opens) = (one.title.clone(), one.title.clone());
        let mut watch = Button::new("spotlight-plays")
            .size(ButtonSize::Lg)
            .child(Icon::new(IconName::Play).size(px(20.0)))
            .child("Watch")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_and_play(plays.clone(), None, window, cx);
            }));
        if let Some(focus) = &self.board.spotlight.play {
            watch = watch.focus_handle(focus);
        }
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(watch)
            .child(
                Button::new("spotlight-opens")
                    .size(ButtonSize::Lg)
                    .variant(ButtonVariant::Outline)
                    .child("More")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(opens.clone(), None, window, cx);
                    })),
            )
            .child(self.highlight_kept(one, cx))
            .children(one.trailer.clone().map(|link| {
                let trailer = Button::new("spotlight-trailer")
                    .variant(ButtonVariant::Ghost)
                    .color(ink())
                    .size(ButtonSize::Icon)
                    .label("Trailer")
                    .child(Icon::path("trailer.svg").size(px(20.0)))
                    .on_click(move |_, _, cx| cx.open_url(link.as_str()));
                hint("spotlight-trailer", "Trailer", trailer)
            }))
    }

    fn highlight_kept(&self, one: &Highlight, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let kept = self.standing(&one.title).in_library;
        let (says, icon) = if kept {
            ("Remove from library", "bookmark.svg")
        } else {
            ("Add to library", "bookmark-empty.svg")
        };
        let tone = cx.theme().tokens.primary.color(1.0);
        let icon = Icon::path(icon).size(px(20.0));
        let title = one.title.clone();
        let button = Button::new("spotlight-keeps")
            .variant(ButtonVariant::Ghost)
            .color(ink())
            .size(ButtonSize::Icon)
            .label(says)
            .child(if kept { icon.color(tone) } else { icon })
            .on_click(cx.listener(move |this, _, window, cx| {
                if kept {
                    this.change_later(What::LeaveLibrary, title.clone(), window, cx);
                } else {
                    this.add_to_library(title.clone(), window, cx);
                }
            }));
        hint("spotlight-keeps", says, button)
    }

    /// Core has it off for everyone. Here it's there until it's turned off.
    pub fn begin_spotlight(&self) {
        if !habits(&self.bridge).knows_spotlight {
            change_habits(&self.bridge, |habits| habits.knows_spotlight = true);
            self.bridge.show_spotlight(true);
        }
    }

    pub fn spotlight_settings(&self, cx: &mut Context<Self>) -> Block {
        let (shows, repeats) = self
            .bridge
            .read(|model| (model.has_spotlight(), model.repeats_spotlight()));
        let (sources, chosen) = self.bridge.spotlight_sources();
        let mut rows = vec![
            Setting::new(
                "Show it on Board",
                toggle(
                    "spotlight-shows",
                    "Show it on Board",
                    shows,
                    cx,
                    |this, on, _| {
                        this.bridge.show_spotlight(on);
                    },
                ),
            )
            .says("A few titles with large pictures, over the rows."),
        ];
        if shows {
            for place in 0..FROM.min(chosen.len() + 1) {
                rows.push(self.spotlight_source(place, &sources, &chosen, cx));
            }
            rows.push(
                Setting::new(
                    "Keep their rows too",
                    toggle(
                        "spotlight-repeats",
                        "Keep their rows too",
                        repeats,
                        cx,
                        |this, on, _| this.bridge.repeat_spotlight(on),
                    ),
                )
                .says("Without it, the catalogs that are in the spotlight have no row."),
            );
        }
        part("Spotlight", rows, cx)
    }

    /// One of the catalogs that it's from.
    fn spotlight_source(
        &self,
        place: usize,
        sources: &[Source],
        chosen: &[(usize, Option<Lacks>)],
        cx: &mut Context<Self>,
    ) -> Setting {
        let this = cx.weak_entity();
        let all = sources.to_vec();
        let lacks = chosen.get(place).and_then(|(_, lacks)| *lacks);
        let chosen: Vec<_> = chosen.iter().map(|(at, _)| *at).collect();
        let had = chosen.clone();
        let none = if place == 0 {
            "The first films and series"
        } else {
            "None"
        };
        let now = chosen.get(place).map(ToString::to_string);
        let others = |at: &usize| !chosen.contains(at) || chosen.get(place) == Some(at);
        let items = (0..sources.len()).filter(others).map(|at| {
            let source = &sources[at];
            SelectItem::new(
                at.to_string(),
                format!("{} ({})", source.name, source.addon),
            )
        });
        let list = Select::new(("spotlight-from", place))
            .value(Some(now.unwrap_or_default()))
            .item(SelectItem::new("", none))
            .items(items)
            .on_change(move |to: &SharedString, _, cx| {
                let mut now = had.clone();
                now.truncate(FROM);
                match to.parse::<usize>() {
                    Ok(to) if place < now.len() => now[place] = to,
                    Ok(to) => now.push(to),
                    Err(_) if place < now.len() => {
                        now.remove(place);
                    }
                    Err(_) => {}
                }
                let from: Vec<_> = now.iter().filter_map(|at| all.get(*at)).collect();
                let _ = this.update(cx, |this, cx| {
                    this.bridge.take_spotlight_from(&from);
                    cx.notify();
                });
            })
            .w(px(260.0));
        let setting = Setting::new(if place == 0 { "From" } else { "And from" }, list);
        match lacks {
            Some(Lacks::Answer) => setting.says("Its addon gave no answer, so it isn't in there."),
            Some(Lacks::Titles) => setting.says("It has no titles now, so it isn't in there."),
            Some(Lacks::Pictures) => {
                setting.says("No large pictures were found of its titles, so it isn't in there.")
            }
            None if chosen.is_empty() && self.board.spotlight.has_none() => {
                setting.says("They have no large pictures. Choose a catalog that has.")
            }
            None => setting,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_waits_for_the_next_picture_but_not_for_long() {
        let mut fade = Fade::new(0);
        let after = |ms| fade.asked + Duration::from_millis(ms);
        let (soon, begins, half, late) = (after(100), after(300), after(600), after(950));
        assert_eq!(fade.step(false, soon), 0.0);
        assert_eq!(fade.step(true, begins), 0.0);
        assert_eq!(fade.step(true, half), 0.5);
        assert_eq!(fade.step(true, late), 1.0);
        let mut fade = Fade {
            begun: None,
            ..fade
        };
        assert_eq!(fade.step(false, late), 0.0);
        assert!(fade.begun.is_some());
    }

    #[test]
    fn words_never_stand_over_each_other() {
        for step in 0..=20 {
            let (before, now) = words_at(step as f32 / 20.0);
            assert!(before == 0.0 || now == 0.0);
        }
        assert_eq!((words_at(0.0), words_at(1.0)), ((1.0, 0.0), (0.0, 1.0)));
    }

    #[test]
    fn turns_round_at_either_end() {
        let mut now = (0, false);
        let all: Vec<_> = (0..7)
            .map(|_| {
                now = next(now.0, 4, now.1);
                now.0
            })
            .collect();
        assert_eq!(all, [1, 2, 3, 2, 1, 0, 1]);
        assert_eq!(next(0, 1, false).0, 0);
    }
}
