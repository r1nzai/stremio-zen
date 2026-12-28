//! Who's watching: the profiles of the account, and changing from one to another. Nothing of one
//! stays for the next. See `specs/profiles.md`.

use std::time::Duration;

use bridge::{Member, PIN};
use chrono::{DateTime, TimeDelta, Utc};
use gpui::{
    AnyElement, Context, EventEmitter, FocusHandle, FontWeight, IntoElement, SharedString, Task,
    Window, div, prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonVariant, CodeInput, Dialog, Icon, IconName, MenuEntry, MenuItem,
    PressableExt, Spinner, TextSize, Toast, Tone, ZenTextExt,
};

use crate::{
    look::round_card,
    people::face,
    shared::{Drawn, Page, Section, Shared, Wants},
};

/// How often it's looked at whether anybody is still there.
const LOOKS: Duration = Duration::from_secs(20);
/// Addons that don't come in this time are shown as they come.
const PATIENCE: Duration = Duration::from_secs(4);
const FACE: f32 = 112.0;

struct Who {
    /// Nothing else shows until somebody has said who they are.
    locked: bool,
    /// Where it goes on if it's the same person.
    behind: Page,
    /// Whose PIN is asked for. They stay while the dialog closes.
    asked: Option<Member>,
    asks: bool,
    /// Goes up with each try: the field starts empty again.
    tries: usize,
    wrong: Option<String>,
    focus: FocusHandle,
    /// By id: Stremio has been asked to change to them.
    going: Option<String>,
    /// It's them now, and their addons are on their way.
    waits: Option<Task<()>>,
    /// It's somebody else than before.
    other: bool,
    _looks: Task<()>,
}

impl Who {
    fn new(window: &Window, cx: &mut Context<WhoPage>) -> Self {
        Self {
            locked: false,
            behind: Page::Board,
            asked: None,
            asks: false,
            tries: 0,
            wrong: None,
            focus: cx.focus_handle(),
            going: None,
            waits: None,
            other: false,
            _looks: cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(LOOKS).await;
                    let looked =
                        this.update_in(cx, |this, window, cx| this.is_anyone_there(window, cx));
                    if looked.is_err() {
                        return;
                    }
                }
            }),
        }
    }

    fn is_going(&self) -> bool {
        self.going.is_some()
    }
}

/// Whether it's asked who is there as the app starts: `after` is how long it goes without asking
/// once nobody touches it.
fn asks_at_start(after: Option<Duration>, last: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    let Some(after) = after else { return false };
    last.is_none_or(|last| !(last <= now && now - last < span(after)))
}

fn span(duration: Duration) -> TimeDelta {
    TimeDelta::from_std(duration).unwrap_or(TimeDelta::MAX)
}

/// The page that asks, and the dialog for a PIN.
pub struct WhoPage {
    shared: Shared,
    who: Who,
}

impl EventEmitter<Wants> for WhoPage {}

impl WhoPage {
    pub fn new(shared: &Shared, window: &Window, cx: &mut Context<Self>) -> Self {
        Self {
            shared: shared.clone(),
            who: Who::new(window, cx),
        }
    }

    /// As the app starts: asks who it is, if there's more than one it could be. Whether it does.
    pub fn ask_at_start(&mut self) -> bool {
        let (asks, after, last) = self.shared.bridge.read(|model| {
            (
                model.asks_who(),
                model.asks_who_after(),
                model.last_active(),
            )
        });
        self.who.locked = asks && asks_at_start(after, last, Utc::now());
        self.who.locked
    }

    /// After how long without anybody it asks again, if it does.
    fn locks_after(&self) -> Option<TimeDelta> {
        let after = self
            .shared
            .bridge
            .read(|model| model.asks_who_after().filter(|_| model.asks_who()))?;
        (!after.is_zero()).then(|| span(after))
    }

    fn is_anyone_there(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = &self.shared.now;
        if now.watch().is_some_and(|watch| !watch.read(cx).is_paused()) {
            now.touch();
        }
        let gone = |after| Utc::now() - now.touched() > after;
        if !self.who.locked && self.locks_after().is_some_and(gone) {
            self.shared.let_go(window, cx);
            cx.emit(Wants::AskWho);
        }
    }

    /// For the next start, before the app closes.
    pub fn note_active(&self) {
        if self.locks_after().is_some() {
            let touched = (!self.who.locked).then_some(self.shared.now.touched());
            self.shared.bridge.note_active(touched);
        }
    }

    /// It's asked who's watching. Without an answer it stays so, if it's `locked`. `behind` is the
    /// page that it goes on at if it's the same person.
    pub fn ask(&mut self, locked: bool, behind: Page) {
        if behind != Page::Who {
            self.who.behind = behind;
        }
        self.who.locked |= locked;
    }

    /// Where it was before it was asked, if there's a way back there.
    pub fn behind(&self) -> Option<Page> {
        (!self.who.locked && !self.who.is_going()).then_some(self.who.behind)
    }

    pub fn pick_member(&mut self, member: &Member, window: &mut Window, cx: &mut Context<Self>) {
        if member.locked || self.who.is_going() {
            return;
        }
        if member.has_pin {
            self.who.asked = Some(member.clone());
            self.who.asks = true;
            self.who.wrong = None;
            self.who.tries += 1;
        } else if member.is_here {
            self.arrive(cx);
        } else {
            self.change_to(member.clone(), None, window, cx);
        }
        cx.notify();
    }

    fn change_to(
        &mut self,
        member: Member,
        pin: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shared.let_go(window, cx);
        self.shared.bridge.change_to(&member, pin);
        self.who.going = Some(member.id);
        self.who.wrong = None;
        cx.notify();
    }

    /// Stremio says it's them. They're shown their own once their addons are here.
    pub fn is_them(&mut self, cx: &mut Context<Self>) {
        self.who.asks = false;
        if self.shared.bridge.read(|model| !model.addons().is_empty()) {
            return self.arrive(cx);
        }
        self.who.waits = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, cx| this.arrive(cx));
        }));
        cx.notify();
    }

    pub fn addons_came(&mut self, cx: &mut Context<Self>) {
        if self.who.waits.is_some() {
            self.arrive(cx);
        }
    }

    /// It wasn't them, or Stremio couldn't say.
    pub fn isnt_them(&mut self, why: String, window: &mut Window, cx: &mut Context<Self>) {
        self.who.going = None;
        if self.who.asks {
            self.who.wrong = Some(why);
            self.who.tries += 1;
        } else {
            Toast::new("The profile didn't change")
                .description(why)
                .tone(Tone::Negative)
                .show(window, cx);
        }
        cx.notify();
    }

    fn arrive(&mut self, cx: &mut Context<Self>) {
        let who = &mut self.who;
        (who.locked, who.going, who.waits) = (false, None, None);
        let other = std::mem::take(&mut who.other);
        self.shared.now.touch();
        cx.emit(Wants::Arrived { other });
    }

    /// Somebody else is signed in now than a moment ago, or nobody.
    pub fn is_another(&mut self) {
        self.who.other = true;
        if !self.shared.now.is_signed_in() {
            // Nobody is there to be asked.
            (self.who.locked, self.who.going, self.who.other) = (false, None, false);
        }
    }

    pub fn is_locked(&self) -> bool {
        self.who.locked
    }

    pub fn is_going(&self) -> bool {
        self.who.is_going()
    }

    /// The others, in the account's menu.
    pub fn others(&self, window: &Window, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let members = self.shared.bridge.read(|model| model.members());
        let mut others = vec![];
        for member in members.into_iter().filter(|member| !member.is_here) {
            let face = face(
                &self.shared.art,
                &member.name,
                member.face().as_ref(),
                20.0,
                window,
                cx,
            );
            // Larger than the other entries' icons, with its name in line with theirs.
            let face = div().size(px(16.0)).child(div().m(px(-2.0)).child(face));
            let this = cx.weak_entity();
            others.push(
                MenuItem::new(member.name.clone())
                    .icon(face)
                    .disabled(member.locked)
                    .on_select(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.pick_member(&member, window, cx));
                    })
                    .into(),
            );
        }
        others
    }

    pub fn pin_dialog(&self, window: &Window, cx: &mut Context<Self>) -> Dialog {
        let who = &self.who;
        let this = cx.weak_entity();
        let name = who.asked.as_ref().map(|member| member.name.clone());
        let name = name.unwrap_or_default();
        let dialog = Dialog::new(
            "pin",
            self.shared.now.asks(who.asks),
            format!("{name}'s PIN"),
        )
        .w(px(360.0))
        .initial_focus(&who.focus)
        .on_open_change(move |open, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.who.asks = open;
                cx.notify();
            });
        });
        let Some(member) = &who.asked else {
            return dialog;
        };
        let t = cx.theme().tokens;
        let face = face(
            &self.shared.art,
            &member.name,
            member.face().as_ref(),
            72.0,
            window,
            cx,
        );
        let id = SharedString::from(format!("pin-{}", who.tries));
        let picked = member.clone();
        let field = CodeInput::new(id)
            .length(PIN)
            .aria_label("PIN")
            .track_focus(&who.focus)
            .disabled(who.is_going())
            .invalid(who.wrong.is_some())
            .on_complete(cx.listener(move |this, pin: &SharedString, window, cx| {
                this.change_to(picked.clone(), Some(pin.to_string()), window, cx);
            }));
        dialog.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(20.0))
                .child(face)
                .child(field)
                .child(
                    // As high without words: the dialog doesn't jump.
                    div()
                        .h(px(20.0))
                        .text(TextSize::Sm)
                        .text_color(t.destructive.color(1.0))
                        .children(who.wrong.clone())
                        .children(who.is_going().then(|| Spinner::new().size(px(16.0)))),
                ),
        )
    }
}

impl Drawn for WhoPage {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let members = self.shared.bridge.read(|model| model.members());
        let going = self.who.going.clone();
        let faces: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(at, member)| {
                let face = face(
                    &self.shared.art,
                    &member.name,
                    member.face().as_ref(),
                    FACE,
                    window,
                    cx,
                );
                let there = going.as_ref() == Some(&member.id);
                let chosen = member.clone();
                div()
                    .id(("who", at))
                    .pressable(member.name.clone(), cx)
                    .w(px(FACE + 48.0))
                    .py(px(20.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.0))
                    .rounded(round_card(cx))
                    .hover(|s| s.bg(t.tint.color(0.06)))
                    .when(member.locked, |one| one.opacity(0.5))
                    .child(face)
                    .child(
                        div()
                            .max_w_full()
                            .px(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .truncate()
                                    .text(TextSize::Base)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(member.name.clone()),
                            )
                            .children(
                                member
                                    .has_pin
                                    .then(|| Icon::new(IconName::Lock).size(px(14.0)).color(muted)),
                            )
                            .children(there.then(|| Spinner::new().size(px(14.0)))),
                    )
                    .children(member.locked.then(|| {
                        div()
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .child("Needs premium")
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_member(&chosen, window, cx);
                    }))
            })
            .collect();
        let quiet = |id: &'static str, says: &'static str| {
            Button::new(id).variant(ButtonVariant::Ghost).child(says)
        };
        let sees = self.shared.bridge.read(|model| model.sees_to_profiles());
        let changes = (sees && !self.who.locked).then(|| {
            quiet("change-profiles", "Change profiles")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Settings(Section::Profiles))))
        });
        let leaves = quiet("who-leaves", "Sign out")
            .on_click(cx.listener(|this, _, window, cx| this.shared.sign_out(window, cx)));
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(36.0))
            .child(
                div()
                    .text(TextSize::Xl3)
                    .font_weight(FontWeight::SEMIBOLD)
                    .tracking_tight()
                    .child("Who's watching?"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(12.0))
                    .max_w(px(1040.0))
                    .children(faces),
            )
            .child(div().flex().gap(px(8.0)).children(changes).child(leaves))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_at_the_start_unless_somebody_was_just_here() {
        let now = Utc::now();
        let ago = |minutes| Some(now - TimeDelta::minutes(minutes));
        let after = |minutes: u64| Some(Duration::from_secs(60 * minutes));
        // Each time, whenever it was.
        assert!(asks_at_start(after(0), ago(0), now));
        assert!(asks_at_start(after(15), ago(20), now));
        assert!(!asks_at_start(after(15), ago(10), now));
        assert!(asks_at_start(after(15), None, now));
        // The clock was set back.
        assert!(asks_at_start(after(15), ago(-60), now));
        assert!(!asks_at_start(None, None, now));
    }
}
