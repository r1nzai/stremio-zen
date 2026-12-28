//! A row that scrolls sideways, drawing only what's in view.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Div, ElementId, FocusHandle, IntoElement, Pixels, ScrollHandle, SharedString,
    Window, div, point, prelude::*, px,
};
use zen::{Button, ButtonSize, ButtonVariant, Icon, IconName, ease, virtual_columns};

use crate::{
    buttons::hint,
    look::{OnPicture, ink},
};

const GLIDE: Duration = Duration::from_millis(420);
pub const GAP: f32 = 16.0;

/// Where a row is, kept from one frame to the next.
#[derive(Clone, Default)]
pub struct Shelf {
    scroll: ScrollHandle,
    glide: Rc<Cell<Option<Glide>>>,
    /// The arrow that was pressed, until the pointer leaves it. It stays there at the row's end, or
    /// the next press would be on the poster under it.
    pressed: Rc<Cell<Option<bool>>>,
    /// Of the items that are drawn, by their place.
    focus: Rc<RefCell<HashMap<usize, FocusHandle>>>,
    /// The one that had the focus as it was drawn last.
    had: Rc<Cell<Option<usize>>>,
}

#[derive(Clone, Copy)]
struct Glide {
    from: Pixels,
    to: Pixels,
    since: Instant,
}

impl Shelf {
    /// Whether there's less than two screenfuls to come, going by how it was drawn last.
    pub fn is_near_the_end(&self) -> bool {
        let wide = self.scroll.bounds().size.width;
        let (most, at) = (self.scroll.max_offset().x, self.scroll.offset().x);
        // One that all fits has nowhere to scroll to.
        let moved = at < px(0.0) || most <= px(0.0);
        wide > px(0.0) && moved && most + at < wide * 2.0
    }

    /// Takes note of which has the focus, if any.
    pub fn note(&self, window: &Window) {
        let all = self.focus.borrow();
        let mut all = all.iter();
        let has = all.find(|(_, focus)| focus.is_focused(window));
        self.had.set(has.map(|(at, _)| *at));
    }

    /// In place of the whole row while it's far from view: what has the focus there still hears
    /// the keys, for itself and for the window.
    pub fn away(&self, window: &Window) -> Option<Div> {
        let all = self.focus.borrow();
        let focused = all.values().find(|focus| focus.is_focused(window));
        focused.map(|focus| div().track_focus(focus))
    }

    fn handle(&self, at: usize, cx: &App) -> FocusHandle {
        let mut all = self.focus.borrow_mut();
        all.entry(at)
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// Gives the focus back to what had it when the page was left. Whether anything had.
    pub fn come_back(&self, window: &mut Window, cx: &mut App) -> bool {
        let all = self.focus.borrow();
        let had = self.had.get().and_then(|at| all.get(&at));
        if let Some(focus) = had {
            focus.focus(window, cx);
        }
        had.is_some()
    }

    /// A screenful further, `ahead` or back, ending on a whole item.
    fn page(&self, ahead: bool, item: Pixels, window: &mut Window) {
        self.pressed.set(Some(ahead));
        let now = self
            .glide
            .get()
            .map_or(self.scroll.offset().x, |glide| glide.to);
        let items = (self.scroll.bounds().size.width / item).floor().max(1.0);
        let to = now + item * if ahead { -items } else { items };
        let to = item * (to / item).round();
        self.glide.set(Some(Glide {
            from: self.scroll.offset().x,
            to: to.clamp(-self.scroll.max_offset().x, px(0.0)),
            since: Instant::now(),
        }));
        // Not `request_animation_frame`: outside of drawing GPUI doesn't know for whom, and
        // panics.
        window.refresh();
    }

    fn step(&self, window: &Window) {
        let Some(glide) = self.glide.get() else {
            return;
        };
        let t = (glide.since.elapsed().as_secs_f32() / GLIDE.as_secs_f32()).min(1.0);
        let x = glide.from + (glide.to - glide.from) * ease::out()(t);
        self.scroll.set_offset(point(x, self.scroll.offset().y));
        if t < 1.0 {
            window.request_animation_frame();
        } else {
            self.glide.set(None);
        }
    }

    /// `count` items `width` wide and `height` tall, `draw` making those in view with the focus
    /// each is to take, `margin` in from the left. Arrows show at its ends while the pointer is over it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        id: impl Into<SharedString>,
        count: usize,
        (width, height): (f32, f32),
        margin: f32,
        draw: impl FnMut(usize, FocusHandle, &mut Window, &mut App) -> AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        self.step(window);
        let id = id.into();
        let mut draw = draw;
        let item = px(width + GAP);
        let shown = virtual_columns(&self.scroll, count, item, window);
        self.focus
            .borrow_mut()
            .retain(|at, focus| shown.range.contains(at) || focus.is_focused(window));
        self.note(window);
        let far = self.had.get().filter(|at| !shown.range.contains(at));
        let away = far.and_then(|_| self.away(window));
        let items: Vec<_> = shown
            .range
            .clone()
            .map(|at| {
                div()
                    .flex_none()
                    .w(item)
                    .child(draw(at, self.handle(at, cx), window, cx))
                    .into_any_element()
            })
            .collect();
        let (offset, most) = (self.scroll.offset().x, self.scroll.max_offset().x);
        let group = SharedString::from(format!("{id}-row"));
        let arrow = |ahead: bool, leads: bool| {
            let shown = leads || self.pressed.get() == Some(ahead);
            shown.then(|| {
                let (shelf, group) = (self.clone(), group.clone());
                let pressed = self.pressed.clone();
                let says = if ahead { "Further" } else { "Back" };
                let button = Button::new(ElementId::from((id.clone(), usize::from(ahead))))
                    .variant(ButtonVariant::Ghost)
                    .color(ink())
                    .size(ButtonSize::Icon)
                    .label(says)
                    .focusable(false)
                    .disabled(!leads)
                    .child(
                        Icon::new(if ahead {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronLeft
                        })
                        .size(px(20.0)),
                    )
                    .on_click(move |_, window, _| shelf.page(ahead, item, window));
                let button = hint(format!("{group}-{says}"), says, button);
                let place = div()
                    .id(ElementId::from((id.clone(), 2 + usize::from(ahead))))
                    .absolute()
                    .top(px((height - 42.0) / 2.0))
                    // What's under it isn't pressed, nor pointed at. The wheel still moves the row.
                    .block_mouse_except_scroll()
                    .on_hover(move |over, window, _| {
                        if !over && pressed.get() == Some(ahead) {
                            pressed.set(None);
                            window.refresh();
                        }
                    })
                    .opacity(0.0)
                    .group_hover(group, |s| s.opacity(1.0))
                    // The row isn't pointed at then either.
                    .hover(|s| s.opacity(1.0))
                    .child(div().behind_buttons(cx).child(button));
                if ahead {
                    place.right(px(16.0))
                } else {
                    place.left(px(16.0))
                }
            })
        };
        let (back, ahead) = (
            arrow(false, offset < px(-1.0)),
            arrow(true, most > px(0.0) && offset > -most + px(1.0)),
        );
        let glide = self.glide.clone();
        div()
            .relative()
            .group(group)
            .child(
                div()
                    .id(id)
                    .flex()
                    // Room for a card to grow in when pointed at.
                    .py(px(8.0))
                    .my(px(-8.0))
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.scroll)
                    // The wheel wins over an arrow's glide.
                    .on_scroll(move |event, window, _| {
                        let went = event.delta.pixel_delta(px(1.0), window.viewport_size());
                        if went.x != px(0.0) {
                            glide.set(None);
                        }
                    })
                    .children(away)
                    .child(div().flex_none().w(px(margin) + shown.before))
                    .children(items)
                    .child(div().flex_none().w(px(margin - GAP) + shown.after)),
            )
            .children(back)
            .children(ahead)
    }
}
