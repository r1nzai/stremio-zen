//! Signing in, and what came with it.

use aiostreams::Health;
use gpui::{AnyElement, Context, IntoElement, SharedString, Window, div, prelude::*, px};
use zen::{
    ActiveTheme, Alert, Badge, BadgeVariant, Button, ButtonVariant, Card, Input, ScrollArea,
    TextSize, Tone, ZenTextExt,
};

use crate::{
    board::head,
    frame::{MARGIN, TOP},
    root::Root,
};

#[derive(Default)]
pub struct AccountForm {
    pub email: String,
    /// Only until it's sent; core keeps a session key, never this.
    pub password: String,
    pub signing_in: bool,
    pub failed: Option<String>,
    pub health: Option<Health>,
    /// Core's complaints that were shown already: a sync says the same again and again.
    told: Vec<String>,
}

impl AccountForm {
    pub fn is_known(&mut self, text: &str) -> bool {
        let known = self.told.iter().any(|told| told == text);
        if !known {
            self.told.push(text.to_owned());
        }
        known
    }
}

impl Root {
    fn sign_in(&mut self, cx: &mut Context<Self>) {
        let form = &mut self.account;
        if form.email.trim().is_empty() || form.password.is_empty() || form.signing_in {
            return;
        }
        form.signing_in = true;
        form.failed = None;
        self.bridge
            .sign_in(form.email.trim(), form.password.clone());
        cx.notify();
    }

    fn check_aiostreams(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.aiostreams.clone() else {
            return;
        };
        let job = self
            .bridge
            .tokio()
            .spawn(async move { client.health().await });
        cx.spawn(async move |this, cx| {
            let health = job.await.ok();
            let _ = this.update(cx, |this, cx| {
                this.account.health = health;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn account_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let account = match &self.email {
            Some(email) => Card::new()
                .p(px(20.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div().child(email.clone()).child(
                        div()
                            .text(TextSize::Sm)
                            .text_color(muted)
                            .child("Signed in"),
                    ),
                )
                .child(
                    Button::new("sign-out")
                        .variant(ButtonVariant::Outline)
                        .child("Sign out")
                        .on_click(cx.listener(|this, _, _, cx| {
                            // It's this account's, not the next one's.
                            this.save_position(cx);
                            this.bridge.sign_out();
                            cx.notify();
                        })),
                )
                .into_any_element(),
            None => Card::new()
                .p(px(20.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text(TextSize::Sm)
                        .text_color(muted)
                        .child("Your Stremio account brings your addons and library."),
                )
                .children(self.account.failed.clone().map(|why| {
                    Alert::new()
                        .tone(Tone::Negative)
                        .title("That didn't sign in")
                        .child(why)
                }))
                .child(
                    Input::new("email")
                        .placeholder("Email")
                        .aria_label("Email")
                        .default_value(self.account.email.clone())
                        .on_change(cx.listener(|this, text: &SharedString, _, _| {
                            this.account.email = text.to_string();
                        })),
                )
                .child(
                    Input::new("password")
                        .placeholder("Password")
                        .aria_label("Password")
                        .password()
                        .on_change(cx.listener(|this, text: &SharedString, _, _| {
                            this.account.password = text.to_string();
                        }))
                        .on_submit(cx.listener(|this, _: &SharedString, _, cx| this.sign_in(cx))),
                )
                .child(
                    Button::new("sign-in")
                        .loading(self.account.signing_in)
                        .child("Sign in")
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
                )
                .into_any_element(),
        };
        let aiostreams = Card::new()
            .p(px(20.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(match &self.aiostreams {
                Some(client) => div()
                    .child(
                        client
                            .account()
                            .server()
                            .host_str()
                            .unwrap_or("")
                            .to_owned(),
                    )
                    .child(
                        div()
                            .text(TextSize::Sm)
                            .text_color(muted)
                            .child("Read from the addon you have installed."),
                    ),
                None => div().child("Not found").child(
                    div()
                        .text(TextSize::Sm)
                        .text_color(muted)
                        .child("It's found by itself once the AIOStreams addon is installed."),
                ),
            })
            .children(self.aiostreams.is_some().then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .children(self.account.health.map(|health| {
                        let (tone, text) = match health {
                            Health::Up => (Tone::Positive, "Answers"),
                            Health::Unwell => (Tone::Negative, "Answers, but isn't well"),
                            Health::Down => (Tone::Negative, "Doesn't answer"),
                        };
                        Badge::new().tone(tone).child(text)
                    }))
                    .child(
                        Button::new("check")
                            .variant(ButtonVariant::Outline)
                            .child("Check")
                            .on_click(cx.listener(|this, _, _, cx| this.check_aiostreams(cx))),
                    )
            }));
        let addons = self.addons.iter().map(|addon| {
            Badge::new()
                .variant(BadgeVariant::Outline)
                .child(addon.name.clone())
        });
        ScrollArea::new("account")
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .pb(self.foot(window, cx))
                    .max_w(px(640.0))
                    .child(head("Stremio", "", cx))
                    .child(div().px(px(MARGIN)).pb(px(28.0)).child(account))
                    .child(head("AIOStreams", "", cx))
                    .child(div().px(px(MARGIN)).pb(px(28.0)).child(aiostreams))
                    .child(head(
                        "Addons",
                        format!("{} installed", self.addons.len()),
                        cx,
                    ))
                    .child(
                        div()
                            .px(px(MARGIN))
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .children(addons),
                    ),
            )
            .into_any_element()
    }
}
