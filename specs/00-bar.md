# The bar

The app has to look and work better than the current official one (asked for on 2026-12-24).

This is the requirement for the whole app. A phase isn't finished when its features exist; it's finished when the screens it touched beat the official app on the checks below, side by side on the same PC.

"The official app" is Stremio's current Windows app: stremio-shell-ng showing stremio-web in WebView2 over mpv.

## First: what's worst in the current app

How long addons take to load, the same title several times in a search, an interface with visible seams, a title bar that doesn't belong to the app, and the memory it uses (named on 2026-12-24).

These five come before everything else on this page. If one of them isn't clearly better, the app has failed its purpose.

### B1. Addon loading time

**Cause.**
- Stream results from AIOStreams arrive all at once. By default it asks every addon together and waits for all of them, so the slowest one sets the time. *Confirmed: its docs, `options.mdx`, "Ask your addons".*
- It doesn't keep stream answers either: `STREAM_CACHE_TTL` is off by default, so opening the same title again runs the whole search again. *Confirmed: `config/schema/resources.ts` and its docs.*
- stremio-core keeps no addon answers of its own. The official app has only the browser's HTTP cache, so on start each Board row waits for the network unless that cache still counts as fresh. *Confirmed: no cache in core's `addon_transport`.*
- The search starts only when the title or episode is opened. *Confirmed: `Details.tsx`.*

**What we do.**
1. *Cached first.* Catalogs, metadata and manifests are kept on disk and shown at once, however old, up to 7 days; a refresh runs behind and replaces them in place. In `DesktopEnv::fetch`, so all of core gets it.
2. *Start early.* Begin the AIOStreams search when a title opens, and for a series, for the episode you'd watch next. Also when the pointer rests on a poster's Play for 150 ms. One search at a time for guesses, and never for whole rows: each search costs the server real work.
3. *Remember results* for 10 minutes, so going back, changing release or reopening is instant. Debrid links and cached status go stale, so not longer.
4. *Each addon by itself.* Every addon's answer shows as it lands. Nothing waits for the slowest.
5. *Say who is slow.* Settings shows each addon's usual time, and AIOStreams' own statistics show its addons', so a slow one can be dropped.
6. *AIOStreams' own switch.* Its **Dynamic** fetching stops waiting once a condition is met, for example enough cached 4K results. That's the user's configuration and the app doesn't change it unasked; it can suggest it, with the trade-off that late results are missed. Its search API can't send partial results, so without Dynamic the first uncached search can't beat its slowest addon. *Confirmed.*

**Check.** On the PC, same account, both apps: Board usable (M1, M2); streams for a title never opened before, and for one opened a minute ago (M14, M15). Pass: Board under 1 s, a repeat under 100 ms, a first search no slower than the official app and faster in feel because it began before the click.

### B2. Duplicates in search

**Cause.** Core makes one list per catalog per addon that can search, and stremio-web draws each as its own row with nothing merged. *Confirmed: `catalogs_with_extra.rs`, `Search.js`.* The same film from Cinemeta, a TMDB addon and AIOStreams appears three times, often under different ids.

**What we do.** One *Best matches* list. Two results are the same title when any of these hold, tried in this order:
1. Same type and same id.
2. Same IMDb id, wherever it's written: the id itself, an IMDb link, or a default video id. *Which addons carry it with a non-IMDb id is inferred; to be checked with the account's addons.*
3. Same type, same name once case, accents, punctuation and a leading "The" are dropped, and the same year. For a series, the first year of "2008-2013".

A missing year matches only if exactly one other result has that name. Different years are never merged, so remakes stay apart. The kept entry prefers an IMDb id (every stream addon understands it), then the one with a poster and the most detail; the others are remembered as sources. Order: exact name first, then names that start with the query, then how many addons returned it and how high.

**Check.** Tests with real shapes: same film from three addons under IMDb, TMDB and Kitsu ids; a remake; a film and a series of the same name; accents. On the PC: ten searches, no title twice (M16).

### B3. Not seamless

**Cause.** Partly feel, so to be pinned down by eye on the PC. In the source: the frame, the video and the interface are three separate things layered (native window, mpv, WebView2); each route loads its state after it opens and shows placeholders first; new rows are requested 250 ms after scrolling ends. *Confirmed: shell-ng `app.rs`, `useModelState`, `useVisibleCatalogs.ts`.*

**What we do.**
- One process and one look, from title bar to player.
- A screen you've seen is there at once when you go back, where you left it: its state is kept, not loaded again.
- A poster grows into its Details page (GPUI view transitions exist in the fork), and Details' backdrop stays up as the player opens until the first frame replaces it.
- Space is held for everything before it loads. Placeholders only after 150 ms, so quick answers never flash one.
- No spinner covers a page. Ever.

**Check.** A screen recording at the display's rate of: start, scroll Board, open a title, play, close, back. No blank frame, no jump of anything already on screen, no lost scroll position (M4, M13, M17).

### B4. The title bar

**Cause.** The official shell keeps Windows' own title bar and paints it one fixed colour, `#15122B`, above an interface with its own gradient and its own floating bar. *Confirmed: shell-ng `window_helper.rs` `set_title_bar_color`.* So there are two bars, and the seam shows.

**What we do.** No Windows title bar. The app draws the whole window: Zen's `Header` is the title bar, on glass over the content, with the page name, search and the window buttons. Dragging, double click to maximise, snapping, and Windows 11's snap layouts on the maximise button must work as in any Windows app. In the player the same buttons fade with the controls.

**Check.** On the PC: drag, double click, Win+arrows, snap layouts on hover, right click for the window menu, maximised with no cut-off edge, 100%, 150% and mixed scaling, light and dark.

### B5. Memory

**Cause.** The official app is a native shell, plus WebView2, which is a full Chromium in several processes, plus a Node server that runs even when every stream is a plain link, plus mpv. *Confirmed structure: shell-ng `app.rs`, `wevbiew.rs`, `stremio_server/`.* How much each takes is for the PC to say.

**What we do.** One process: no Chromium, no Node. Then keep our own costs bounded:

| Part | Budget |
| --- | --- |
| App, GPUI, fonts, core's state | 120 MB |
| Decoded posters, only near the screen, at the size drawn | 100 MB, oldest go first |
| Everything else idle | 80 MB |
| **Idle on Board** | **300 MB** |
| mpv read-ahead while playing | 300 MB, and 50 MB behind |
| mpv decoding and frames, 4K HDR | PC, plus the video memory |
| **Playing 4K** | **800 MB** |

A decoded 168×252 poster at 150% scaling is about 380 KB, so 100 MB holds about 260 of them. Leaving the player frees mpv altogether.

**Check.** `tools/measure.ps1` adds up a whole process tree the way Task Manager does, for both apps: idle after start, after five minutes of scrolling, playing 4K, and after closing the player (M11, M12, M18).

## How the official app is built, and what that costs it

| | What it does | Source |
| --- | --- | --- |
| Start | Starts a Node process (`server.js`), waits for it to answer (up to 30 s), then loads the interface from `https://web.stremio.com/` into WebView2, behind a splash image | Confirmed: shell-ng `app.rs` `on_server_notice` → `load_webui`, `constants.rs`, `stremio_server/server.rs` |
| If the server fails | A native message box: Retry, or Cancel to quit the app, even when every stream is a plain link that never needs the server | Confirmed: `app.rs` `on_server_notice` |
| Processes | Shell + WebView2's several processes + Node + mpv in the shell | Confirmed structure; memory: PC |
| Video | mpv straight into the window, d3d11, HDR passthrough. This part is good, and ours must match it | Confirmed: shell-ng `player.rs` |

We need no Node server and no remote interface, so start time and memory are where we should win most clearly.

## Measurable targets

Measure both apps on the same PC, same network, signed in, warm disk cache unless it says cold. Take the median of five. The targets are first guesses; once the official app's numbers are in, a target that isn't clearly better than them gets tightened.

| # | Measure | Target | Official app now |
| --- | --- | --- | --- |
| M1 | Launch to a Board you can use, with cached rows shown | under 1 s | PC |
| M2 | Launch to Board, no cache | under 3 s | PC |
| M3 | Launch with no internet: Board, Library and Continue Watching from cache | works | Interface is remote, though a WebView2 cache may cover it: PC |
| M4 | Scrolling Board and a 1,000-poster grid | no frame over 16.7 ms at 60 Hz; aim for the display's own rate | PC |
| M5 | A poster coming into view from disk cache | under 50 ms, no layout shift | PC |
| M6 | Clicks from a poster to a film playing, never watched before | 1 (Play on the poster) or 2 (open, Play) | 2: open, pick a stream. No Play button is offered for something not started (confirmed: `usePrimaryAction.ts` returns none) |
| M7 | Clicks from a series poster to its next episode playing | 1 or 2 | 3 when not started: open, episode, stream (confirmed: `Details.tsx`, `usePrimaryAction.ts`). Resume is 1 from Continue Watching |
| M8 | Play pressed to first frame, cached TorBox link | no slower than the official app; under 2 s | PC |
| M9 | Pause and play by click on the video | under 50 ms | A fixed 200 ms wait, to tell a double click (confirmed: `Player.js`) |
| M10 | Arrow-key seek starts | under 50 ms after the key | 300 ms wait after the last key (confirmed: `useKeyboardSeek.ts`) |
| M11 | Memory, all processes, idle on Board | under 300 MB, and under half the official app's | PC |
| M12 | Memory and CPU, all processes, playing 4K HDR | below the official app | PC |
| M13 | Resize, maximise, fullscreen and moving between monitors while playing | overlay and video never visibly apart; no flash | One window there: PC |
| M14 | Streams for a title never opened before | no slower, and started before the click | PC |
| M15 | Streams for a title opened in the last 10 minutes | under 100 ms | Searches again (AIOStreams keeps nothing by default, confirmed) |
| M16 | Same title twice in search results | never | One row per catalog, repeats included (confirmed) |
| M17 | Going back to a screen | next frame, same position | PC |
| M18 | Memory an hour after start, and after closing the player | within 10% of idle | PC |

## Screen by screen

"Falls short" is judged against what we want, from the source. Anything about feel needs the PC and is marked.

### Board
- **Now.** A spotlight on top, Continue Watching, then a row per catalog. Rows load as they come near, 250 ms after scrolling stops, five rows ahead (confirmed: `Board.js`, `useVisibleCatalogs.ts`).
- **Falls short.** Scrolling quickly reaches rows that haven't been asked for yet. Order is addon order, with nothing drawn from what you watch.
- **Ours must.** Show the last Board instantly from disk and refresh in place; load ahead while scrolling, not after; put Continue Watching and Trakt's Up Next and Recommended first; offer Play on each poster.

### Details
- **Now.** Hero, then episodes or streams. The one main button is Resume, only for something already started (confirmed).
- **Falls short.** To start something new you always read a stream list and choose.
- **Ours must.** Always have one main button that plays: Play best, Resume, or Play S2 E5. Streams are there when wanted, never in the way.

### Stream list
- **Now.** Streams grouped by addon. Each is a name, a free-text description from the addon, and any badges; the only filter is which addon (confirmed: `Streams.tsx`, `Stream.tsx`). Badges are new in core 0.72.0 and AIOStreams 2.39.2 doesn't send them (confirmed: no use in its source).
- **Falls short.** Resolution, size, audio and cached status are buried in text whose format changes by addon. All rows are drawn at once.
- **Ours must.** Read as a table at a glance: resolution, HDR, audio, size, group, cached. Filter in one tap. Keep AIOStreams' order. Stay smooth with 500 results.

### Search
- **Now.** A row per catalog that answers (confirmed: `Search.js`).
- **Falls short.** The same title repeats across rows, and a slow addon's placeholder stays in the middle of the page.
- **Ours must.** One merged best-match list first, results as they arrive without moving what's under the pointer, Play from the result.

### Library, Discover
- **Now.** Poster grids with type and sort menus.
- **Ours must.** Scroll without a dropped frame at any size, remember filters and position on return.

### Player
- **Now.** Controls hide after 3 s (confirmed). Intro and outro skipping, next-episode popup, subtitle and audio menus, speed, statistics, casting, picture in picture (confirmed: `src/routes/Player`).
- **Falls short.** The click and seek waits above. Next episode depends on an addon stream with the same binge group (confirmed: core `is_binge_match`); otherwise it goes back to the stream list.
- **Ours must.** React at once. Match its video quality (same mpv path). Always find a next episode when AIOStreams has any playable result. Pick your audio and subtitle language before the first frame. Say in words why something won't play, with the next-best release one tap away.

### Errors
- **Now.** A server failure stops the app (above). A failed stream shows an error over the player.
- **Ours must.** Never block the app for one service. Say which part is down (AIOStreams, TorBox, Stremio, Trakt) and what still works.

### What we don't try to match
Casting, downloads, live TV guide, user profiles, gamepad, external players, raw torrents. The official app has them; they aren't needed for this install (see [decisions.md](decisions.md)). If one is missed, it goes into a phase.

## Looks

Judged by eye, side by side, by whoever uses it. What the design must do is in [design.md](design.md). Checks that aren't taste:

- Every state is designed: loading, empty, error, offline, long titles, missing poster.
- Nothing jumps when content arrives.
- One focus ring, visible everywhere, and every action reachable from the keyboard.
- Text over artwork stays readable on a white and on a black poster.

