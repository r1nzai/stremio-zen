# Reviewing a version

The code is reviewed thoroughly, for structure, correctness, cleanliness and speed (asked for on 2026-12-25). Every version's changes are reviewed before they go to `main`: the whole difference from the last version, read line by line, and not only the parts that were worked on last. What's found is fixed in the same version, in commits apart from the features. What's too large for that is listed in [PROGRESS.md](PROGRESS.md) with the reason.

## What's looked at

**Correctness**
- What happens when it's cut off: a power cut, a closed window, a lost network, a request that never ends. Files of the account's are on the disk before they take the old one's place (`Care::Lasting`).
- What happens when two things overlap: an answer that comes after its question is out of date, a change that fails after another was made, a key let go in another window. Undo only what one did oneself.
- Nothing is decided once and for good because of one failure.
- Everything from a server has a limit on its size, and a field nobody uses isn't read: one with an unexpected value would stop the whole answer.

**Speed and memory**
- Nothing on the main thread that waits: no network, and no files while drawing.
- What's drawn is what's in view. A list that can grow past a screen or two is virtual, also on a page with other things above it (`grid::rows_below`).
- A frame doesn't work out again what hasn't changed, and doesn't copy a list to read it.
- What moves in many steps (a window, a slider) is written down once.

**Structure and cleanliness**
- One place for one thing. The same rule written twice goes into one function; a helper used by three pages doesn't live in one of them.
- A file is about one thing. Past a thousand lines without its tests, it's looked at whether it's two.
- No unused field, parameter or option. Comments are true, and stand over what they're about.
- Specs say what the code does.

**Design** (since 0.21.0; the first of the whole app is in [review-whole.md](review-whole.md))
- Every page and panel the version touches is captured again, and beside the pages it didn't touch: 2560 x 1440, 1600 x 1000 and 760 x 640.
- In each of its states: loading, empty, failed, offline, signed out, one entry, 30 of them, a name of 200 characters, no picture, a white picture, over a film.
- What's the same on two pages is in the same place and has the same size, weight and words. What loads has the shape of what comes.
- Nothing is cut off, touches, or ends in a line that isn't an edge. What's said to be glass shows what's behind it, and what's said to move is watched moving, with the pointer left where it would lie.

**Use**
- The journeys the version touches are gone through from Board to their end, with the mouse and then with the keyboard alone, and the presses counted. None gets longer without a reason that's written down.
- The same with the addons stopped halfway, and started again: the app says what's the matter, says nothing untrue, and there's a way on from there without leaving the page.
- Where the keyboard is can be seen at every step, and Back returns it to where it was.
- Every new word is read by itself: does it say what happens to somebody who has read none of this?

## How

1. `git diff` against the last version on `main`, all of it.
2. `cargo fmt`, `cargo test --workspace`, and clippy for Linux and for Windows, without a warning.
3. The app itself on what changed, with real shapes of data, and random clicks and keys on Linux and on the Windows build under Wine.
4. The app's captures and journeys, as above, on what a user would notice. What's a matter of taste goes to the owner as a choice, with pictures.
5. When drawing, loading or memory was touched: the figures in [PROGRESS.md](PROGRESS.md#measurements) again, with a finished build, before and after.

## The first one, of all the code

0.17.3, on 2026-12-25: every file of the app, its crates and its tools was read. What was fixed is in PROGRESS.md under that version.
