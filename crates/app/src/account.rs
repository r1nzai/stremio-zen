//! Signing in, and what came with it.

use aiostreams::Health;
use gpui::{
    AnyElement, Context, FontWeight, ScrollHandle, SharedString, Window, div, prelude::*, px,
};
use url::Url;
use zen::{
    ActiveTheme, Alert, Avatar, Badge, Button, ButtonTone, ButtonVariant, Input, TextSize, Tone,
    ZenTextExt,
};

use crate::{
    place::{Block, Sheet, Spot, columns, lines, part, titled},
    root::{Page, Root},
    settings::Section,
    tastes::Setting,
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
    scroll: ScrollHandle,
}

impl AccountForm {
    /// For another account. What's typed goes too.
    pub fn begin_again(&mut self) {
        *self = Self::default();
    }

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

    pub fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.let_go(window, cx);
        self.bridge.sign_out();
        cx.notify();
    }

    /// Asks it how it is, as the page comes up.
    pub fn check_aiostreams(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.aiostreams.clone() else {
            return;
        };
        let job = self
            .bridge
            .tokio()
            .spawn(async move { client.health().await });
        let since = self.who.since();
        cx.spawn(async move |this, cx| {
            let health = job.await.ok();
            let _ = this.update(cx, |this, cx| {
                if this.who.since() == since {
                    this.account.health = health;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn account_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let blocks = match self.email.clone() {
            Some(email) => vec![self.signed_in(email, cx), self.kept(cx), self.connected(cx)],
            None => vec![self.signing_in(cx), self.connected(cx)],
        };
        let sheet = Sheet::new(columns(blocks, window));
        let scroll = self.account.scroll.clone();
        self.place(Spot::Account, &scroll, sheet, window, cx)
    }

    fn signed_in(&self, email: String, cx: &mut Context<Self>) -> Block {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let who = div()
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(Avatar::new(email.clone()).size(px(48.0)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text(TextSize::Base)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(email),
                    )
                    .child(
                        div()
                            .text(TextSize::Sm)
                            .text_color(muted)
                            .child("Your addons, library and progress are kept here."),
                    ),
            );
        let leaves = Button::new("sign-out")
            .variant(ButtonVariant::Outline)
            .child("Sign out")
            .on_click(cx.listener(|this, _, window, cx| this.sign_out(window, cx)));
        let site = Button::new("account-site")
            .variant(ButtonVariant::Outline)
            .child("Open")
            .on_click(|_, _, cx| cx.open_url("https://www.stremio.com/acc-settings"));
        let rows = vec![
            Setting::new("Signed in on this PC", leaves),
            Setting::new("Password and your data", site)
                .says("Change it, or export or delete the account, on Stremio's site."),
        ];
        let card = titled("Stremio").child(who).child(lines(rows, cx));
        Block::new(266.0, card)
    }

    /// What came with it.
    fn kept(&self, cx: &mut Context<Self>) -> Block {
        let goes = |id: &'static str, page: Page, cx: &mut Context<Self>| {
            Button::new(id)
                .variant(ButtonVariant::Outline)
                .child("Open")
                .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
        };
        let titles = match self.bridge.read(|model| model.library_size()) {
            1 => "1 film or series".to_owned(),
            n => format!("{n} films and series"),
        };
        let rows = vec![
            Setting::new("Addons", goes("to-addons", Page::Addons, cx))
                .says(format!("{} installed", self.addons.len())),
            Setting::new("Library", goes("to-library", Page::Library, cx)).says(titles),
        ];
        part("In your account", rows, cx)
    }

    fn signing_in(&self, cx: &mut Context<Self>) -> Block {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let away = |id: &'static str, says: &'static str| {
            Button::new(id)
                .variant(ButtonVariant::Link)
                .tone(ButtonTone::Muted)
                .child(says)
        };
        let form = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child("Your addons, library and progress come with your account."),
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
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text(TextSize::Sm)
                    .child(
                        away("forgot", "Forgot your password?").on_click(cx.listener(
                            |this, _, _, cx| {
                                // Its page wants to know whose, and takes it from its address.
                                let page = Url::parse("https://www.strem.io/reset-password/");
                                let mut page = page.expect("it's an address");
                                if let Ok(mut path) = page.path_segments_mut() {
                                    path.pop_if_empty().push(this.account.email.trim());
                                }
                                cx.open_url(page.as_str());
                            },
                        )),
                    )
                    .child(
                        away("sign-up", "Create an account")
                            .on_click(|_, _, cx| cx.open_url("https://web.stremio.com/#/intro")),
                    ),
            );
        Block::new(312.0, titled("Sign in to Stremio").child(form))
    }

    /// What else there is, and how it is.
    fn connected(&self, cx: &mut Context<Self>) -> Block {
        let goes = |id: &'static str, to: Section, cx: &mut Context<Self>| {
            Button::new(id)
                .variant(ButtonVariant::Outline)
                .child("Open")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_settings(Some(to), window, cx);
                }))
        };
        let beside = |badge: Option<(Tone, &'static str)>, button: Button| {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .children(badge.map(|(tone, says)| Badge::new().tone(tone).child(says)))
                .child(button)
        };
        let host = self.aiostreams.as_ref().map(|client| {
            let server = client.account().server();
            server.host_str().unwrap_or_default().to_owned()
        });
        let health = self.account.health.map(|health| match health {
            Health::Up => (Tone::Positive, "Working"),
            Health::Unwell => (Tone::Negative, "Has a problem"),
            Health::Down => (Tone::Negative, "Not answering"),
        });
        let health = health.filter(|_| host.is_some());
        let says = host.unwrap_or("Not installed".into());
        let aiostreams = beside(health, goes("to-aiostreams", Section::Sources, cx));
        let (tone, badge, says_trakt) = self.trakt_in_short();
        let trakt = beside(Some((tone, badge)), goes("to-trakt", Section::Trakt, cx));
        let rows = vec![
            Setting::new("AIOStreams", aiostreams).says(says),
            Setting::new("Trakt", trakt).says(says_trakt),
        ];
        part("Connected", rows, cx)
    }
}
