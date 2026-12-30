# Progress

**Phase 1, the spike.** Version 0.22.7. Last updated 2026-12-30.

The spike runs on the PC. Seen there in screenshots on 2026-12-24: the window with its own title bar, Board with real addons and posters, Continue Watching, a series with its episodes, and releases from a real AIOStreams. Films have been played there since: the controls, the audio and subtitle menus and the volume work. **Not told yet: how the picture itself behaves**, and everything else in [WINDOWS.md](WINDOWS.md).

## Done

Seen working on Linux, with the made-up addons of `tools/demo.py`, unless it says otherwise.

- **The window.** Zen draws all of it, title bar included, and every way round it is in there. Pages: Board, Discover, Library, Calendar, Search, a title's own, Account, Addons, Settings, Updates, Speed.
- **Core.** Upstream stremio-core runs on our DesktopEnv. Addon answers are kept on disk, shown at once and refreshed behind. Tested against a local addon.
- **Board.** The spotlight, Continue Watching and a row per catalog, five rows ahead of what's in view. A slow or broken addon holds nothing up.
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
- **Other releases** over the film, going on from the same second ([player.md](player.md#other-releases)).
- **Episodes.** Previous, next, the list over the picture and Up next, on the same release group. What the official player has and we don't is a table in [player.md](player.md).
- **Subtitles, sound, playback.** From the file, AIOStreams, addons and one's own files; timing by hand, by ear and by itself; look; sound tracks; speed; what plays. Tried on a made-up film with synthetic speech.
- **Skip intro, recap and credits**, for premium accounts only. Tried with a made-up Stremio.
- **The small player.** Back while something plays puts it in a corner. Drag it, size it, browse behind it.
- **The film in the app's window**, all of it or just the small player's part, under what GPUI draws ([player.md](player.md#the-film-in-the-apps-window)). Its place and size tested under Wine; how it looks is for the PC.
- **Pictures.** Decoded at the size shown; 64 MB in memory at most, 300 MB on disk.
- **Speed page.** Memory, start, addon times, AIOStreams' time and the time to a picture.
- `tools/measure.ps1` for both apps. *Never run.*
- **The installer.** Setup, uninstaller, icon, one running copy, and its own libmpv ([installer.md](installer.md)). Tried under Wine, from the setup to a film playing.
- **It opens as it was left**, and a crash leaves its reason behind ([design.md](design.md#whats-remembered), [architecture.md](architecture.md)).
- **Profiles**, the official app's own, with a PIN and *Who's watching?*, and nothing mixed between them ([profiles.md](profiles.md)). Only on a made-up account.
- **Beside the clock** when the window is closed: an icon that tells of new episodes ([tray.md](tray.md)). Tried with the Windows build under Wine.
- **Stremio's links** open here once that's asked for ([tray.md](tray.md#stremios-links)). Under Wine too.
- **Updating from source.** The Updates page, the hourly look and the script, tried here against a made-up repository.

## What was asked for

| Asked | Version |
| --- | --- |
| No title twice in a row: Trakt's history row showed a series once for every episode watched. Now each title is in a row once | 0.1.1 |
| Search once, not twice: out of the side bar, and Ctrl+K reaches the box in the title bar | 0.1.1 |
| Continue Watching said "0 min left" for a title that's there for a new episode, or whose length nobody saved | 0.1.1 |
| Tooltips with padding: they have it now, and stand clear of the bar. They were ours to pad; these are the app's only tooltips | 0.2.0 |
| Updating from source, by a press: [updates.md](updates.md) | 0.2.0 |
| The title bar says a title's name and basic details once its page is scrolled down | 0.3.0 |
| Episodes and releases side by side rather than one under the other. Why is in [design.md](design.md) | 0.3.0 |
| Seen in the same screenshot: a release named its source twice, rows ran across the whole window, episodes were read off a bright picture | 0.3.0 |
| A way to take something out of Continue Watching: a cross on the card, with Undo ([browse.md](browse.md)) | 0.4.0 |
| Right-click menus: posters, Continue Watching, episodes and releases have one | 0.4.0 |
| Going back while something plays leaves it in a small floating player: [player.md](player.md) | 0.5.0 |
| A `main` branch: finished versions go there, and Updates follows it ([updates.md](updates.md)) | 0.5.1 |
| The position is saved and resumed | 0.6.0 |
| Seeking back with the left arrow: after a click on the volume or the seek bar the arrows were theirs. Seeks also add up, go to the exact second and say how far | 0.6.0 |
| A volume above 100%: to 200%, without crackling | 0.6.0 |
| The player's bar stays while the pointer is on it, and the pointer doesn't flicker as it moves | 0.6.0 |
| Going to the next episode, and the list of them, from the player: previous and next, a list over the picture, and Up next ([player.md](player.md)) | 0.7.0 |
| A better subtitles menu, with auto sync and a delay to set, and a choice of sound tracks: one panel for subtitles, sound and playback ([player.md](player.md)) | 0.8.0 |
| Skip intro, for accounts with premium only: Stremio's times, then the file's chapters ([player.md](player.md)) | 0.9.0 |
| No side bar, as it wasted space: it's gone, and all of it is in the title bar ([design.md](design.md)) | 0.10.0 |
| Marks for watched and in the library on Board's posters: both, and what's begun, with the episode it's at ([design.md](design.md)) | 0.11.0 |
| Zen's components as they come, without corners of our own: every style of ours over Zen's is gone, and what still differs is listed ([design.md](design.md#zens-look)) | 0.12.0 |
| A page for the library: beside Board, Ctrl+2 ([design.md](design.md#library)) | 0.12.0 |
| An installer as a finished product has one, with an icon: [installer.md](installer.md) | 0.12.0 |
| Found while trying it under Wine: with the official app's libmpv on Windows, a film could end where it stood after a seek, when the server closes its connections ([player.md](player.md)) | 0.12.0 |
| Remembering which release was chosen: the release picked for a film or series is taken from then on ([aiostreams.md](aiostreams.md)) | 0.12.1 |
| Remembering which tab of the library was open: it does, with the releases' filter, the volume, the window and the small player ([design.md](design.md#whats-remembered)) | 0.12.1 |
| Next on a row pressed the card behind it, and crashed the app: both, on every press, in every version before. Reproduced with 0.12.0's Windows build: it ends in the same place as the crash Windows recorded on the PC. A crash leaves its reason now ([architecture.md](architecture.md)) | 0.12.1 |
| Found on the way: after opening a title from Library or Search the keys did nothing; closing the window lost changes of the last 30 seconds | 0.12.1 |
| Left from the list of what was to be built before the next version: Discover and Settings ([browse.md](browse.md)), installing and removing addons, and streams from the other addons beside AIOStreams' ([addons.md](addons.md)) | 0.13.0 |
| Found on the way: Escape with a list open left the page instead of closing the list | 0.13.0 |
| Trakt: [trakt.md](trakt.md) | 0.14.0 |
| Found on the way: a film resumed near its end, in a release that's shorter, could be taken for watched to the end, about one time in six; and a title's page had no button for the library | 0.14.0 |
| Picture in picture: [player.md](player.md#picture-in-picture) | 0.15.0 |
| The rest of a close integration with AIOStreams: its sources, services and limits changed from Settings, and posters with ratings ([aiostreams.md](aiostreams.md#settings-and-posters)) | 0.15.0 |
| Left from the official app: the calendar ([browse.md](browse.md#calendar)) | 0.15.0 |
| Found on the way: the title bar's icons couldn't be read on a title with a bright picture | 0.15.0 |
| Trakt through the link in the Stremio account, with nothing to set up: it's used as it is ([trakt.md](trakt.md#through-the-stremio-account)) | 0.16.0 |
| Addons, and most pages of Settings, were hard to read and badly laid out: one layout for all of them ([design.md](design.md#settings-and-the-like)) | 0.16.0 |
| Nothing about the trouble with Local Files ([addons.md](addons.md)). 0.16.0 claimed it and still showed it on a title's releases | 0.16.1 |
| The app shows in docks while it's open, and not as an empty window in Alt+Tab: one window without an owner, and stills of the film ([player.md](player.md#as-other-programs-see-it)). Seen in a dock on the PC | 0.16.0 |
| The video and the app change together on minimizing, maximizing and resizing: both at once now, while something plays ([player.md](player.md#moving-together)) | 0.16.0 |
| Found on the way: at 2560 x 1440 the Calendar left a third of the window empty | 0.16.0 |
| Updates with a progress bar in the app, and no terminal: the app updates itself, with a bar, a ring on other pages, Cancel, and the reason when it fails ([updates.md](updates.md#in-the-app-without-a-terminal)). The update *to* this version is still started by the one before, with its terminal | 0.16.2 |
| After the last episode, back to its page, with it marked as watched: for films too ([player.md](player.md#episodes-and-up-next)) | 0.17.0 |
| Marking as watched: an episode, a season, a series and a film, with Undo ([browse.md](browse.md#right-click)) | 0.17.0 |
| What isn't cached never plays, and a button has the debrid service get it ([aiostreams.md](aiostreams.md#what-isnt-cached)) | 0.17.0 |
| File names on releases, so that one of another series can be told ([design.md](design.md#stream-list)) | 0.17.0 |
| Found on the way: a stream that broke off counted as watched to its end, and so did an addon's notice in the place of a film; Play on a series marked by hand went back to its first episode | 0.17.0 |
| Tooltips that don't flicker from one button to the next: Zen 0.58.0 has one tooltip for a window, which moves from button to button. Every tooltip here is that one now, a release's file name too. *Seen on Linux in the title bar, the releases and the player's bar, and 111 random presses without a crash* | 0.17.1 |
| A release said that it was being cached when the debrid service had never got it, and forgot it on a restart. Now it's *Asked for* until the service's own list has it, says so when there's no sign of it, can be asked for again, and goes on after a restart ([aiostreams.md](aiostreams.md#what-isnt-cached)). An addon's link that first leads on within its own server is followed: before, nothing had been asked for then | 0.17.2 |
| Seen in the same list: a release of which only the name is known had an empty line above it | 0.17.2 |
| A review of all the code, for structure, correctness, cleanliness and speed: every file was read ([review.md](review.md)). What was wrong and is fixed is [below](#what-the-review-found) | 0.17.3 |
| The cast on a title's page: directors, writers and who is in it, and a name opens a search ([design.md](design.md#cast-and-crew)) | 0.18.0 |
| Better than the official app in everything: every screen of it was compared with ours in the source of both ([00-bar.md](00-bar.md#side-by-side)), and what was missing or less good is built ([below](#what-the-comparison-found)). What was left out here without asking is [a list of questions](00-bar.md#left-out) | 0.18.0 |
| Trailers open in the browser, as before: kept so by choice | 0.19.0 |
| A spotlight on Board, from catalogs of one's choice ([design.md](design.md#board)) | 0.19.0 |
| An icon beside the clock with notices of new episodes: what stays is a small process without a window ([tray.md](tray.md)) | 0.19.0 |
| Stremio's links open here, after a press in Settings ([tray.md](tray.md#stremios-links)) | 0.19.0 |
| Profiles: changing, adding, changing one and deleting, with a PIN ([profiles.md](profiles.md)) | 0.19.0 |
| Buttons over pictures were hard to see: one dark backing for all of them, in rows, on title pages, in the spotlight and over films, measured on white pictures ([design.md](design.md#buttons-over-pictures)) | 0.19.0 |
| The spotlight didn't show: its catalogs send no large pictures, so they're looked up now; signing in for the first time turned it off ([design.md](design.md#board)) | 0.19.1 |
| The lists in Settings, Rows had no greatest height ([design.md](design.md#board)) | 0.19.1 |
| Rows with the same name say what tells them apart | 0.19.1 |
| The player's bar more modern, of glass and with a glow: a floating pane, with the film really soft behind it ([design.md](design.md#glass-over-a-film)) | 0.19.1 |
| Marked as watched, an episode gave its minutes left to the next one ([player.md](player.md#where-it-was-left)) | 0.19.1 |
| Sliders more modern and fluid: Zen 0.59.0's, for the time, the volume and in Settings ([design.md](design.md#glass-over-a-film)) | 0.20.0 |
| The film and the app move as one when minimizing, maximizing and sizing: the film is in the app's own window ([player.md](player.md#moving-together)). The film shows there on the PC, with the bar over it | 0.20.0 |
| The bar didn't look like glass: clearer, the film bent at its edge, and light from its coloured parts ([design.md](design.md#glass-over-a-film)) | 0.20.1 |
| Seeking or changing the volume with the arrows doesn't bring a hidden bar back ([player.md](player.md#the-bar-and-the-pointer)) | 0.20.1 |
| On a wide film the bar had a piece of the film in the wrong place: over black it's dark glass now ([design.md](design.md#glass-over-a-film)) | 0.20.2 |
| A very long title without a poster ran out of its card, and stood there twice ([design.md](design.md#board)) | 0.20.3 |
| The spotlight didn't change by itself: it waited while the pointer was anywhere on it, or another app in front ([design.md](design.md#board)) | 0.20.3 |

| A review of the design, the use and the architecture of the whole app, as none had been done: [review-whole.md](review-whole.md). The clear faults are fixed: 9 of 12 in the design, 10 of 13 in the use, and what was small in the code. Every version is reviewed for design and use from now on ([review.md](review.md)) | 0.21.0 |
| Found by it, the largest: the arrow keys work on every page ([browse.md](browse.md#with-the-keyboard)); offline the app says so and has *Try again* everywhere, where Search said that nothing had that name | 0.21.0 |
| The four things that review left as a choice: the spotlight fades and its buttons stay in place ([design.md](design.md#board)), the account's menu is shorter, another release can be chosen over the film ([player.md](player.md#other-releases)), and in the code every page stands alone ([architecture.md](architecture.md#the-apps-own-crate)) | 0.22.0 |
| The cast that some titles' pages lacked. No version took it out: 0.20.3, 0.21.0 and 0.22.0 show the same on the same titles. It comes from whichever addon sent it now, and where none did the page says so ([design.md](design.md#cast-and-crew)) | 0.22.1 |
| *More* beside the cast looked out of place: it's text at the end of the names | 0.22.1 |
| The title bar's places moved from Board to a title's page: nothing in it moves any more, whatever the page ([design.md](design.md#frame)) | 0.22.1 |
| A new version that was found stays on offer while the hourly look runs or fails ([updates.md](updates.md)) | 0.22.2 |
| Undo for *Clear* on what was searched before, and for what else was forgotten or reset without a question: AIOStreams' password, the release that was chosen, the timing of subtitles and sound | 0.22.2 |
| Tooltips on every button without words, an empty Board that says what's really missing, names for the window's own buttons, and panels that end above the subtitles ([design.md](design.md), [player.md](player.md#subtitles-and-audio)) | 0.22.2 |
| A square behind the update's ring: fixed in Zen 0.59.1, which this version has | 0.22.2 |
| What stands in while something loads didn't match what came: every page, compared and measured, with one source for the sizes ([design.md](design.md#while-it-loads)) | 0.22.3 |
| A film got stuck, without its blur, when another program's window opened in front of it: one that's stuck is replaced at the same second ([player.md](player.md#when-the-picture-stops)). It also stopped mpv from waiting for the screen, for a cause that the log didn't bear out | 0.22.4 |
| The same, after the log of it: the graphics card was held up for seconds, not mpv for good. The glass holds up the sound far less while the picture is slow, Windows is asked to serve the app before others, the card decodes again once it has got over it, and a film that only creeps is noticed. Why the card was held up isn't known; the log says more the next time. *For the PC* | 0.22.5 |
| Updates don't pile up gigabytes: what one was built from is cleared a minute after the new version starts, with a switch and *Clear now* on the Updates page ([updates.md](updates.md#what-an-update-leaves)) | 0.22.6 |
| The whole bar with Zen's light, not only its coloured parts: it runs along the edge near the pointer again, on the bar and on every other pane over a film ([design.md](design.md#glass-over-a-film)) | 0.22.7 |
| The blur over episodes that aren't watched was blocky: a real one now ([design.md](design.md)) | 0.22.7 |
| Found in a review by someone who hadn't written the code: a new version that crashes as it opens left no way back. The last one comes back by itself now ([updates.md](updates.md#a-new-version-that-wont-open)) | 0.22.7 |
| The timeline and the volume should grow smoothly under the pointer. They grow in whole pixels, 6, 8 and 10: Zen's to change ([Zen gaps](#zen-gaps)) | Zen |

## What the review of 0.22.6 found

- Another source folder could be chosen while the first was being cleared, and what came of that would have been said of the new one. *Change* waits for it.

## What the review of 0.22.5 found

- The app's place before others on the graphics card was given back once mpv had ended, up to two seconds after a film was closed. A film opened in between would have lost it. It's given back as closing begins.
- What a graphics card is asked for the log was asked on the app's main thread, where one that's held up would have held up the window too. It has a thread of its own.

## What the review of 0.22.4 found

- While a film starts, the thread that hears mpv asked it for the length of the file with the player's state locked. An mpv that got stuck just then would have taken the app's window with it. It asks before it locks now, and the panel's room for subtitles is worked out from what mpv has told already.
- Two mpvs in one window: only the older heard of its size, and the picture was cut off in the small player. Seen under Wine; each has a window of its own.
- A player closed while mpv was stuck never let go, so that nothing else could be played.

## What the review of 0.22.3 found

- **A face's initial showed for a moment** before the photo came, which is the same fault as the ones this version is about. What stands in is a face without a letter now, and the initial is only for those without a photo.
- **A channel's videos** had 8 px of nothing before *Find an episode* in a narrow window.
- **The backdrop went dark** when an addon told of a picture of its own, until that was there. The one before stays under it.

## What the review of 0.22.2 found

- **The window's buttons did nothing for a screen reader on Windows**, though they had names by then: the mouse is Windows' own business there, and GPUI presses for a screen reader as if by mouse, so both were left alone. They listen to a screen reader by itself now.
- **Discover led to the account** where it has no catalogs, with the same fault as Board.
- **A failed look said *Checked just now***, right after saying that it couldn't.
- **Subtitles switched on by a key** with a panel open already went under it.
- **"Written by" stood without a name** at the end of its line where the name didn't fit, in windows about 1000 px wide.

## What the review of 0.22.1 found

- **A name with a line break in it**, which an addon can send, made its line two high and pushed the rest out of sight, and measuring it would have stopped a debug build. Names are one line as they're read.
- **The two sides of the search box weren't equally wide**: it stood up to 10 px off the middle, and in the smallest window an update's ring moved it by 3 px. The test found it.
- **What's in the bar stood half a pixel higher** on pages with a line under it than on those without.
- **Local Files** could be named among those who had trouble, when nothing should speak of it.
- **With faces, *More* stood a face's width away from the last one** wherever not all of them fit.

## What the review of 0.22.0 found

Of the version's own changes, before it went out. All of it was so before 0.22.0 too, and came to light as each page was taken apart and tried again:

- A title that was removed from the library stayed on the Library page, beside the notice that it's gone, for as long as it could be undone. It goes at once now, and is back with *Undo*.
- With the small player open the keys did nothing once the button that had them was gone, as after *Start caching*.
- *Try again*, and another release for a film that hadn't loaded, began at its start and not where it had been left.
- A link of which only the id is known, and which turned out to be a series, opened its page also when somebody had gone on to another one by then.

## What the review of 0.21.0 found

Of the version's own changes, before it went out ([the one of the whole app](review-whole.md) is apart):

- Right went from a card in Continue watching to the cross in its corner, which can't be seen, and Enter took the title out. The arrows leave out what's inside a card or a row.
- Two rows of Board could both seem to have had the focus, and Back went to either.
- What was searched for still stood in the box after going back past Search.
- The part of the spotlight's picture behind the scrollbar could stay away after a turn, as nothing drew the window once more.
- *Try again* in Search asked for nothing: core takes the same search as done. So it did for a title's page.

## What the review of 0.20.1 found

Before it went out:

- The clearer glass relies on mpv holding back what's bright. A shader that a graphics card doesn't take would have left white words on a white film: the panes go dark then.
- Panels beside a wide film had a hard line where the picture ends.
- The light round the bar's coloured parts was drawn while the bar was hidden, which took a third more work with nothing to see.
- A test of the updater looked for the end of a process too early on a busy machine, and failed now and then.

## What the review of 0.19.1 found

- The panels beside a film, *Up next* and *Skip intro* stood 12 and 24 px from the window's edge and the new bar 20: all of them 20 now.

## What the review of 0.19.0 found

- An answer that was asked for before the profile was changed could still land with the next one: releases from the other's addons, a season marked in the wrong history, AIOStreams' state, an own Trakt app. Each question remembers now for whom it was.
- The time bar, the end time and the line under a title over a film were grey on a bright picture, and so was the spinner.
- *Quit* in the account's menu had a word too many, and Updates said that closing the window stops an update when it doesn't.

## What the comparison found

Built in 0.18.0. Seen on Linux with the made-up addons and account, unless it says otherwise.

- **A title's page**: cast and crew, its own lettering, all of what it's about, the trailer, like and love, links to IMDb, genres and a link to share. Finding an episode, going to the one to watch next, what's left of a begun one, pictures blurred until they're watched, and a season and episode by number where an addon tells of none. One addon's releases alone. Channels and videos without a number play.
- **Board**: rows go on past their first page; their order, and which are hidden, for accounts with premium. Notices of a series' new episodes off and on.
- **Search**: what was searched before; links to a title, an addon or a video.
- **The player**: Windows' media panel and the media keys (*only built, for the PC to try*), a clock with when it ends, twice the speed while the mouse is held, the loading speed, only the languages wanted, the outline's colour, saving subtitles, one's own `mpv.conf`, what it's about and who is in it, NVIDIA's upscaling (*only built, for the PC to try*).
- **The app**: everything larger or smaller, the official app's keys without Ctrl, a search for settings, Stremio's pages for the account, an addon's link, the calendar's link.
- **Found on the way**: a title with less than a minute left said "0 min left" on Board.

## Next

1. Trying what's new since 0.1.0 on the PC, and measuring both apps ([WINDOWS.md](WINDOWS.md)).
2. From that: tighten the targets in [00-bar.md](00-bar.md).
3. Everything asked for was to reach the PC in one version. So `main` went from 0.5.1 to 0.11.1 at once, with every row above without "phase 8". All of it is built and was tried together on 2026-12-24: on Linux, hundreds of random keys and clicks while playing, and the player opened and closed ten times over without memory growing; and under Wine every test but those that need libmpv, and the one that reads the process's memory, which Wine doesn't tell. 
4. **The installer went first**, in 0.12.0, and the rest reached the installed copy together as 0.13.0: Discover, Settings, addons, streams from other addons. Tried together on 2026-12-24: about 1,500 random clicks and keys over all pages on Linux and more on the Windows build under Wine, without a crash.
   0.15.0, with AIOStreams' settings, the calendar and picture in picture, had about 1,000 random clicks and keys on Linux and as many with the Windows build under Wine, a fifth of them with the small window out. 0.16.0 had about 700 on Linux and 250 with the Windows build. 0.18.0 had about 460 on Linux and 260 with the Windows build, the new keys and sizes among them, and a film played with everything at 125%. 0.19.0 had about 600 on Linux and 220 with the Windows build. 0.19.1 had about 460 on Linux and 350 with the Windows build, more than half of them in the player with its glass. 0.20.0 had about 300 on Linux and 200 with the Windows build, most of them in the player. 0.22.0 had about 1,900 on Linux, most of them arrow keys, and 180 with the Windows build.
5. Watching something with 0.16.0 or later on the PC, and it's checked that Trakt has it once. An own Trakt app only for what it adds.
6. Settings, AIOStreams with the password of a real one, once. Then the same for the made-up AIOStreams.
7. The film in the app's own window (0.20.0) on the PC: it shows there, under the controls. Whether it moves with them, and the clearer glass of 0.20.1 ([WINDOWS.md](WINDOWS.md)).
8. Phase 2's leftovers and polish: Windows' media keys and panel, a clock in the player, and whatever still loses to the official app.
9. Tests of the other pages by themselves, as each is worked on (`stage.rs`).
10. Every version's changes are reviewed before they go out ([review.md](review.md)). The whole of the code was, for 0.17.3.

## What the review found

All of it is in 0.17.3.

**Wrong, and fixed**
- Holding Space plays at twice the speed. Changing window or going back while it was held left it at that speed for good.
- A picture that failed to load once, or was cut off while it was written, was missing until the next start or for good. Now it's asked for again after a while, and what isn't a picture isn't kept.
- After a power cut the account's files could be empty, which signs the app out: they're on the disk now before they take the old ones' place. Trakt's and AIOStreams' keys too.
- A change that Trakt refused also took back others made since.
- After leaving Trakt, something still being sent could put the old account's list back on the disk.
- A field of AIOStreams' answer that the app never used could stop the whole answer from being read. Those aren't read any more.
- Subtitles were fetched whole before their size was looked at, and pictures had no limit at all.
- Search called channels and TV "Series". The setup's list of licences had the app's own Trakt part among those of others.

**Slow, and fixed**
- A long season drew all of its episodes, in view or not, on its page and in the player's list. See [the figures](#measurements).
- After a fast scroll, pictures that had gone past were fetched before those in view.
- The Updates page looked through the source folder's files in every frame; moving picture in picture wrote a file at every step; the player's list of tracks was copied with every tick; Search copied every title four times; addons' answers that hadn't changed were written again.

**Tidied**
- `watch.rs` was 1,600 lines about everything: its keys, its small player, its controls and its view have files of their own.
- What was written two to five times is there once: whether an episode is out, what kind a title is, an empty page, the small pictures' controls. Unused fields and parameters are gone, and comments that stood in the wrong place are where they belong.

**Left as it is**
- All of Board is read again when one of its rows changes. It's a few milliseconds, some twenty times at the start.
- `Backdrop` draws the window six times a second: Zen's to change ([Zen gaps](#zen-gaps)).
- `watch/tracks.rs` and `title.rs` are about a thousand lines each, of one thing each.
- What Stremio's account key is kept in is as before: phase 4.

## Measurements

The finished build on the Linux machine, with the made-up addons and no graphics card, on 2026-12-25 and 26. Work is what the app's own thread used in 10 s, of 10 s.

| What | 0.17.1 | 0.17.3 | 0.18.0 | 0.19.0 | 0.19.1 | 0.20.0 | 0.20.1 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Start to the first frame, Board's rows already in it (the middle of three) | 0.16 s | 0.17 s | 0.16 s | 0.16 s | 0.15 s | 0.15 s | 0.15 s |
| Memory, idle on Board | 120 to 133 MB | 133 MB | 140 MB | 130 MB | 141 MB | 125 MB | 129 MB |
| Memory, playing a 720p file of 450 MB, picture not drawn. Up to 225 MB of it is read ahead | 519 MB | 516 MB | 490 MB | 493 MB | 510 MB | 482 MB | 491 MB |
| Work, idle on Board | 0.8 s | 0.9 s | 0.7 s | 0.8 s | 0.7 s | 0.6 s | 0.8 s |
| A series with 300 episodes a season: memory | 222 MB | 168 MB | 142 MB | 90 MB, opened by a link | not measured | not measured | not measured |
| Its page: work | 2.0 s | 0.4 s | 0.4 s | 0.4 s | not measured | not measured | not measured |
| The player's list of its episodes: work | 2.3 s | 1.0 s | 0.7 s | not measured | not measured | not measured | not measured |

0.19.0 was measured again beside 0.19.1 and had 141 MB idle on Board too. What the glass over a film costs is in [player.md](player.md#glass).

While a film plays, the app's own thread worked 0.25 s of 10 s with the bar hidden, and 0.35 s with it shown, in 0.20.0 as in 0.19.1: the new sliders cost nothing that can be measured. Nor does the clearer glass of 0.20.1, measured beside 0.20.0. The whole app, with a processor drawing in place of a graphics card, takes a tenth more with the bar shown, for the soft light in it.

0.22.0, with every page on its own in the code, was measured beside 0.20.1 twice, with 30 rows on Board: the first frame after 0.15 s in both, 134 and 150 MB against 149 and 155 MB, and 0.6 s of work in 10 s in both.

Beside the clock, with the window closed, 0.19.0 takes 26 MB in all and no work that can be measured in 20 s.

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

- What stays out by decision: [00-bar.md](00-bar.md#left-out).
- Of the official app's profiles: copying another account's library into one, and choosing a Gravatar ([profiles.md](profiles.md#not-here)).
- AIOStreams' admin parts, on purpose ([aiostreams.md](aiostreams.md#settings-and-posters)).

- Windows' setting for no animations isn't read ([review-whole.md](review-whole.md), U13).

## Unverified

- On Windows: what the unticked lines of [WINDOWS.md](WINDOWS.md) ask, and the test above under Wine isn't Windows. Updating, the menus and the small player haven't run there.
- The Windows build made on Linux has run under Wine only, and there with a GPUI changed for it: Wine lacks parts of Windows that GPUI needs.
- HDR and hardware decoding.
- Start caching with a real debrid service: through one addon's link the torrent came into the service's list, through another's it didn't, though that addon's answer hadn't been understood as a refusal ([aiostreams.md](aiostreams.md#what-isnt-cached)). What each addon answers, and whether AIOStreams' `library` mark comes in time, is for the PC and its log.
- Trakt: nothing has been said to the real one yet, nor to Stremio for it.
- Alt+Tab, the taskbar and docks on Windows: Wine has none of them.
- Why a certain title has no cast on the PC: its addons can't be asked from here. Its page and *More* say who was asked and what came.
- What real addons send of cast and crew: made after core's and the shell's source, and after how AIOMetadata's is described ([design.md](design.md#cast-and-crew)).
- Windows' media panel, the media keys and NVIDIA's upscaling: built for Windows, and nothing here can show them.
- Like and love, notices of new episodes, the rows' order: only against a made-up Stremio.
- Profiles of a real account: made after core's and the official app's source, tried on a made-up account.
- The icon beside the clock, its notices, sleep, and Windows' page to choose an app for links: under Wine only ([tray.md](tray.md#checked)).
- Changing the settings of a real AIOStreams, and its rating posters.
- Picture in picture on Windows itself: whether the picture and its controls stay together while it's dragged. Under Wine they do.
- An update in the app with the real git, Rust and Visual Studio on Windows ([updates.md](updates.md#checked)): under Wine they were stand-ins.
- Everything marked *inferred* or *PC* in the specs.
- What's tried here is tried on made-up addons. `ADDONS=FILE tools/demo.py` adds Stremio's official ones as they describe themselves; real ones may differ in more than that.

## Zen gaps

General parts the app needs that Zen for GPUI v0.59.1 doesn't export. They're made here for now.

- A remote image with a disk cache, a placeholder and a fallback (the Compose library has one). Here: `art.rs`.
- A row that scrolls sideways with arrows, draws only what's in view and doesn't snap. `Carousel` draws every slide. Here: `shelf.rs`.
- `Avatar` draws a photo square: its round corners don't cut what's in them (GPUI clips to a rectangle). Here: `people.rs` draws the photo round over it.
- Window buttons for an app that draws its own title bar. Here: `buttons.rs`.
- Whether Escape closed a popup, for a page that would otherwise go back on it. Only Zen's own handler knows, so the key is sent a second time to ask it. Here: `Root::escape`.
- A ground for buttons over a picture: `Button` has none that's seen on any picture. Here: `look.rs` puts one behind it ([design.md](design.md#buttons-over-pictures)).
- `CodeInput` can't hide what's typed, for a PIN. Here it shows, as nothing else can take four digits one by one.
- A row of a `SortableList` that's dragged goes out of sight once its own place has scrolled out of the list's view, while the gap for it still shows: it's painted from there and cut off. Here since lists scroll in their cards, 0.19.1.
- `Skeleton`, `Card` and the rest have glass for a page. Over what another window draws they can't blur; here mpv does ([player.md](player.md#glass)).
- `glow_edge` lights an element's border, and can't be had without one. Glass over a film has none, so here a border that can't be seen lies round it (`watch/glass.rs`).
- A slider's track grows in steps: its edges are laid on whole pixels, so at 100% it's 6, then 8, then 10 px, about 50 and 125 ms after the pointer comes (*measured*, the same with the film paused; no frame was left out). At 125% there are three steps too, at 150% four or five (*by sums*).
- Icons: link, a circled minus for *Mark as unwatched*, home, window minimize, maximize and restore, fullscreen, subtitles, person, a filled bookmark, a compass, a puzzle piece.
- `Backdrop` drifts six times a second for as long as the window is open, and each step draws the whole window again. It could rest while the window isn't the active one. (Without a graphics card, as on the Linux machine, that's a whole processor core; with one it should hardly show. M12 will tell.)
- `Carousel` slides, and can't fade. Here `spotlight.rs` leaves its slides empty and fades what's over them.
- `CarouselPrevious` and `CarouselNext` have a name for screen readers and no tooltip. Here `spotlight.rs` puts one round them.
- `ScrollArea` keeps 10 px for its bar, which a picture across the page can't go under. Here `spotlight_edge` draws that part.
- Its bar has a small triangle at each end, as Windows had before 11.
- `Side` has Below and Beside; a player bar would like its menus Above by choice (they do flip up by themselves).

In GPUI: no list of what can have the focus, with where it is, for keys that go to what's nearest (`arrows.rs` goes through all of them instead). Focusing something scrolls it just into view, without the room round it.

In GPUI too: no way to hide the pointer until it moves, and none to keep a window's shape while it's sized. The player needs both.

## Changes since the feasibility study

- Zen went from 0.30.1 to 0.59.1, and its GPUI pin from `fc82fa25` to `f9747ed7`.
- stremio-core went to 0.72.0, which keeps a new optional `badges` list on streams. AIOStreams' own parsed data is still dropped, and AIOStreams doesn't send badges.
- stremio-shell-ng now has a GPL-3.0 licence.
- AIOStreams' `requiredFields` drops results; the study described it as choosing fields.
