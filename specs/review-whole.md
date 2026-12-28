# The app as a whole: design, use and architecture

Reviewed on 2026-12-28, on 0.20.3, because every earlier check went page by page as things were built, and faults between the pages got past them. [review.md](review.md) has what's repeated for every version from now on.

**How.** The app on the made-up account of `tools/demo.py`, in about 80 captures: every page, panel and menu at 2560 x 1440, 1600 x 1000 and 760 x 640, and empty, signed out, offline, with a failing addon, with 30 catalogs, with very long names, without pictures, and over a film. Then the journeys below, once with the mouse and once with the keyboard alone, their steps counted. Then the code against [architecture.md](architecture.md): what imports what, who owns what, and how long the files are. What was left as a choice is in 0.22.0. Each list goes from what's noticed most, or costs most later, to the least.

All of it is *confirmed* on Linux unless it says otherwise. **Fixed** means in 0.21.0, and seen working there.

## Design

| | What | Where it was seen | |
| --- | --- | --- | --- |
| D1 | The names of the pages lost their words and moved together on a title's page and in Settings, also in a window of 2560 px with room for all of them. The way round the app changed place with every page | Board beside Settings | Fixed in part: they still lost their words under 1900 px on a title's page, and moved by 4 px beside Back at any width. Fixed in 0.22.1, and a test compares all pages |
| D2 | Names on posters stood on three heights in one row: 12, 16 or 20 px from the edge, by whether a title was begun | Library, Discover, Search | Fixed: one line |
| D3 | The spotlight's picture ended in a hard line 10 px before the window's edge, beside the scrollbar | Board at every size | Fixed: it goes on behind the scrollbar |
| D4 | A row that failed was 250 px of nothing with one grey line in it, once for every row of that addon | Board with a failing addon | Fixed: one line over the rows, with *Try again* |
| D5 | In a low window the shade under the title bar lay over the spotlight's name and greyed it | Board at 760 x 640 | Fixed |
| D6 | *Calendar* touched the search box | 760 px wide | Fixed: icons alone under 840 px |
| D7 | What stands in while Search loads had another size and place than the posters that follow, so they jumped | Search | Fixed: the same grid |
| D8 | The last poster in Settings, Appearance was cut through | Settings | Fixed: as many as are whole |
| D9 | *See all* ended 12 px before the row's edge | Board | Fixed |
| D10 | The spotlight slides sideways across the whole window, with a hard edge between two pictures and one's buttons passing over the other's. The official one fades | Board | It fades since 0.22.0 |
| D11 | Headings are of two kinds: small on Board, Discover, Library and Calendar, large with a gradient in Settings | Board beside Settings | Left: Settings has room and a page's name to say, the others are named in the title bar |
| D12 | Small triangles at the ends of every scrollbar | Everywhere | Left: they're Zen's ([Zen gaps](PROGRESS.md#zen-gaps)) |

## Use

| | What | Where it was seen | |
| --- | --- | --- | --- |
| U1 | Offline, Search said that nothing has that name, and to try fewer letters, when nobody could be asked. It's the one place where the app said something untrue | Search, demo stopped | Fixed: it says so, with *Try again*. When only some fail, it's beside the number of titles |
| U2 | From the start the arrows did nothing on Board, though Shortcuts lists them. Tab took 27 presses to the first poster: the buttons of all six spotlight titles came first, five of them out of sight | Board, keyboard | Fixed: Down goes to *Watch*, then the rows: 2 presses |
| U3 | On a title's page: 4 Tabs to Play, over 40 to the first release, and no arrows between episodes and releases | Title, keyboard | Fixed: Down to Play, Down to the episodes, Right to the releases beside them |
| U4 | A poster reached with the keyboard didn't say its name: only the pointer brought it | Board, keyboard | Fixed |
| U5 | No way to try again but to leave and come back: Board's rows, a title's releases, its episodes, and a film that doesn't open | Offline, and with a broken link | Fixed: *Try again* on all four. On a title's page one press asks for all that's missing |
| U6 | Going back to Board with the keyboard began at its top again | Board, keyboard | Fixed: back to the poster |
| U7 | What was searched for stayed in the box on every other page | Search, then Library | Fixed: it's there again on the way back |
| U8 | Offline, the notice said *Failed to fetch: It can't be reached*, and not who | Any page | Fixed: it names Stremio's own server |
| U9 | *Timing: as they come* didn't say that it means no delay | Player, Subtitles and Sound | Fixed: *on time* |
| U10 | With no addon for releases a title's page only said to install one | Signed out | Fixed: a button to Addons |
| U11 | The account's menu repeats four entries of Settings, and one of them, *Speed*, is a page of figures for finding faults | Menu | Shorter since 0.22.0 |
| U12 | Another release in the middle of a film: Back, a press in the list, and it goes on where it was. Three steps, and the film is out of sight in between. The official app has the same | Player | Two presses since 0.22.0, over the film: [player.md](player.md#other-releases) |
| U13 | Windows' setting for no animations isn't read | *Inferred* from the source: neither GPUI nor the app asks | Left: reading it would also stop the spotlight for whoever has it off, so it's not done unasked |

**The journeys**, in presses, without what's typed:

| | Mouse | Keyboard in 0.20.3 | Keyboard now |
| --- | --- | --- | --- |
| From Board, go on with the first of Continue watching | 2 | 33 | 5 |
| Find a title and play it | 3 | 8 | 5 |
| From an episode's page, a release that isn't the best | 1 | over 40 | 7 |
| A title's page that didn't load, once the connection is back | leave, and open it again | the same | 3 |

In the player every journey was already a key or two: the next episode, subtitles, sound, the list of episodes. Adding an addon by its link, changing profile, a wrong PIN, a link that isn't an addon, the first sign-in, and an empty library and calendar were gone through too, and nothing was wrong there.


## Architecture

| | What | Evidence | |
| --- | --- | --- | --- |
| A1 | The app's own crate hangs on one type. `Root` has some 40 fields and about 280 methods, in 33 blocks over 32 files, and each page's file reaches into the others through it. 26 of its 58 files form one circle of imports. Every new page makes it larger, any change draws the whole window again, and a page can't be tried alone | `crates/app/src/root.rs` | Rebuilt in 0.22.0: [architecture.md](architecture.md#the-apps-own-crate). The largest circle is of five files, and no page is in one |
| A2 | Nothing tests a page as a page. The crates below have tests of their own, and the app's cover what can be worked out without a window. What's pressed is only tried by hand and by random clicks, which find crashes and not wrong words | `cargo test -p stremio-zen` | Begun in 0.22.0: `stage.rs` has a page in a window of a test's own, goes to its buttons with Tab, and hears what the page wants then. Three pages have such a test |
| A3 | Trouble is a sentence made in `bridge`, not a kind. So a page can't tell *nobody could be reached* from *there's nothing*, which is how U1 came about | `RowState::Failed(String)` | Partly fixed: Board, Search and a title's page tell failed from empty, and nobody asked from nobody answered. The sentences are as they were |
| A4 | Measures of the title bar and the pages stood in `frame.rs`, which needs `root.rs`. That alone tied the grid, the rows, the spotlight and the panels over a film to the circle | `TOP`, `MARGIN` | Fixed: in `look.rs`, which needs nothing of the app |
| A5 | Four files are near a thousand lines: `watch/tracks.rs` (1,080 without its tests), `player.rs`, `update/build.rs`, `watch/side.rs` | `wc -l` | Left: each is about one thing |
| A6 | architecture.md named two key files as they were before profiles | `trakt.key`, `aiostreams.key` | Fixed |

What holds: dependencies go one way, as the drawing in architecture.md has them, and only `app` knows GPUI. Core's state has one owner, and pages get copies under a short lock. Nothing on the main thread waits for the network or, while drawing, for a file. A question remembers for whom it was asked, so a late answer lands nowhere. Files are replaced whole, and the account's are on the disk first. Links with credentials are in no log.

## Choices

What's a matter of taste, changes how something works or is a large rebuild was not done in 0.21.0, and was put to the owner. All four are in 0.22.0:

1. **The spotlight fades** from one title to the next, and its buttons stay where they are (D10). It needs a few lines here in place of Zen's `Carousel`, or a fade in Zen.
2. **A shorter account menu**: profiles, Addons, Settings and Quit, with *Updates* only when there's a version, and *Speed* in Settings alone (U11).
3. **Another release from inside the player**: a panel like the one of the episodes (U12).
4. **Pages of their own in the code** (A1, A2): each page with its own state, drawn and tested alone. Nothing to see, but about thirty files change. Best before the next large feature, and one page at a time.

## Only on the PC

- How it moves: the spotlight, panels and hovering at the screen's own rate. Here there's no graphics card.
- Text at Windows' own scaling and with its smoothing.
- The glass over a real film, and HDR.
- Whether the focus ring is easy to see from where one sits.
- Real addons: how often one fails, and so how often the line over Board's rows is there.
