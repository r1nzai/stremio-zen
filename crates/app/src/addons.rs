//! Addons: those the account has, those its lists know, and adding one by its link.

use std::collections::HashMap;

use bridge::{Plugin, PluginList, addon_link, look_at};
use gpui::{
    AnyElement, App, ClipboardItem, ClipboardKind, Context, Div, EventEmitter, FontWeight,
    IntoElement, ScrollHandle, SharedString, Window, div, prelude::*, px, size,
};
use zen::{
    ActiveTheme, Alert, Badge, BadgeVariant, Button, ButtonSize, ButtonTone, ButtonVariant, Card,
    ConfirmDialog, Dialog, DialogFooter, EmptyState, Icon, IconName, Input, InputGroup,
    InputGroupAddon, InputGroupInput, Pill, Pills, Skeleton, TextSize, Toast, Tone, ZenTextExt,
    virtual_rows,
};

use crate::{
    art::Look,
    buttons::hint,
    card::look,
    look::{Lines, round},
    place::{HasSheet, Sheet, room},
    shared::{Shared, Wants},
    waits,
};

/// An addon's card, and what's between two.
const ADDON: f32 = 190.0;
const BETWEEN: f32 = 16.0;
const LOGO: f32 = 52.0;

#[derive(Default)]
struct Addons {
    /// This profile isn't let change them.
    fixed: bool,
    installed: Vec<Plugin>,
    lists: Vec<PluginList>,
    /// The list that shows, by its name; None for what's installed.
    showing: Option<String>,
    read: HashMap<String, Listed>,
    /// Part of a name.
    looked_for: String,
    link: String,
    /// The dialog that takes a link is open.
    adding: bool,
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

/// The page of it.
pub struct AddonsPage {
    shared: Shared,
    page: Addons,
}

impl EventEmitter<Wants> for AddonsPage {}

impl AddonsPage {
    pub fn new(shared: &Shared) -> Self {
        Self {
            shared: shared.clone(),
            page: Addons::default(),
        }
    }

    /// For somebody else's.
    pub fn begin_again(&mut self) {
        self.page = Addons::default();
    }

    /// Reads what's installed, while it's on screen or about to be.
    pub fn read(&mut self) {
        let (installed, lists, may) = self.shared.bridge.read(|model| {
            (
                model.plugins(),
                model.plugin_lists(),
                model.may_change_addons(),
            )
        });
        let page = &mut self.page;
        page.fixed = !may;
        (page.installed, page.lists) = (installed, lists);
        let there = |name: &String| page.lists.iter().any(|list| &list.name == name);
        page.showing = page.showing.take().filter(there);
    }

    fn show_list(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.page.showing.clone_from(&name);
        self.page.scroll.set_offset(gpui::Point::default());
        if let Some(name) = name {
            self.read_list(name, window, cx);
        }
        cx.notify();
    }

    fn read_list(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.page;
        let known = page.read.get(&name);
        if matches!(known, Some(Listed::Waiting | Listed::Ready(_))) {
            return;
        }
        let Some(list) = page.lists.iter().find(|list| list.name == name).cloned() else {
            return;
        };
        page.read.insert(name.clone(), Listed::Waiting);
        let job = self.shared.bridge.tokio().spawn(list.read());
        let since = self.shared.now.since();
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update(cx, |this, cx| {
                let listed = match answer {
                    Ok(Ok(all)) => Listed::Ready(all),
                    Ok(Err(why)) => Listed::Failed(why),
                    Err(_) => Listed::Failed("Reading it stopped.".into()),
                };
                if this.shared.now.since() == since {
                    this.page.read.insert(name, listed);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Shows what the addon at `link` is, to be added.
    pub fn look_at(&mut self, link: String, window: &mut Window, cx: &mut Context<Self>) {
        self.read();
        if self.page.fixed {
            // The page says why.
            return;
        }
        self.page.link = link;
        self.page.adding = true;
        self.look_at_link(window, cx);
    }

    /// Asks the addon at the link typed what it is, and offers it.
    fn look_at_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.page;
        if page.asking || page.link.trim().is_empty() {
            return;
        }
        let Some(link) = addon_link(&page.link) else {
            page.wrong = Some("That isn't an addon's link.".into());
            return cx.notify();
        };
        page.asking = true;
        page.wrong = None;
        let job = self.shared.bridge.tokio().spawn(look_at(link));
        let since = self.shared.now.since();
        cx.spawn_in(window, async move |this, cx| {
            let answer = job.await;
            let _ = this.update(cx, |this, cx| {
                if this.shared.now.since() != since {
                    return;
                }
                let page = &mut this.page;
                page.asking = false;
                match answer {
                    Ok(Ok(plugin)) => {
                        // Closed while it was asked: it isn't wanted any more.
                        if !std::mem::take(&mut page.adding) {
                            return;
                        }
                        page.link.clear();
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
    pub fn told(&mut self, id: &str, came: bool, window: &mut Window, cx: &mut App) {
        let page = &self.page;
        let one = if came { &page.offered } else { &page.leaving };
        // From another device, or as part of something larger.
        let Some(one) = one.as_ref().filter(|one| one.id() == id) else {
            return;
        };
        let says = if came { "is installed" } else { "is removed" };
        Toast::new(format!("{} {says}", one.name())).show(window, cx);
    }

    /// Takes the link of one to add.
    fn by_link(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = &self.page;
        let this = cx.weak_entity();
        let input = Input::new("addon-link")
            .placeholder("https://")
            .aria_label("The addon's link")
            .value(page.link.clone())
            .invalid(page.wrong.is_some())
            .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                this.page.link = text.to_string();
                this.page.wrong = None;
                cx.notify();
            }))
            .on_submit(cx.listener(|this, _: &SharedString, window, cx| {
                this.look_at_link(window, cx);
            }));
        let wrong = page.wrong.clone().map(|why| {
            Alert::new()
                .tone(Tone::Negative)
                .title("That link didn't work")
                .child(why)
        });
        let next = Button::new("look-at")
            .loading(page.asking)
            .disabled(page.link.trim().is_empty())
            .child("Continue")
            .on_click(cx.listener(|this, _, window, cx| this.look_at_link(window, cx)));
        let says = "Paste its link, or the link of its setup page. You see what it is before it's \
                    installed.";
        Dialog::new("by-link", self.shared.now.asks(page.adding), "Add an addon")
            .description(says)
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.page.adding = open;
                    cx.notify();
                });
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(input)
                    .children(wrong),
            )
            .child(DialogFooter::new().child(next))
    }

    fn addon(
        &self,
        at: usize,
        plugin: &Plugin,
        installed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        // Its own line breaks would push the rest out.
        let about: Vec<_> = plugin.about().split_whitespace().collect();
        let act = |id: &'static str, variant: ButtonVariant| {
            Button::new((id, at)).size(ButtonSize::Sm).variant(variant)
        };
        let fixed = self.page.fixed;
        let setup = plugin.setup().filter(|_| installed && !fixed);
        let setup = setup.map(|page| {
            act("set-up", ButtonVariant::Secondary)
                .child("Configure")
                .on_click(move |_, _, cx| cx.open_url(page.as_str()))
        });
        let link = plugin.link().clone();
        // Before its manifest there's what was chosen on its page, often with a password.
        let own = link.path_segments().into_iter().flatten().count() > 1;
        let one = plugin.clone();
        let stays = installed && plugin.stays();
        let there = matches!(
            stands(plugin, &self.page.installed),
            Stands::Installed | Stands::Renewed
        );
        let does = if stays || fixed && (installed || !there) {
            None
        } else if installed {
            let remove = act("remove", ButtonVariant::Ghost).child("Remove");
            Some(remove.on_click(cx.listener(move |this, _, _, cx| {
                this.page.leaving = Some(one.clone());
                this.page.leaves = true;
                cx.notify();
            })))
        } else if there {
            let tick = Icon::new(IconName::CheckMicro).size(px(16.0));
            let there = act("there", ButtonVariant::Ghost).disabled(true);
            Some(there.child(tick).child("Installed"))
        } else {
            let install = act("install", ButtonVariant::Secondary).child("Install");
            Some(install.on_click(cx.listener(move |this, _, _, cx| {
                this.page.offered = Some(one.clone());
                this.page.offering = true;
                cx.notify();
            })))
        };
        let badge = match (stays, plugin.is_official()) {
            (true, _) => Some("Built in"),
            (_, true) => Some("Official"),
            _ => None,
        };
        let badge = badge.map(|says| Badge::new().variant(BadgeVariant::Outline).child(says));
        let name = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text(TextSize::Base)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(plugin.name().to_owned()),
            )
            .children(badge);
        let brings = div()
            .truncate()
            .text(TextSize::Sm)
            .child(plugin.brings().join(" · "));
        let says = div()
            .lines(2)
            .text(TextSize::Sm)
            .text_color(muted)
            .child(about.join(" "));
        laid(
            self.logo(plugin, window, cx),
            div().child(name).child(brings),
            says,
            div()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text(TextSize::Xs)
                        .text_color(muted)
                        .child(format!("{} · {}", plugin.version(), plugin.host())),
                )
                .child(hint(
                    SharedString::from(format!("share {at}")),
                    "Copy its link",
                    act("share", ButtonVariant::Ghost)
                        .size(ButtonSize::IconSm)
                        .label(format!("Copy the link of {}", plugin.name()))
                        .child(Icon::path("link.svg").size(px(16.0)))
                        .on_click(move |_, window, cx| {
                            cx.write_clipboard(
                                ClipboardKind::Standard,
                                ClipboardItem::new_string(link.to_string()),
                            );
                            let copied = Toast::new("Link copied");
                            let copied = if own {
                                copied.description("Your own setup is in it: keep it to yourself.")
                            } else {
                                copied
                            };
                            copied.show(window, cx);
                        }),
                ))
                .children(does)
                .children(setup),
        )
        .into_any_element()
    }

    /// Its own, or an icon for what it brings.
    fn logo(
        &self,
        plugin: &Plugin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = cx.theme().tokens;
        let area = size(px(LOGO), px(LOGO));
        let own = plugin
            .logo()
            .map(|link| look(&self.shared.art, link, area, window, cx))
            .filter(|look| !matches!(look, Look::Missing))
            .map(|look| waits::picture("logo", look, area, round(cx), cx));
        let brings = plugin.brings();
        let icon = if brings.contains(&"Streams") {
            Icon::new(IconName::Play)
        } else if brings == ["Subtitles"] {
            Icon::path("subtitles.svg")
        } else if brings.contains(&"Catalogs") {
            Icon::new(IconName::Squares)
        } else {
            Icon::path("addons.svg")
        };
        let none = own.is_none();
        div()
            .relative()
            .flex_none()
            .size(px(LOGO))
            .flex()
            .items_center()
            .justify_center()
            .rounded(round(cx))
            .when(none, |tile| {
                tile.bg(t.primary.color(0.1))
                    .text_color(t.primary.color(1.0))
                    .child(icon.size(px(24.0)))
            })
            .children(own)
    }

    /// What an addon is, before it's installed.
    fn offer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = &self.page;
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let this = cx.weak_entity();
        let title = page.offered.as_ref().map_or("", Plugin::name).to_owned();
        let dialog = Dialog::new("offer", self.shared.now.asks(page.offering), title)
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.page.offering = open;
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
                "It has to be set up first. Its page then gives you a link of your own to add here.",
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
                .child("Configure in browser")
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
                    let page = &mut this.page;
                    page.offering = false;
                    page.showing = None;
                    page.scroll.set_offset(gpui::Point::default());
                    cx.notify();
                }))
        };
        if !plugin.wants_setup() {
            let one = plugin.clone();
            let install = move |this: &mut Self| this.shared.bridge.install(one.clone());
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
                        Box::new(move |this| this.shared.bridge.renew(one.clone())),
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
                                this.shared.bridge.install(one.clone());
                                this.shared.bridge.uninstall(own.clone());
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
        let page = &self.page;
        let name = page.leaving.as_ref().map_or("", Plugin::name);
        let mut says = if self.shared.now.is_signed_in() {
            "It's removed from your Stremio account, so from your other devices too.".to_owned()
        } else {
            "Its catalogs and streams go with it.".to_owned()
        };
        let theirs = self.shared.now.aiostreams();
        let theirs = theirs.as_ref().map(|client| client.account());
        if let (Some(leaving), Some(account)) = (&page.leaving, theirs)
            && leaving.is_at(account.server())
        {
            says += " Your releases come from it.";
        }
        let (this, that) = (cx.weak_entity(), cx.weak_entity());
        ConfirmDialog::new(
            "farewell",
            self.shared.now.asks(page.leaves),
            format!("Remove {name}?"),
            "Remove",
        )
        .description(says)
        .tone(ButtonTone::Negative)
        .on_open_change(move |open, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.page.leaves = open;
                cx.notify();
            });
        })
        .on_confirm(move |_, cx| {
            let _ = that.update(cx, |this, _| {
                if let Some(leaving) = this.page.leaving.clone() {
                    this.shared.bridge.uninstall(leaving);
                }
            });
        })
    }
}

/// An addon's card: its logo, what it's called and brings, what it does, and what's done with it.
fn laid(logo: impl IntoElement, name: Div, says: Div, foot: Div) -> Card {
    let head = div()
        .flex()
        .items_center()
        .gap(px(14.0))
        .child(logo)
        .child(name.flex_1().min_w_0());
    Card::new()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(head.debug_selector(|| "addon-head".into()))
        .child(div().flex_1().min_h_0().child(says))
        .child(
            foot.debug_selector(|| "addon-foot".into())
                .h(px(32.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0)),
        )
}

/// In place of one that's on its way.
fn waiting(at: usize, cx: &App) -> Card {
    let line = |n: &str, wide: f32, size: TextSize| {
        let name = SharedString::from(format!("addon-{n}-{at}"));
        waits::words(name, wide, size.line_height())
    };
    let some = (at * 47 % 80) as f32;
    let logo = Skeleton::new(("addon-logo", at));
    laid(
        logo.flex_none().size(px(LOGO)).rounded(round(cx)),
        div()
            .child(line("name", 110.0 + some, TextSize::Base))
            .child(line("brings", 130.0, TextSize::Sm)),
        div().child(line("says", 340.0, TextSize::Sm)).child(line(
            "more",
            160.0 + some,
            TextSize::Sm,
        )),
        div()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line("from", 150.0, TextSize::Xs)),
            )
            .child(Skeleton::new(("addon-does", at)).w(px(84.0)).h(px(32.0))),
    )
}

impl HasSheet for AddonsPage {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        let page = &self.page;
        let words = page.looked_for.trim().to_lowercase();
        let matches = |plugin: &&Plugin| {
            let has = |text: &str| text.to_lowercase().contains(&words);
            words.is_empty() || has(plugin.name()) || has(plugin.about())
        };
        let nothing = |title: &'static str, why: String| {
            let icon = Icon::path("addons.svg").size(px(24.0));
            EmptyState::new(title)
                .icon(icon)
                .description(why)
                .into_any_element()
        };
        let listed = page.showing.as_ref().map(|name| page.read.get(name));
        let all: Vec<&Plugin> = match &listed {
            None => page.installed.iter().filter(matches).collect(),
            Some(Some(Listed::Ready(all))) => all.iter().filter(matches).collect(),
            Some(_) => vec![],
        };
        let room = room(window);
        // So wide at least is a card; a little less in a small window, so that there are two.
        let least = if room < 900.0 { 400.0 } else { 440.0 };
        let across = ((room + BETWEEN) / (least + BETWEEN)).max(1.0) as usize;
        let row = || {
            div()
                .grid()
                .grid_cols(across as u16)
                .gap(px(BETWEEN))
                .h(px(ADDON))
                .mb(px(BETWEEN))
        };
        let body = match &listed {
            Some(None | Some(Listed::Waiting)) => {
                let tall = window.viewport_size().height;
                let lines = 0..waits::enough(tall, ADDON, BETWEEN);
                let line = |line| {
                    let all = (0..across).map(|at| waiting(line * across + at, cx));
                    row().children(all)
                };
                div().children(lines.map(line)).into_any_element()
            }
            Some(Some(Listed::Failed(why))) => nothing("The list didn't load", why.clone()),
            _ if all.is_empty() && !words.is_empty() => {
                nothing("No addon like that", "Try part of its name.".into())
            }
            _ if all.is_empty() => nothing(
                "No addons yet",
                "Add one by its link, or pick one from the lists.".into(),
            ),
            _ => {
                let lines: Vec<_> = all.chunks(across).collect();
                // The list starts some way down its page, so a little more is drawn than shows.
                let tall = px(ADDON + BETWEEN);
                let rows = virtual_rows(&page.scroll, lines.len(), tall, window).range;
                let rows = rows.start.saturating_sub(3)..rows.end;
                let (above, under) = (rows.start, lines.len() - rows.end);
                let mut drawn = vec![];
                for line in rows {
                    let mut cards = vec![];
                    for (at, one) in lines[line].iter().enumerate() {
                        let at = line * across + at;
                        cards.push(self.addon(at, one, listed.is_none(), window, cx));
                    }
                    drawn.push(row().children(cards));
                }
                div()
                    .child(div().h(tall * above as f32))
                    .children(drawn)
                    .child(div().h(tall * under as f32))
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
        let installed = format!("Installed ({})", page.installed.len());
        let mut pills = vec![pill(None, installed, cx)];
        for list in &page.lists {
            pills.push(pill(Some(&list.name), list.name.clone(), cx));
        }
        let add = Button::new("add-addon")
            .variant(ButtonVariant::Outline)
            .child(Icon::path("link.svg").size(px(16.0)))
            .child("Add by link")
            .on_click(cx.listener(|this, _, _, cx| {
                this.page.adding = true;
                this.page.wrong = None;
                cx.notify();
            }));
        let search = InputGroup::new("addon-search-box")
            .child(InputGroupAddon::new().child(Icon::new(IconName::Search).size(px(16.0))))
            .child(
                InputGroupInput::new("addon-search")
                    .placeholder("Find an addon")
                    .aria_label("Find an addon")
                    .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                        this.page.looked_for = text.to_string();
                        this.page.scroll.set_offset(gpui::Point::default());
                        cx.notify();
                    })),
            );
        let choose = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(Pills::new("addon-lists", pills))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(div().w(px(260.0)).child(search))
                    .children((!page.fixed).then_some(add)),
            );
        let note = if !self.shared.now.is_signed_in() {
            Some((
                "You aren't signed in",
                "What you add or remove here stays on this PC.",
            ))
        } else {
            page.fixed.then_some((
                "This profile can't change its addons",
                "Whoever has the account can allow it, in Profiles.",
            ))
        };
        let note = note.map(|(title, why)| Alert::new().title(title).child(why));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .children(note)
            .child(choose)
            .child(body);
        let scroll = page.scroll.clone();
        let whole = div()
            .child(body)
            .child(self.by_link(cx))
            .child(self.offer(cx))
            .child(self.farewell(cx));
        Sheet::new(whole, &scroll)
    }
}
