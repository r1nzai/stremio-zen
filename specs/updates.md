# Updating from source

Rinzai: "lets keep our pattern of updating from source". The pattern is Kaze's and Michi's (*confirmed* in both repos' `source_update.rs`, `update.rs` and `update-from-source.ps1`, 2026-12-24): the app looks at GitHub for commits it wasn't built from, says how many, and a press builds them on the PC and puts them in place. No releases, no Actions, nothing downloaded to run.

## What it does

- **Looks** 15 seconds after the start and then once an hour, by asking GitHub's public API to compare the commit the app was built from (`build.rs`) with the newest on `main`. It sends nothing else. *Look by itself* turns it off.
- **Says so** with a dot on the account's button in the title bar, a badge on Updates in its menu, and one toast, never over a film. The Updates page shows the count and what the newest commits say.
- **Nothing is fetched or built until *Update from source* is pressed.** Then `tools/update-from-source.ps1` checks the checkout, hidden. If it can't update, the page says why in a sentence. If it can, it runs again in a console window of its own where the build shows.
- **Builds before replacing.** The `update` profile has its own folder, `target\update`, so the running copy isn't in the linker's way. A build that fails leaves the copy there was, and stays on offer.
- **Replaces while it runs.** Windows lets a running exe be renamed, not overwritten: the old one becomes `stremio-zen.exe.old`, the new one takes its name, and if that fails the old one comes back. The next start deletes the `.old`.
- **Restarts** by itself once built, unless something is playing. Then a toast offers *Restart now* when the player is left.
- **The data folder isn't touched**, apart from `updates.json` with these two settings.

**`main` holds finished versions only** (Rinzai, 2026-12-24: "Yes, create main"). Work happens on another branch and is pushed there as it goes. `main` moves forward to a commit when that version is finished: its tests pass, it was tried as far as it can be off the PC, and PROGRESS.md says so. Never backwards, and never by force.

**A checkout from before there was a `main`** is on `claude/project-thread-i0iqq9`. Its first update takes it to `main`: git keeps files it doesn't know, and refuses rather than overwrite one. The old branch stays in the checkout as it was. If it has commits that GitHub doesn't, or edits that aren't committed, nothing moves and the reason is shown. If it's ahead of `main`, it stays until `main` has something new.

**An installed copy** ([installer.md](installer.md)) updates the same way: the build comes from the checkout, and its exe takes the place of the installed one. libmpv and the licences stay as the setup left them, and Windows' Installed apps gets the new version at the next start. **Without a checkout** the page says there's none and what to clone, rather than asking for a folder nobody has. Without Git or Rust the script says which one is missing.

The checkout is the folder chosen on the page, else the one the app was built in, else `%USERPROFILE%\stremio-zen`; with none of them it says so. It's never forced: uncommitted changes, another branch, or commits GitHub doesn't have stop the update with the reason.

## Where it differs from Kaze and Michi

| Theirs | Here | Why |
| --- | --- | --- |
| The script closes the app | The app closes itself when the build is done | A film mustn't stop because a build finished |
| `.git\kaze-installed` remembers what was installed | The app passes the commit it was built from | Right also after a `git pull` by hand |
| Needs an installed copy (Kaze refuses one in its build folder) | Works for `target\release` too, where `cargo run --release` puts it | It was run that way first |

## Checked

On Linux with PowerShell 7.4, a made-up repository and a stand-in for Cargo: nothing new, new commits, a build that fails, one that works, uncommitted changes, another branch, unpushed commits, a second update at once; from the old branch to `main`, with other files beside, one in the way, edits, own commits, and ahead of it; and in the app from the toast to the restarted new version. In 0.12.0 also without Git, without Rust, and with Rust in its folder but not on PATH. *PC:* Windows PowerShell 5.1, the console window, renaming the running exe, the folder picker.
