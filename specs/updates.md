# Updating from source

The app updates from source, by a pattern that other desktop apps built on Zen already have (*confirmed* in their source, 2026-12-24): it looks at GitHub for commits it wasn't built from, says how many, and a press builds them on the PC and puts them in place. No releases, no Actions, nothing downloaded to run.

## What it does

- **Looks** 15 seconds after the start and then once an hour, by asking GitHub's public API to compare the commit the app was built from (`build.rs`) with the newest on `main`. It sends nothing else. *Look by itself* turns it off. A version that was found stays on show while the next look runs and when it fails (0.22.2): the dot, the page and its button. Beside it the page says that it couldn't look for more, why, and when it last could. Before, both took it away until the next look that worked, an hour or more later.
- **Says so** with a dot on the account's button in the title bar, a badge on Updates in its menu, and one toast, never over a film. The Updates page shows the count and what the newest commits say.
- **Nothing is fetched or built until *Update from source* is pressed.** Then the app does it itself (`crates/app/src/update/`), with no console anywhere: see [In the app](#in-the-app-without-a-terminal).
- **Builds before replacing.** The `update` profile has its own folder, `target\update`, so the running copy isn't in the linker's way. A build that fails leaves the copy there was, and stays on offer.
- **Replaces while it runs.** Windows lets a running exe be renamed, not overwritten: the old one becomes `stremio-zen.exe.old`, the new one takes its name, and if that fails the old one comes back. The next start deletes the `.old`.
- **Never restarts by itself.** Once it's in place the page offers *Restart now*, and a toast does on any other page, or when the player is left. Else the new version is there from the next start.
- **The data folder isn't touched**, apart from `updates.json` with these two settings.

**`main` holds finished versions only** (since 2026-12-24). Work happens on another branch and is pushed there as it goes. `main` moves forward to a commit when that version is finished: its tests pass, it was tried as far as it can be off the PC, and PROGRESS.md says so. Never backwards, and never by force.

**A checkout from before there was a `main`** is on `claude/project-thread-i0iqq9`. Its first update takes it to `main`: git keeps files it doesn't know, and refuses rather than overwrite one. The old branch stays in the checkout as it was. If it has commits that GitHub doesn't, or edits that aren't committed, nothing moves and the reason is shown. If it's ahead of `main`, it stays until `main` has something new.

**An installed copy** ([installer.md](installer.md)) updates the same way: the build comes from the checkout, and its exe takes the place of the installed one. libmpv and the licences stay as the setup left them, and Windows' Installed apps gets the new version at the next start. **Without a checkout** the page says there's none and what to clone, rather than asking for a folder nobody has. Without Git or Rust it says which one is missing.

The checkout is the folder chosen on the page, else the one the app was built in, else `%USERPROFILE%\stremio-zen`; with none of them it says so. It's never forced: uncommitted changes, another branch, or commits GitHub doesn't have stop the update with the reason.

## In the app, without a terminal

A bar in the app, and no terminal (asked for on 2026-12-24). Since 0.16.2.

**What shows.** The Updates page has Zen's Meter with the step in words, and how far it is only when git or cargo says so. The same is a ring in the title bar on every other page, with the words in its tooltip; a press on it goes to the page.

| Step | What runs | How far |
| --- | --- | --- |
| Looking at the source folder | git, on what's there | not known |
| Getting the new version | `git fetch`, then the checkout moves | git's percentage of what it receives |
| Downloading what it's built with | `rustc -vV`, which has rustup get the version in `rust-toolchain.toml`, then `cargo fetch` | downloads of so many |
| Building it | `cargo build --profile update` | parts of so many |
| Putting it in place | the swap | a moment |

Cargo counts what was built before as done from the start (*confirmed*, 1.100): a small change begins at 632 of 640. So the count here begins at what cargo first says, and that build is "0 of 8 parts". The last part is the app itself and takes longest, which the page says, with the minutes so far. No time is guessed.

**What runs shows no window and holds nothing up** (`group.rs`). Each command starts without a console, below normal priority, in a job of its own that Windows ends with everything in it: when the command ends, on *Cancel*, and when the app ends in any way. It joins the job before it runs its first instruction, so nothing it starts can be outside.

**Nothing can ask.** A question would wait for ever, unseen. Git's prompt, its password windows, Credential Manager's window and SSH's questions are off, so what would have been asked fails with words. A download that says nothing for two and a half minutes is ended.

**Cancel, and closing the app.** Two things are finished once they're begun: moving the checkout, which would leave git's own lock behind, and the swap. Closing waits for them, and ends the rest. What was built so far is kept, so the next one goes on from there.

Since 0.19.0 closing hands the build on to the icon beside the clock, if that stays: this copy ends what runs, and the icon's goes on from there ([tray.md](tray.md#updates)).

**A failure** is a sentence that says what to do, for: no Git, no Rust, no C++ tools, a Rust that's too old, the network, a sign-in, an SSH key or a host that isn't known, a full disk, no memory left, a folder of another Windows account, and what the checkout itself doesn't allow. Anything else is the first error of git or cargo. *Open the log* has all they said (`update.log` in the data folder, without the passwords that web addresses can hold).

**The script stays**, for updating by hand and for versions up to 0.16.1, which start it in a window. Both hold the same lock.

## Where it differs from that pattern

| Theirs | Here | Why |
| --- | --- | --- |
| The script closes the app | The app is closed by whoever uses it | A film mustn't stop because a build finished |
| A build window | A bar in the app | Asked for, in 0.16.2 |
| A file in `.git` remembers what was installed | The app passes the commit it was built from | Right also after a `git pull` by hand |
| Needs an installed copy (one in its build folder is refused) | Works for `target\release` too, where `cargo run --release` puts it | It was run that way first |

## Checked

**0.16.2, in the app.** Tests with real checkouts and git and a stand-in for cargo (`update/build.rs`): the new version in place, nothing new, a build that fails, a cancel that ends what the build had started, uncommitted work, another branch, unpushed commits, the old branch to `main`, a second update at once, and no GitHub. Seen on Linux at 2560 x 1440 and 900 x 700. With the Windows build under Wine, with stand-ins for git and cargo that start others: the update, *Restart now* and the old exe gone after it; a failed build, a full disk and a cancel, each with its words and the copy still whole; closing and killing the app during a build, which leave no process; and no window of any of them in the X server the whole time. *PC:* the real git, rustup and Visual Studio's linker, that no console flashes, and how much of the PC the build leaves.

**The script.** On Linux with PowerShell 7.4, a made-up repository and a stand-in for Cargo: nothing new, new commits, a build that fails, one that works, uncommitted changes, another branch, unpushed commits, a second update at once; from the old branch to `main`, with other files beside, one in the way, edits, own commits, and ahead of it; and in the app from the toast to the restarted new version. In 0.12.0 also without Git, without Rust, and with Rust in its folder but not on PATH. *PC:* Windows PowerShell 5.1, the console window, renaming the running exe, the folder picker.
