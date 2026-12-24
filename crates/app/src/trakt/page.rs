//! Trakt's part of Settings, and the dialog that rates.

use bridge::Title;
use gpui::{
    AnyElement, ClipboardItem, Context, FontWeight, IntoElement, SharedString, Window, div,
    prelude::*, px,
};
use trakt::REDIRECT;
use zen::{
    ActiveTheme, Alert, Button, ButtonVariant, Card, Dialog, DialogFooter, Input, Segmented,
    SegmentedItem, Spinner, TextSize, Toast, Tone, ZenTextExt,
};

use super::{Own, State};
use crate::{
    root::Root,
    settings::{part, toggle},
    tastes::Setting,
};

/// Where the user makes the app that Trakt asks for.
const APPS: &str = "https://developer.trakt.tv/apps";
/// Trakt wants this to be said.
const APART: &str = "Stremio Zen uses Trakt but is not endorsed or certified by Trakt.";

impl Root {
    pub fn trakt_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut parts = match &self.trakt.state {
            State::On(teller) => self.trakt_connected(teller.waiting(), cx),
            _ => vec![self.trakt_setup(cx)],
        };
        parts.push(
            div()
                .text(TextSize::Xs)
                .text_color(cx.theme().tokens.muted_foreground.color(1.0))
                .child(APART)
                .into_any_element(),
        );
        parts
    }

    fn trakt_connected(&self, waiting: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let own = &self.trakt.own;
        let leaves = Button::new("leave-trakt")
            .variant(ButtonVariant::Outline)
            .child("Disconnect")
            .on_click(cx.listener(|this, _, _, cx| this.leave_trakt(cx)));
        let says: SharedString = match waiting {
            0 => "What you watch here goes to Trakt.".into(),
            1 => "One thing you watched waits until Trakt can be reached.".into(),
            n => format!("{n} things you watched wait until Trakt can be reached.").into(),
        };
        let account = vec![Setting::new(format!("Connected as {}", own.name), leaves).says(says)];
        fn set(this: &mut Root, cx: &mut Context<Root>, change: impl FnOnce(&mut Own)) {
            change(&mut this.trakt.own);
            this.keep_trakt(cx);
        }
        let shows = vec![
            Setting::new(
                "Go on where Trakt has you",
                toggle(
                    "trakt-resumes",
                    "Go on where Trakt has you",
                    own.resumes,
                    cx,
                    |this, on, cx| set(this, cx, |own| own.resumes = on),
                ),
            )
            .says("What you watched in other apps, in Continue watching and on a title's page."),
            Setting::new(
                "Watchlist",
                toggle(
                    "trakt-watchlist",
                    "Watchlist",
                    own.watchlist,
                    cx,
                    |this, on, cx| set(this, cx, |own| own.watchlist = on),
                ),
            )
            .says("As a row on Board."),
            Setting::new(
                "Recommended",
                toggle(
                    "trakt-picks",
                    "Recommended",
                    own.picks,
                    cx,
                    |this, on, cx| set(this, cx, |own| own.picks = on),
                ),
            )
            .says("Films and series that Trakt thinks you'd like, as rows on Board."),
        ];
        vec![part("Trakt", account, cx), part("Shown here", shows, cx)]
    }

    fn trakt_setup(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let asking = matches!(self.trakt.state, State::Asking(_));
        let lost = matches!(self.trakt.state, State::Lost);
        let step = |n: u32, says: &'static str, does: Option<AnyElement>| {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(16.0))
                        .flex_none()
                        .tabular_nums()
                        .text_color(muted)
                        .child(format!("{n}")),
                )
                .child(div().flex_1().min_w_0().child(says))
                .children(does)
        };
        let opens = Button::new("trakts-page")
            .variant(ButtonVariant::Outline)
            .child("Open Trakt's page")
            .on_click(|_, _, cx| cx.open_url(APPS));
        let copies = Button::new("copy-redirect")
            .variant(ButtonVariant::Outline)
            .child("Copy")
            .on_click(|_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(REDIRECT.into()));
                Toast::new("Copied").show(window, cx);
            });
        let last = if asking {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(Spinner::new().size(px(16.0)))
                .child(div().flex_1().child("Say yes in your browser"))
                .child(
                    Button::new("stop-asking")
                        .variant(ButtonVariant::Ghost)
                        .child("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.stop_asking_trakt(cx))),
                )
        } else {
            let input = Input::new("trakt-app")
                .placeholder("Client ID")
                .aria_label("Client ID")
                .default_value(self.trakt.typed.clone())
                .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                    this.trakt.typed = text.to_string();
                    this.trakt.wrong = None;
                    cx.notify();
                }))
                .on_submit(cx.listener(|this, _: &SharedString, window, cx| {
                    this.connect_trakt(window, cx);
                }));
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(div().flex_1().min_w_0().child(input))
                .child(
                    Button::new("connect-trakt")
                        .disabled(self.trakt.typed.trim().is_empty())
                        .child("Connect")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.connect_trakt(window, cx);
                        })),
                )
        };
        let wrong = self.trakt.wrong.clone().or_else(|| {
            lost.then(|| "Trakt doesn't know this PC any more. Connect it again.".to_owned())
        });
        Card::new()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .child(div().font_weight(FontWeight::MEDIUM).child("Connect Trakt"))
                    .child(div().text(TextSize::Sm).text_color(muted).child(
                        "What you watch here goes there, and you go on here where you were in \
                         other apps. Trakt wants you to make an app of your own first. It's free, \
                         and once is enough.",
                    )),
            )
            .children(wrong.map(|why| {
                Alert::new()
                    .tone(Tone::Negative)
                    .title("Trakt isn't connected")
                    .child(why)
            }))
            .child(step(
                1,
                "Make an app there. It asks for your GitHub account once.",
                Some(opens.into_any_element()),
            ))
            .child(step(
                2,
                "Call it what you like, and give it this redirect address.",
                None,
            ))
            .child(
                div()
                    .pl(px(28.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new("redirect")
                                .aria_label("Redirect address")
                                .value(REDIRECT)
                                .read_only(true),
                        ),
                    )
                    .child(copies),
            )
            .child(step(
                3,
                "Paste its client ID here, and say yes in the browser.",
                None,
            ))
            .child(div().pl(px(28.0)).child(last))
            .into_any_element()
    }

    pub fn ask_for_rating(&mut self, title: Title, cx: &mut Context<Self>) {
        self.trakt.rating = Some(title);
        self.trakt.rates = true;
        cx.notify();
    }

    fn stop_rating(&mut self, cx: &mut Context<Self>) {
        self.trakt.rates = false;
        cx.notify();
    }

    /// The dialog that rates. Over every page: it can come after a film.
    pub fn rating_dialog(&self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.trakt.rating.clone();
        let name = title.as_ref().map_or("", |title| &title.name);
        let now = title.as_ref().and_then(|title| self.trakt.rating(title));
        let this = cx.weak_entity();
        let dialog = Dialog::new("rate", self.trakt.rates, format!("Rate {name}"))
            .description("From 1 to 10. It goes to Trakt.")
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.trakt.rates = open;
                    cx.notify();
                });
            });
        let Some(title) = title else {
            return dialog;
        };
        let (this, of) = (cx.weak_entity(), title.clone());
        let numbers = Segmented::new(
            "rating",
            (1..=10).map(|n| SegmentedItem::new(n.to_string()).child(n.to_string())),
        )
        .aria_label("Rating")
        .fill(true)
        .value(now.map(|now| now.to_string()))
        .on_change(move |to: &SharedString, window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.rate(&of, to.parse().ok(), window, cx);
                this.stop_rating(cx);
            });
        });
        let removes = now.map(|_| {
            DialogFooter::new().child(
                Button::new("no-rating")
                    .variant(ButtonVariant::Ghost)
                    .child("Remove rating")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.rate(&title, None, window, cx);
                        this.stop_rating(cx);
                    })),
            )
        });
        dialog.child(numbers).children(removes)
    }
}
