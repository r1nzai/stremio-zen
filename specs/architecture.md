# Architecture

One Windows process, all Rust except mpv. No web view, no Node server. When the window is closed a smaller one of the same exe stays beside the clock ([tray.md](tray.md)).

```
crates/
  aiostreams/   AIOStreams' HTTP API: search, health, status. No UI, no core.
  bridge/       stremio-core on native: DesktopEnv, the app model, the runtime.
  player/       mpv, loaded when needed: typed state and commands. The picture's window on Windows.
  subtitles/    What's in a subtitle file, languages by name, and where lines fit what's heard. No player, no UI.
  trakt/        Trakt's API: signing in, scrobbling, lists. No UI, no core.
  app/          GPUI: windows, screens, credentials. The `stremio-zen` binary.
```

Dependencies point one way: `app` → `bridge`, `aiostreams`, `player`, `subtitles`, `trakt`, and `bridge` → `subtitles` for the hash. The others don't know each other or GPUI, so each can be tested alone, on Linux too.

## Pins

| What | Pin | Why |
| --- | --- | --- |
| Zen | tag `v0.59.0` of `r1nzai/Zen`, package `rinzai-zen` | It moves fast; an update is a deliberate commit |
| GPUI | rev `f9747ed7efbf0a647ed98ddd0221f723656ef8e0` of `r1nzai/gpui` | Exactly what Zen v0.59.0 pins. A different rev is a different library to Cargo |
| stremio-core | rev `e0b1862f` (0.72.0) of `Stremio/stremio-core`, feature `env-future-send` | Not on crates.io. Upstream, no fork |
| Rust | 1.100.0 | What Zen's `rust-toolchain.toml` names |

## Core bridge

stremio-core is an Elm-like runtime: `Action`s in, `Effect`s run through an `Env`, `NewState(fields)` and `Event`s out.

- **AppModel** derives core's `Model` over the pieces we use: `ctx`, `continue_watching_preview`, `board`, `discover`, `library`, `calendar`, `search`, `meta_details`, `installed_addons`, `remote_addons`, `player` and `streaming_server`. Core's own `WebModel` (stremio-core-web, MIT) is the reference for how each is built.
- **DesktopEnv** implements `Env`:
  - `fetch`: reqwest with the system's own TLS (Schannel on Windows), on our tokio runtime. JSON body only when it isn't null and the method isn't GET, anything but HTTP 200 is an error, and errors name the JSON path that failed. This is what the official web Env does (confirmed: stremio-core-web `env.rs`).
  - **Addon cache** inside `fetch`: `GET`s for catalogs, metadata and manifests are answered from disk when there's a copy, up to 7 days old, while a refresh runs behind; if the refresh differs, the bridge reloads that model. Streams, subtitles and Stremio's API are never answered from disk. Every request's time is recorded per host.
  - `get_storage` / `set_storage`: one JSON file per key in the data folder, written to a temporary file, put on the disk and renamed, so that neither a crash nor a power cut leaves half a file.
  - `exec_concurrent`: a tokio task. `exec_sequential`: one task that takes them in order, so storage writes can't overtake each other.
  - `now`: the system clock. Analytics: never sent, `flush_analytics` does nothing.
- **Start**: run core's storage migration, read its buckets, build the model, then ask for the user, addons and library from Stremio's API.
- **To the UI**: a task drains runtime events and forwards the changed fields. The app copies what a screen needs out of the model under a short read lock; it never holds core's lock while painting.

Rules from core's own AGENTS.md that matter here: an effect must never return an `Action` (it panics); watched state comes from `time_watched`, never from position.

## Threads

| Thread | Does |
| --- | --- |
| Main | GPUI, all windows, Win32 messages. Never blocks |
| tokio (2 workers) | Core's effects, AIOStreams, Trakt, images |
| tokio's blocking ones | Files: storage, pictures being decoded |
| update | An update from source, while it runs ([updates.md](updates.md)) |
| mpv events | Waits on mpv, turns events into `State` |

GPUI has its own executor. Work from tokio reaches it through a channel that a GPUI task awaits.

## The app's own crate

Since 0.22.0 each page stands alone. Before, all of them were parts of one type that held everything's state.

- **`Root`** (`root.rs`) is the window: which page shows, how it was reached, the keys, and what each page asks for. `frame.rs` is its title bar, `playing.rs` its way to the player and from one episode to the next, `called.rs` what a link from outside opens. No page knows it.
- **A page** is an entity with its own state: `BoardPage`, `DiscoverPage`, `LibraryPage`, `CalendarPage`, `SearchPage`, `TitlePage`, `AccountPage`, `AddonsPage`, `SettingsPage` (with `SourcesPage` and `ProfilesPage` in it), `UpdatesPage`, `SpeedPage`, `WhoPage`. It draws itself (`Drawn`, or `HasSheet` for those with the column of pages at the left, `place.rs`), and says with an event what it can't do by itself: `Wants`, in `now.rs`, as to open a title or go to another page. `Root::does` does it.
- **`Shared`** (`shared.rs`) is what every page is given: `bridge`, the pictures, and
  - `Now` (`now.rs`): how things stand outside of a page. Who is here, which page shows, what plays. Only the window changes it.
  - `Titles` (`menus.rs`): what's done with a title anywhere, its menu, and its marks, with *Undo*.
  - `Trakt` (`trakt.rs`), which is a page of Settings too.
  - `Finder` (`streams.rs`, `caching.rs`): releases of a film or an episode, and what a debrid service was asked to get. Whoever asks gets what's there at once, and hears `Says` when more comes.
- **`Watch`** (`watch.rs`, `watch/`) is what plays, a view of its own. It tells `Root` what happened with events (`Happened`), and knows nothing of releases: the list of others over the film (`others.rs`) is made by `Root` and given to it.
- **Tried alone**: `stage.rs` shows a page in a window of a test's own, on a made-up account. A test goes to a button with Tab, presses it and looks at what the page wants. What the keyboard can't reach fails there too.
- **What needs neither**: `look.rs` (measures, corners, colours), `card.rs`, `grid.rs`, `shelf.rs` (posters, and rows and grids of them), `arrows.rs` (the arrow keys), `art.rs` (pictures).
- **The keys** go from what has the focus outwards: a list, a slider or a grid takes its arrows first, then `Root::key` does the app's, and what's left of the arrows goes to the nearest thing that way ([browse.md](browse.md#with-the-keyboard)).

## Windows

- **Main window**: normal GPUI window with Zen's custom title bar.
- **Player**: the same window, with mpv's picture in a child window of it that GPUI draws over. It's in [player.md](player.md). The fork's `NativeView` is macOS only.
- **Picture in picture**: a small GPUI window over all others, with mpv's under it instead. The app ends with its main window, and the tray's process takes its place ([player.md](player.md#picture-in-picture)).

## Data on disk

`%LOCALAPPDATA%\stremio-zen\`

| Path | Holds |
| --- | --- |
| `core\*.json` | Core's storage keys. `profile` includes the Stremio session key |
| `addons\` | Addon answers, by URL hash |
| `art\` | Posters and backdrops as they came, by URL hash, 300 MB, oldest used go first |
| `core\stremio_zen_choices.json` | What was chosen for each title and release, and how the app was left ([design.md](design.md#whats-remembered)) |
| `core\stremio_zen_choices_of_ID.json` | The same of the profiles that aren't here ([profiles.md](profiles.md#nothing-is-mixed)) |
| `core\stremio_zen_told_of_ID.json` | Which episodes were told of ([tray.md](tray.md)) |
| `core\stremio_zen_trakt_of_ID.json` | What Trakt last said, for Board's first frame |
| `trakt-ID.key` | Trakt's tokens, encrypted |
| `aiostreams-ID.key` | AIOStreams' password, encrypted, once it was given |
| `mpv.conf` | One's own options for mpv, once it was opened from Settings |
| `running`, `updating` | The lock of the one copy that runs, and an update that goes on in the next ([tray.md](tray.md#updates)) |
| `updates.json` | Whether to look for updates, and the source folder ([updates.md](updates.md)) |
| `update.log` | What git and cargo said in the last update |
| `log.txt`, `log-before.txt` | This run's log and the last one's, with no addresses in them |
| `last-crash.txt` | Why it crashed, if it did |

## Credentials

- AIOStreams needs nothing of its own to search: the installed addon's link holds the user id and an encrypted password, and the API takes both as they are. The link is in core's `profile`, with the account's other addons. Changing its settings takes the password itself, which is asked for then and kept like Trakt's tokens, in `aiostreams-ID.key`.
- Trakt tokens: `trakt-ID.key`, encrypted for the Windows account ([trakt.md](trakt.md#signing-in)). On Linux, where the app is only developed, a file that only its owner can read.
- The Stremio session key lives in core's `profile` key. The official web app keeps it in browser storage the same way. Moving it to Credential Manager is phase 4 work.
- `STREMIO_ZEN_AIOSTREAMS` gives an addon link for one session, for testing; nothing is saved.
- Links that contain credentials (manifest URLs, debrid links) are treated as secrets: redacted in logs, in `Debug` output and in errors.

## When it goes wrong

A panic on the main thread ends the app: on Windows it can't go back through Windows' own calls. Since 0.12.1 (`app/src/crashes.rs`) its message and where it happened are written to `last-crash.txt` and `log.txt` before that, and the next start says so with a button to the file. `log.txt` starts anew each time and the one before is `log-before.txt`. *Confirmed* under Wine with a finished build: the first panic's message is there, and not only the second one that ends the app.

`request_animation_frame` and `current_view` in GPUI may only be called while drawing. In a click they panic; `refresh` is for that. This was the crash of the row's arrows: every press in 0.12.0 and before.

What's still to be written down when the window closes is written by `Root::finish`: the position, and changes that wait for their *Undo*. Until 0.12.1 it wasn't called when the window was closed by its cross, so changes of the last 30 seconds were lost.
