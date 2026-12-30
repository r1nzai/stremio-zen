# Updating from source

The app updates from source, by a pattern that other desktop apps built on Zen already have (*confirmed* in their source, 2026-12-24): it looks at GitHub for commits it wasn't built from, says how many, and a press builds them on the PC and puts them in place. No releases, no Actions, nothing downloaded to run.

## What it does

- **Looks** 15 seconds after the start and then once an hour, by asking GitHub's public API to compare the commit the app was built from (`build.rs`) with the newest on `main`. It sends nothing else. *Look by itself* turns it off. A version that was found stays on show while the next look runs and when it fails (0.22.2): the dot, the page and its button. Beside it the page says that it couldn't look for more, why, and when it last could. Before, both took it away until the next look that worked, an hour or more later.
- **Says so** with a dot on the account's button in the title bar, a badge on Updates in its menu, and one toast, never over a film. The Updates page shows the count and what the newest commits say.
- **Nothing is fetched or built until *Update from source* is pressed.** Then the app does it itself (`crates/app/src/update/`), with no console anywhere: see [In the app](#in-the-app-without-a-terminal).
- **Builds before replacing.** The `update` profile has its own folder, `target\update`, so the running copy isn't in the linker's way. A build that fails leaves the copy there was, and stays on offer.
- **Replaces while it runs.** Windows lets a running exe be renamed, not overwritten: the old one becomes `stremio-zen.exe.old`, the new one takes its name, and if that fails the old one comes back. The new file is forced to the disk before it gets its name. The `.old` stays until the new version has shown that it opens ([below](#a-new-version-that-wont-open)); a `.new` that a cut-off swap left goes with it.
- **Never restarts by itself.** Once it's in place the page offers *Restart now*, and a toast does on any other page, or when the player is left. Else the new version is there from the next start.
- **The data folder isn't touched**, apart from `updates.json` with this page's settings and `update.log`, which each update writes anew.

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

## A new version that won't open

Since 0.22.7 (`update/trial.rs`). Before, a new version deleted the last one as nearly the first thing it did, so one that crashed as it opened left nothing to go back to, and the updater is inside the app.

- **It's on trial while there's a `.old`.** Each start with a window is counted in the data folder (`update-trial`). Closing the app as usual takes that back, and so does a minute with its window: then the `.old` is deleted.
- **The third start after two that failed puts the last version back**, before anything else is opened, and starts it. That one says so in a toast and on Updates, and keeps offering the update: a later fix comes the same way. What the failed build made stays for the next one.
- **Two updates without a start in between** keep the `.old` of the version that ran.
- **Not covered**: a program Windows can't even load, since it has to run to put the last one back. Then rename `stremio-zen.exe.old` by hand, or run the setup. A PC that's switched off within a minute of the start, twice in a row, counts as failing too. And if the last version is 0.22.6 or older, it comes back without a word.
- The icon beside the clock has no window, so its starts aren't counted.

*Tried* on Linux with a build made to crash as its window opens, over one that works, and with the Windows build under Wine, ended by force as it opened: the third start had the last version back, and it said so.

## What an update leaves

A build takes 2.1 GB of the disk (*measured* on Linux, one full build; more once a few updates have built there), in the checkout. Clearing it away was asked for on 2026-12-30. In code: `update/clean.rs`. Since 0.22.6.

**A minute after the new version starts** what it was built from goes, unless *Clear build files after an update* is off. Not while a film plays: then a minute after that at the latest. The price is that the next update builds everything again, as the first did, and the page says so. *Clear now* does it by hand, at any time but during an update.

**What goes** is `target/update` in the checkout and nothing else. Only updates build there, from the app or by the script. It's found by what's in it, not by a note of the update: a build that was begun has no exe in there until it's done, and one that isn't newer than the copy that runs has done its work. So the first start of 0.22.6 clears up after the update that brought it too, though an older version ran that one.

**What an update leaves that failed, was cancelled, or couldn't be put in place, stays**: the next goes on from there. *Clear now* takes that as well.

**What stays, whatever is pressed:**

| | Why |
| --- | --- |
| The rest of `target`: `debug`, `release` | Built by hand, by whoever works on the app. The page says how much it is |
| What Cargo downloaded (`.cargo` in the user's folder) | Every Rust project on the PC uses the same. Cargo itself clears what wasn't used for months |
| Rust's versions, and sccache's store | The same. `sccache` keeps to a size of its own |
| `update.log` | One file, written anew by each update |

**It refuses**, and the page says why, when:

- `target` or `target/update` is a link or a junction to somewhere else. Links inside are deleted, not followed.
- `CARGO_TARGET_DIR` points at that `target`: then other projects build there too. *Not noticed: the same set in Cargo's own `config.toml`.*
- The copy that runs is in there.
- Git knows a file in there as part of the source, or can't say.
- An update runs in the checkout (the same lock), a Cargo builds there (Cargo's own locks), or on Windows any file in there is in use.
- The folder has none of Cargo's locks, so it isn't Cargo's.

It's renamed first and then deleted. Cut off in between, no half of a build is left to build on, and the next start deletes the rest.

Setups aren't downloaded by the app, so there are none to clear.

## Where it differs from that pattern

| Theirs | Here | Why |
| --- | --- | --- |
| The script closes the app | The app is closed by whoever uses it | A film mustn't stop because a build finished |
| A build window | A bar in the app | Asked for, in 0.16.2 |
| A file in `.git` remembers what was installed | The app passes the commit it was built from | Right also after a `git pull` by hand |
| Needs an installed copy (one in its build folder is refused) | Works for `target\release` too, where `cargo run --release` puts it | It was run that way first |

## Checked

**0.22.6, clearing up.** Tests with real checkouts and git (`update/clean.rs`): each of the refusals above, one that was cut off, what a failed update leaves, a link in the middle, and builds of one's own beside it. In the app on Linux, with a real build of all of it: 2.1 GB gone a minute after the start, and a made-up `target/release` still there. With the Windows build under Wine, with stand-ins for git and cargo: the update, *Restart now*, the files gone a minute later; and *Clear now* with a program running from in there, which says so and leaves that one file for the next time. *PC:* all of it on real Windows, a junction above all, and what a build takes there.

**0.16.2, in the app.** Tests with real checkouts and git and a stand-in for cargo (`update/build.rs`): the new version in place, nothing new, a build that fails, a cancel that ends what the build had started, uncommitted work, another branch, unpushed commits, the old branch to `main`, a second update at once, and no GitHub. Seen on Linux at 2560 x 1440 and 900 x 700. With the Windows build under Wine, with stand-ins for git and cargo that start others: the update, *Restart now* and the old exe gone after it; a failed build, a full disk and a cancel, each with its words and the copy still whole; closing and killing the app during a build, which leave no process; and no window of any of them in the X server the whole time. *PC:* the real git, rustup and Visual Studio's linker, that no console flashes, and how much of the PC the build leaves.

**The script.** On Linux with PowerShell 7.4, a made-up repository and a stand-in for Cargo: nothing new, new commits, a build that fails, one that works, uncommitted changes, another branch, unpushed commits, a second update at once; from the old branch to `main`, with other files beside, one in the way, edits, own commits, and ahead of it; and in the app from the toast to the restarted new version. In 0.12.0 also without Git, without Rust, and with Rust in its folder but not on PATH. *PC:* Windows PowerShell 5.1, the console window, renaming the running exe, the folder picker.
