# Browsing

What each screen does. How it looks is in [design.md](design.md); what it's judged on is in [00-bar.md](00-bar.md). Which core model feeds it is *confirmed* from stremio-web's routes.

| Screen | Core model | Must do |
| --- | --- | --- |
| Board | `continue_watching_preview`, `board` (`CatalogsWithExtra`) | Continue Watching first, then Trakt rows, then catalogs. `LoadRange` for rows in view and ahead. Next page as a row reaches its end |
| Discover | `discover` (`CatalogWithFilters`) | Type, catalog and genre; endless poster grid. Built in 0.13.0, [below](#discover) |
| Details | `meta_details` | Film or series, seasons and episodes, one main button, streams from the AIOStreams API with other addons' after them |
| Search | `search` (`CatalogsWithExtra` with a search extra) | As you type, merged best matches, then by addon |
| Library | Core's library as it is, not its `LibraryWithFilters` ([design.md](design.md#library)) | By kind, by how far it's watched, by name, five orders. Built in 0.12.0 |
| Calendar | `calendar` | Episodes by day. Built in 0.15.0, [below](#calendar) |
| Addons | The account's addons as they are; their `addon_catalog`s | See [addons.md](addons.md). Built in 0.13.0 |
| Settings | `ctx.profile.settings` and ours | Playback, sound, subtitles, look, keys. Built in 0.13.0, [below](#settings). The account has a page of its own |

**Images.** GPUI's `img` can load from a URL but keeps nothing on disk. We add a cache: memory for what's on screen, disk for the rest. Decode off the main thread at the size drawn. Cancel what scrolls away. A failed poster shows the title on a plain card.

**Saved state.** On leaving a screen keep its scroll position, filters and focus, and restore them on return. On exit save a snapshot of Board, so the next start paints it before any request.

**Offline.** Core's storage has the library, so Library and Continue Watching always open. Rows that can't load say so once, with Retry.

**Keyboard.** Arrows move between posters and rows, Enter opens, Space plays, Ctrl+K opens the command palette, `/` searches, Esc or Alt+Left goes back.

## Right click

Asked for on 2026-12-24, with a way to take something out of Continue Watching. One menu, Zen's `ContextMenu`, everywhere there's something to act on. It opens at the pointer, and from the menu key or Shift+F10 on whatever has the focus. A ring shows what it's for. Only what works now is in it.

| On | Offers |
| --- | --- |
| A poster, on Board or in Search | Play, Open details, Add to or Remove from library, Mark as watched or unwatched, and Remove from Continue watching if it's there. For a series in the library, notices of new episodes off and on (0.18.0) |
| A card in Continue Watching | The same, with Resume for Play, and for a series also its episode, as "Mark S1 E3 as watched" |
| An episode | Play or Resume, Mark as watched or unwatched. A watched one has a tick on its still |
| A release | Play, or Start caching if it isn't cached; Copy link |

**Mark as watched**, and as unwatched. Asked for on 2026-12-25: an episode, a season, a series and a film, each from its page and from the menus. Since 0.17.0. It replaces the rule that a whole series couldn't be marked.

- On a title's page: a tick beside the library's button for the film or the series, *Mark season 1 as watched* beside the seasons, and a tick on each episode.
- **A series or a season** takes the episodes that are out. Specials aren't meant by a series; a season of them can be marked by itself. Taking marks off goes for everything.
- **An episode** changes at once, as the same press takes it back. A season, a series and a film can be undone, as below. A second mark on a series makes the one before it, so undoing goes back one step.
- **What follows from it**: Continue watching goes on to the first episode that's left, or loses the title; the posters' marks, and Play, which goes on at the next that wasn't watched. A series' new episodes are no news any more once it's all watched.
- **In the account** it's core's own record (`bridge/src/marking.rs`), written and sent once, however many episodes. Core has an action for a season, but it takes those that aren't out yet, and knows only the series that's open.
- **Trakt** is told with an own Trakt app: see [trakt.md](trakt.md#rules).

**Remove from Continue watching** is also a cross on the card, shown under the pointer and when Tab reaches it.

- It does what the official web app does (*confirmed* in its source: `RewindLibraryItem`, then `DismissNotificationItem`): the saved position goes to 0 and its news of new episodes is read. It stays in the library, and no addon is told, so Trakt isn't either. The account's other devices follow.
- Playing it again brings it back.

**Undo.** Core has no way to put a position back, so nothing is sent while Undo can still be pressed. The title goes from the screen at once, the toast offers Undo for 10 seconds, longer while it's pointed at, and after 30 seconds the change goes to the account. Closing the app sends what waits; if the app is killed first, nothing has changed. Undo then restores everything exactly, since nothing was touched. Removing from the library and marking a film, a season or a series work the same way. Adding, unmarking a film and marking an episode are done at once: the same menu takes them back.

**Checks** (Linux, on a made-up account that is signed out, 2026-12-24):
- [x] The cross and the menu remove a title; the others keep their places and positions.
- [x] Undo brings it back in its place with its time left.
- [x] Closing right after removing still writes it, and it's gone after a restart.
- [x] It stays in the library, and an addon's own id finds the record kept under the IMDb one.
- [x] Tab, Enter, Shift+F10 and the arrows reach all of it.
- [x] Marks on an episode, a season, a series and a film, undone and taken back, seen on the page and on Board; the record itself in `bridge/tests/watching.rs` (0.17.0).
- [ ] *PC:* the official app and Trakt show what's expected.

## With the keyboard

Since 0.21.0 the arrows work on every page. *Seen on Linux on all of them.* In `app/src/arrows.rs`.

- **From what has the focus to the nearest thing that way.** What lies beside the way counts three times what lies along it, so Down in a row of posters goes to the one below, and Right leaves the episodes for the releases beside them. What's scrolled out of view comes into it.
- **From nothing**, Down goes to what the page is for: *Watch* in the spotlight, *Play* on a title's page, the first poster in Discover, Library and Search, and else to what's first.
- **What has its own use for them** has them first: a grid, a list, a slider, a text field, a menu. In the search box only Down leaves it.
- **Not to a button inside a card or a row** (the cross on Continue watching, *Mark as watched*, *Start caching*): somebody on their way along a row would press it. Tab reaches those, and Shift+F10 the menu that has the same.
- **Not out of a dialog**, and to the title bar only when nothing on the page is left above.
- Tab goes to the buttons of the spotlight's title that shows and not to the other five's.
- **Back** returns the focus to the poster that was opened, on Board too.

GPUI has no list of what can have the focus, so it's gone through once per press, with `focus_next` until it comes round, and the focus put back.

## Discover

Any catalog of any addon: the kind, the catalog under its addon's name, and what the addon lets it be narrowed by (genre, year). Posters in the same grid as the library's, page after page: the next one is asked for some lines before the end is in view. **See all** at a row of Board goes there. Changing the kind keeps the catalog and the genre where the addon has them for that kind too.

- If a page fails, what's there stays, and *Try again* asks for all of it again behind it.
- Three pages in a row without anything new are the end: some addons answer every page with the first (*inferred*, from the protocol: nothing says that a page is the last).
- The kind and the catalog are remembered for the next start, by the addon's id and not its link, which can hold a password.

## Calendar

Ctrl+4, or the fourth place in the title bar. In code: `app/src/calendar.rs`, `bridge/src/calendar.rs`.

- **A month**, with the posters of what comes out on each day, beside a list of what comes from today on. Pressing a day lists that day; pressing it again goes back. A narrow window, under 1000 px, has the list alone.
- **For the series in the library**, as in the official app: core asks Cinemeta's calendar catalog for up to 100 of them, the ones changed last first (*confirmed in core*).
- A series is there once a day: a season that comes at once is "S2 E1 to E8 · 8 episodes". A press opens the title at that episode.
- An episode that's been watched has a tick. One whose time is given as midnight UTC is on that day without a time: it's how a day alone is written.
- Weeks start on Sunday.
- **In another calendar** (0.18.0): *Copy link* gives the account's own calendar feed of Stremio's, as in the official app. Whoever has the link can see it.

**New episodes** are also told of by the icon beside the clock when the app is closed, since 0.19.0 ([tray.md](tray.md)). While it's open they're in Continue watching, in the marks on posters, and here.

**Checks** (Linux, made-up series, 2026-12-24):
- [x] Months back and on, days, the list, opening an episode and coming back to the same day.
- [x] From 900 to 2560 px wide. The weeks share the window's height, up to 320 px each (0.16.0).
- [ ] *PC:* the days and times are those of the official app.

## Settings

From the menu at the right, or Ctrl+comma. Everything but AIOStreams takes effect at once, also in the small player.

**Finding a setting** by its name or by another word for it: a box over the list, since 0.18.0.

**One place, one layout**, since 0.16.0. Account, Addons, Settings, Updates and Speed were pages of their own, each laid out for itself in a strip down the middle. Now all of them are entries of one list, on one layout ([design.md](design.md#settings-and-the-like)). In code: `app/src/place.rs`.

| Entry | Has |
| --- | --- |
| *Your account* | |
| Account | Who is signed in, what the account has in it, and whether AIOStreams and Trakt work, each with the way to it. Signing up, a new password, one's data and deleting the account are Stremio's own pages, opened from here (0.18.0) |
| Addons | [addons.md](addons.md) |
| AIOStreams | Its sources, debrid services and limits, and posters with ratings ([aiostreams.md](aiostreams.md#settings-and-posters)). The one that changes something elsewhere, so it has a Save |
| Trakt | Whether it's connected through the Stremio account, and an own Trakt app for more ([trakt.md](trakt.md)) |
| *Preferences* | |
| Playback | The next episode by itself, and how long before the end it's announced. Skipping intros without asking. How far the arrows go, also with Shift. Pause when minimized. Decoding on the graphics card, NVIDIA's upscaling, one's own `mpv.conf`. The clock and the loading speed. Blurring what isn't watched yet. Sound: two languages to choose by themselves; Dolby and DTS as they are, for a receiver |
| Subtitles | On by themselves, two languages, and how they look, with a line to see it on |
| Rows | The catalogs' order on Board and which are hidden, for accounts with premium ([design.md](design.md#board)) |
| Appearance | The size of everything, the posters' size (80, 100, 120 or 135%) with a poster at that size, the colour (Zen's presets), and the lines behind the pages: none, faint or clear |
| Shortcuts | All the keys, by where they work; Ctrl+/ opens it, and the player's Playback tab has its own |
| *Stremio Zen* | |
| Updates | [updates.md](updates.md) |
| Speed | Memory, times, and how fast each addon answers |
| About | The version and commit, the log, the data's folder, the licences |

What core has a setting for is kept there (`crates/bridge/src/settings.rs`). Those stay on this PC: core doesn't send settings to the account (*confirmed* in its source). The controls for sound and subtitles are the same code as the player's panel (`crates/app/src/tastes.rs`), so the two can't differ.

Settings of the official app that aren't here: the streaming server's and external players (there is no server), the interface language, Discord and the gamepad, [by decision](00-bar.md#left-out).

**Escape** closes a list or a dialog that's open, and only then leaves the page.

**Checks** (Linux and Wine, on a made-up account, 2026-12-24):
- [x] Each control changes what it says, and it's there after a restart.
- [x] The arrow keys go as far as chosen, in what's already playing. A hidden window pauses it and goes on when it's back.
- [x] Narrow and wide windows: every entry at 2560 x 1440 and at 900 x 700 (0.16.0).
- [ ] *PC:* Dolby and DTS to a receiver; decoding with and without the graphics card; minimizing.
