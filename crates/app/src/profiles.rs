//! The page that sees to the profiles of the account: who there is, what they're called, and when
//! it's asked who's watching. Changing from one to another is in [`crate::who`].

use std::time::Duration;

use bridge::{Edit, Member, PICTURES, PIN, Plugin};
use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, FontWeight, IntoElement, ScrollHandle,
    SharedString, Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonTone, ButtonVariant, CodeInput, ConfirmDialog, Dialog, DialogFooter,
    Input, PressableExt, ScrollArea, Select, SelectItem, TextSize, Toggle, ZenTextExt,
};

use crate::{
    people::face,
    place::{Block, HasSheet, Sheet, columns, lines, part, titled},
    shared::{Shared, Wants},
    tastes::Setting,
};

/// As the official app has them, in minutes. Nothing is only as the app starts.
const AFTER: [(u64, &str); 7] = [
    (0, "When the app starts"),
    (5, "After 5 minutes"),
    (10, "After 10 minutes"),
    (15, "After 15 minutes"),
    (30, "After 30 minutes"),
    (60, "After an hour"),
    (24 * 60, "After a day"),
];
const FACE: f32 = 40.0;
const CHOICE: f32 = 52.0;

#[derive(Default, PartialEq)]
enum Pin {
    /// As it was.
    #[default]
    Same,
    /// The digits so far.
    New(String),
    None,
}

/// A profile as it's to be.
#[derive(Default)]
struct Form {
    /// None makes a new one.
    of: Option<Member>,
    name: String,
    picture: Option<u8>,
    pin: Pin,
    may_change_addons: bool,
    with_addons: bool,
    /// The addons that are to come or to go.
    addons: Vec<(Plugin, bool)>,
}

struct Profiles {
    /// What the others have was asked for.
    is_open: bool,
    form: Form,
    edits: bool,
    /// Goes up with each form: its fields begin with what's in it.
    forms: usize,
    /// The new PIN's field has it as it comes up.
    focus: FocusHandle,
    /// Asked about. They stay while the dialog closes.
    leaving: Option<Member>,
    leaves: bool,
}

impl Profiles {
    fn new(cx: &App) -> Self {
        Self {
            is_open: false,
            form: Form::default(),
            edits: false,
            forms: 0,
            focus: cx.focus_handle(),
            leaving: None,
            leaves: false,
        }
    }
}

impl Form {
    fn new() -> Self {
        Self {
            may_change_addons: true,
            with_addons: true,
            ..Self::default()
        }
    }

    fn of(member: Member) -> Self {
        Self {
            name: member.name.clone(),
            picture: member.picture,
            may_change_addons: member.may_change_addons,
            of: Some(member),
            ..Self::default()
        }
    }

    fn is_whole(&self) -> bool {
        let pin = match &self.pin {
            Pin::New(digits) => digits.len() == PIN,
            _ => true,
        };
        pin && !self.name.trim().is_empty()
    }

    /// What's different from how it was.
    fn edit(&self) -> Edit {
        let was = self.of.as_ref();
        let name = self.name.trim().to_owned();
        Edit {
            name: Some(name).filter(|name| was.is_none_or(|was| was.name != *name)),
            picture: self
                .picture
                .filter(|picture| was.is_none_or(|was| was.picture != Some(*picture))),
            pin: match &self.pin {
                Pin::Same => None,
                Pin::New(digits) => Some(digits.clone()),
                Pin::None => Some(String::new()),
            },
            may_change_addons: Some(self.may_change_addons)
                .filter(|may| was.is_none_or(|was| was.may_change_addons != *may)),
        }
    }
}

/// The part of Settings that shows them.
pub struct ProfilesPage {
    shared: Shared,
    pub scroll: ScrollHandle,
    profiles: Profiles,
}

impl EventEmitter<Wants> for ProfilesPage {}

impl ProfilesPage {
    pub fn new(shared: &Shared, cx: &App) -> Self {
        Self {
            shared: shared.clone(),
            profiles: Profiles::new(cx),
            scroll: ScrollHandle::new(),
        }
    }

    /// Its page is there, or isn't any more.
    pub fn open(&mut self, open: bool) {
        if self.profiles.is_open != open {
            self.profiles.is_open = open;
            if open {
                self.shared.bridge.look_at_profiles();
            } else {
                self.shared.bridge.leave_profiles();
            }
        }
    }

    fn fill_in(&mut self, form: Form, cx: &mut Context<Self>) {
        self.profiles.form = form;
        self.profiles.forms += 1;
        self.profiles.edits = true;
        cx.notify();
    }

    fn save_profile(&mut self, cx: &mut Context<Self>) {
        let form = &mut self.profiles.form;
        if !form.is_whole() {
            return;
        }
        let edit = form.edit();
        match &form.of {
            None => self.shared.bridge.add_profile(edit, form.with_addons),
            Some(member) => {
                if edit != Edit::default() {
                    self.shared.bridge.change_profile(member, edit);
                }
                for (plugin, has) in std::mem::take(&mut form.addons) {
                    self.shared.bridge.give_addon(member, plugin, has);
                }
            }
        }
        self.profiles.edits = false;
        cx.notify();
    }

    fn everyone(
        &self,
        members: &[Member],
        sees: bool,
        has: bool,
        adds: Option<Button>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Block {
        if members.is_empty() {
            let opens = Button::new("premium")
                .variant(ButtonVariant::Outline)
                .child("Open")
                .on_click(|_, _, cx| cx.open_url("https://www.stremio.com/acc-settings"));
            let (name, says) = match (self.shared.now.is_signed_in(), has) {
                (true, true) => return nobody_yet(adds, cx),
                (true, false) => (
                    "Profiles come with Stremio premium",
                    "Up to six people then have a library, a history and addons of their own.",
                ),
                (false, _) => (
                    "Sign in for profiles",
                    "They're in your Stremio account, the same in all its apps.",
                ),
            };
            let row = Setting::new(name, opens).says(says);
            return part("Profiles", vec![row], cx);
        }
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let rows: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(at, member)| {
                let photo = member.face();
                let mut says = vec![];
                if member.is_main {
                    says.push("Whose account it is");
                }
                if member.has_pin {
                    says.push("Has a PIN");
                }
                if !member.may_change_addons {
                    says.push("Can't change addons");
                }
                if member.locked {
                    says.push("Needs premium");
                }
                if member.is_here {
                    says.push("Watching now");
                }
                let one = member.clone();
                let edits = sees.then(|| {
                    Button::new(("edit-profile", at))
                        .variant(ButtonVariant::Outline)
                        .label(format!("Edit {}", member.name))
                        .child("Edit")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.fill_in(Form::of(one.clone()), cx);
                        }))
                });
                div()
                    .min_h(px(60.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .child(face(
                        &self.shared.art,
                        &member.name,
                        photo.as_ref(),
                        FACE,
                        window,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(member.name.clone()),
                            )
                            .children((!says.is_empty()).then(|| {
                                div()
                                    .text(TextSize::Sm)
                                    .text_color(muted)
                                    .child(says.join(" · "))
                            })),
                    )
                    .children(edits)
            })
            .collect();
        let note = (!sees)
            .then(|| members.iter().find(|member| member.is_main))
            .flatten()
            .map(|main| {
                div()
                    .pt(px(8.0))
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child(format!("Only {} can change them.", main.name))
            });
        let tall = 60.0 * members.len() as f32 + 140.0;
        let adds = adds.map(|adds| div().pt(px(16.0)).flex().child(adds));
        let card = titled("Profiles")
            .children(rows)
            .children(note)
            .children(adds);
        Block::new(tall, card)
    }

    fn asking(&self, sees: bool, cx: &mut Context<Self>) -> Block {
        let now = self.shared.bridge.read(|model| model.asks_who_after());
        let now = now.map_or("never".to_owned(), |now| (now.as_secs() / 60).to_string());
        let this = cx.weak_entity();
        let after = Select::new("ask-who")
            .value(Some(now))
            .disabled(!sees)
            .items(AFTER.map(|(minutes, says)| SelectItem::new(minutes.to_string(), says)))
            .item(SelectItem::new("never", "Never"))
            .on_change(move |to: &SharedString, _, cx| {
                let after = to
                    .parse()
                    .ok()
                    .map(|minutes: u64| Duration::from_secs(60 * minutes));
                let _ = this.update(cx, |this, cx| {
                    this.shared.bridge.ask_who_after(after);
                    cx.notify();
                });
            })
            .w(px(200.0));
        let row = Setting::new("Ask who's watching", after)
            .says("With a time, only once nobody has used the app for that long.");
        part("On this PC", vec![row], cx)
    }

    fn profile_form(
        &self,
        members: &[Member],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let page = &self.profiles;
        let form = &page.form;
        let this = cx.weak_entity();
        let name = match &form.of {
            None => "New profile".to_owned(),
            Some(member) => member.name.clone(),
        };
        let dialog = Dialog::new("profile-form", self.shared.now.asks(page.edits), name)
            .w(px(520.0))
            .on_open_change(move |open, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.profiles.edits = open;
                    cx.notify();
                });
            });
        let input = Input::new(("profile-name", page.forms))
            .placeholder("Name")
            .aria_label("Name")
            .max_length(40)
            .default_value(form.name.clone())
            .on_change(cx.listener(|this, text: &SharedString, _, cx| {
                this.profiles.form.name = text.to_string();
                cx.notify();
            }));
        let is_main = form.of.as_ref().is_some_and(|member| member.is_main);
        let mut rows = self.pin_settings(cx);
        if form.of.is_none() {
            let copies = switch(
                "copy-addons",
                "Copy my addons",
                form.with_addons,
                cx,
                |form, on| {
                    form.with_addons = on;
                },
            );
            rows.push(
                Setting::new("Copy my addons", copies)
                    .says("Without them it starts with Stremio's own few."),
            );
        }
        if !is_main {
            let may = switch(
                "may-change",
                "Can change addons",
                form.may_change_addons,
                cx,
                |form, on| form.may_change_addons = on,
            );
            rows.push(Setting::new("Can change addons", may));
        }
        let other = form.of.as_ref().filter(|member| !member.is_main);
        let addons = other.and_then(|member| self.addons_of(member, cx));
        let goes = other.map(|member| {
            let member = member.clone();
            Button::new("delete-profile")
                .variant(ButtonVariant::Ghost)
                .tone(ButtonTone::Negative)
                .child("Delete")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.profiles.edits = false;
                    this.profiles.leaving = Some(member.clone());
                    this.profiles.leaves = true;
                    cx.notify();
                }))
        });
        let saves = Button::new("save-profile")
            .disabled(!form.is_whole())
            .child(if form.of.is_none() { "Add" } else { "Save" })
            .on_click(cx.listener(|this, _, _, cx| this.save_profile(cx)));
        let taken = |picture| {
            let others = members
                .iter()
                .filter(|member| form.of.as_ref().is_none_or(|own| own.id != member.id));
            others.into_iter().any(|m| m.picture == Some(picture))
        };
        let pictures = (0..PICTURES).filter(|picture| !taken(*picture));
        let pictures: Vec<_> = pictures
            .map(|picture| self.picture_choice(picture, window, cx))
            .collect();
        dialog
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(input)
                    .child(div().flex().flex_wrap().gap(px(8.0)).children(pictures))
                    .child(lines(rows, cx))
                    .children(addons),
            )
            .child(
                DialogFooter::new()
                    .children(goes)
                    .child(div().flex_1())
                    .child(saves),
            )
    }

    fn picture_choice(
        &self,
        picture: u8,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = cx.theme().tokens;
        let chosen = self.profiles.form.picture == Some(picture);
        let link = bridge::face(picture);
        div()
            .id(("picture", usize::from(picture)))
            .pressable(format!("Picture {}", picture + 1), cx)
            .p(px(3.0))
            .rounded_full()
            .border_2()
            .border_color(t.primary.color(if chosen { 1.0 } else { 0.0 }))
            .child(face(&self.shared.art, " ", Some(&link), CHOICE, window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.profiles.form.picture = Some(picture);
                cx.notify();
            }))
    }

    fn pin_settings(&self, cx: &mut Context<Self>) -> Vec<Setting> {
        let page = &self.profiles;
        let form = &page.form;
        let had = form.of.as_ref().is_some_and(|member| member.has_pin);
        let sets =
            |id: &'static str, says: &'static str, to: fn() -> Pin, cx: &mut Context<Self>| {
                Button::new(id)
                    .variant(ButtonVariant::Outline)
                    .child(says)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.profiles.form.pin = to();
                        if matches!(this.profiles.form.pin, Pin::New(_)) {
                            this.profiles.focus.focus(window, cx);
                        }
                        cx.notify();
                    }))
            };
        let new = || Pin::New(String::new());
        let (control, says): (AnyElement, _) = match &form.pin {
            Pin::New(_) => {
                let field = CodeInput::new(("new-pin", page.forms))
                    .length(PIN)
                    .aria_label("PIN")
                    .track_focus(&page.focus)
                    .on_change(cx.listener(|this, digits: &SharedString, _, cx| {
                        this.profiles.form.pin = Pin::New(digits.to_string());
                        cx.notify();
                    }));
                let row = div().flex().items_center().gap(px(12.0)).child(field);
                let row = row.child(sets("keep-pin", "Cancel", || Pin::Same, cx));
                (row.into_any_element(), "Four digits.")
            }
            Pin::Same if had => {
                let row = div()
                    .flex()
                    .gap(px(8.0))
                    .child(sets("change-pin", "Change", new, cx))
                    .child(sets("drop-pin", "Remove", || Pin::None, cx));
                (row.into_any_element(), "Asked for before anyone gets in.")
            }
            Pin::Same | Pin::None => (
                sets("set-pin", "Set a PIN", new, cx).into_any_element(),
                "Nobody else gets in without it.",
            ),
        };
        vec![Setting::new("PIN", control).says(says)]
    }

    /// Which addons somebody else has, to choose from what the account's own profile has.
    fn addons_of(&self, member: &Member, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (mine, theirs) = self
            .shared
            .bridge
            .read(|model| (model.plugins(), model.plugins_of(&member.id)));
        let theirs = theirs?;
        let mut all: Vec<_> = theirs.iter().filter(|one| !one.stays()).cloned().collect();
        let more = mine.into_iter().filter(|one| !one.stays());
        all.extend(more.filter(|one| !theirs.iter().any(|had| had.is_same(one))));
        let rows: Vec<_> = all
            .into_iter()
            .enumerate()
            .map(|(at, plugin)| {
                let had = theirs.iter().any(|one| one.is_same(&plugin));
                let changes = &self.profiles.form.addons;
                let changed = changes.iter().find(|(one, _)| one.is_same(&plugin));
                let has = changed.map_or(had, |(_, has)| *has);
                let name = plugin.name().to_owned();
                let this = cx.weak_entity();
                let toggle = Toggle::new(("their-addon", at))
                    .checked(has)
                    .label(name.clone())
                    .on_change(move |on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            let changes = &mut this.profiles.form.addons;
                            changes.retain(|(one, _)| !one.is_same(&plugin));
                            if on != had {
                                changes.push((plugin.clone(), on));
                            }
                            cx.notify();
                        });
                    });
                Setting::new(name, toggle)
            })
            .collect();
        let t = cx.theme().tokens;
        // Some four of them, and half of the next to say that there are more.
        let list = ScrollArea::new("their-addons")
            .h(px((60.0 * rows.len() as f32).min(270.0)))
            .child(div().pr(px(12.0)).child(lines(rows, cx)));
        let head = div()
            .text(TextSize::Sm)
            .text_color(t.muted_foreground.color(1.0))
            .child("Addons");
        Some(div().child(head).child(list).into_any_element())
    }

    fn profile_goes(&self, cx: &mut Context<Self>) -> ConfirmDialog {
        let page = &self.profiles;
        let name = page.leaving.as_ref().map(|member| member.name.clone());
        let name = name.unwrap_or_default();
        let (this, that) = (cx.weak_entity(), cx.weak_entity());
        ConfirmDialog::new(
            "profile-goes",
            self.shared.now.asks(page.leaves),
            format!("Delete {name}?"),
            "Delete",
        )
        .description("Its library and history go too, in all your apps. This can't be undone.")
        .tone(ButtonTone::Negative)
        .on_open_change(move |open, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.profiles.leaves = open;
                cx.notify();
            });
        })
        .on_confirm(move |_, cx| {
            let _ = that.update(cx, |this, _| {
                if let Some(member) = &this.profiles.leaving {
                    this.shared.bridge.remove_profile(member);
                }
            });
        })
    }
}

impl HasSheet for ProfilesPage {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        let (members, sees, has, most) = self.shared.bridge.read(|model| {
            (
                model.members(),
                model.sees_to_profiles(),
                model.has_profiles(),
                model.most_profiles(),
            )
        });
        let adds = (sees && has).then(|| {
            Button::new("add-profile")
                .variant(ButtonVariant::Outline)
                .disabled(members.len() >= most)
                .child("Add profile")
                .on_click(cx.listener(|this, _, _, cx| this.fill_in(Form::new(), cx)))
        });
        let mut blocks = vec![self.everyone(&members, sees, has, adds, window, cx)];
        if sees && members.len() > 1 || members.iter().any(|one| one.is_here && one.has_pin) {
            blocks.push(self.asking(sees, cx));
        }
        let body = div()
            .child(columns(blocks, window))
            .child(self.profile_form(&members, window, cx))
            .child(self.profile_goes(cx));
        Sheet::new(body, &self.scroll)
    }
}

/// The account can have them, and hasn't one.
fn nobody_yet(adds: Option<Button>, cx: &mut Context<ProfilesPage>) -> Block {
    let row = Setting::new("It's only you so far", div().children(adds))
        .says("Each profile has a library, a history, addons and settings of its own.");
    part("Profiles", vec![row], cx)
}

fn switch(
    id: &'static str,
    name: &'static str,
    on: bool,
    cx: &mut Context<ProfilesPage>,
    set: fn(&mut Form, bool),
) -> Toggle {
    let this = cx.weak_entity();
    Toggle::new(id)
        .checked(on)
        .label(name)
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                set(&mut this.profiles.form, on);
                cx.notify();
            });
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_is_sent() {
        let mut form = Form::new();
        assert!(!form.is_whole());
        form.name = " Bo ".into();
        form.pin = Pin::New("12".into());
        assert!(!form.is_whole());
        form.pin = Pin::New("1234".into());
        assert!(form.is_whole());
        let new = Edit {
            name: Some("Bo".into()),
            picture: None,
            pin: Some("1234".into()),
            may_change_addons: Some(true),
        };
        assert_eq!(form.edit(), new);
    }
}
