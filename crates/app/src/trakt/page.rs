//! Trakt's part of Settings, and the dialog that rates.

use bridge::{Title, TraktLink};
use gpui::{
    AnyElement, ClipboardItem, ClipboardKind, Context, IntoElement, SharedString, Window, div,
    prelude::*, px,
};
use trakt::REDIRECT;
use zen::{
    ActiveTheme, Alert, Badge, BadgeVariant, Button, ButtonTone, ButtonVariant, CardHeader,
    CardTitle, ConfirmDialog, Dialog, DialogFooter, Icon, IconName, Input, Segmented,
    SegmentedItem, Spinner, TextSize, Toast, Tone, ZenTextExt,
};

use super::{Own, State};
use crate::{
    place::{Block, Sheet, columns, part, titled},
    root::{Page, Root},
    settings::toggle,
    tastes::Setting,
};

/// Where the user makes the app that Trakt asks for.
const APPS: &str = "https://developer.trakt.tv/apps";
/// Trakt wants this to be said.
const APART: &str = "Stremio Zen uses Trakt but is not endorsed or certified by Trakt.";

/// What only an app of the user's own can do: Stremio's link takes what's watched, and gives lists.
const MORE: [&str; 4] = [
    "Continue watching picks up where you were in other apps, with the next episodes",
    "Rate films and series, and add them to your watchlist",
    "What you mark as watched by hand goes to Trakt too",
    "What you watched offline is sent later",
];

impl Root {
    /// How it stands with Trakt, for a badge, and in a line.
    pub fn trakt_in_short(&self) -> (Tone, &'static str, SharedString) {
        let own = &self.trakt.own.name;
        match (&self.trakt.state, self.trakt.link) {
            (State::On(_), _) => (Tone::Positive, "Connected", format!("As {own}").into()),
            (_, TraktLink::On) => (
                Tone::Positive,
                "Connected",
                "Through your Stremio account".into(),
            ),
            (_, TraktLink::Expired) => (
                Tone::Negative,
                "Expired",
                "What you watch doesn't reach it now".into(),
            ),
            _ => (
                Tone::Default,
                "Not connected",
                "Keeps your watch history".into(),
            ),
        }
    }

    pub fn trakt_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let blocks = match &self.trakt.state {
            State::On(teller) => self.trakt_connected(teller.waiting(), cx),
            _ => vec![
                self.trakt_through_stremio(cx),
                self.trakts_rows(cx),
                self.trakt_of_their_own(cx),
            ],
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(columns(blocks, window))
            .child(div().text(TextSize::Xs).text_color(muted).child(APART))
            .child(self.trakt_setup(cx))
            .child(self.trakts_farewell(cx));
        Sheet::new(body)
    }

    /// The link in the Stremio account: there already for whoever made it in the official app.
    fn trakt_through_stremio(&self, cx: &mut Context<Self>) -> Block {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let link = self.trakt.link;
        let says = match link {
            TraktLink::On => {
                "Your Stremio account is linked to Trakt, so what you watch here goes there, as \
                 it does in the official app. There's nothing to set up."
            }
            TraktLink::Expired => {
                "Your Stremio account was linked to Trakt, but that link has expired. What you \
                 watch doesn't reach Trakt until you connect it again."
            }
            TraktLink::None => {
                "Connect Trakt to your Stremio account once, in your browser. What you watch then \
                 goes to Trakt, here and in the official app."
            }
            TraktLink::SignedOut => {
                "Sign in to Stremio first. If your account is linked to Trakt, it works here at \
                 once."
            }
        };
        let opens = |says: &'static str, cx: &mut Context<Self>| {
            Button::new("link-trakt")
                .child(says)
                .on_click(cx.listener(|this, _, _, cx| {
                    let page = this.bridge.read(|model| model.trakts_page());
                    if let Some(page) = page {
                        this.trakt.linking = true;
                        cx.open_url(page.as_str());
                    }
                }))
        };
        let does = match link {
            TraktLink::On => Button::new("unlink-trakt")
                .variant(ButtonVariant::Outline)
                .child("Disconnect")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.trakt.unlinks = true;
                    cx.notify();
                })),
            TraktLink::Expired => opens("Connect again", cx),
            TraktLink::None => opens("Connect", cx),
            TraktLink::SignedOut => {
                Button::new("sign-in-first")
                    .child("Sign in")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.go(Page::Account, window, cx);
                    }))
            }
        };
        let badge = match link {
            TraktLink::On => Badge::new().tone(Tone::Positive).child("Connected"),
            TraktLink::Expired => Badge::new().tone(Tone::Negative).child("Expired"),
            _ => Badge::new()
                .variant(BadgeVariant::Outline)
                .child("Not connected"),
        };
        let card = zen::Card::new()
            .child(
                CardHeader::new()
                    .mb(px(8.0))
                    .child(CardTitle::new().child("Through your Stremio account"))
                    .child(badge),
            )
            .child(div().text(TextSize::Sm).text_color(muted).child(says))
            .child(div().pt(px(16.0)).flex().child(does));
        Block::new(200.0, card)
    }

    /// The lists that Stremio's own addon has from Trakt.
    fn trakts_rows(&self, cx: &mut Context<Self>) -> Block {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let there = self.trakt.lists_there;
        let linked = self.trakt.link == TraktLink::On;
        let says = if there {
            "Your history, watchlist and recommendations from Trakt are rows on Board, through \
             Stremio's own Trakt addon."
        } else {
            "Stremio's own Trakt addon brings your history, watchlist and recommendations as rows \
             on Board."
        };
        let does = if there {
            Button::new("to-trakts-addon")
                .variant(ButtonVariant::Outline)
                .child("Open Board")
                .on_click(cx.listener(|this, _, window, cx| this.go(Page::Board, window, cx)))
        } else {
            Button::new("add-trakts-lists")
                .variant(ButtonVariant::Outline)
                .disabled(!linked)
                .child("Add the rows")
                .on_click(cx.listener(|this, _, _, _| this.bridge.add_trakts_lists()))
        };
        let card = titled("Rows on Board")
            .child(div().text(TextSize::Sm).text_color(muted).child(says))
            .child(div().pt(px(16.0)).flex().child(does));
        Block::new(180.0, card)
    }

    /// What there is beyond the link, for whoever wants it.
    fn trakt_of_their_own(&self, cx: &mut Context<Self>) -> Block {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let lost = matches!(self.trakt.state, State::Lost);
        let more = MORE.map(|says| {
            div()
                .py(px(5.0))
                .flex()
                .gap(px(10.0))
                .text(TextSize::Sm)
                .child(
                    Icon::new(IconName::CheckMicro)
                        .size(px(16.0))
                        .color(t.primary.color(1.0)),
                )
                .child(div().flex_1().min_w_0().child(says))
        });
        let says = if self.trakt.link == TraktLink::On {
            "Only if you want more than the link gives. It takes a free app that you make \
             at Trakt, once:"
        } else {
            "Works without the link in your Stremio account, and does more. It takes a free app \
             that you make at Trakt, once:"
        };
        let opens = Button::new("set-trakt-up")
            .variant(ButtonVariant::Outline)
            .child(if lost { "Connect again" } else { "Set up" })
            .on_click(cx.listener(|this, _, _, cx| {
                this.trakt.sets_up = true;
                cx.notify();
            }));
        let card = zen::Card::new()
            .child(
                CardHeader::new()
                    .mb(px(8.0))
                    .child(CardTitle::new().child("With your own Trakt app"))
                    .child(
                        Badge::new()
                            .variant(BadgeVariant::Outline)
                            .child("Optional"),
                    ),
            )
            .children(lost.then(|| {
                div().pb(px(12.0)).child(
                    Alert::new()
                        .tone(Tone::Negative)
                        .title("Your own Trakt app isn't connected any more")
                        .child("Trakt doesn't know this PC any more."),
                )
            }))
            .child(
                div()
                    .pb(px(8.0))
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child(says),
            )
            .children(more)
            .child(div().pt(px(16.0)).flex().child(opens));
        Block::new(300.0, card)
    }

    fn trakts_farewell(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (this, that) = (cx.weak_entity(), cx.weak_entity());
        let says = "It ends the link in your Stremio account, so in the official app and on your \
                    other devices too. Your history at Trakt stays.";
        ConfirmDialog::new(
            "unlink",
            self.trakt.unlinks,
            "Disconnect Trakt?",
            "Disconnect",
        )
        .description(says)
        .tone(ButtonTone::Negative)
        .on_open_change(move |open, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.trakt.unlinks = open;
                cx.notify();
            });
        })
        .on_confirm(move |_, cx| {
            let _ = that.update(cx, |this, _| this.bridge.unlink_trakt());
        })
    }

    fn trakt_connected(&self, waiting: usize, cx: &mut Context<Self>) -> Vec<Block> {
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
        let mut account =
            vec![Setting::new(format!("Connected as {}", own.name), leaves).says(says)];
        if self.trakt.link == TraktLink::On {
            let unused = Badge::new()
                .variant(BadgeVariant::Outline)
                .child("Not used");
            account.push(
                Setting::new("The link in your Stremio account", unused)
                    .says("Your own app does its work, so nothing is counted twice."),
            );
        }
        fn set(this: &mut Root, cx: &mut Context<Root>, change: impl FnOnce(&mut Own)) {
            change(&mut this.trakt.own);
            this.keep_trakt(cx);
        }
        let shows = vec![
            Setting::new(
                "Continue from other apps",
                toggle(
                    "trakt-resumes",
                    "Continue from other apps",
                    own.resumes,
                    cx,
                    |this, on, cx| set(this, cx, |own| own.resumes = on),
                ),
            )
            .says("In Continue watching, and on a title's page."),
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
                "Recommendations",
                toggle(
                    "trakt-picks",
                    "Recommendations",
                    own.picks,
                    cx,
                    |this, on, cx| set(this, cx, |own| own.picks = on),
                ),
            )
            .says("Films and series that Trakt thinks you'd like, as rows on Board."),
        ];
        vec![
            part("Your own Trakt app", account, cx),
            part("What's shown from Trakt", shows, cx),
        ]
    }

    /// Takes the user through making an app of their own at Trakt.
    fn trakt_setup(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let asking = matches!(self.trakt.state, State::Asking(_));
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
            .child("Open Trakt")
            .on_click(|_, _, cx| cx.open_url(APPS));
        let copies = Button::new("copy-redirect")
            .variant(ButtonVariant::Outline)
            .child("Copy")
            .on_click(|_, window, cx| {
                cx.write_clipboard(
                    ClipboardKind::Standard,
                    ClipboardItem::new_string(REDIRECT.into()),
                );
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
        let wrong = self.trakt.wrong.clone().map(|why| {
            Alert::new()
                .tone(Tone::Negative)
                .title("Trakt isn't connected")
                .child(why)
        });
        let redirect = Input::new("redirect")
            .aria_label("Redirect address")
            .value(REDIRECT)
            .read_only(true);
        let redirect = div()
            .pl(px(28.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(div().flex_1().min_w_0().child(redirect))
            .child(copies);
        let this = cx.weak_entity();
        Dialog::new("trakt-setup", self.trakt.sets_up, "Your own Trakt app")
            .description("It's free, and once is enough.")
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.trakt.sets_up = open;
                    cx.notify();
                });
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .children(wrong)
                    .child(step(
                        1,
                        "Make an app at Trakt. It asks for your GitHub account once.",
                        Some(opens.into_any_element()),
                    ))
                    .child(step(
                        2,
                        "Call it what you like, and give it this redirect address.",
                        None,
                    ))
                    .child(redirect)
                    .child(step(
                        3,
                        "Paste its client ID here, and say yes in the browser.",
                        None,
                    ))
                    .child(div().pl(px(28.0)).child(last)),
            )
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
