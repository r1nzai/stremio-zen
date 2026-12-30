# Design

Built from Zen v0.59.1 for GPUI, in Zen's own look: dark glass, hairline borders that catch the pointer's light, one accent. The artwork brings the colour; the interface stays quiet around it.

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

**Everything is in the title bar.** There was a side bar of 72 px too, with four icons in it. That was a waste of space (2026-12-24): 5% of a 1320 px window for one page to go to and three that are opened now and then. Since 0.10.0 the posters have it. In code: `app/src/frame.rs`.

- **Left: the places**, in the order of Ctrl+1 to 4. Board, Discover, Library, Calendar. From 1320 px wide they have their names, and narrower they're icons, on every page alike (0.22.1). Which page is shown, whether Back stands beside them and whether a title says its name there changes nothing: how wide they are is up to the window alone, so nothing in the bar moves from page to page. A test goes through all the pages at eight widths and compares where everything is. Before, their names came and went with the page, and the row stood 4 px further in beside Back.
- **Middle: the search box**, on every page, and Ctrl+K. No Search among the places: a second way in was one too many.
- **Right: the account**, its first letter in a circle, or a figure when signed out. Its menu says who is signed in, has the other profiles, and leads to Addons and Settings (0.22.0; before, it had half of Settings' own pages too). *Sign in* is in it while nobody is, and *Updates* while there's a new version. All those pages are on [one layout](#settings-and-the-like). A dot on the circle says there's a new version.
- **Then the window's buttons**, as wide as Windows', with its snap layouts. What's empty between all these drags the window. The spinner and an update's ring stand to the left of the account, one at a time, and move nothing. A screen reader has their names and can press them (0.22.2): they're drawn here, so nothing else told it what they are.
- **A title's page** has Back and the name after the places, and Settings and the like have Back alone, as they say their name themselves.  Back, Esc, Alt+Left and the mouse's back button leave it for the page it was opened from: from a title to Account and back is the same title, where it was.
- **Where a title's name has no room**, under 972 px and from 1320 to 1900 px, the search box steps aside for it, as an icon, once the page is scrolled; pressing that or Ctrl+K brings it back. The smallest window, 720 px, has room for four places as icons, Back, a name, the icon and the account.
- The account's menu opens over the small player, wherever that is.
- What it replaces isn't lost: nothing that was in the side bar is more than one press further away, and all of it has a place in the keyboard's order.

Checked on Linux at 720, 960 and 1320 px, on every page, signed in and out. *PC:* dragging, double click, snap layouts ([WINDOWS.md](WINDOWS.md)).

- **Size of everything** (0.18.0): 75 to 175%, by Ctrl with + and -, or in Settings, on top of what Windows scales. The whole window is laid out in as much less room and drawn larger (`app/src/zoom.rs`), so a large size is a small window's layout, and all of it moves together: menus, tooltips, dialogs and the player's bars.
- **What a button without words does** is said by Zen's tooltip once it's pointed at (`hint` in `buttons.rs`), with its key where it has one. Since 0.22.2 on every such button: until then not on those of the small player and picture in picture, the calendar's and the rows' arrows, Back, the cross on a card, or the spotlight's arrows.
- **Keys without Ctrl** as the official app has them, while nothing is typed into: 1 to 4 for the places, 5 for addons, 6 for settings, 0 for the search, F for fullscreen, Backspace for back.
- `Backdrop` behind everything, without its contour lines unless they're asked for in Settings: they ran behind words. On Details, the title's backdrop replaces it.
- `Toaster` at the bottom for results of actions, never for errors that need a decision.
- Spacing in Zen's 4 px steps; 32 px page margin; Geist at 14 px, titles larger.

## Zen's look

The app follows Zen's rules (asked for on 2026-12-24, when the search box was a pill of our own over Zen's Input). Since 0.12.0 what Zen has is used as it comes: Button, InputGroup, Kbd, Avatar, Badge, Pills, Select, Segmented, Card, Menu, Tooltip, EmptyState. What's ours takes its corners, colours and borders from Zen's tokens, through `app/src/look.rs`.

Where it still differs, and why:

| What | Differs by | Because |
| --- | --- | --- |
| What lies over a film | A clear glass of our own: a tint of 30% where Zen's `glass` has 70 to 82%, a light line for its edge, and lighter grey words ([below](#glass-over-a-film)). With an mpv that can't blur, 80% black with a light edge | Zen's glass is made for a page. Over a film so little of that came through that it didn't look like glass. Picked on 2026-12-27 from two drawn bars |
| Marks on posters | Badge, white on nearly black | They stand on any artwork, white included |
| The end of a picture | Fades to black or into the page | So that the words on it can be read |
| The window's buttons | Windows' size, square, a red cross | They're Windows' own, with its snap layouts |
| Progress bars, dots | Fully round | As Zen's own Slider and SeekBar are |
| An addon's logo | On a small tile of Zen's muted ground and radius | Logos come in any shape and colour, and some have none |

### Glass over a film

Asked for on 2026-12-26: the player's bar more modern, of glass and with a glow, by Zen's rules. Built in 0.19.1. On a real film the tint hid nearly all of it, and on a wide film there was only black behind it, so on 2026-12-27 a clearer one was picked from two drawings, and built in 0.20.1.

- **The bar** is a pane, Zen's `Card`, 20 px from the edges and 1240 px wide at most: where it is along the top, and under that the volume, the ways through the film around a play button of Zen's first kind, and what's chosen. Its edge lights up near the pointer, as every card's does (gone from 0.20.1 to 0.22.6).
- **The glass** (`look.rs`, `watch/glass.rs`): the film behind it soft by Zen's 18 px, its colours a little stronger and what's bright held back, under a grey tint of 30%. A white film becomes a grey of 35%, on which words can be read; a dark one keeps nearly all its light.
- **It bends the film** within 14 px of its edge, as thick glass with a round edge does: there the film is taken from up to 24 px further in, and is nearly sharp and a little brighter. A line of light runs round it, brighter above.
- **The coloured parts light it** (`watch/light.rs`): the play button, and what's filled of the timeline and the volume, each with a soft light in Zen's glow colour that moves with it, also while it's dragged. Kept faint: no neon, no coloured edge and no colour fringes, which were turned down in a drawing.
- **The edge near the pointer lights up too**, on every pane: Zen's own `glow_edge`, with its strength and the theme's glow, on the line of light that runs round the glass. Zen draws that light in a border, and clear glass had lost its border. None is drawn once the controls are gone. Measured on Linux with a film playing: 1 to 3% more work while the pointer moves over the bar, none that shows while it's hidden.
- **It shows only what's really behind it.** Beside a wide film that's black, so there the glass is dark, with the light on its edge and that of its coloured parts. Where the film ends under the bar, it goes over into the dark within 36 px. 0.20.1 had mpv put the film there, enlarged and soft: a bright window showed in the bar beside where it was in the film, and looked like a fault. Any piece of the film there would, with black between it and the film.
- **The panels, *Up next*, *Skip intro*, the small player's buttons and picture in picture's** are of the same glass.
- **Words**: Zen's grey can't be read on it over a white film, so what lies on it has a theme of its own (Zen's `Themed`) in which that grey is lighter. The app's own words there take `quiet` from `look.rs`.
- **The sliders** are Zen 0.59.0's (0.20.0): a thin line at rest that grows under the pointer, sprung, and over the time bar a bubble with the time under the pointer. The bubble is Zen's popup, dark enough by itself over a snowy film, so the film needn't be soft behind it. The mark for the volume's 100% is below its track, which would hide it as it grows.

### Buttons over pictures

Over films this is replaced by [glass](#glass-over-a-film) since 0.19.1. The arrows of a row, the icons on a title page, the spotlight's buttons, the window's own buttons over a backdrop, and everything over a film were hard to see on many pictures (2026-12-25). Zen's quiet button is made for a page: it has no ground, and its icon is grey. Since 0.19.0 there's one rule for all of them, in `look.rs`:

- **A backing of the app's own behind the button**: black at 66%, with a light hairline and Zen's radius. Buttons that belong together share one. The button on it is Zen's as it comes, so pointing at it, pressing it and one that can't be pressed look as they do elsewhere.
- **The icon nearly white** (`ink`), through the colour that Zen's Button takes.
- Along the top of the window, and beside the words of a title's page and of the spotlight, a backing for each would be a row of boxes. There the picture fades into the page's dark instead: three title bars deep, and as far as the words go.

Measured on a fully white picture, icon or words against what's behind them (3 to 1 is the least for an icon, 4.5 for small words):

| Where | Before | Now |
| --- | --- | --- |
| Arrow of a row | 1.1 | 6.3 |
| Small player: pause, close, previous | 2.1, 2.6, 1.1 | 8.2, 13.4, 8.7 |
| Player: time, title, Back | | 5.6, 9.0, 5.4 |
| Title page and spotlight: places in the bar, facts | | 13.9, 5.4 |
| Name on a card of Continue watching | 3.2 | 6.0 |

Over a film, with a snowy picture behind the clearer glass of 0.20.1: the bar's times 5.1 and its buttons 5.6.

On black pictures the hairline shows where the button is. Looked at on white, black and busy pictures, at 2560 x 1440 and in small windows.

## Settings and the like

Addons and most pages of Settings were found hard to read and badly laid out at 2560 x 1440 (2026-12-24). They were strips of one column in the middle of a wide window, with the same tabs twice, lines through the words and nothing to look at first. Since 0.16.0 eleven pages have one layout, in `app/src/place.rs`:

- **At the left** Zen's `SideNav`, in three named groups. Under 1000 px the same groups are `Pills` over the page.
- **Then the page**: `PageHeader` with its name and one line on what it's for, then cards over all the width there is: one to three across, each 460 to 780 px wide, the next one always into the shortest column.
- **A card** is one matter, with its name, its state as a `Badge` where it has one, and its controls. What it does is said in one line under it, only where the name doesn't.
- **One thing stands out** on a page, or none: the button that's most likely wanted, in the accent. What can be undone only with work (*Remove*, *Sign out*) is quiet, and asks.
- **Words** are those of whoever uses it: *Configure*, *Add by link*, *Through your Stremio account*. No protocol's words and no addresses.

- **Find a setting** (0.18.0), over the list: by its name or by another word for it, as *spoilers* or *captions*. What's found stands in the list's place with the page it's on, shortcuts too. Escape empties it. In code: `place/finding.rs`, and a test keeps its names those of the pages.

Seen on Linux at 2560 x 1440, 1320 x 840, 900 x 700 and 720 x 700.

## Poster card (ours, in `app`)

The part seen most, so it gets the most care.

- 2:3, 168 px wide by default; Settings has 134, 202 and 227 beside it. Zen's card radius, hairline border.
- At rest: artwork, and what the account knows of it ([below](#marks-on-a-poster)).
- Names on posters stand on one line, 20 px from the edge, whether there's a bar under them or not (0.21.0).
- Reached with the keyboard, a poster shows its name as under the pointer (0.21.0).
- Hover or focus: lifts 2%, border lights, title and year appear on glass at the bottom with a round **Play** and a **⋯** menu (watchlist, library, mark watched, details). Neighbours don't move.
- No poster: the title in the middle of the card on a muted ground, the year under it, and no caption, which would say the same twice. It has as many lines as fit clear of the marks, then "…" (0.20.3: a very long one ran out of its card).
- Wherever text has so many lines at most, it ends in "…": `Lines` in `look.rs`. GPUI's `line_clamp` alone cuts the last line off in the middle of a word (*confirmed* in its `elements/text.rs`).
- On a title's page and in the spotlight a name longer than 60 characters is smaller, on three lines, so that all of it can be read somewhere.
- Landscape and square shapes keep the same height in a row.

### Marks on a poster

What's watched and what's in the library is marked (asked for on 2026-12-24): on every poster, on Board and in Search. Built in 0.11.0. In code: `app/src/card.rs`, and what they say in `bridge/src/marks.rs`.

| Mark | Where | Says |
| --- | --- | --- |
| A tick | Top left | Watched. For a series, nothing is left to watch |
| "S2 E5" | Top left | A series begun, and the episode it's at. "Begun" where that isn't known |
| "2 new" | Top left | A series watched to its end, and so many episodes have come since. Core looks for those only for what's in the library |
| A bar | Bottom | How far into the film, or into that episode |
| A ribbon | Top right | In the library |

- **White on nearly black glass with a light edge**, so they stand on a white poster and on a black one. Each has a shape or words of its own: nothing is said by colour alone.
- Pointing at the poster says the same in words after the year, and so does a screen reader.
- They change at once: after the menu, its Undo, an episode's tick, and while something plays in the corner.
- Worked out once after each change and kept, not with every frame, so scrolling costs no more than before.
- Continue watching has none: its cards say more already.

**A series isn't ticked after one episode.** The official app does that: core counts episodes, and it reads any count as watched (*confirmed in core*, `LibraryItem::watched`). Core's record of the episodes doesn't say how many there are. So the tick is given when its page or the player showed here that every episode that's out was watched, which is remembered until the record changes; or, for a series never opened here, when core has stopped on the last episode it saw watched and has gone on to none, or when it was marked watched as a whole. *What can be missed:* a series ticked episode by episode in the official app shows its episode until its page is opened here once.

Checked on Linux: every mark, on dark, coloured and white posters; the menu, Undo and playback. The rules for a series: `bridge/src/marks.rs` and `bridge/tests/watching.rs`.

## Board

1. **Continue Watching**: landscape cards, 16:9, episode still or backdrop, "S2 E5 · 21 min left", progress bar. Without a saved length there's no time and no bar; a title there for a new episode says so. A click plays. This row is why the app is opened, so it's on top and biggest.
2. **From Trakt**, once it's connected: the watchlist, and recommended films and series. Its next episodes are in Continue watching, as "Next: S2 E6" ([trakt.md](trakt.md)). Each can be turned off.
3. A row per catalog, each title in it once, where it came first: a history has an entry for every episode watched. Repeats in *different* rows stay. A row that's short for it asks its addon for up to 5 pages: `Carousel` without snapping to one, title on the left, See all on the right. Arrows show on hover. Near its end a row asks for its catalog's next page (0.18.0).

**The arrows** at a row's ends show while the pointer is over it. They take the click for themselves, and one that has come to its end stays, greyed out, until the pointer leaves it, so that a next press doesn't open the poster under it. Until 0.12.1 Next also pressed the card behind it, and crashed the app. What lies over something that can be pressed (arrows, the title bar, the small player, panels, toasts, menus) always keeps the click.

**Order.** The addons' own, or one's own for an account with premium (0.18.0): *Rows* in Settings lists every catalog, to drag into order and to hide, for Board and for the search. Each list is no taller than fits in the window and scrolls in its card, while a row is dragged near its edge too (0.19.1; `place::listed`, for AIOStreams' sources as well). Rows that read the same say more: what their addon calls them itself (`tmdb top`), or else where it is. It's the account's own setting, so the official apps follow.

**The spotlight** (0.19.0, `spotlight.rs`). Up to six titles over Board's rows, each with its picture across the whole window, its name or lettering, the year, length, rating and genres, two lines of what it's about, and *Watch*, *More*, the library and the trailer. They're from the first catalog with films and the first with series, or from up to three chosen in Settings, Rows, where it's also turned off, and where the catalogs it's from can lose their row. The title bar is clear over it.

*It turns by itself*, every 8 s, as the official one. Up to 0.20.2 it did only with the pointer off it and the app in front. It's as wide as the window and half as high, so the pointer nearly always lies on it, and it stood still. Since 0.20.3 it waits only while its words or buttons are pointed at or have the keyboard, and goes on 2 s after that at most; and it turns behind other windows too, where it may be seen. It rests while it's scrolled away, while the window is minimized, on other pages, under a film, and once it's been stopped with its button or motion is reduced in GPUI, which nothing does yet: neither GPUI nor the app reads that setting of Windows. At the last one it turns round.

*Titles without a large picture* (0.19.1). In 0.19.0 there was no spotlight at all if its catalogs sent posters alone: core leaves out every title without a `background` (*confirmed* in `merge_spotlight_items`), and some addons send no other (*inferred* for Stremio's own Trakt addon, with which it was missed: what that sends wasn't seen). Now `bridge/src/spotlight.rs` works out the titles from the catalogs that core has asked for:
- A catalog that has large pictures is taken as it is. For one without any, the first six titles are asked about, all at once, as when their pages are opened: the first addon that has a large picture of one says the rest too. That's kept on disk like every answer.
- With nothing chosen, a catalog that has nothing makes way for the next one on Board of its kind that was asked for.
- Its place is held for 5 s at most while titles are asked about. Then it's what's there. Settings says under a chosen catalog why it isn't in there, and the log why there's no spotlight.
- Signing in for the first time turned it off: core begins its settings anew then. It's turned on again.

- Only the pictures of the one that shows and its neighbours are in memory.
- Core has it off for everyone. Here it's turned on once for each profile, and from then on it's as they leave it.

*One fades into the next* (0.22.0), in 0.6 s. Until then they slid past, with a hard edge between two pictures and one's buttons over the other's. The new picture comes over the old one. The words before go in the first third, and the new ones come after that, as they'd be read through each other. The buttons, the arrows and the dots stay where they are, and so does the keyboard. A picture that isn't there yet is waited for, 0.8 s at most. With motion reduced it's there at once. Zen's `Carousel` still hears the keys, the swipes and the dots, but its slides are empty, and 96 px wide, as it's only at the next one once it has scrolled halfway there: with slides as wide as the window that took 0.4 s after a press.

*Its picture goes on behind the scrollbar* (0.21.0): the page ends 10 px before the window, and the picture did too, in a hard line. What's missing is drawn under the page.

**Addons that had trouble** (0.21.0) are named with *Try again*, and their rows aren't there. Since 0.22.3 that stands at the right end of the first heading, where it moves nothing as it comes; it was a line of its own that pushed the rows down. Before, each such row was an empty one with a sentence in it. If there's nothing else, that's what the page says. Local Files is never counted ([addons.md](addons.md)).

## Details

Two panes side by side, each scrolling by itself, in a window from 1000 px wide:

- **Left**, up to 1120 px: the name, one line of facts (year, runtime, IMDb rating, genres), the main button, what it's about, who made it and who is in it, then the seasons and their episodes.
- **Right**, 46% of the room, 500 to 1080 px: the releases of the film, or of the episode picked, on glass. It says which episode they're for. Picking another episode changes them in place, from the top.

**Why not one under the other** (as it was until 0.3.0): a whole season stood between picking an episode and seeing its releases, and rows ran the full width of the window with nothing in the middle. The name and the button are in the left pane rather than across the top, so that the releases have the window's full height.

**Narrower**, one pane at a time: pressing an episode shows its releases in the list's place, and Back or Esc returns to the list, where it was. *Releases* beside the main button does the same. A film has no list to choose from, so its releases just follow under it.

- **The title bar** says the name, and under it the episode picked, year, runtime and rating, as soon as the name has scrolled off the page, or when a narrow window shows only releases. The search box stays centred, 220 to 380 px wide, and steps aside in a narrow window ([Frame](#frame)).
- **A dark fade** behind the title bar while the page is at its top, or its icons couldn't be read on a bright picture.
- **The backdrop** stays under the title's own until that's there (0.22.3), stays put behind everything, fades into the page below and to the left, and goes dark as the page scrolls over it. Nothing is read off a bright picture.
- **The title's own lettering** where the addon sends one (0.18.0), in the room the name has, so nothing moves when it comes. Without it, and until it's there, the name.
- **Main button**: *Play*, *Resume*, or *Play S2 E5*. Under it, small: what will play. Beside it, as icons with tooltips: the library, watched, like, love, Trakt's, and the trailer last, since nobody knows of one before it's there (0.22.3).
- **Who made it and who is in it** ([below](#cast-and-crew)).
- **Pressing a fact goes there**: the rating to IMDb, a genre to Discover.
- **What it's about**, three lines; *More* has all of it, with everybody, awards, the country and the links.
- Episodes: still, number and name, two lines of what happens, date. One that isn't out yet is dimmed. Double click plays. Each has a tick to mark it as watched ([browse.md](browse.md#right-click)). A begun one says how much is left.
- **Finding an episode** (0.18.0): by name, number, "s2e30" or day, over all seasons. *Go to S2 E30* is there when the one to go on with isn't in view.
- **What isn't watched yet can be blurred**, its picture alone (Settings, Playback). It's blurred once, as it's decoded, by a ninth of its height, and the small result is stretched (`art.rs`). Until 0.22.6 it was only decoded at a sixteenth of its size, which showed as blocks.
- **A series whose addon tells of no episodes** has two numbers to set, season and episode, and the releases for them.

### Cast and crew

Asked for on 2026-12-25; since 0.18.0. In code: `bridge/src/credits.rs`, `title/about.rs`, `people.rs`.

- **From what the title's addon already sends**, with nothing new asked for and no key. Core keeps an addon's `links` by category, which is where Cinemeta has actors, directors and writers, each with a search as its link (*inferred* from core and the shell; to be seen on the PC). Core drops older fields such as `cast`, `director` and `writer`, so they're read out of the answer itself as it comes in. AIOMetadata's `app_extras.cast` has photos and roles; how its fields are named is *inferred* from its issues, so they're read tolerantly.
- **From whichever addon sent it** (0.22.1). The page is told by the first of the account's addons that knows the title, but directors, writers and cast each come from the first that says something of them. Before, a first addon without a cast hid the one that a second had sent. What was read stays while others are looked at: the spotlight's titles, asked of several addons each, could push out what the open one's had said.
- Cinemeta had lists with roles as The Movie Database has them, `credits_cast` and `credits_crew`; they're read too, for names and roles (*inferred*: from another project's description of undocumented fields. Whether they're still sent can't be seen from here). Their photos aren't fetched: that would ask one more service.
- *Directed by* and *Written by* are one line. Those who are in it follow under it: faces with their roles where there are photos, in one line, or else names in two. As many as fit are measured, so that *More* follows the last of them.
- ***More* is text at the end of the names**, on their line and in their size, underlined as links in text are, and with faces in the middle of their line (0.22.1). It was a button that stood between the two lines of names, or lower than one. The dialog has all of them, and at its end who told it: each addon that was asked, with a cast, without one, or why it couldn't say.
- **A name opens a search for it**, as in the official app, and Back is the page again, where it was.
- **No cast sent**: once all have answered, a quiet line says from whom there is none and who had trouble (0.22.1), so that it doesn't look like something the app left out. Before, there was nothing at all.
- **Under the button and over the episodes**, a line or two: at 2560 x 1440 the season's first episodes stay in view, and the releases have their own pane.

Seen on Linux at 2560 x 1440, 1100 x 700 and 700 x 640, with made-up answers in each of these shapes.

## Stream list

One row per release, 74 px, read across like a table:

```
4K   DV  HDR10+  BluRay REMUX · HEVC · FraMeSToR     TrueHD Atmos 7.1     18.2 GB
     A.Film.2026.2160p.BluRay.REMUX-FraMeSToR.mkv    English, Hindi       ● Cached
     TorBox · Torrentio
```

Under 700 px the sound and the languages go in the last line, before the source. Each thing is said once.

- **The file's name** on every row, since 0.17.0. A torrent that an addon had filed under the wrong series played another one, and the row only said "WEB-DL". Cut at its end when it's long, and whole in a tooltip. When the name doesn't have all the words of the title in it, the torrent's name or folder stands in front of it. Nothing is hidden or moved for it.
- Not cached: *Start caching* stands where the mark would, and the row doesn't play ([aiostreams.md](aiostreams.md#what-isnt-cached)).
- Resolution is large and first. HDR tags are `Badge`s. Size lines up on the right. Cached is a filled dot and a word, never colour alone.
- Above: `Pills` for Cached and 4K, with counts, and a list to see one addon's alone (0.18.0). They hide rows and never reorder. Which one is on is remembered; where it would leave nothing of a title, all are shown.
- The release Play best would take is marked **Best**. The one that was chosen last, for this film or series, is marked **Last used** and stands first: the one exception to AIOStreams' order ([aiostreams.md](aiostreams.md)).
- AIOStreams' errors: one `Alert`, at the foot of the pane since 0.22.3, where it pushes no release down as it comes. Where the list is part of its page, or empty, it's above it. Its statistics, later: a `Disclosure` below.
- Can't be played: greyed, with the reason in words.
- Only the rows in view are drawn, so 500 scroll like 5.

## Search

`Input` in the header; results fill the page while typing. *Best matches* on top as posters, films and series together, repeats merged by id. Then a row per addon. What was searched before, while nothing is typed (0.18.0): core's own list, which the official apps have too, with *Clear*. *Clear* offers Undo (0.22.2): core can't put a list back, so the bridge only hides it, and forgets it with the next search or after half a minute.

**When addons fail** (0.21.0): if some do, it's beside the number of titles, with *Try again*. If all do, the page says that none could search. *Nothing called …* is only there when somebody answered.

The box is empty again on the other pages; on the way back from one the words are there.

**A pasted link goes where it leads** (0.18.0): a title's id or its page at IMDb, a title or page of Stremio's, an addon's manifest, which opens what it is with *Install*, and a link to a video, which plays. That one is in no library and no list.

## Library

All that's in the account's library, on a page (asked for on 2026-12-24). Built in 0.12.0, on Ctrl+2. In code: `app/src/library.rs`, `app/src/grid.rs`, `bridge/src/kept.rs`.

- All that the account keeps, in a grid that fills the width: 3 posters in a line at 760 px, 6 at 1320. Only the lines in view are drawn.
- **Over it**: kinds (films, series and whatever else there is), how far it's watched (*Unwatched*, *In progress*, *Watched*), a box that finds by name, and the order: last watched, recently added, name both ways, most watched. The order is remembered.
- A series with new episodes is in *Watched* and in *In progress*: it was seen to its end, and there's something to go on with.
- **Keys**: Down goes from the boxes to the first poster, the arrows, Home and End go through them, Enter opens. Search has the same grid and keys.
- The right-click menu is the one all posters have. Removing one takes it out at once, with Undo.
- The marks are Board's, without the ribbon: here all of them have it.

## Player

- Picture edge to edge, black behind it. Controls on glass at the bottom, title at the top left, close and window buttons at the top right.
- The bar over the film ([glass](#glass-over-a-film)): `SeekBar`, back and on, play, volume; subtitles, audio, speed, episodes, fullscreen.
- Controls and pointer fade after 2.5 s still; any movement brings them back within a frame. They stay while a menu is open or it's paused.
- Seeking shows the target time large; volume shows a small meter. No other pop-ups over the picture.
- What opens over the picture opens at the right, 420 px wide, between the two bars, and the picture plays on beside it: the episodes, the subtitles, the sound.
- Next episode: a card bottom right with the still, the name and the time until it starts.
- A button without words says what it does and its key once the pointer rests on it.
- Buffering: nothing for the first 400 ms, then a small spinner.

## While it loads

What stands in for something has its place, its size and its corners, and nothing moves when it comes (0.22.3). In code: `waits.rs` has the pieces, and every page lays out its stand-in with the same function as what follows, so that no size is written twice. Tests draw both, at widths from 720 to 2560 px, posters of 70, 100 and 130%, and all three shapes, and compare where the parts are.

| Where | What was off until then |
| --- | --- |
| Posters | No light edge on what stood in; then a darker box while the picture loaded. Now one look until the picture comes up |
| A row on Board | Twelve posters, whatever the window's width, and always upright ones |
| The spotlight | Its name, facts and words up to 26 px from where they came. A title with one line said of it stood lower than one with two |
| A title's name | It was gone while its lettering loaded. Now it's there until then |
| Facts, and what it's about | Nothing stood for them |
| The buttons beside *Play* | A trailer pushed all of them to the right, *S1 E1* widened *Play*, and like, love and watched came in between |
| Directors and cast | Blank, and 4 px too small; more was off with only one of the two |
| Episodes | Five blocks without the line that chooses the season, so they all moved down by 52 px |
| Releases, also over a film | No line for *All, Cached, 4K*, so they moved down by 52 px; eight of them, which didn't fill the pane |
| Addons | Three lines of empty blocks, whatever the height |
| Calendar | Nothing in the list beside the month |
| AIOStreams' settings | A spinner for three cards |

What can't be known before it's there, and what's done about it:

- **The shape of a row** that was never there: upright, the most common one. All shapes are equally high, so no other row moves. Once it was there its shape is kept, by its name and its addon's.
- **How many** episodes, addons, releases or days there are: as many stand in as fill the window. For AIOStreams' lists it's as many as last time.
- **Whether the cast has faces**: names stand in, in the same height. That height stays also where nothing is sent.
- **A row that turns out empty, or whose addon fails,** goes, and those below move up. So does the spotlight if nothing has a picture for it.

## What's remembered

The library's tab, and what else was chosen (asked for on 2026-12-24). Since 0.12.1, after a restart:

| As it was left | Not, and why |
| --- | --- |
| Library: films or series, how far watched, the order | What was typed in its search: it would hide titles for no reason that's still known |
| The releases' filter: All, Cached, 4K | The page. It opens on Board, where Continue watching is |
| The release, sound, subtitles and speed chosen for a title | The season looked at. A series opens at what's next to watch |
| The volume, up to 100% | A louder one, which was for one title's sound; and mute, or the next film would seem broken |
| The window's place, its size, and whether it was maximized | Fullscreen: that was for a film |
| The small player's corner and size | Discover's genre and other filters |
| Discover: the kind and the catalog | |
| The posters' size, the size of everything and the colour, from Settings | The calendar's month: it opens on this one |
| Whether posters have ratings | |
| The shapes of Board's rows that aren't upright | |
| Picture in picture: its place and its width | Whether it was out. A film starts in the app |

If the display that the window was on is gone, it opens in the middle of the main one. All of it is in one file of our own, `core/stremio_zen_choices.json`; in code `app/src/remembered.rs` and `bridge/src/choices.rs`.

## States

| State | Shows |
| --- | --- |
| Loading | `Skeleton` in the final shape and place ([below](#while-it-loads)) |
| Empty | `EmptyState` with the one thing to do next, which is what's really missing. On Board (0.22.2): an account, an addon with catalogs, a row that isn't hidden, or titles from the addons there are. Before, it said *Sign in* to whoever was signed in too, and Discover led to the account |
| One part failed | What failed and why in that part's place, with *Try again*; the rest works. On a title's page one press asks for all that's missing (0.21.0) |
| AIOStreams down | A slim banner naming it, and playback that says why |
| Offline | A slim banner; Library and Continue Watching stay |
| Signed out | Board from the default addons, and a quiet Sign in |

## From Zen, and from us

In Zen v0.59.1 (*confirmed* in its exports): Header, Toolbar, Carousel, Card, Badge, Pills, Segmented, Select, Menu, ContextMenu, Popover, Tooltip, Dialog, ConfirmDialog, Alert, Toaster, Skeleton, EmptyState, VirtualList and `virtual_rows`, PlayerBar, SeekBar, Slider, ProgressRing, Spinner, Kbd, CommandPalette, Input, Toggle, ThemeSettings, PageTransition, Motion, ImageViewer.

Ours, app-specific: poster card, continue-watching card, stream row, episode row, details hero, player overlay.

General, and missing in Zen: listed under *Zen gaps* in [PROGRESS.md](PROGRESS.md).
