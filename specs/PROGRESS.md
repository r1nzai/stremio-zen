# Progress

**Phase 1, the spike.** Version 0.17.0. Last updated 2026-12-25.

The spike runs on Rinzai's PC. Seen there in screenshots on 2026-12-24: the window with its own title bar, Board with real addons and posters, Continue Watching, a series with its episodes, and 26 releases from their own AIOStreams. They have since played something there: the controls, the audio and subtitle menus and the volume work well enough to complain about. **Not told yet: how the picture itself behaves**, and everything else in [WINDOWS.md](WINDOWS.md).

## Done

Seen working on Linux, with the made-up addons of `tools/demo.py`, unless it says otherwise.

- **The window.** Zen draws all of it, title bar included, and every way round it is in there. Pages: Board, Discover, Library, Calendar, Search, a title's own, Account, Addons, Settings, Updates, Speed.
- **Core.** Upstream stremio-core runs on our DesktopEnv. Addon answers are kept on disk, shown at once and refreshed behind. Tested against a local addon.
- **Board.** Continue Watching and a row per catalog, five rows ahead of what's in view. A slow or broken addon holds nothing up.
- **Library.** Everything the account keeps, by kind, by how far it's watched, by name and in five orders ([design.md](design.md#library)).
- **Discover.** Any catalog, by kind and genre, page after page ([browse.md](browse.md#discover)).
- **Settings and addons**, eleven pages on one layout ([design.md](design.md#settings-and-the-like)), and streams of every addon ([browse.md](browse.md#settings), [addons.md](addons.md)). Installing and removing were tried on a made-up account.
- **Trakt.** What's watched goes there through the Stremio account's own link, with nothing to set up. With an own Trakt app also: Continue watching goes on where other apps left off, and its watchlist and recommendations are rows on Board ([trakt.md](trakt.md)). Only against a made-up Stremio and Trakt so far.
- **AIOStreams changed from here.** Its sources, debrid services, resolutions and *only cached*, in Settings, and its rating posters all over the app ([aiostreams.md](aiostreams.md#settings-and-posters)). Only against a made-up AIOStreams so far.
- **Calendar.** A month of the library's episodes beside what comes next ([browse.md](browse.md#calendar)).
- **Picture in picture.** What plays in a small window over all others, while the app shows its pages or is minimized ([player.md](player.md#picture-in-picture)). Tried on Linux and with the Windows build under Wine.
- **Search.** Each title once, whatever id an addon gives it. Late answers add titles and move none.
- **Title page.** Episodes on the left and the picked one's releases on the right, each scrolling by itself; one at a time in a narrow window. One Play button that takes AIOStreams' first cached result, and the full list in its order, with All, Cached and 4K. Looked at from 800 to 2489 px wide.
- **Marks on posters**: watched, begun, new episodes, in the library.
- **Right-click menus**, and the account's side of them: library, watched, Continue Watching, tested on a made-up account.
- **AIOStreams.** Its account is read from the installed addon. Results are kept for 10 minutes. Tested against a made-up server.
- **Player.** Play, pause, seek, volume, fullscreen, keys, controls that fade. It says why something won't play.
- **Where it was left** is saved and resumed, the end marks it watched, and a crash loses 5 seconds at most. Tested on a made-up account that is signed out; not against Stremio's servers.
- **Episodes.** Previous, next, the list over the picture and Up next, on the same release group. What the official player has and we don't is a table in [player.md](player.md).
- **Subtitles, sound, playback.** From the file, AIOStreams, addons and one's own files; timing by hand, by ear and by itself; look; sound tracks; speed; what plays. Tried on a made-up film with synthetic speech.
- **Skip intro, recap and credits**, for premium accounts only. Tried with a made-up Stremio.
- **The small player.** Back while something plays puts it in a corner. Drag it, size it, browse behind it.
- **The two windows.** mpv's lies under the app's, all of it or just the small player's part, and stays exactly there. To other programs the app is one ordinary window, whatever plays ([player.md](player.md#as-other-programs-see-it)). Tested under Wine.
- **Pictures.** Decoded at the size shown; 64 MB in memory at most, 300 MB on disk.
- **Speed page.** Memory, start, addon times, AIOStreams' time and the time to a picture.
- `tools/measure.ps1` for both apps. *Never run.*
- **The installer.** Setup, uninstaller, icon, one running copy, and its own libmpv ([installer.md](installer.md)). Tried under Wine, from the setup to a film playing.
- **It opens as it was left**, and a crash leaves its reason behind ([design.md](design.md#whats-remembered), [architecture.md](architecture.md)).
- **Updating from source.** The Updates page, the hourly look and the script, tried here against a made-up repository.

## From Rinzai's first look

| Asked | Version |
| --- | --- |
| "whats with the duplicates here": Trakt's history row showed a series once for every episode watched. Now each title is in a row once | 0.1.1 |
| "search is redundant here": out of the side bar, and Ctrl+K reaches the box in the title bar | 0.1.1 |
| Continue Watching said "0 min left" for a title that's there for a new episode, or whose length nobody saved | 0.1.1 |
| "your sidebar tooltips have no padding": they do now, and stand clear of the bar. They were ours to pad; these are the app's only tooltips | 0.2.0 |
| "lets keep our pattern of updating from source": [updates.md](updates.md) | 0.2.0 |
| "the header here should say the name and basic details while im scrolled down": it does | 0.3.0 |
| "are you sure stacking the episode and sources list verically is the best move?": no. Side by side now, and why in [design.md](design.md) | 0.3.0 |
| Seen in the same screenshot: a release named its source twice, rows ran across the whole window, episodes were read off a bright picture | 0.3.0 |
| "i dont have a way to remove or hide something from my continue watching list": a cross on the card, with Undo ([browse.md](browse.md)) | 0.4.0 |
| "lets see if we can do a right click menu": posters, Continue Watching, episodes and releases have one | 0.4.0 |
| "a floating mini player if i hit back to home screen": [player.md](player.md) | 0.5.0 |
| "Yes, create main": finished versions go there, and Updates follows it ([updates.md](updates.md)) | 0.5.1 |
| "Save position first" | 0.6.0 |
| "seeking backwards with left arrow doesnt seem to work": after a click on the volume or the seek bar the arrows were theirs. Seeks also add up, go to the exact second and say how far | 0.6.0 |
| "volume should be adjustable beyond 100%": to 200%, without crackling | 0.6.0 |
| "seekbar and entire player bar hides even if mouse is hovering it, and mouse bugs in and out of visibility" | 0.6.0 |
| "i dont see a way to go to the next episode or see the episode list": previous and next, a list over the picture, and Up next ([player.md](player.md)) | 0.7.0 |
| "Subtitles menu needs a lot of work", "doesnt offer any auto sync or delay adjustment capability", "you also dont let the user choose in multi audio track situations": one panel for subtitles, sound and playback ([player.md](player.md)) | 0.8.0 |
| "where is the skip intro feature", "i only want it to work if the account has premium": Stremio's times, then the file's chapters ([player.md](player.md)) | 0.9.0 |
| "isnt the sidebar really a waste of space here": gone, and all of it is in the title bar ([design.md](design.md)) | 0.10.0 |
| "are we not showing watched and in library markers in the home screen posters?": both, and what's begun, with the episode it's at ([design.md](design.md)) | 0.11.0 |
| "why are we ignoring zen rules and making this rounded": every style of ours over Zen's is gone, and what still differs is listed ([design.md](design.md#zens-look)) | 0.12.0 |
| "and where do i see my library": beside Board, Ctrl+2 ([design.md](design.md#library)) | 0.12.0 |
| "get me an installer ready so i can try this out properly": [installer.md](installer.md) | 0.12.0 |
| Found while trying it under Wine: with the official app's libmpv on Windows, a film could end where it stood after a seek, when the server closes its connections ([player.md](player.md)) | 0.12.0 |
| "it doesnt seem to remember which debrid i chose": the release picked for a film or series is taken from then on ([aiostreams.md](aiostreams.md)) | 0.12.1 |
| "does it remember which tab i chose in library?": now it does, with the releases' filter, the volume, the window and the small player ([design.md](design.md#whats-remembered)) | 0.12.1 |
| "hitting next on one of the carousels not only clicked the card behind but also crashed the app": both, on every press, in every version before. Reproduced with 0.12.0's Windows build: it ends in the same place as the crash Windows recorded on the PC. A crash leaves its reason now ([architecture.md](architecture.md)) | 0.12.1 |
| Found on the way: after opening a title from Library or Search the keys did nothing; closing the window lost changes of the last 30 seconds | 0.12.1 |
| Left from the list of what was to be built before the next version: Discover and Settings ([browse.md](browse.md)), installing and removing addons, and streams from the other addons beside AIOStreams' ([addons.md](addons.md)) | 0.13.0 |
| Found on the way: Escape with a list open left the page instead of closing the list | 0.13.0 |
| "trakt should work as well": [trakt.md](trakt.md) | 0.14.0 |
| Found on the way: a film resumed near its end, in a release that's shorter, could be taken for watched to the end, about one time in six; and a title's page had no button for the library | 0.14.0 |
| "lets also see if we can do a PIP mode", "no last phase is fine": [player.md](player.md#picture-in-picture) | 0.15.0 |
| Left from "very good integration with aiostreams": its sources, services and limits changed from Settings, and posters with ratings ([aiostreams.md](aiostreams.md#settings-and-posters)) | 0.15.0 |
| Left from the official app: the calendar ([browse.md](browse.md#calendar)) | 0.15.0 |
| Found on the way: the title bar's icons couldn't be read on a title with a bright picture | 0.15.0 |
| "but trakt is already integrated into my stremio account": it's used as it is ([trakt.md](trakt.md#through-the-stremio-account)) | 0.16.0 |
| "what even is this ui and layout", of Addons, and "most of your settings pages are like that": one layout for all of them ([design.md](design.md#settings-and-the-like)) | 0.16.0 |
| "no need to show this", of the trouble with Local Files ([addons.md](addons.md)). 0.16.0 said so and still showed it on a title's releases ("oh ffs") | 0.16.1 |
| "stremio zen doesnt show up in kaze while open", "yes its in alt tab but as an empty window": one window without an owner, and stills of the film ([player.md](player.md#as-other-programs-see-it)). *The PC has the last word* | 0.16.0 |
| "the video does the change instantly while the rest animtes", on minimizing and maximizing: both at once now, while something plays ([player.md](player.md#moving-together-and-one-window)) | 0.16.0 |
| Found on the way: at 2560 x 1440 the Calendar left a third of the window empty | 0.16.0 |
| "can you make it so the updates dont opena  terminal and can just be a progress bar on the ui?": the app updates itself, with a bar, a ring on other pages, Cancel, and the reason when it fails ([updates.md](updates.md#in-the-app-without-a-terminal)). The update *to* this version is still started by the one before, with its terminal | 0.16.2 |
| "after finishing the final episode, it should go back to the page so the episode can be marked finished": for films too ([player.md](player.md#episodes-and-up-next)) | 0.17.0 |
| "also lets add a mark as watched feature", "per show and per episode": an episode, a season, a series and a film, with Undo ([browse.md](browse.md#right-click)) | 0.17.0 |
| "if something is not cached,dont start playing it, lets do a start caching button" ([aiostreams.md](aiostreams.md#what-isnt-cached)) | 0.17.0 |
| "Yes, show file names", after a release of another series played ([design.md](design.md#stream-list)) | 0.17.0 |
| Found on the way: a stream that broke off counted as watched to its end, and so did an addon's notice in the place of a film; Play on a series marked by hand went back to its first episode | 0.17.0 |

## Next

1. Rinzai tries playing and what's new since 0.1.0 on the PC, and measures both apps ([WINDOWS.md](WINDOWS.md)).
2. From that: keep the two windows, or the one-line change in the GPUI fork ([player.md](player.md)); and tighten the targets in [00-bar.md](00-bar.md).
3. Pulled forward by Rinzai's feedback, to reach the PC all at once: "dont give me a version until everything is built". So `main` went from 0.5.1 to 0.11.1 at once, with every row above without "phase 8". All of it is built and was tried together on 2026-12-24: on Linux, hundreds of random keys and clicks while playing, and the player opened and closed ten times over without memory growing; and under Wine every test but those that need libmpv, and the one that reads the process's memory, which Wine doesn't tell. 
4. **The installer went first**, in 0.12.0, and the rest reached the installed copy together as 0.13.0: Discover, Settings, addons, streams from other addons. Tried together on 2026-12-24: about 1,500 random clicks and keys over all pages on Linux and more on the Windows build under Wine, without a crash.
   0.15.0, with AIOStreams' settings, the calendar and picture in picture, had about 1,000 random clicks and keys on Linux and as many with the Windows build under Wine, a fifth of them with the small window out. 0.16.0 had about 700 on Linux and 250 with the Windows build.
5. Rinzai watches something with 0.16.0, and it's checked that Trakt has it once. An own Trakt app only if they want what it adds.
6. Rinzai gives Settings, AIOStreams its password once. Then the same for the made-up AIOStreams.
7. Rinzai, 2026-12-24, of the PC: "the video and the rest of app move at different speed when minimising maximising or resizing", "the video does the change instantly while the rest animtes". Since 0.16.0 neither animates while something plays. The real answer is one window, which takes a line in the GPUI fork: Rinzai's to decide ([player.md](player.md#moving-together-and-one-window)).
8. Phase 2's leftovers and polish: Windows' media keys and panel, a clock in the player, and whatever still loses to the official app.

9. **A review of all the code** as the version after 0.17.0, before anything new: structure, correctness, cleanliness and speed, with memory, start and loading measured before and after. Rinzai, 2026-12-24: "Make sure you are thoroughly reviewing the code for structure,correctness and cleanliness and performance".

## First measurements

The finished build on the Linux machine it was written on, with the made-up addons (0.15 to 2.5 s late on purpose) and no graphics card, so drawing is slower and takes more memory than it should on the PC. A baseline for later builds, not to be compared with the official app.

| What | Took |
| --- | --- |
| Start to the first frame, Board's rows already in it, addons answered before | 0.22 s |
| The same with nothing on disk: first row, first three rows | 0.26 s, 0.83 s |
| Memory, idle on Board | 136 MB |
| Memory, after scrolling Board to the end and back, twice | 135 MB |
| Memory, playing a small 720p file, picture not drawn | 254 MB |

After playing, Linux's allocator keeps what mpv gave back, so the figure stays up until it's told to let go; with that done it was 179 MB. What Windows does is M18's to say.

## Not there yet

- Media keys and Windows' media panel; a clock in the player.
- AIOStreams' admin parts, on purpose ([aiostreams.md](aiostreams.md#settings-and-posters)).

## Unverified

- On Windows: what the unticked lines of [WINDOWS.md](WINDOWS.md) ask, and the test above under Wine isn't Windows. Updating, the menus and the small player haven't run there.
- The Windows build made on Linux has run under Wine only, and there with a GPUI changed for it: Wine lacks parts of Windows that GPUI needs.
- mpv's picture through the GPU, HDR and hardware decoding.
- Start caching with a real debrid service, and what addons other than AIOStreams answer to it.
- Trakt: nothing has been said to the real one yet, nor to Stremio for it.
- Alt+Tab, the taskbar and Kaze on Windows: Wine has none of them.
- Changing the settings of a real AIOStreams, and its rating posters.
- Picture in picture on Windows itself: whether the picture and its controls stay together while it's dragged. Under Wine they do.
- An update in the app with the real git, Rust and Visual Studio on Windows ([updates.md](updates.md#checked)): under Wine they were stand-ins.
- Everything marked *inferred* or *PC* in the specs.
- What's tried here is tried on made-up addons. `ADDONS=FILE tools/demo.py` adds Stremio's official ones as they describe themselves; real ones may differ in more than that.

## Zen gaps

General parts the app needs that Zen for GPUI v0.57.0 doesn't export. They're made here for now.

- A remote image with a disk cache, a placeholder and a fallback (the Compose library has one). Here: `art.rs`.
- A row that scrolls sideways with arrows, draws only what's in view and doesn't snap. `Carousel` draws every slide. Here: `shelf.rs`.
- Window buttons for an app that draws its own title bar. Here: `frame.rs`.
- One `Tooltip` for a row of buttons. Rinzai, 2026-12-24: "tooltips in general seem to be a bit buggy", "They flicker", "why arent we sharing popups when switching fast?". Each trigger has a popup of its own, which opens at 0 ms and goes 100 ms late, so crossing a row shows two at a time, one over the other (*seen* here, in the title bar and the player's bar). It's Zen's to build, and Rinzai takes it there; here `hint()` moves on to it then. Seen beside that: it stays after a click, over a menu that's open, and when the pointer leaves the window; it stands against the window's edge without a gap; and words narrower than their button aren't centred. While the pointer rests nothing flickers, also while a film plays and the pointer trembles.
- `Tooltip` has no padding of its own, so every use sets the same three styles; Zen's showcase leaves them out too. A default would do.
- Whether Escape closed a popup, for a page that would otherwise go back on it. Only Zen's own handler knows, so the key is sent a second time to ask it. Here: `Root::escape`.
- Icons: link, a circled minus for *Mark as unwatched*, home, window minimize, maximize and restore, fullscreen, subtitles, person, a filled bookmark, a compass, a puzzle piece.
- `Backdrop` drifts six times a second for as long as the window is open, and each step draws the whole window again. It could rest while the window isn't the active one. (Without a graphics card, as on the Linux machine, that's a whole processor core; with one it should hardly show. M12 will tell.)
- `Side` has Below and Beside; a player bar would like its menus Above by choice (they do flip up by themselves).

In GPUI: no way to hide the pointer until it moves, and none to keep a window's shape while it's sized. The player needs both.

## Changes since the feasibility study

- Zen went from 0.30.1 to 0.57.0, and its GPUI pin from `fc82fa25` to `a5c5dc39`.
- stremio-core went to 0.72.0, which keeps a new optional `badges` list on streams. AIOStreams' own parsed data is still dropped, and AIOStreams doesn't send badges.
- stremio-shell-ng now has a GPL-3.0 licence.
- AIOStreams' `requiredFields` drops results; the study described it as choosing fields.
