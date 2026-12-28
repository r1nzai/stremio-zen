//! Which of the addons' rows are on Board, and in which order; and which catalogs are searched.

use bridge::{Arranged, FROM, Lacks, Rows, Source};
use gpui::{
    Context, FontWeight, IntoElement, ScrollHandle, SharedString, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Select, SelectItem, SortableHandle, SortableList, TextSize, Toggle, ZenTextExt,
    use_sortable,
};

use crate::{
    place::{Block, listed, part, titled},
    settings::SettingsPage,
    tastes::{Setting, toggle},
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

impl SettingsPage {
    pub fn arrange_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Block> {
        let (can, board, search) = self.shared.bridge.read(|model| {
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
                        this.shared.bridge.put_row(row, other);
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
                    this.shared.bridge.show_row(&row, on);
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

    pub fn spotlight_settings(&self, cx: &mut Context<Self>) -> Block {
        let (shows, repeats) = self
            .shared
            .bridge
            .read(|model| (model.has_spotlight(), model.repeats_spotlight()));
        let (sources, chosen) = self.shared.bridge.spotlight_sources();
        let mut rows = vec![
            Setting::new(
                "Show it on Board",
                toggle(
                    "spotlight-shows",
                    "Show it on Board",
                    shows,
                    cx,
                    |this, on, _| {
                        this.shared.bridge.show_spotlight(on);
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
                        |this, on, _| this.shared.bridge.repeat_spotlight(on),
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
                    this.shared.bridge.take_spotlight_from(&from);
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
            None if chosen.is_empty() && self.of_board.no_pictures => {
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
    fn says_what_a_drag_moved_and_whose_place_it_took() {
        let old = ["a", "b", "c", "d"];
        assert_eq!(moved(&old, &["b", "c", "a", "d"]), Some((&"a", &"c")));
        assert_eq!(moved(&old, &["a", "d", "b", "c"]), Some((&"d", &"b")));
        assert_eq!(moved(&old, &["b", "a", "c", "d"]), Some((&"a", &"b")));
        assert_eq!(moved(&old, &old), None);
    }
}
