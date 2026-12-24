# Architecture

One Windows process, all Rust except mpv. No web view, no Node server.

```
crates/
  aiostreams/   AIOStreams' HTTP API: search, health, status. No UI, no core.
  bridge/       stremio-core on native: DesktopEnv, the app model, the runtime.
  player/       mpv: an actor thread, typed state and commands. The video window on Windows.
  app/          GPUI: windows, screens, credentials. The `stremio-zen` binary.
```

Dependencies point one way: `app` → `bridge`, `aiostreams`, `player`. The other three don't know each other or GPUI, so each can be tested alone, on Linux too.

## Pins

| What | Pin | Why |
| --- | --- | --- |
| Zen | tag `v0.57.0` of `r1nzai/Zen`, package `rinzai-zen` | It moves fast; an update is a deliberate commit |
| GPUI | rev `a5c5dc39c818a329d4ceff86c72f3946176e8348` of `r1nzai/gpui` | Exactly what Zen v0.57.0 pins. A different rev is a different library to Cargo |
| stremio-core | rev `e0b1862f` (0.72.0) of `Stremio/stremio-core`, feature `env-future-send` | Not on crates.io. Upstream, no fork |
| libmpv2 | `6` from crates.io | The crate shell-ng uses |
| Rust | 1.100.0 | What Zen's `rust-toolchain.toml` names |

## Core bridge

stremio-core is an Elm-like runtime: `Action`s in, `Effect`s run through an `Env`, `NewState(fields)` and `Event`s out.

- **AppModel** derives core's `Model` over the pieces we use: `ctx`, `continue_watching_preview`, `board`, `discover`, `library`, `search`, `meta_details`, `installed_addons`, `remote_addons`, `player` and `streaming_server`. Core's own `WebModel` (stremio-core-web, MIT) is the reference for how each is built.
- **DesktopEnv** implements `Env`:
  - `fetch`: reqwest with rustls, on our tokio runtime. JSON body only when it isn't null and the method isn't GET, anything but HTTP 200 is an error, and errors name the JSON path that failed. This is what the official web Env does (confirmed: stremio-core-web `env.rs`).
  - **Addon cache** inside `fetch`: `GET`s for catalogs, metadata and manifests are answered from disk when there's a copy, up to 7 days old, while a refresh runs behind; if the refresh differs, the bridge reloads that model. Streams, subtitles and Stremio's API are never answered from disk. Every request's time is recorded per host.
  - `get_storage` / `set_storage`: one JSON file per key in the data folder, written to a temporary file and renamed, so a crash can't leave half a file.
  - `exec_concurrent`: a tokio task. `exec_sequential`: one worker, in order, so storage writes can't overtake each other.
  - `now`: the system clock. Analytics: never sent, `flush_analytics` does nothing.
- **Start**: run core's storage migration, read its buckets, build the model, then ask for the user, addons and library from Stremio's API.
- **To the UI**: a task drains runtime events and forwards the changed fields. The app copies what a screen needs out of the model under a short read lock; it never holds core's lock while painting.

Rules from core's own AGENTS.md that matter here: an effect must never return an `Action` (it panics); watched state comes from `time_watched`, never from position.

## Threads

| Thread | Does |
| --- | --- |
| Main | GPUI, all windows, Win32 messages. Never blocks |
| tokio (2 workers) | Core's effects, AIOStreams, Trakt, images |
| storage | Core's sequential effects |
| mpv events | Waits on mpv, turns events into `PlayerState` |

GPUI has its own executor. Work from tokio reaches it through a channel that a GPUI task awaits.

## Windows

- **Main window**: normal GPUI window with Zen's custom title bar.
- **Player**: two windows moving as one, because GPUI draws with Direct3D 11 and offers no way to show mpv's picture inside its own window on Windows.
  - *Video window*: a plain Win32 window mpv draws into through its `wid` option.
  - *Overlay window*: a transparent, borderless GPUI window owned by the video window, so Windows keeps it directly above.

  Details and the traps are in [player.md](player.md). The fork's `NativeView` is macOS only; a Windows version there could replace the overlay later.

## Data on disk

`%LOCALAPPDATA%\stremio-zen\`

| Path | Holds |
| --- | --- |
| `core\*.json` | Core's storage keys. `profile` includes the Stremio session key |
| `addons\` | Addon answers, by URL hash |
| `images\` | Poster and backdrop cache, by URL hash, 1 GB cap, oldest used go first |
| `settings.json` | Our settings that aren't secret: AIOStreams address, window placement |
| `logs\` | Rolling log. URLs are logged without query or credentials |

## Credentials

- AIOStreams password, Trakt tokens: Windows Credential Manager, through the `keyring` crate. Never in a file.
- The Stremio session key lives in core's `profile` key. The official web app keeps it in browser storage the same way. Moving it to Credential Manager is phase 4 work.
- For the spike, the AIOStreams address, user id and password come from environment variables, and nothing is saved.
- Links that contain credentials (manifest URLs, debrid links) are treated as secrets: redacted in logs, in `Debug` output and in errors.
