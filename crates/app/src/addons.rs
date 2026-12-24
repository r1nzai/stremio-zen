//! Addons: those the account has, those its lists know, and adding one by its link.

use std::collections::HashMap;

use bridge::{HostTiming, Plugin, PluginList, addon_link, look_at};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ScrollHandle, SharedString, Window, div,
    prelude::*, px, size,
};
use zen::{
    ActiveTheme, Alert, Avatar, Badge, BadgeVariant, Button, ButtonSize, ButtonTone, ButtonVariant,
    ConfirmDialog, Dialog, DialogFooter, EmptyState, Icon, IconName, Input, Pill, Pills,
    ScrollArea, Skeleton, TextSize, Toast, Tone, ZenTextExt, virtual_rows,
};

use crate::{
    card::{look, picture},
    frame::{MARGIN, TOP},
    look::{round, round_inside},
    root::Root,
};

/// One addon, with the space under it.
const ADDON: f32 = 104.0;
const LOGO: f32 = 48.0;
/// So wide at most is what's read.
const READ: f32 = 1040.0;

#[derive(Default)]
pub struct Addons {
    installed: Vec<Plugin>,
    lists: Vec<PluginList>,
    times: Vec<HostTiming>,
    /// The list that shows, by its name; None for what's installed.
    showing: Option<String>,
    read: HashMap<String, Listed>,
    /// Part of a name.
    looked_for: String,
    link: String,
    /// One is being asked what it is.
    asking: bool,
    wrong: Option<String>,
    /// Looked at, to be installed or not. It stays while its dialog closes.
    offered: Option<Plugin>,
    offering: bool,
    leaving: Option<Plugin>,
    leaves: bool,
    scroll: ScrollHandle,
}

enum Listed {
    Waiting,
    Ready(Vec<Plugin>),
    Failed(String),
}

/// How an addon stands to what's installed.
enum Stands<'a> {
    New,
    Installed,
    /// It's there, and says something else of itself by now.
    Renewed,
    /// The same one is there under another link.
    Other(&'a Plugin),
}

fn stands<'a>(plugin: &Plugin, installed: &'a [Plugin]) -> Stands<'a> {
    if let Some(own) = installed.iter().find(|own| own.is_same(plugin)) {
        return if plugin.is_news_to(own) && !own.stays() {
            Stands::Renewed
        } else {
            Stands::Installed
        };
    }
    let like = installed.iter().find(|own| own.is_like(plugin));
    like.map_or(Stands::New, Stands::Other)
}

impl Root {
    /// Reads what's installed, while it's on screen or about to be.
    pub fn read_addons(&mut self) {
        let (installed, lists) = self
            .bridge
            .read(|model| (model.plugins(), model.plugin_lists()));
        let page = &mut self.addon_page;
        (page.installed, page.lists) = (installed, lists);
        page.times = self.bridge.timings();
        let there = |name: &String| page.lists.iter().any(|list| &list.name == name);
        page.showing = page.showing.take().filter(there);
    }

    fn show_list(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.addon_page.showing.clone_from(&name);
        self.addon_page.scroll.set_offset(gpui::Point::default());
        if let Some(name) = name {
            self.read_list(name, window, cx);
        }
        cx.notify();
    }

    fn read_list(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.addon_page;
        let known = page.read.get(&name);
        if matches!(known, Some(Listed::Waiting | Listed::Ready(_))) {
            return;
        }
        let Some(list) = page.lists.iter().find(|list| list.name == name).cloned() else {
            return;
        };
        page.read.insert(name.clone(), Listed::Waiting);
        let job = self.bridge.tokio().spawn(list.read());
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update(cx, |this, cx| {
                let listed = match answer {
                    Ok(Ok(all)) => Listed::Ready(all),
                    Ok(Err(why)) => Listed::Failed(why),
                    Err(_) => Listed::Failed("Reading it stopped.".into()),
                };
                this.addon_page.read.insert(name, listed);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the addon at the link typed what it is, and offers it.
    fn look_at_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.addon_page;
        if page.asking || page.link.trim().is_empty() {
            return;
        }
        let Some(link) = addon_link(&page.link) else {
            page.wrong = Some("That isn't an addon's link.".into());
            return cx.notify();
        };
        page.asking = true;
        page.wrong = None;
        let job = self.bridge.tokio().spawn(look_at(link));
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update(cx, |this, cx| {
                let page = &mut this.addon_page;
                page.asking = false;
                match answer {
                    Ok(Ok(plugin)) => {
                        page.offered = Some(plugin);
                        page.offering = true;
                    }
                    Ok(Err(why)) => page.wrong = Some(why),
                    Err(_) => page.wrong = Some("Asking it stopped.".into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// An addon was added or has gone, by its id.
    pub fn told_of_addon(&mut self, id: &str, came: bool, window: &mut Window, cx: &mut App) {
        let page = &self.addon_page;
        let one = if came { &page.offered } else { &page.leaving };
        // From another device, or as part of something larger.
        let Some(one) = one.as_ref().filter(|one| one.id() == id) else {
            return;
        };
        let says = if came { "is installed" } else { "is gone" };
        Toast::new(format!("{} {says}", one.name())).show(window, cx);
    }

    pub fn addons_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let page = &self.addon_page;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let words = page.looked_for.trim().to_lowercase();
        let matches = |plugin: &&Plugin| {
            [plugin.name(), plugin.about()]
                .iter()
                .any(|text| text.to_lowercase().contains(&words))
        };
        let nothing = |title: String, why: String| {
            div()
                .py(px(48.0))
                .flex()
                .justify_center()
                .child(EmptyState::new(title).description(why))
                .into_any_element()
        };
        let listed = page.showing.as_ref().map(|name| page.read.get(name));
        let all: Vec<&Plugin> = match &listed {
            None => page.installed.iter().filter(matches).collect(),
            Some(Some(Listed::Ready(all))) => all.iter().filter(matches).collect(),
            Some(_) => vec![],
        };
        let body = match &listed {
            Some(None | Some(Listed::Waiting)) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children((0..6).map(|at| {
                    Skeleton::new(("addon-wait", at as usize))
                        .w_full()
                        .h(px(ADDON - 8.0))
                        .rounded(round(cx))
                }))
                .into_any_element(),
            Some(Some(Listed::Failed(why))) => nothing("The list didn't load".into(), why.clone()),
            _ if all.is_empty() && !words.is_empty() => {
                nothing("No addon like that".into(), "Try part of its name.".into())
            }
            _ if all.is_empty() => nothing("No addons yet".into(), "Paste a link above.".into()),
            _ => {
                // The list starts some way down its page, so a little more is drawn than shows.
                let rows = virtual_rows(&page.scroll, all.len(), px(ADDON), window).range;
                let rows = rows.start.saturating_sub(4)..rows.end;
                let (above, under) = (rows.start, all.len() - rows.end);
                let drawn: Vec<_> = rows
                    .map(|at| self.addon(at, all[at], listed.is_none(), window, cx))
                    .collect();
                div()
                    .child(div().h(px(ADDON * above as f32)))
                    .children(drawn)
                    .child(div().h(px(ADDON * under as f32)))
                    .into_any_element()
            }
        };
        let pill = |name: Option<&String>, says: String, cx: &mut Context<Self>| {
            let name = name.cloned();
            Pill::new(SharedString::from(says.clone()))
                .active(page.showing == name)
                .child(says)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show_list(name.clone(), window, cx);
                }))
        };
        let mut pills = vec![pill(
            None,
            format!("Installed {}", page.installed.len()),
            cx,
        )];
        for list in &page.lists {
            pills.push(pill(Some(&list.name), list.name.clone(), cx));
        }
        let add = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new("addon-link")
                        .placeholder("Paste an addon's link to add it")
                        .aria_label("An addon's link")
                        .invalid(page.wrong.is_some())
                        .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                            this.addon_page.link = text.to_string();
                            this.addon_page.wrong = None;
                            cx.notify();
                        }))
                        .on_submit(cx.listener(|this, _: &SharedString, window, cx| {
                            this.look_at_link(window, cx);
                        })),
                ),
            )
            .child(
                Button::new("look-at")
                    .loading(page.asking)
                    .disabled(page.link.trim().is_empty())
                    .child("Look at it")
                    .on_click(cx.listener(|this, _, window, cx| this.look_at_link(window, cx))),
            );
        let choose = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(Pills::new("addon-lists", pills))
            .child(
                div().w(px(240.0)).child(
                    Input::new("addon-search")
                        .placeholder("Find an addon")
                        .aria_label("Find an addon")
                        .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                            this.addon_page.looked_for = text.to_string();
                            this.addon_page.scroll.set_offset(gpui::Point::default());
                            cx.notify();
                        })),
                ),
            );
        let note = self.email.is_none().then(|| {
            div()
                .text(TextSize::Sm)
                .text_color(muted)
                .child("You aren't signed in, so changes here stay on this PC.")
        });
        let whole = ScrollArea::new("addons")
            .track_scroll(&page.scroll)
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .pb(self.foot(window, cx))
                    .px(px(MARGIN))
                    .max_w(px(READ))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(add)
                    .children(page.wrong.clone().map(|why| {
                        Alert::new()
                            .tone(Tone::Negative)
                            .title("That link didn't work")
                            .child(why)
                    }))
                    .children(note)
                    .child(choose)
                    .child(body),
            );
        div()
            .size_full()
            .child(whole)
            .child(self.offer(cx))
            .child(self.farewell(cx))
            .into_any_element()
    }

    fn addon(
        &self,
        at: usize,
        plugin: &Plugin,
        installed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let timing = self
            .addon_page
            .times
            .iter()
            .find(|timing| installed && timing.host == plugin.host() && timing.requests > 0);
        let says = [
            Some(plugin.brings().join(", ")),
            Some(plugin.host().to_owned()),
            timing.map(|timing| format!("answers in {} ms", timing.median.as_millis())),
        ];
        let says: Vec<_> = says
            .into_iter()
            .flatten()
            .filter(|says| !says.is_empty())
            .collect();
        // Its own line breaks would push the rest out.
        let about: Vec<_> = plugin.about().split_whitespace().collect();
        let act = |id: &'static str, variant: ButtonVariant| {
            Button::new((id, at)).size(ButtonSize::Sm).variant(variant)
        };
        let setup = plugin.setup().filter(|_| installed).map(|page| {
            act("set-up", ButtonVariant::Ghost)
                .child("Set up")
                .on_click(move |_, _, cx| cx.open_url(page.as_str()))
        });
        let one = plugin.clone();
        let does = if installed && plugin.stays() {
            div()
                .text(TextSize::Xs)
                .text_color(muted)
                .child("Always there")
                .into_any_element()
        } else if installed {
            act("remove", ButtonVariant::Outline)
                .child("Remove")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.addon_page.leaving = Some(one.clone());
                    this.addon_page.leaves = true;
                    cx.notify();
                }))
                .into_any_element()
        } else if matches!(
            stands(plugin, &self.addon_page.installed),
            Stands::Installed | Stands::Renewed
        ) {
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text(TextSize::Sm)
                .text_color(muted)
                .child(Icon::new(IconName::CheckMicro).size(px(16.0)))
                .child("Installed")
                .into_any_element()
        } else {
            act("install", ButtonVariant::Secondary)
                .child("Install")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.addon_page.offered = Some(one.clone());
                    this.addon_page.offering = true;
                    cx.notify();
                }))
                .into_any_element()
        };
        let row = div()
            .h(px(ADDON - 8.0))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .rounded(round(cx))
            .bg(t.tint.color(0.04))
            .border_1()
            .border_color(t.tint.color(0.06))
            .child(self.logo(plugin, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(plugin.name().to_owned()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text(TextSize::Xs)
                                    .text_color(muted)
                                    .child(plugin.version()),
                            )
                            .children(plugin.is_official().then(|| {
                                Badge::new()
                                    .flex_none()
                                    .variant(BadgeVariant::Outline)
                                    .child("Official")
                            })),
                    )
                    .children(
                        (!about.is_empty())
                            .then(|| div().truncate().text(TextSize::Sm).child(about.join(" "))),
                    )
                    .child(
                        div()
                            .truncate()
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .child(says.join("  ·  ")),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .children(setup)
                    .child(does),
            );
        div().h(px(ADDON)).child(row).into_any_element()
    }

    fn logo(
        &self,
        plugin: &Plugin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let area = size(px(LOGO), px(LOGO));
        let own = plugin
            .logo()
            .map(|link| look(&self.art, link, area, window, cx))
            .and_then(|look| picture(look, area, round_inside(cx)));
        let none = own.is_none();
        div()
            .relative()
            .flex_none()
            .size(px(LOGO))
            .children(own)
            .children(none.then(|| Avatar::new(plugin.name().to_owned()).size(px(LOGO))))
    }

    /// What an addon is, before it's installed.
    fn offer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = &self.addon_page;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let this = cx.weak_entity();
        let title = page.offered.as_ref().map_or("", Plugin::name).to_owned();
        let dialog =
            Dialog::new("offer", page.offering, title).on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.addon_page.offering = open;
                    cx.notify();
                });
            });
        let Some(plugin) = page.offered.clone() else {
            return dialog;
        };
        let stands = stands(&plugin, &page.installed);
        let facts = [
            ("Brings", plugin.brings().join(", ")),
            ("For", plugin.kinds().join(", ")),
            ("From", plugin.host().to_owned()),
            ("Version", plugin.version()),
        ];
        let facts = facts.into_iter().filter(|(_, says)| !says.is_empty());
        let note = match &stands {
            _ if plugin.wants_setup() => Some(
                "It has to be set up first. Its page gives a link of your own: paste that here.",
            ),
            Stands::Installed => Some("You have this one already."),
            Stands::Renewed => Some("You have this one, and it has changed since."),
            Stands::Other(_) => {
                Some("You have this addon already, with other settings. Replace it, or keep both.")
            }
            Stands::New => None,
        };
        let mut foot = DialogFooter::new();
        let setup = plugin.setup().map(|page| {
            Button::new("offer-setup")
                .variant(if plugin.wants_setup() {
                    ButtonVariant::Default
                } else {
                    ButtonVariant::Ghost
                })
                .child("Open its setup page")
                .on_click(move |_, _, cx| cx.open_url(page.as_str()))
        });
        foot = foot.children(setup);
        let act = |id: &'static str,
                   says: &'static str,
                   variant: ButtonVariant,
                   cx: &mut Context<Self>,
                   does: Box<dyn Fn(&mut Self)>| {
            Button::new(id)
                .variant(variant)
                .child(says)
                .on_click(cx.listener(move |this, _, _, cx| {
                    does(this);
                    let page = &mut this.addon_page;
                    page.offering = false;
                    page.showing = None;
                    page.scroll.set_offset(gpui::Point::default());
                    cx.notify();
                }))
        };
        if !plugin.wants_setup() {
            let one = plugin.clone();
            let install = move |this: &mut Self| this.bridge.install(one.clone());
            foot = match stands {
                Stands::New => foot.child(act(
                    "install-it",
                    "Install",
                    ButtonVariant::Default,
                    cx,
                    Box::new(install),
                )),
                Stands::Installed => foot,
                Stands::Renewed => {
                    let one = plugin.clone();
                    foot.child(act(
                        "renew-it",
                        "Update",
                        ButtonVariant::Default,
                        cx,
                        Box::new(move |this| this.bridge.renew(one.clone())),
                    ))
                }
                Stands::Other(own) => {
                    let (own, one, stays) = (own.clone(), plugin.clone(), own.stays());
                    foot.child(act(
                        "keep-both",
                        "Keep both",
                        ButtonVariant::Outline,
                        cx,
                        Box::new(install),
                    ))
                    .children((!stays).then(|| {
                        act(
                            "replace-it",
                            "Replace",
                            ButtonVariant::Default,
                            cx,
                            Box::new(move |this| {
                                // In this order: if the new one is refused, the old one is there.
                                this.bridge.install(one.clone());
                                this.bridge.uninstall(own.clone());
                            }),
                        )
                    }))
                }
            };
        }
        dialog
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .children((!plugin.about().is_empty()).then(|| plugin.about().to_owned()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .text(TextSize::Sm)
                            .children(facts.map(|(name, says)| {
                                div()
                                    .flex()
                                    .gap(px(12.0))
                                    .child(
                                        div().flex_none().w(px(72.0)).text_color(muted).child(name),
                                    )
                                    .child(div().flex_1().min_w_0().child(says))
                            })),
                    )
                    .children(note.map(|note| Alert::new().child(note))),
            )
            .child(foot)
    }

    fn farewell(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = &self.addon_page;
        let name = page.leaving.as_ref().map_or("", Plugin::name);
        let mut says = if self.email.is_some() {
            "It goes from your Stremio account, so from your other devices too.".to_owned()
        } else {
            "Its catalogs and streams go with it.".to_owned()
        };
        let theirs = self.aiostreams.as_ref().map(|client| client.account());
        if let (Some(leaving), Some(account)) = (&page.leaving, theirs)
            && leaving.is_at(account.server())
        {
            says += " Releases come from it.";
        }
        let (this, that) = (cx.weak_entity(), cx.weak_entity());
        ConfirmDialog::new("farewell", page.leaves, format!("Remove {name}?"), "Remove")
            .description(says)
            .tone(ButtonTone::Negative)
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.addon_page.leaves = open;
                    cx.notify();
                });
            })
            .on_confirm(move |_, cx| {
                let _ = that.update(cx, |this, _| {
                    if let Some(leaving) = this.addon_page.leaving.clone() {
                        this.bridge.uninstall(leaving);
                    }
                });
            })
    }
}
