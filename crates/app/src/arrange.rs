//! Which of the addons' rows are on Board, and in which order; and which catalogs are searched.

use bridge::{Arranged, Rows};
use gpui::{
    Context, FontWeight, IntoElement, ScrollHandle, SharedString, Window, div, prelude::*, px,
};
use zen::{ActiveTheme, SortableHandle, SortableList, TextSize, Toggle, ZenTextExt, use_sortable};

use crate::{
    place::{Block, listed, titled},
    root::Root,
};

const LINE: f32 = 56.0;

/// Which was taken out of `old`, and in whose place it is in `new`: what a drag of one row did.
fn moved<'a, T: PartialEq>(old: &'a [T], new: &[T]) -> Option<(&'a T, &'a T)> {
    let differs = |at: &usize| old.get(*at) != new.get(*at);
    let first = (0..old.len()).find(differs)?;
    let last = (0..old.len()).rfind(differs)?;
    Some(if new.get(last) == Some(&old[first]) {
        (&old[first], &old[last])
    } else {
        (&old[last], &old[first])
    })
}

impl Root {
    pub fn arrange_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Block> {
        let (can, board, search) = self.bridge.read(|model| {
            (
                model.can_arrange(),
                model.arranged(Rows::Board),
                model.arranged(Rows::Search),
            )
        });
        if !can {
            let muted = cx.theme().tokens.muted_foreground.color(1.0);
            let says = "Stremio keeps the order of the rows with your account, and only does so \
                        with Stremio premium.";
            let order = titled("The addons' own order");
            let order = order.child(div().text_color(muted).child(says));
            return vec![self.spotlight_settings(cx), Block::new(120.0, order)];
        }
        let spotlight = self.spotlight_settings(cx);
        let board = self.arranged("Board", "rows-board", board, window, cx);
        let search = self.arranged("Search", "rows-search", search, window, cx);
        vec![spotlight, board, search]
    }

    fn arranged(
        &self,
        name: &'static str,
        id: &'static str,
        rows: Vec<Arranged>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Block {
        let ids: Vec<SharedString> = rows.iter().map(|row| row.id().into()).collect();
        let this = cx.weak_entity();
        let (all, before) = (rows.clone(), ids.clone());
        let order = use_sortable(
            id,
            ids.clone(),
            move |now, _, cx| {
                let Some((from, to)) = moved(&before, now) else {
                    return;
                };
                let of = |id| before.iter().position(|own| own == id).map(|at| &all[at]);
                if let (Some(row), Some(other)) = (of(from), of(to)) {
                    let _ = this.update(cx, |this, cx| {
                        this.bridge.put_row(row, other);
                        cx.notify();
                    });
                }
            },
            window,
            cx,
        );
        let scroll = window.use_keyed_state(id, cx, |_, _| ScrollHandle::new());
        let scroll = scroll.read(cx).clone();
        let order = order.scroll_in(&scroll);
        let whole = rows.len() as f32 * LINE;
        let mut list = SortableList::new(&order);
        for (id, row) in ids.into_iter().zip(rows) {
            let handle = order.handle(id.clone(), row.name().to_owned());
            let line = self.row_line(handle, &id, row, cx);
            list = list.item(id, line);
        }
        listed(name, whole, &scroll, list, window)
    }

    fn row_line(
        &self,
        handle: SortableHandle,
        id: &SharedString,
        row: Arranged,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let this = cx.weak_entity();
        let (shows, name, from) = (!row.hidden, row.name().to_owned(), row.addon().to_owned());
        let switch = Toggle::new(SharedString::from(format!("show {id}")))
            .checked(shows)
            .label(format!("Show {name}"))
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.bridge.show_row(&row, on);
                    cx.notify();
                });
            });
        div()
            .h(px(LINE))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(handle)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(!shows, |words| words.opacity(0.5))
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                    .child(
                        div()
                            .truncate()
                            .text(TextSize::Sm)
                            .text_color(muted)
                            .child(from),
                    ),
            )
            .child(switch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_a_drag_moved_and_whose_place_it_took() {
        let old = ["a", "b", "c", "d"];
        assert_eq!(moved(&old, &["b", "c", "a", "d"]), Some((&"a", &"c")));
        assert_eq!(moved(&old, &["a", "d", "b", "c"]), Some((&"d", &"b")));
        assert_eq!(moved(&old, &["b", "a", "c", "d"]), Some((&"a", &"b")));
        assert_eq!(moved(&old, &old), None);
    }
}
