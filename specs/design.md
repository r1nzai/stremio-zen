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
┌────────────────────────────────────────────────────────┐
│ ⌂ Board            ⌕ Search films and series   (S)  — ▢ ✕ │
│                                                        │
│ content scrolls under the glass, the whole width       │
└────────────────────────────────────────────────────────┘
```

**Everything is in the title bar.** There was a side bar of 72 px too, with four icons in it. Rinzai, 2026-12-24: "isnt the sidebar really a waste of space here since we already have things to show up top?" It was: 5% of a 1320 px window for one page to go to and three that are opened now and then. Since 0.10.0 the posters have it. In code: `app/src/frame.rs`.

- **Left: the places**, in the order of Ctrl+1, 2, 3. Board now; Discover and Library stand beside it once they exist, and never before.
- **Middle: the search box**, on every page, and Ctrl+K. No Search among the places: a second way in was one too many ("search is redundant here").
- **Right: the account**, its first letter in a circle, or a figure when signed out. Its menu says who is signed in and holds Account and addons, Updates and Speed, and Settings once built. A dot on the circle says there's a new version, and so does a badge on Updates in the menu.
- **Then the window's buttons**, as wide as Windows', with its snap layouts. What's empty between all these drags the window.
- **A page with a name of its own** (a title, Account, Updates, Speed) has Back and the name after the places, which shrink to their icons and stay where they were. Back, Esc, Alt+Left and the mouse's back button leave it for the page it was opened from: from a title to Account and back is the same title, where it was.
- **Narrow**, under 972 px, the search box steps aside for a name, as an icon; pressing that or Ctrl+K brings it back. The smallest window, 720 px, has room for three places as icons, Back, a name, the icon and the account.
- The account's menu opens over the small player, wherever that is.
- What it replaces isn't lost: nothing that was in the side bar is more than one press further away, and all of it has a place in the keyboard's order.

Checked on Linux at 720, 960 and 1320 px, on every page, signed in and out. *PC:* dragging, double click, snap layouts ([WINDOWS.md](WINDOWS.md)).

- `Backdrop` behind everything. On Details, the title's backdrop replaces it.
- `Toaster` at the bottom for results of actions, never for errors that need a decision.
- Spacing in Zen's 4 px steps; 32 px page margin; Geist at 14 px, titles larger.

## Poster card (ours, in `app`)

The part seen most, so it gets the most care.

- 2:3, 168 px wide by default, setting from 132 to 220. 10 px radius, hairline border.
- At rest: artwork, and what the account knows of it ([below](#marks-on-a-poster)).
- Hover or focus: lifts 2%, border lights, title and year appear on glass at the bottom with a round **Play** and a **⋯** menu (watchlist, library, mark watched, details). Neighbours don't move.
- No poster: the title set in the card on a muted ground.
- Landscape and square shapes keep the same height in a row.

### Marks on a poster

Rinzai, 2026-12-24: "also are we not showing watched and in library markers in the home screen posters?" On every poster, on Board and in Search. Built in 0.11.0. In code: `app/src/card.rs`, and what they say in `bridge/src/marks.rs`.

| Mark | Where | Says |
| --- | --- | --- |
| A tick in a circle | Top left | Watched. For a series, nothing is left to watch |
| "S2 E5" | Top left | A series begun, and the episode it's at. "Begun" where that isn't known |
| "2 new" | Top left | A series watched to its end, and so many episodes have come since. Core looks for those only for what's in the library |
| A bar | Bottom | How far into the film, or into that episode |
| A ribbon in a circle | Top right | In the library |

- **White on nearly black glass with a light edge**, so they stand on a white poster and on a black one. Each has a shape or words of its own: nothing is said by colour alone.
- Pointing at the poster says the same in words after the year, and so does a screen reader.
- They change at once: after the menu, its Undo, an episode's tick, and while something plays in the corner.
- Worked out once after each change and kept, not with every frame, so scrolling costs no more than before.
- Continue watching has none: its cards say more already.

**A series isn't ticked after one episode.** The official app does that: core counts episodes, and it reads any count as watched (*confirmed in core*, `LibraryItem::watched`). Core's record of the episodes doesn't say how many there are. So the tick is given when its page or the player showed here that every episode that's out was watched, which is remembered until the record changes; or, for a series never opened here, when core has stopped on the last episode it saw watched and has gone on to none, or when it was marked watched as a whole. *What can be missed:* a series ticked episode by episode in the official app shows its episode until its page is opened here once.

Checked on Linux: every mark, on dark, coloured and white posters; the menu, Undo and playback. The rules for a series: `bridge/src/marks.rs` and `bridge/tests/watching.rs`.

## Board

1. **Continue Watching**: landscape cards, 16:9, episode still or backdrop, "S2 E5 · 21 min left", progress bar. Without a saved length there's no time and no bar; a title there for a new episode says so. A click plays. This row is why the app is opened, so it's on top and biggest.
2. **Up Next** and **Recommended** from Trakt (phase 6).
3. A row per catalog, each title in it once, where it came first: a history has an entry for every episode watched. Repeats in *different* rows stay. A row that's short for it asks its addon for up to 5 pages: `Carousel` without snapping to one, title on the left, See all on the right. Arrows show on hover.

No spotlight that rotates by itself.

## Details

Two panes side by side, each scrolling by itself, in a window from 1000 px wide:

- **Left**, up to 1120 px: the name, one line of facts (year, runtime, IMDb rating, genres), the main button, what it's about, then the seasons and their episodes.
- **Right**, 46% of the room, 500 to 1080 px: the releases of the film, or of the episode picked, on glass. It says which episode they're for. Picking another episode changes them in place, from the top.

**Why not one under the other** (Rinzai, 2026-12-24: "are you sure stacking the episode and sources list verically is the best move?"): it wasn't. A whole season stood between picking an episode and seeing its releases, and rows ran the full width of the window with nothing in the middle. The name and the button are in the left pane rather than across the top, so that the releases have the window's full height.

**Narrower**, one pane at a time: pressing an episode shows its releases in the list's place, and Back or Esc returns to the list, where it was. *Releases* beside the main button does the same. A film has no list to choose from, so its releases just follow under it.

- **The title bar** says the name, and under it the episode picked, year, runtime and rating, as soon as the name has scrolled off the page, or when a narrow window shows only releases. The search box stays centred, 220 to 380 px wide, and steps aside in a narrow window ([Frame](#frame)).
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

In Zen v0.57.0 (*confirmed* in its exports): Header, Toolbar, Carousel, Card, Badge, Pills, Segmented, Select, Menu, ContextMenu, Popover, Tooltip, Dialog, ConfirmDialog, Alert, Toaster, Skeleton, EmptyState, VirtualList and `virtual_rows`, PlayerBar, SeekBar, Slider, ProgressRing, Spinner, Kbd, CommandPalette, Input, Toggle, ThemeSettings, PageTransition, Motion, ImageViewer.

Ours, app-specific: poster card, continue-watching card, stream row, episode row, details hero, player overlay.

General, and missing in Zen: listed under *Zen gaps* in [PROGRESS.md](PROGRESS.md).
