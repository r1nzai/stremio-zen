//! What it is that plays, beside it: what it's about, who made it and who is in it.

use bridge::Lead;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, Hsla, IntoElement, Window, div, prelude::*, px,
};
use zen::{TextSize, ZenTextExt};

use super::{Happened, Watch, side::Side};
use crate::{
    art::Art,
    look::quiet,
    people::{Follows, all_of_it},
};

impl Follows for Watch {
    fn art(&self) -> &Entity<Art> {
        &self.art
    }

    /// The pages show where it leads, with this in its corner.
    fn follow(&mut self, lead: &Lead, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        cx.emit(Happened::Leads(lead.clone()));
    }

    fn quiet(_: &App) -> Hsla {
        quiet()
    }
}

impl Watch {
    pub(super) fn toggle_about(&mut self, cx: &mut Context<Self>) {
        if self.series.is_some() {
            self.toggle_side(Side::About, cx);
        }
    }

    /// The panel's head and the rest of it.
    pub(super) fn about_panel(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, AnyElement)> {
        let details = self.series.as_ref()?;
        let muted = quiet();
        let head = div()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.asked.title.name.clone());
        let playing = &self.asked.keep.video;
        let episode = details.episodes.iter().find(|at| &at.id == playing);
        let episode = episode.map(|at| {
            div()
                .pb(px(20.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(match at.number {
                            0 => at.name.clone(),
                            number => format!("S{} E{number} · {}", at.season, at.name),
                        }),
                )
                .children(
                    at.about
                        .clone()
                        .map(|about| div().text(TextSize::Sm).text_color(muted).child(about)),
                )
        });
        let body = div()
            .px(px(8.0))
            .pb(px(8.0))
            .children(episode)
            .child(all_of_it(self, details, 1, window, cx))
            .into_any_element();
        Some((head.into_any_element(), self.scrolls(vec![body])))
    }
}
