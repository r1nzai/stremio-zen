//! Profiles: several people with one Stremio account, the same ones as in the official apps. To
//! Stremio each is a user of its own, with addons, a library and settings of its own, and so they
//! are to core. See `specs/profiles.md`.

use std::time::Duration;

use chrono::{DateTime, Utc};
use stremio_core::{
    runtime::msg::{Action, ActionCtx, ActionLoad, ActionProfilesManager},
    types::profile::{ProfileData, User, UserId},
};
use url::Url;

use crate::{AppModel, Bridge, DesktopEnv, Field, Plugin};

/// How many pictures Stremio has to choose from.
pub const PICTURES: u8 = 12;
/// With premium, where the account doesn't say how many. As in the official app.
const MOST: usize = 6;
pub const PIN: usize = 4;

/// Somebody who watches with this account.
#[derive(Clone, PartialEq)]
pub struct Member {
    pub id: String,
    pub name: String,
    /// One of Stremio's.
    pub picture: Option<u8>,
    /// From Gravatar, if that was chosen in another app.
    gravatar: Option<Url>,
    pub has_pin: bool,
    pub may_change_addons: bool,
    /// The account hasn't the premium any more that it was made with.
    pub locked: bool,
    /// Whose account it is, and who sees to the others.
    pub is_main: bool,
    pub is_here: bool,
}

impl Member {
    pub fn face(&self) -> Option<Url> {
        self.picture.map(face).or_else(|| self.gravatar.clone())
    }
}

/// Stremio's picture of that number.
pub fn face(picture: u8) -> Url {
    let link = format!("https://www.stremio.com/images/avatars/avatar-{picture}.png");
    Url::parse(&link).expect("it's an address")
}

/// What's asked for of Gravatar, made anew: the link is whatever was put in the account.
fn gravatar(link: &str) -> Option<Url> {
    let link = Url::parse(link).ok()?;
    let host = link.host_str()?;
    if host != "gravatar.com" && !host.ends_with(".gravatar.com") {
        return None;
    }
    let name = link.path().strip_prefix("/avatar/")?;
    let hash = name.split_once('.').map_or(name, |(hash, _)| hash);
    let fits = hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit());
    let hash = fits.then(|| hash.to_ascii_lowercase())?;
    Url::parse(&format!(
        "https://gravatar.com/avatar/{hash}?s=512&r=g&d=404"
    ))
    .ok()
}

/// What's to be different of one. None leaves it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub name: Option<String>,
    pub picture: Option<u8>,
    /// Empty takes it away.
    pub pin: Option<String>,
    pub may_change_addons: Option<bool>,
}

fn members(user: &User) -> Vec<Member> {
    let main = user.parent_id.as_ref().unwrap_or(&user.id);
    let all = user.premium_prefs.as_ref();
    let all = all.and_then(|prefs| prefs.user_profiles.as_ref());
    let member = |(id, about): (&String, &ProfileData)| Member {
        id: id.clone(),
        name: about.name.clone().unwrap_or_else(|| "Profile".into()),
        picture: about
            .avatar
            .and_then(|picture| u8::try_from(picture).ok())
            .filter(|picture| *picture < PICTURES),
        gravatar: about.gravatar.as_deref().and_then(gravatar),
        has_pin: about.has_pin.unwrap_or(false),
        may_change_addons: about.can_manage_addons.unwrap_or(true),
        locked: about.locked.unwrap_or(false),
        is_main: *id == main.0,
        is_here: *id == user.id.0,
    };
    let mut all: Vec<_> = all.into_iter().flatten().map(member).collect();
    all.sort_by(|a, b| (!a.is_main, &a.id).cmp(&(!b.is_main, &b.id)));
    all
}

impl AppModel {
    fn user(&self) -> Option<&User> {
        self.ctx.profile.auth.as_ref().map(|auth| &auth.user)
    }

    /// Everyone with this account, whose account it is first. None before there has ever been
    /// a profile.
    pub fn members(&self) -> Vec<Member> {
        self.user().map(members).unwrap_or_default()
    }

    /// Who's here now, where there are profiles.
    pub fn member(&self) -> Option<Member> {
        self.members().into_iter().find(|member| member.is_here)
    }

    pub fn may_change_addons(&self) -> bool {
        self.member().is_none_or(|member| member.may_change_addons)
    }

    /// Whether whoever is here sees to the profiles: the account has them, and is theirs.
    pub fn sees_to_profiles(&self) -> bool {
        let own = self.user().is_some_and(User::is_master_account);
        own && (self.has_profiles() || self.members().len() > 1)
    }

    /// They come with Stremio premium.
    pub fn has_profiles(&self) -> bool {
        let profile = &self.ctx.profile;
        profile.has_feature::<DesktopEnv>(|features| features.profiles > 1)
    }

    pub fn most_profiles(&self) -> usize {
        let Some(user) = self.user() else { return 1 };
        match &user.features {
            Some(features) => features.profiles as usize,
            None if self.ctx.profile.has_premium::<DesktopEnv>() => MOST,
            None => 1,
        }
    }

    /// Whether it's asked who is watching at all: there's more than one, or a PIN.
    pub fn asks_who(&self) -> bool {
        let all = self.members();
        all.len() > 1 || all.iter().any(|member| member.is_here && member.has_pin)
    }

    /// How long nobody has to touch the app until it asks again who is watching. Nothing for only
    /// as it starts, None for never.
    pub fn asks_who_after(&self) -> Option<Duration> {
        let after = self.ctx.profile.settings.profile_lock_timeout?;
        Some(Duration::from_millis(after.into()))
    }

    pub fn last_active(&self) -> Option<DateTime<Utc>> {
        self.ctx.profile.settings.profile_lock_last_activity
    }

    /// Another profile's addons, once [`Bridge::look_at_profiles`] has brought them.
    pub fn plugins_of(&self, member: &str) -> Option<Vec<Plugin>> {
        let mut all = self.profiles.profiles.iter();
        let addons = all.find(|own| own.id.0 == member)?.addons.clone()?;
        Some(addons.into_iter().map(Plugin).collect())
    }
}

impl Bridge {
    /// Changes to somebody else's addons, library and settings. The PIN is left out where there's
    /// none. `ProfileSwitched` is heard once it's done, or an error whose source is one.
    ///
    /// Whatever plays has to have been let go of before: it would be kept as the other's.
    pub fn change_to(&self, member: &Member, pin: Option<String>) {
        self.forget_searches();
        // As the official app has it: the account's own is asked for by no name.
        let by_name = pin.is_some() || !member.is_main;
        self.act(ActionCtx::SwitchProfile {
            profile_id: by_name.then(|| UserId(member.id.clone())),
            pin,
        });
    }

    /// Brings what the others' profiles hold, for the page that changes them.
    pub fn look_at_profiles(&self) {
        let everyone = ActionLoad::ProfilesManager(None);
        self.dispatch(Some(Field::Profiles), Action::Load(everyone));
    }

    pub fn leave_profiles(&self) {
        self.dispatch(Some(Field::Profiles), Action::Unload);
    }

    fn tend(&self, action: ActionProfilesManager) {
        self.dispatch(Some(Field::Profiles), Action::ProfilesManager(action));
    }

    /// With the addons of whoever makes it, or the few that Stremio starts with.
    pub fn add_profile(&self, new: Edit, with_addons: bool) {
        self.tend(ActionProfilesManager::CreateProfile {
            name: new.name,
            clone_addons: with_addons,
            pin: new.pin.filter(|pin| !pin.is_empty()),
            can_manage_addons: new.may_change_addons,
            avatar: new.picture.map(i32::from),
            gravatar_hash: None,
        });
    }

    pub fn change_profile(&self, member: &Member, edit: Edit) {
        // A picture of Stremio's doesn't show while there's one of Gravatar's.
        let other = edit.picture.is_some() && member.gravatar.is_some();
        self.tend(ActionProfilesManager::UpdateProfile {
            profile_id: UserId(member.id.clone()),
            name: edit.name,
            pin: edit.pin,
            can_manage_addons: edit.may_change_addons,
            avatar: edit.picture.map(i32::from),
            gravatar_hash: other.then(String::new),
        });
    }

    /// With all that it has seen and kept.
    pub fn remove_profile(&self, member: &Member) {
        let profile_id = UserId(member.id.clone());
        self.tend(ActionProfilesManager::DeleteProfile { profile_id });
    }

    pub fn give_addon(&self, member: &Member, Plugin(addon): Plugin, has: bool) {
        let profile_id = UserId(member.id.clone());
        self.tend(if has {
            ActionProfilesManager::InstallAddonForProfile { profile_id, addon }
        } else {
            ActionProfilesManager::UninstallAddonForProfile { profile_id, addon }
        });
    }

    pub fn ask_who_after(&self, after: Option<Duration>) {
        let after = after.map(|after| after.as_millis().try_into().unwrap_or(u32::MAX));
        self.change_settings(|settings| settings.profile_lock_timeout = after);
    }

    /// When somebody was last here, for when the app starts the next time. None for a locked one.
    pub fn note_active(&self, when: Option<DateTime<Utc>>) {
        if self.read(|model| model.last_active()) != when {
            self.change_settings(|settings| settings.profile_lock_last_activity = when);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_gravatar_for_nothing_but_a_picture() {
        let hash = "0123456789abcdefABCDEF0123456789abcdef0123456789abcdef0123456789";
        let there = gravatar(&format!("https://www.gravatar.com/avatar/{hash}.jpg?d=x"));
        let there = there.unwrap();
        assert_eq!(there.host_str(), Some("gravatar.com"));
        assert!(there.path().ends_with(&hash.to_lowercase()));
        for link in [
            format!("https://gravatar.com.example/avatar/{hash}"),
            "https://gravatar.com/avatar/12".to_owned(),
            format!("https://gravatar.com/profile/{hash}"),
        ] {
            assert_eq!(gravatar(&link), None, "{link}");
        }
    }
}
