# Specs

Written so that someone with none of the earlier conversations can pick the work up.

| File | Covers |
| --- | --- |
| [00-bar.md](00-bar.md) | The requirement everything is judged against, and how to measure it |
| [PROGRESS.md](PROGRESS.md) | Done, next, unverified. Changes with every commit |
| [architecture.md](architecture.md) | Crates, threads, state, windows, storage, credentials |
| [design.md](design.md) | How the main screens look and behave, on Zen |
| [aiostreams.md](aiostreams.md) | The AIOStreams integration: endpoints, fields, features |
| [trakt.md](trakt.md) | The direct Trakt module |
| [addons.md](addons.md) | Stremio addon compatibility |
| [browse.md](browse.md) | Board, Discover, Details, Search, Library, Calendar, Settings |
| [profiles.md](profiles.md) | Several people with one account, and what's kept apart for each |
| [tray.md](tray.md) | What stays when the window is closed, notices of new episodes, and Stremio's links |
| [player.md](player.md) | mpv, its place in the app's window, controls, tracks, next episode |
| [updates.md](updates.md) | Updating from source |
| [review.md](review.md) | How every version is reviewed before it goes out: code, design and use |
| [review-whole.md](review-whole.md) | The design, use and architecture of the whole app, as reviewed for 0.21.0: what was wrong, what's left |
| [installer.md](installer.md) | The setup, the icon, the libmpv it ships, and making one |
| [phases.md](phases.md) | Build order, with acceptance checks |
| [WINDOWS.md](WINDOWS.md) | Building, trying and measuring on the PC |
| [decisions.md](decisions.md) | What was decided and why |

**Marks.** *Confirmed* means seen in source at the commit named, or in a test that ran. *Inferred* means read from docs or reasoned, and still to be tested. *PC* means only the Windows PC can settle it.

Sources read on 2026-12-24: stremio-core `e0b1862f` (0.72.0), stremio-core-web's env in that repo, stremio-web `6396c4ca9` (6.3.2), stremio-shell-ng `c03b69b` (5.0.31), stremio-video `46c0812` (0.5.0), AIOStreams `a5dd3b73` (2.39.2), Zen `v0.58.0`, GPUI fork `a5c5dc39`; since 0.20.0 Zen `v0.59.0` and since 0.22.2 `v0.59.1`, GPUI fork `f9747ed7`.
