# Reviewing the code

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

## How

1. `git diff` against the last version on `main`, all of it.
2. `cargo fmt`, `cargo test --workspace`, and clippy for Linux and for Windows, without a warning.
3. The app itself on what changed, with real shapes of data, and random clicks and keys on Linux and on the Windows build under Wine.
4. When drawing, loading or memory was touched: the figures in [PROGRESS.md](PROGRESS.md#measurements) again, with a finished build, before and after.

## The first one, of all the code

0.17.3, on 2026-12-25: every file of the app, its crates and its tools was read. What was fixed is in PROGRESS.md under that version.
