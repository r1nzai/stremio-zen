//! The people of a title and what else is said of it, on its page and beside the player.

use bridge::{Cast, Details, Lead, Named, Person, Teller};
use gpui::{
    AnyElement, App, Context, Entity, Hsla, IntoElement, SharedString, Window, div, prelude::*, px,
};
use url::Url;
use zen::{
    ActiveTheme, Avatar, Button, ButtonTone, ButtonVariant, PressableExt, TextSize, ZenTextExt,
};

use crate::{
    art::{Art, Look},
    card::look,
    look::round,
    waits,
};

/// How high a face is.
pub const FACE: f32 = 40.0;

/// Whoever shows them, and goes where a name leads.
pub trait Follows: Sized + 'static {
    fn art(&self) -> &Entity<Art>;
    fn follow(&mut self, lead: &Lead, window: &mut Window, cx: &mut Context<Self>);

    /// What's less important is written in this: a role, what a part is called.
    fn quiet(cx: &App) -> Hsla {
        cx.theme().tokens.muted_foreground.color(1.0)
    }
}

/// A name that leads somewhere.
fn name<V: Follows>(id: SharedString, name: &str, lead: Lead, cx: &mut Context<V>) -> Button {
    Button::new(id)
        .variant(ButtonVariant::Link)
        .tone(ButtonTone::Inherit)
        .child(name.to_owned())
        .on_click(cx.listener(move |this, _, window, cx| this.follow(&lead, window, cx)))
}

pub fn person<V: Follows>(id: String, person: &Person, cx: &mut Context<V>) -> AnyElement {
    let lead = Lead::Search(person.name.clone());
    name(id.into(), &person.name, lead, cx).into_any_element()
}

/// One that's only told, or one that leads somewhere.
pub fn named<V: Follows>(id: String, named: &Named, cx: &mut Context<V>) -> AnyElement {
    match named.to.clone() {
        Some(lead) => name(id.into(), &named.name, lead, cx).into_any_element(),
        None => div().child(named.name.clone()).into_any_element(),
    }
}

/// Somebody's photo, or their initial where there's none.
pub fn face<V: 'static>(
    art: &Entity<Art>,
    name: &str,
    photo: Option<&Url>,
    size: f32,
    window: &Window,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let area = gpui::size(px(size), px(size));
    let photo = photo
        .map(|link| look(art, link, area, window, cx))
        .filter(|look| !matches!(look, Look::Missing))
        .map(|look| waits::picture("face", look, area, px(size / 2.0), cx));
    // Not the initial for a moment and then the photo.
    let initial = photo.is_none().then(|| {
        Avatar::new(name.to_owned())
            .size(px(size))
            // As Zen has them to each other.
            .text_size(px(size * 14.0 / 36.0))
    });
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .children(initial)
        .children(photo)
}

/// Somebody with a face, and who they play.
pub fn member<V: Follows>(
    this: &V,
    id: (&'static str, usize),
    who: &Person,
    window: &Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let (t, quiet) = (cx.theme().tokens, V::quiet(cx));
    let lead = Lead::Search(who.name.clone());
    div()
        .id(id)
        .pressable(who.name.clone(), cx)
        .flex()
        .items_center()
        .gap(px(10.0))
        .h(px(FACE))
        .min_w_0()
        .max_w_full()
        .rounded(round(cx))
        .group("member")
        .child(face(
            this.art(),
            &who.name,
            who.photo.as_ref(),
            FACE,
            window,
            cx,
        ))
        .child(
            div()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text(TextSize::Sm)
                        .line_height(px(20.0))
                        .text_color(t.foreground.color(0.9))
                        .group_hover("member", |s| s.text_color(t.foreground.color(1.0)))
                        .child(who.name.clone()),
                )
                .children(who.role.clone().map(|role| {
                    div()
                        .truncate()
                        .text(TextSize::Xs)
                        .line_height(px(16.0))
                        .text_color(quiet)
                        .child(role)
                })),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.follow(&lead, window, cx)))
        .into_any_element()
}

/// What's known of it and who is in it, all of it.
pub fn all_of_it<V: Follows>(
    this: &V,
    details: &Details,
    columns: u16,
    window: &Window,
    cx: &mut Context<V>,
) -> AnyElement {
    let t = cx.theme().tokens;
    let muted = V::quiet(cx);
    let part = |what: String, said: AnyElement| {
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(div().text(TextSize::Xs).text_color(muted).child(what))
            .child(said)
    };
    let line = || {
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(12.0))
            .gap_y(px(6.0))
            .text(TextSize::Sm)
    };
    let mut parts = vec![];
    let credits = &details.credits;
    for (trade, people) in [
        ("Directed by", &credits.directors),
        ("Written by", &credits.writers),
    ] {
        if !people.is_empty() {
            let names: Vec<_> = people
                .iter()
                .enumerate()
                .map(|(at, who)| person(format!("all {trade} {at}"), who, cx))
                .collect();
            parts.push(part(
                trade.into(),
                line().children(names).into_any_element(),
            ));
        }
    }
    let known = |who: &Person| who.photo.is_some() || who.role.is_some();
    if credits.cast.iter().any(known) {
        let cast: Vec<_> = credits
            .cast
            .iter()
            .enumerate()
            .map(|(at, who)| member(this, ("member", at), who, window, cx))
            .collect();
        let grid = div()
            .grid()
            .grid_cols(columns)
            .gap_x(px(16.0))
            .gap_y(px(12.0));
        parts.push(part("Cast".into(), grid.children(cast).into_any_element()));
    } else if !credits.cast.is_empty() {
        let names: Vec<_> = credits
            .cast
            .iter()
            .enumerate()
            .map(|(at, who)| person(format!("member {at}"), who, cx))
            .collect();
        parts.push(part(
            "Cast".into(),
            line().children(names).into_any_element(),
        ));
    }
    for (category, all) in &details.others {
        let names: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(at, one)| named(format!("{category} {at}"), one, cx))
            .collect();
        let names = line().children(names).into_any_element();
        parts.push(part(category.clone(), names));
    }
    if !details.tellers.is_empty() {
        let tellers = details.tellers.iter().map(told_by);
        let tellers = div().text(TextSize::Sm).children(tellers);
        parts.push(part("Told by".into(), tellers.into_any_element()));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .children(details.title.about.clone().map(|about| {
            div()
                .text(TextSize::Sm)
                .line_height(px(22.0))
                .text_color(t.foreground.color(0.82))
                .child(about)
        }))
        .children(parts)
        .into_any_element()
}

/// Whose word it is, and whether a cast came with it.
fn told_by(teller: &Teller) -> impl IntoElement + use<> {
    let cast = match &teller.cast {
        Cast::Waiting => "still asked",
        Cast::Sent => "with a cast",
        Cast::None => "without a cast",
        Cast::Failed(why) => why,
    };
    div().child(format!("{}: {cast}", teller.addon))
}
