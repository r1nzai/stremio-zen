//! The settings for sound and subtitles, wherever they stand: in the player's panel, where the
//! picture shows them at once, and on the Settings page.

use bridge::Tastes;
use gpui::{AnyElement, Context, Div, IntoElement, SharedString, Window, div, prelude::*, px};
use subtitles::language;
use zen::{Segmented, SegmentedItem, Select, SelectItem, Slider, TextSize, Toggle, ZenTextExt};

pub const TEXTS: [(&str, &str); 4] = [
    ("White", "#FFFFFFFF"),
    ("Grey", "#D9D9D9FF"),
    ("Yellow", "#FFE066FF"),
    ("Green", "#9BE88FFF"),
];
pub const EDGES: [(&str, &str); 4] = [
    ("Black", "#000000"),
    ("Grey", "#595959"),
    ("White", "#FFFFFF"),
    ("Blue", "#1B2F8A"),
];
pub const BEHIND: [(&str, &str); 3] = [
    ("None", "#00000000"),
    ("Shade", "#00000099"),
    ("Black", "#000000FF"),
];

/// One thing to set: its name, what more there's to say of it, and what sets it.
pub struct Setting {
    pub name: SharedString,
    pub says: Option<SharedString>,
    pub control: AnyElement,
}

impl Setting {
    pub fn new(name: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            name: name.into(),
            says: None,
            control: control.into_any_element(),
        }
    }

    pub fn says(mut self, says: impl Into<SharedString>) -> Self {
        self.says = Some(says.into());
        self
    }
}

/// Whoever shows them.
pub trait HasTastes: Sized + 'static {
    fn tastes(&self) -> &Tastes;

    fn taste(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Tastes));

    /// A list to choose from, in case something has to know that it's open.
    fn list(&self, list: Select, _: &mut Context<Self>) -> Div {
        div().child(list)
    }

    /// Something was chosen from it.
    fn chosen(&mut self, _: &mut Window, _: &mut Context<Self>) {}
}

/// How all subtitles look.
pub fn look<T: HasTastes>(this: &T, cx: &mut Context<T>) -> Vec<Setting> {
    let tastes = this.tastes();
    vec![
        slide(
            "size",
            "Size",
            tastes.size,
            (50.0, 250.0),
            |t, to| t.size = to,
            cx,
        ),
        slide(
            "height",
            "Height",
            tastes.up,
            (0.0, 90.0),
            |t, to| t.up = to,
            cx,
        ),
        one_of(
            "colour",
            "Colour",
            &TEXTS,
            &tastes.text,
            |t, to| t.text = to,
            cx,
        ),
        one_of(
            "outline",
            "Outline",
            &EDGES,
            &tastes.outline,
            |t, to| t.outline = to,
            cx,
        ),
        one_of(
            "behind",
            "Background",
            &BEHIND,
            &tastes.behind,
            |t, to| t.behind = to,
            cx,
        ),
        switch("bold", "Bold", tastes.bold, |t, on| t.bold = on, cx),
        switch(
            "over-theirs",
            "Apply to styled subtitles too",
            tastes.over_theirs,
            |t, on| t.over_theirs = on,
            cx,
        ),
    ]
}

/// The languages to choose by themselves, in every film.
pub fn languages<T: HasTastes>(this: &T, subtitles: bool, cx: &mut Context<T>) -> Vec<Setting> {
    let tastes = this.tastes();
    let mut settings = vec![];
    if subtitles {
        settings.push(switch(
            "show-subtitles",
            "Turn on automatically",
            tastes.show_subtitles,
            |t, on| t.show_subtitles = on,
            cx,
        ));
    }
    settings.push(language(this, subtitles, 0, cx));
    settings.push(language(this, subtitles, 1, cx));
    if subtitles {
        let tastes = this.tastes();
        settings.push(switch(
            "only-wanted",
            "List only these two",
            tastes.only_wanted,
            |t, on| t.only_wanted = on,
            cx,
        ));
    }
    settings
}

fn language<T: HasTastes>(this: &T, subtitles: bool, place: usize, cx: &mut Context<T>) -> Setting {
    let tastes = this.tastes();
    let now = if subtitles {
        &tastes.subtitles
    } else {
        &tastes.audio
    };
    let value = now[place]
        .as_deref()
        .map(language::code)
        .unwrap_or_default();
    let (id, name, none) = match (subtitles, place) {
        (true, 0) => ("subtitles-first", "First choice", "None"),
        (true, _) => ("subtitles-second", "Second choice", "None"),
        (false, 0) => ("sound-first", "First choice", "The film's own"),
        _ => ("sound-second", "Second choice", "None"),
    };
    let entity = cx.weak_entity();
    let names = language::all();
    let list = Select::new(id)
        .value(Some(value))
        .item(SelectItem::new("", none))
        .items(
            names
                .into_iter()
                .map(|(code, name)| SelectItem::new(code, name)),
        )
        .on_change(move |to: &SharedString, window, cx| {
            let to = (!to.is_empty()).then(|| to.to_string());
            let _ = entity.update(cx, |this, cx| {
                this.chosen(window, cx);
                this.taste(cx, |tastes| {
                    let all = if subtitles {
                        &mut tastes.subtitles
                    } else {
                        &mut tastes.audio
                    };
                    all[place] = to;
                });
            });
        })
        .w(px(190.0));
    Setting::new(name, this.list(list, cx))
}

fn slide<T: HasTastes>(
    id: &'static str,
    name: &'static str,
    value: u8,
    range: (f64, f64),
    set: fn(&mut Tastes, u8),
    cx: &mut Context<T>,
) -> Setting {
    let this = cx.weak_entity();
    let slider = Slider::new(id)
        .label(name)
        .range(range.0, range.1)
        .step(1.0)
        .value(f64::from(value))
        .on_change(move |to, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.taste(cx, |tastes| set(tastes, to as u8));
            });
        });
    let says = div()
        .w(px(40.0))
        .text_right()
        .text(TextSize::Sm)
        .tabular_nums()
        .child(format!("{value}%"));
    let control = div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(div().w(px(160.0)).child(slider))
        .child(says);
    Setting::new(name, control)
}

fn one_of<T: HasTastes>(
    id: &'static str,
    name: &'static str,
    all: &[(&'static str, &'static str)],
    now: &str,
    set: fn(&mut Tastes, String),
    cx: &mut Context<T>,
) -> Setting {
    let this = cx.weak_entity();
    let mut colours = all.iter();
    let now = colours.find(|(_, colour)| colour.eq_ignore_ascii_case(now));
    let items = all
        .iter()
        .map(|(name, colour)| SegmentedItem::new(*colour).child(*name));
    let control = Segmented::new(id, items.collect::<Vec<_>>())
        .aria_label(name)
        .value(now.map(|(_, colour)| *colour))
        .on_change(move |to, _, cx| {
            let to = to.to_string();
            let _ = this.update(cx, |this, cx| this.taste(cx, |tastes| set(tastes, to)));
        });
    Setting::new(name, control)
}

fn switch<T: HasTastes>(
    id: &'static str,
    name: &'static str,
    on: bool,
    set: fn(&mut Tastes, bool),
    cx: &mut Context<T>,
) -> Setting {
    let this = cx.weak_entity();
    let control = Toggle::new(id)
        .checked(on)
        .label(name)
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| this.taste(cx, |tastes| set(tastes, on)));
        });
    Setting::new(name, control)
}

/// Something of `V` that's on or off.
pub fn toggle<V: 'static>(
    id: &'static str,
    name: &'static str,
    on: bool,
    cx: &Context<V>,
    set: fn(&mut V, bool, &mut Context<V>),
) -> Toggle {
    let this = cx.weak_entity();
    Toggle::new(id)
        .checked(on)
        .label(name)
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                set(this, on, cx);
                cx.notify();
            });
        })
}
