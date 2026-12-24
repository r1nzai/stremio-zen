# Design

Built from Zen v0.57.0 for GPUI, in Zen's own look: dark glass, hairline borders that catch the pointer's light, one accent. The artwork brings the colour; the interface stays quiet around it.

## Principles

1. **One obvious thing to press.** Every title has a single bright button, and it plays.
2. **Artwork first.** Posters and backdrops are large and never stretched. Glass sits over artwork, not instead of it.
3. **Nothing moves by surprise.** Space is held before content arrives. Skeletons have the shape of what replaces them.
4. **Instant, then animated.** An action takes effect at once; motion only explains it. Nothing waits for an animation. Reduced motion is respected.
5. **Details on demand.** The best release is chosen for you; the full list is one step away.

## Frame

```
┌──────┬──────────────────────────────────────────────┐
│      │  Board                    ⌕ Search   ◐  — ▢ ✕ │
│ side │                                                │
│ nav  │  content scrolls under a glass header          │
│ 72px │                                                │
└──────┴──────────────────────────────────────────────┘
```

- `SideNav`: 72 px of icons, 232 px with labels when the window is 1400 px or wider. Board, Discover, Library, Calendar, Addons, Settings. **No Search**: its box is in the title bar on every page, reached with Ctrl+K, and a second way in was one too many (Rinzai, 2026-12-24: "search is redundant here"). Speed and Updates sit at its foot, with a dot on Updates when there's a new version. An icon's tooltip is padded and starts clear of the bar.
- `Header` as the title bar: page name, search, window buttons. Glass, over the content.
- `Backdrop` behind everything. On Details, the title's backdrop replaces it.
- `Toaster` at the bottom for results of actions, never for errors that need a decision.
- Spacing in Zen's 4 px steps; 32 px page margin; Geist at 14 px, titles larger.

## Poster card (ours, in `app`)

The part seen most, so it gets the most care.

- 2:3, 168 px wide by default, setting from 132 to 220. 10 px radius, hairline border.
- At rest: artwork only. A thin progress bar if started, a small check if watched.
- Hover or focus: lifts 2%, border lights, title and year appear on glass at the bottom with a round **Play** and a **⋯** menu (watchlist, library, mark watched, details). Neighbours don't move.
- No poster: the title set in the card on a muted ground.
- Landscape and square shapes keep the same height in a row.

## Board

1. **Continue Watching**: landscape cards, 16:9, episode still or backdrop, "S2 E5 · 21 min left", progress bar. Without a saved length there's no time and no bar; a title there for a new episode says so. A click plays. This row is why the app is opened, so it's on top and biggest.
2. **Up Next** and **Recommended** from Trakt (phase 6).
3. A row per catalog, each title in it once, where it came first: a history has an entry for every episode watched. Repeats in *different* rows stay. A row that's short for it asks its addon for up to 5 pages: `Carousel` without snapping to one, title on the left, See all on the right. Arrows show on hover.

No spotlight that rotates by itself.

## Details

Two panes side by side, each scrolling by itself, in a window from 1072 px wide:

- **Left**, up to 1120 px: the name, one line of facts (year, runtime, IMDb rating, genres), the main button, what it's about, then the seasons and their episodes.
- **Right**, 46% of the room, 500 to 1080 px: the releases of the film, or of the episode picked, on glass. It says which episode they're for. Picking another episode changes them in place, from the top.

**Why not one under the other** (Rinzai, 2026-12-24: "are you sure stacking the episode and sources list verically is the best move?"): it wasn't. A whole season stood between picking an episode and seeing its releases, and rows ran the full width of the window with nothing in the middle. The name and the button are in the left pane rather than across the top, so that the releases have the window's full height.

**Narrower**, one pane at a time: pressing an episode shows its releases in the list's place, and Back or Esc returns to the list, where it was. *Releases* beside the main button does the same. A film has no list to choose from, so its releases just follow under it.

- **The title bar** says the name, and under it the episode picked, year, runtime and rating, as soon as the name has scrolled off the page, or when a narrow window shows only releases. The search box stays centred, 220 to 380 px wide. In a window under 972 px it steps aside for the name as an icon; pressing that or Ctrl+K brings it back.
- **The backdrop** stays put behind everything, fades into the page below and to the left, and goes dark as the page scrolls over it. Nothing is read off a bright picture.
- **Main button**: *Play*, *Resume*, or *Play S2 E5*. Beside it, small: what will play.
- Episodes: still, number and name, two lines of what happens, date. One that isn't out yet is dimmed. Double click plays.
- Later: title art, watchlist, watched marks, progress on each episode, the next one to watch brought into view.

## Stream list

One row per release, 56 px, read across like a table:

```
4K   DV  HDR10+  BluRay REMUX · HEVC · FraMeSToR     TrueHD Atmos 7.1     18.2 GB
     TorBox · Torrentio                              English, Hindi       ● Cached
```

Under 700 px the sound and the languages go in the second line, before the source. Each thing is said once.

- Resolution is large and first. HDR tags are `Badge`s. Size lines up on the right. Cached is a filled dot and a word, never colour alone.
- Above: `Pills` for Cached and 4K, with counts; HDR and language later. They hide rows and never reorder.
- The release Play best would take is marked **Best**; later, the last one used is marked **Last used**.
- AIOStreams' errors: one `Alert` above the list. Its statistics, later: a `Disclosure` below.
- Can't be played: greyed, with the reason in words.
- Only the rows in view are drawn, so 500 scroll like 5.

## Search

`Input` in the header; results fill the page while typing. *Best matches* on top as posters, films and series together, repeats merged by id. Then a row per addon. Recent searches before anything is typed. `CommandPalette` on Ctrl+K for jumping to titles, pages and actions.

## Player

- Picture edge to edge, black behind it. Controls on glass at the bottom, title at the top left, close and window buttons at the top right.
- `PlayerBar` with `SeekBar`: play, 10 s back and on, volume; time and remaining; subtitles, audio, speed, episodes, fullscreen.
- Controls and pointer fade after 2.5 s still; any movement brings them back within a frame. They stay while a menu is open or it's paused.
- Seeking shows the target time large; volume shows a small meter. No other pop-ups over the picture.
- What opens over the picture opens at the right, 420 px wide, between the two bars, and the picture plays on beside it: the episodes, the subtitles, the sound.
- Next episode: a card bottom right with the still, the name and the time until it starts.
- A button without words says what it does and its key once the pointer rests on it.
- Buffering: nothing for the first 400 ms, then a small spinner.

## States

| State | Shows |
| --- | --- |
| Loading | `Skeleton` in the final shape, after 150 ms |
| Empty | `EmptyState` with the one thing to do next |
| One part failed | An `Alert` in that part's place, with Retry; the rest works |
| AIOStreams down | A slim banner naming it, and playback that says why |
| Offline | A slim banner; Library and Continue Watching stay |
| Signed out | Board from the default addons, and a quiet Sign in |

## From Zen, and from us

In Zen v0.57.0 (*confirmed* in its exports): SideNav, Header, Toolbar, Carousel, Card, Badge, Pills, Segmented, Select, Menu, ContextMenu, Popover, Tooltip, Dialog, ConfirmDialog, Alert, Toaster, Skeleton, EmptyState, VirtualList and `virtual_rows`, PlayerBar, SeekBar, Slider, ProgressRing, Spinner, Kbd, CommandPalette, Input, Toggle, ThemeSettings, PageTransition, Motion, ImageViewer.

Ours, app-specific: poster card, continue-watching card, stream row, episode row, details hero, player overlay.

General, and missing in Zen: listed under *Zen gaps* in [PROGRESS.md](PROGRESS.md).
