# Profiles

Several people with one Stremio account, each with a library, addons and a history of their own. They're the official app's own profiles: what's changed here is changed there. Since 0.19.0.

They come with Stremio premium, up to as many as the account's plan says (*confirmed*: `features.profiles` in stremio-core). Without it there's nothing about them anywhere but one line in Settings.

## How Stremio has them

*Confirmed* in stremio-core `e0b1862f` and stremio-web `6396c4ca9`.

- The account's own user lists them in `premium_prefs.user_profiles`, by id: name, picture (one of twelve of Stremio's, or a Gravatar), whether there's a PIN, whether they may change addons, and whether one is locked because the plan got smaller.
- Each profile is a user of its own, with its own session key, library, addons and settings. `authenticateProfile` gives that key for the account's own one, an id and the PIN. Core keeps the account's key beside it as `master_key`, so changing needs no password.
- Core keeps the settings of whoever isn't here (`inactive_settings`), so size, languages and rows are each one's.
- The PIN is checked by Stremio's server. Without a network core checks it itself, against a hash of the one that was right last (`profile_pin.json`), so that the PC can still be unlocked. The digits aren't kept or logged.

## What's here

- **Changing**: the others are in the account menu, with their faces. A PIN is asked for in a dialog. What plays is closed first, and saved for whoever watched it.
- **Who's watching?** A page with everyone on it, before anything else is shown: when the app starts, or once nobody has used it for a time of one's choice (*On this PC*, in Settings, Profiles). While it's asked, no key, link or button leads past it.
- **Settings, Profiles**: add, change and delete. A name, a picture, a PIN, whether they may change addons, and which of the account's addons they have. Only whoever's account it is can do that. Deleting asks first and says that the library goes too.
- **Addons** of a profile that may not change them: the page says so, and has no buttons for it.

## Nothing is mixed

What this app keeps itself is each one's own, by the user's id:

| What | Where |
| --- | --- |
| Releases, subtitles and sound chosen for a title, what's being cached | `stremio_zen_choices`, and `stremio_zen_choices_of_ID` for those who aren't here |
| Posters' size, colour, filters of the library and of releases | in the same file |
| The own Trakt app's sign-in, and what's still to be sent to it | `trakt-ID.key`, `stremio_zen_trakt_later_of_ID` |
| The AIOStreams password for its settings | `aiostreams-ID.key` |
| Episodes that were told of | `stremio_zen_told_of_ID` |

Files from before 0.19.0 have no id. They go to whoever is signed in at the first start. The window's place, the volume and the small player's place are the PC's, for everyone.

An answer that comes for somebody who has left is dropped: every request remembers for whom it was asked.

## Not here

Taking another Stremio account's library into a profile, choosing a Gravatar (one that was chosen elsewhere shows), and arranging another profile's rows without changing to it. The official app has these.

## Checked

On made-up accounts only (`PROFILES=yes tools/demo.py`), on Linux, 2026-12-25: changing with a right and a wrong PIN; asking at the start and after a time; adding, changing and deleting; a film that plays while it's changed, whose position and Trakt event went to the first one; a profile that can't change addons. A test starts the bridge on the files of two people (`crates/bridge/tests/profiles.rs`). *PC:* all of it with a real account.
