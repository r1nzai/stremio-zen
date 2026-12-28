//! Who's watching: the profiles of the account, and changing from one to another. Nothing of one
//! stays for the next. See `specs/profiles.md`.

use std::time::Duration;

use bridge::{Followed, Member, PIN};
use chrono::{DateTime, TimeDelta, Utc};
use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, IntoElement, SharedString, Task, Window, div,
    prelude::*, px,
};
use zen::{
    ActiveTheme, Button, ButtonVariant, CodeInput, Dialog, Icon, IconName, MenuEntry, MenuItem,
    PressableExt, Spinner, TextSize, Toast, Tone, ZenTextExt,
};

use crate::{
    addons::Addons,
    calendar::CalendarPage,
    discover::Discover,
    library::Library,
    look::round_card,
    people::face,
    remembered::{change_habits, habits},
    root::{Page, Root},
    settings::{Section, wear},
    sources::Sources,
    trakt::Trakt,
    zoom,
};

/// How often it's looked at whether anybody is still there.
const LOOKS: Duration = Duration::from_secs(20);
/// Addons that don't come in this time are shown as they come.
const PATIENCE: Duration = Duration::from_secs(4);
const FACE: f32 = 112.0;

pub struct Who {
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
    /// Goes up when that happens.
    since: Since,
    /// When somebody was last here.
    pub touched: DateTime<Utc>,
    _looks: Task<()>,
}

/// Tells whoever is here from whoever was before them. An answer that comes for somebody who has
/// left isn't for the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Since(usize);

impl Who {
    pub fn new(window: &Window, cx: &mut Context<Root>) -> Self {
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
            since: Since::default(),
            touched: Utc::now(),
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

    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn since(&self) -> Since {
        self.since
    }

    pub fn is_going(&self) -> bool {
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

impl Root {
    /// As the app starts: asks who it is, if there's more than one it could be.
    pub fn ask_at_start(&mut self) {
        let (asks, after, last) = self.bridge.read(|model| {
            (
                model.asks_who(),
                model.asks_who_after(),
                model.last_active(),
            )
        });
        if asks && asks_at_start(after, last, Utc::now()) {
            self.who.locked = true;
            self.page = Page::Who;
        }
    }

    /// After how long without anybody it asks again, if it does.
    fn locks_after(&self) -> Option<TimeDelta> {
        let after = self
            .bridge
            .read(|model| model.asks_who_after().filter(|_| model.asks_who()))?;
        (!after.is_zero()).then(|| span(after))
    }

    fn is_anyone_there(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let plays = |watch: &gpui::Entity<crate::watch::Watch>| !watch.read(cx).is_paused();
        if self.watch.as_ref().is_some_and(plays) {
            self.who.touched = Utc::now();
        }
        let gone = |after| Utc::now() - self.who.touched > after;
        if !self.who.locked && self.locks_after().is_some_and(gone) {
            self.let_go(window, cx);
            self.ask_who(true, window, cx);
        }
    }

    /// For the next start, before the app closes.
    pub fn note_active(&self) {
        if self.locks_after().is_some() {
            let touched = (!self.who.locked).then_some(self.who.touched);
            self.bridge.note_active(touched);
        }
    }

    /// The page that asks who's watching. Without an answer it stays, if it's `locked`.
    pub fn ask_who(&mut self, locked: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Who {
            self.who.behind = self.page;
        }
        self.who.locked |= locked;
        self.page = Page::Who;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Back to where it was before it was asked.
    pub fn back_from_who(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Who || self.who.locked || self.who.is_going() {
            return;
        }
        self.page = self.who.behind;
        self.read_page();
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Whatever is still to be written down is this person's, and is before anybody else comes.
    pub fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.next = None;
        if let Some(watch) = self.watch.clone() {
            watch.update(cx, |watch, cx| watch.end(window, cx));
        }
        self.change_all_now();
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
            self.arrive(window, cx);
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
        self.let_go(window, cx);
        self.bridge.change_to(&member, pin);
        self.who.going = Some(member.id);
        self.who.wrong = None;
        cx.notify();
    }

    /// Stremio says it's them. They're shown their own once their addons are here.
    pub fn is_them(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.who.asks = false;
        if self.bridge.read(|model| !model.addons().is_empty()) {
            return self.arrive(window, cx);
        }
        self.who.waits = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update_in(cx, |this, window, cx| this.arrive(window, cx));
        }));
        cx.notify();
    }

    pub fn addons_came(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.who.waits.is_some() {
            self.arrive(window, cx);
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

    fn arrive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let who = &mut self.who;
        (who.locked, who.going, who.waits) = (false, None, None);
        who.touched = Utc::now();
        if std::mem::take(&mut who.other) {
            self.go(Page::Board, window, cx);
        } else {
            self.back_from_who(window, cx);
        }
        self.open_waiting_link(window, cx);
    }

    /// Reads all of it again if somebody else is signed in than a moment ago.
    pub fn follow_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let followed = self.bridge.follow_account();
        if followed == Followed::Same {
            return;
        }
        if followed == Followed::First {
            change_habits(&self.bridge, |habits| habits.knows_spotlight = false);
        }
        if followed == Followed::New {
            // A new one begins with what the app looks like now, as with core's own settings.
            let now = self.settings.habits().clone();
            change_habits(&self.bridge, |habits| {
                (habits.posters, habits.colour) = (now.posters, now.colour);
                habits.lines = now.lines;
            });
        }
        self.who.since.0 += 1;
        self.begin_spotlight();
        let folder = self.settings.folder().to_owned();
        let whose = self.bridge.whose();
        self.trakt.leave();
        self.trakt = Trakt::new(&self.bridge, &folder);
        self.sources = Sources::new(&folder, &whose);
        self.library = Library::new(self.bridge.ours().library, habits(&self.bridge));
        self.library_typed += 1;
        self.bridge.leave_discover();
        self.discover = Discover::default();
        self.calendar = CalendarPage::default();
        self.addon_page = Addons::default();
        self.account.begin_again();
        self.fill_search("", cx);
        self.title = None;
        self.leave_steps();
        self.found.clear();
        self.marks.borrow_mut().clear();
        self.board.begin_again();
        self.forget_caching();
        self.go_on_caching(window, cx);
        self.read_settings();
        self.zoom = zoom::of(&self.bridge);
        wear(self.settings.habits(), cx);
        self.rate_posters(cx);
        self.read_profile();
        self.refresh_trakt(Duration::ZERO, cx);
        self.who.other = true;
        if self.email.is_none() {
            // Nobody is there to be asked.
            (self.who.locked, self.who.going, self.who.other) = (false, None, false);
            if self.page == Page::Who {
                self.go(Page::Account, window, cx);
            }
        }
        if !matches!(self.page, Page::Who) && !self.page.is_in_the_menu() {
            self.go(Page::Board, window, cx);
        }
    }

    pub fn who_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let members = self.bridge.read(|model| model.members());
        let going = self.who.going.clone();
        let faces: Vec<_> = members
            .iter()
            .enumerate()
            .map(|(at, member)| {
                let face = face(
                    &self.art,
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
        let sees = self.bridge.read(|model| model.sees_to_profiles());
        let changes = (sees && !self.who.locked).then(|| {
            quiet("change-profiles", "Change profiles").on_click(cx.listener(
                |this, _, window, cx| this.open_settings(Some(Section::Profiles), window, cx),
            ))
        });
        let leaves = quiet("who-leaves", "Sign out")
            .on_click(cx.listener(|this, _, window, cx| this.sign_out(window, cx)));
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

    /// The others, in the account's menu.
    pub fn others(&self, window: &Window, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let members = self.bridge.read(|model| model.members());
        let mut others = vec![];
        for member in members.into_iter().filter(|member| !member.is_here) {
            let face = face(
                &self.art,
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
        let dialog = Dialog::new("pin", self.asks(who.asks), format!("{name}'s PIN"))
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
            &self.art,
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
