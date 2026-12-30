# On the Windows PC

A ticked line was seen on the PC; the rest is for these steps to find out.

## The installer

The quickest way in, since 0.12.0 ([installer.md](installer.md)). It was made on Linux and tried under Wine, so each line is new.

- [ ] Run `StremioZen-0.20.0-setup.exe`. Windows warns, as it isn't signed: *More info*, *Run anyway*. It asks for no administrator.
- [ ] The app opens, signed in, with your Board as it was.
- [ ] The icon is sharp in the title of Alt+Tab, on the taskbar, in Start and in Installed apps, where the version is the setup's.
- [ ] Play something: the picture shows with the controls over it.
- [ ] Start it a second time from Start: the first window comes to the front.
- [ ] Run the setup again while a film plays: it closes the app, and *Resume* goes on from there.
- [ ] *Updates* finds your checkout. After an update, Installed apps has the new version.
- [ ] Uninstall, say no to deleting the data, install again: still signed in.

## Build

You need Rust through rustup, and Visual Studio's *Desktop development with C++* with a Windows SDK, as for any GPUI app here. The SDK's `fxc.exe` compiles GPUI's shaders. Rustup fetches Rust 1.100 by itself.

```powershell
git clone -b main https://github.com/r1nzai/stremio-zen
cd stremio-zen
cargo run --release
```

From 0.2.0 on it updates itself from this checkout: *Updates*, in the account's menu. A checkout from before there was a `main` needs this once:

```powershell
git fetch
git switch main
cargo run --release
```

The first build takes a while. If Cargo can't fetch Zen or GPUI, let it use your own git: `$env:CARGO_NET_GIT_FETCH_WITH_CLI = "true"`.

**mpv.** Playing needs `libmpv-2.dll`. The app looks for it in this order: the file that `STREMIO_ZEN_MPV` names, beside `stremio-zen.exe`, where the setup puts it, then in the official Stremio's folder (`%LOCALAPPDATA%\Programs\Stremio`, `%ProgramFiles%\Stremio`). With Stremio installed there's nothing to do. *Its place there is confirmed in shell-ng's installer, not on a PC.*

**Where things are.** `%LOCALAPPDATA%\stremio-zen`: core's state, addon answers, posters, and `log.txt`. The log has no addresses and no passwords in it. Delete the folder to start afresh.

## Try it

Sign in under Account, at the top right. Your addons and library come with the account, and AIOStreams is set up from the addon itself; there's nothing to type in.

Each line is something only the PC can tell. Write what you see beside it, or just what's wrong.

**The window (B4)**
- [x] It opens with its own title bar and no second one.
- [ ] Drag it by the empty parts of the title bar, on both sides of the search box; double click there; Win + arrows. Board, Back and the account press at once and never drag.
- [ ] Rest the pointer on the maximize button: Windows 11's layouts show.
- [ ] Maximized, no edge is cut off.

**All of it by keyboard, and without a connection** (0.21.0)
- [ ] On Board: Down goes to *Watch*, Down again to Continue watching, and the arrows go on from there. It's always easy to see where the keyboard is.
- [ ] On a series: Down to *Resume*, on to the episodes, and Right to the releases.
- [ ] The spotlight's picture reaches the window's right edge, behind the scrollbar, and nothing flickers there as it turns.
- [ ] Turn the network off. Search, Board and a title's page say so, and *Try again* works once it's back on.
- [ ] If a line over Board's rows says that an addon had trouble: which one, and how often it's there.

**Other releases, over the film** (0.22.0)
- [ ] O, or the button beside *About it*: the list over the film, with what's on first. Another one goes on from the same second. How long is it dark in between?
- [ ] One that doesn't play: *Choose another* opens the same list, and what's picked starts where the first would have.
- [ ] The spotlight fades from one title to the next, without a jerk, and its buttons stay where they are.

**In the taskbar, Alt+Tab and a dock** (0.16.0). For each: one Stremio Zen, with its name and icon, and a small picture that isn't empty.
- [x] On Board, with nothing playing: a dock lists it.
- [ ] While a film plays: the small picture is of the film with its controls, and moves. Also in fullscreen.
- [ ] Minimized while a film plays.
- [ ] After closing the film.
- [ ] While a film plays, open another app over it and click Stremio Zen again: the picture and its buttons are together at once.
- [ ] Win+Ctrl+arrow to another virtual desktop while it plays: nothing of it is left there.

**Trakt through your Stremio account** (0.16.0)
- [ ] Settings, Trakt says *Connected*, or that the link has expired.
- [ ] Watch some minutes of something: Trakt shows it as watching now. Watch one to its end: it's in the history once.

**Settings and Addons** (0.16.0)
- [ ] Maximized, each entry of the list at the left uses the window's width, and your addons have their logos.
- [ ] A title with *Some sources had trouble* doesn't name Local Files (0.16.1).

**Picture in picture** (0.15.0)
- [ ] Press W while something plays: it goes on in a small window at the bottom right, over your other apps.
- [ ] Drag it, pull its corner: the picture and its buttons stay together, without black edges.
- [ ] Minimize the app: it plays on. Double click it: the app is back, at the same second.
- [ ] With a second display: drag it there, close it and open it again: it's there.

**AIOStreams' settings** (0.15.0). A save counts for all your devices.
- [ ] Settings, AIOStreams: give it your password. Your sources and services are the ones listed.
- [ ] Turn one source off, Save, open a title: it's not among the releases. Turn it on again. On AIOStreams' own page nothing else has changed.
- [ ] *Ratings on every poster*, if a poster service is set up there.

**Calendar** (0.15.0)
- [ ] Ctrl+4: your series, on the days the official app has them.

**An own Trakt app** (0.14.0), only if you want what it adds
- [ ] Settings, Trakt, *Set up*. Trakt's page may look different from what's said there.
- [ ] Watch some minutes of something and close it: Trakt has it as in progress. Watch one to its end: it's in the history once, not twice.
- [ ] Go on with something in another app that has Trakt: Continue watching has it there within minutes.
- [ ] The watchlist and the recommendations on Board are yours.

**Discover, Settings and addons** (0.13.0)
- [ ] Discover: pick a genre and scroll far down.
- [ ] Addons: the Community list loads; install one, see its streams under AIOStreams', and remove it.
- [ ] Settings: pause when minimized; with a receiver, Dolby and DTS as they are.

**What was fixed and is remembered** (0.12.1)
- [ ] Press the arrow at the end of a row, quickly and often: it moves, opens nothing, and nothing crashes.
- [ ] Pick a release from the list, close it, press Resume: the same one plays. So does the next episode.
- [ ] Choose Films in the library, move and size the window, close the app and open it: all as it was, also on a second display.

**Library** (0.12.0)
- [ ] Ctrl+2: everything your account keeps, the last watched first, with as many titles as the official app.
- [ ] Type in *Find in your library*, press Down: the arrows go through the posters, Enter opens one.

**Board and addons (B1)**
- [x] Your addons' rows show with posters.
- [ ] Quit and start again: they're there at once.
- [ ] Trakt's history shows each series once, the latest first (0.1.1).
- [ ] Speed, in the account's menu, shows how long each addon takes.

**Updating from source** ([updates.md](updates.md), 0.2.0)
- [ ] `git status` in the folder says `main` (0.5.1).
- [ ] *Updates* shows the version and says it's up to date.
- [ ] With something new on GitHub: a dot on the account's button at the top right, a toast, and what's new on the page.
- [ ] From 0.16.1 and before, *Update from source* opens a build window, for the last time: that version starts it.
- [ ] From 0.16.2 on: no window opens or flashes, the bar moves with the step in words, and a ring in the title bar shows it on other pages.
- [ ] The PC and the app can be used meanwhile, and a film plays without stutter.
- [ ] *Cancel* ends it: Task Manager shows no `cargo`, `rustc` or `link` a moment later. So does closing the app during a build.
- [ ] Once built, it asks to restart and doesn't by itself. After *Restart now* your account and posters are still there.
- [ ] Press it while something plays: the film goes on, and *Restart now* shows once you leave it.
- [ ] Beside the exe there's no `stremio-zen.exe.old` two minutes later.

**Watched and cached** (0.17.0)
- [ ] The last episode of a season that has no next one, or a film, to its end: back on its page, with a tick. The official app and Trakt have it as watched.
- [ ] A season marked as watched and undone; one marked and left: the official app has it a minute later.
- [ ] Each release shows its file's name.
- [ ] A release that isn't cached doesn't play. *Start caching* on it: TorBox's own page lists it, and the row turns to Cached once it's done.

**Search (B2)**
- [ ] Ten searches. No title shows twice, and no two different ones became one.

**Right click and Continue watching** (0.4.0). This writes to your real account, and to your other devices with it.
- [ ] Right-click a poster, a Continue watching card, an episode and a release: each has its menu, at the pointer.
- [ ] The cross on a Continue watching card removes it. Press *Undo*: it's back in its place with the same time left.
- [ ] Remove one for good and wait a minute: the official app doesn't have it in Continue watching any more, and still has it in the library.
- [ ] Mark an episode as watched: it gets a tick, and Trakt has it, if it's connected or its addon is installed.

**A title's page** (0.3.0)
- [ ] Maximized: episodes left, releases right, each with its own scrolling. Picking an episode changes the releases beside it.
- [ ] Scroll the left side: the name, episode, year and rating come into the title bar, and the picture goes dark.
- [ ] Snap the window to a third of the screen: pressing an episode shows its releases, and Esc goes back to the same place in the list.

**Closed, but beside the clock** (0.19.0)
- [ ] Close the window: an icon stays beside the clock, perhaps under the arrow, and a notice says so once. Task Manager shows one small `stremio-zen.exe`. Its memory, please.
- [ ] Click the icon: the app opens at once, as it was. Right click: *Open* and *Quit*, which ends all of it.
- [ ] When a series in your library has a new episode, a notice names it. A press on it opens the app.
- [ ] Close the window while an update builds: the icon goes on with it, and the app that's opened later is the new one.
- [ ] Put the PC to sleep over an hour and wake it: the icon is there and works.
- [ ] *Stay beside the clock* off, in Settings, This PC: closing the window ends all of it.

**Stremio's links** (0.19.0)
- [ ] Before anything is pressed, a `stremio:` link in the browser opens what it did before.
- [ ] Settings, This PC, *Open them here*. With the official app installed Windows asks which one: choose Stremio Zen. A link then opens here, with the app open and closed.
- [ ] *Stop*: the links are the official app's again. Uninstalling does the same.

**Profiles** (0.19.0)
- [ ] The account's menu has your profiles, with the official app's names and pictures. Change to another one: another library and Continue watching. The PIN is asked for where there's one.
- [ ] Watch something in one. The other one, and its Trakt, know nothing of it.

**The clearer glass** (0.20.1)
- [ ] The bar is clear glass: the film's colours show in it, and bend at its edge. The words can be read over a bright scene.
- [ ] A wide film, with black above and below (0.20.2): the bar on the black is dark glass, with nothing of the film in it. Where the film ends under the bar, there's no line.
- [ ] *Drawn by* in Speed, picture and details says `gpu-next by d3d11`.
- [ ] With the bar hidden, the arrows seek and change the volume with only a line at the top. The bar stays away.

**The film in the app's window, and the sliders** (0.20.0)
- [x] A film shows, with the bar over it.
- [ ] Drag an edge of the window while it plays: the picture goes along, without the desktop showing at the edges.
- [ ] The small player in each corner, and picture in picture there and back, more than once.
- [ ] Close the app with its cross while a film plays: it goes at once, and *Resume* knows where.
- [ ] An HDR film is as bright as before, and with hardware decoding (Speed, picture and details).
- [ ] The time bar and the volume are thin lines that grow under the pointer, with the time in a bubble over the bar.

**The spotlight by itself, and long titles** (0.20.3)
- [ ] With the pointer resting on its picture, it changes every 8 s, also with another window in front of a part of it.
- [ ] With the pointer on its words or buttons it stays, and goes on soon after.
- [ ] Minimized for a while and back, it goes on.
- [ ] A title without a poster and with a very long name stays in its card, in Search too.

**The spotlight, the player's bar and what's left of an episode** (0.19.1)
- [ ] With Trakt's Recommendations chosen in Settings, Rows, the spotlight shows. If not, that page says why under the catalog.
- [ ] The bar over a film is a pane of glass: the film is soft behind it and moves with it. It fades in and out without a jump, in fullscreen too, and with an HDR film.
- [ ] The small player and picture in picture have the same glass, in the right place while they're dragged and sized.
- [ ] Marking an episode as watched leaves the next one without minutes left.

**The spotlight, and buttons over pictures** (0.19.0)
- [ ] Large pictures over Board's rows that change by themselves, and stop while the pointer is on them.
- [ ] The row's arrows, the small player and the buttons over a film are easy to see on a bright picture.

**Cast, trailers and the rest of a title's page** (0.18.0)
- [ ] A film from Cinemeta has directors, writers and a cast under the button, and a name opens a search. The same with your own metadata addon: photos and roles too? If a title you know has none, tell me which addon its page comes from.
- [ ] A title without a cast says who sent none. If one that should have a cast lacks it, tell me what stands there, and what *More* says under *Told by* (0.22.1).
- [ ] From Board to a title's page and back, nothing in the title bar moves (0.22.1).
- [ ] The title's own lettering stands where the name was.
- [ ] The trailer opens in the browser. Like and love are the same in the official app.

**Smaller things** (0.22.2)
- [ ] While an update is on offer it stays so, also after an hour offline.
- [ ] *Clear* on what was searched before, then *Undo*: they're back.
- [ ] With *Releases* or *Subtitles* open over a film, two lines of subtitles can be read to their end.
- [ ] Minimize, maximize and close work by the mouse as before, with snap layouts on maximize. With Narrator on, each says its name.
- [ ] During an update, the ring in the title bar has a round glow and no square.

**The light on the glass** (0.22.7)
- [ ] Along the edge of the player's bar and of the panels over a film, a light in the theme's glow follows the pointer. Faint, one line, and gone where the pointer isn't near.
- [ ] The film stays as smooth while the pointer moves over the bar.

**After an update** (0.22.7)
- [ ] `stremio-zen.exe.old` is beside the exe at first, and gone a minute after the new version's window opened.

**Clearing up after updates** (0.22.6)
- [ ] A minute after the first start of 0.22.6, `target\update` in the source folder is gone, and *Build files* on the Updates page says there are none. If they're still there, the page or `log.txt` says why.
- [ ] `target\release` and `target\debug`, if there are any, are still there.
- [ ] The next update works, and takes about as long as the first.
- [ ] After an update that failed or was cancelled the files stay, and *Clear now* takes them.

**A window in front of a film** (0.22.5)
- [ ] While a film plays, open a Chrome window over it, over all of it and over a part, with a video in it too. Go back to the film: it plays, and the blur is behind the controls.
- [ ] The same in fullscreen, and with the small player.
- [ ] It looks as smooth as before, above all when the camera moves sideways.
- [ ] If the picture stops all the same, `log.txt` in `%LOCALAPPDATA%\stremio-zen` has what's needed to find out more: *graphics cards*, *the film is held up* with the card's memory, *the film goes on after*, *mpv is stuck*. One that's stuck for good is back after 10 to 15 seconds, at the same second.
- [ ] The log also says whether Windows let the app go before others on the graphics card.

**While it loads** (0.22.3)
- [ ] Board, a title's page, Search and Addons: what stands in turns into the real thing without anything moving. If something still jumps, a screenshot of just before it says which.

**Windows' media panel** (0.18.0)
- [ ] While something plays, the panel over the volume shows the title, the episode and the poster. The keyboard's media keys pause, play and change the episode, also from another program.
- [ ] With an NVIDIA RTX card: Settings, Playback, *Upscale with NVIDIA RTX*, then a 1080p film. `log.txt` has no complaint about `d3d11vpp`, and the picture is as smooth as before.

**Playing: the riskiest part**
- [x] Open a title. Its releases show with resolution, audio, size and cached.
- [ ] Play. The picture shows, with the controls over it.
- [ ] Drag the window, resize it, maximize it, press F for fullscreen and Esc to leave. The picture and the controls never come apart, and nothing flashes.
- [ ] Move it to another monitor, if there is one.
- [ ] Minimize, restore and maximize: the picture and the controls go and come as one, with Windows' own animation (0.20.0).
- [ ] HDR looks as it does in the official app.
- [ ] `log.txt` says `decoded by d3d11va` after playing something.
- [ ] Closing the window ends the program.

**The bar, the pointer and the keys** (0.6.0), in a window and in fullscreen
- [ ] Leave the pointer on the picture: it goes with the bar after 2.5 seconds. Move it slowly: both come back at once and stay.
- [ ] Leave it on the bar for 10 seconds: both stay. Move it slowly along the bar, over the buttons: it never flickers.
- [ ] Hold the seek bar's knob for 10 seconds without moving: nothing goes.
- [ ] Click the volume, then press Left twice: it goes 20 seconds back, says so, and the volume stays.
- [ ] On a big 4K release: press Left ten times quickly. It goes back 100 seconds; note how long until the picture moves.
- [ ] Volume to 200% on something quiet: louder, and it doesn't crackle.

**Episodes** (0.7.0)
- [ ] In a series, the next button changes to the next episode in the same quality and from the same group, with your AIOStreams.
- [ ] E opens the list over the picture; it plays on behind, and scrolling the list doesn't make it stutter.
- [ ] Near the end the next episode is announced, and starts by itself.

**Subtitles and sound** (0.8.0)
- [ ] S lists your languages, and picking one from an addon shows it within a second or two.
- [ ] A film whose subtitles are off: press *Auto sync*. Note how long it took, whether it's right, and the film's release if it isn't.
- [ ] *Match by ear*: press the line you hear, and they fit.
- [ ] A release with two languages of sound: A shows both, switching changes what you hear, and lips still match.
- [ ] The next episode keeps both choices.
- [ ] Drop an SRT file on the picture: it shows.
- [ ] D shows the file's HDR and that the graphics card decodes it. Copy those details for me if something plays badly.

**Where it was left** (0.6.0). This writes to your real account.
- [ ] Watch five minutes, press Back until it closes: Continue watching has it, with the time left. Play it again: it goes on from there.
- [ ] The official app has the same time. Watch on there, start this app again: it goes on from there too.
- [ ] End the app in Task Manager while something plays. Start it: it's at most 5 seconds behind.
- [ ] Board's posters: a tick on films and series you've finished, an episode's number on series you're in, a ribbon on what's in your library. Tell me of one that's wrong.
- [ ] Start an episode of a well-known series: *Skip intro* comes with the titles and ends where they end. If it never comes, the log says whether Stremio answered.
- [ ] Skip to the last minute of an episode you did watch, and let it end: it has a tick, and Continue watching has the next one.

**The small player** (0.5.0)
- [ ] Back while something plays: it goes on in the bottom right corner, with no black or white flash.
- [ ] Open other pages and scroll: the picture stays in its place, and only there.
- [ ] Drag it to each corner. The picture and its frame go together. If the picture trails, say by how much.
- [ ] Pull its inner corner to size it. Move and resize the app's window with it there.
- [ ] Click it: it's large again at the same second. The cross stops it.

If the picture is black, or shows beside the window rather than in it, stop there: `log.txt` and one screenshot say most of what's needed.

## Measure

Both apps, the same account, the same network. Open them, do the same in each, then:

```powershell
powershell -ExecutionPolicy Bypass -File tools\measure.ps1 "idle on Board"
```

It prints memory and CPU for each app with all its processes, and adds them to `target\measurements.csv`. Five moments, a few minutes in all:

| Say | Do first |
| --- | --- |
| `"idle on Board"` | Start both, wait a minute |
| `"after scrolling"` | Scroll Board to the end and back, twice |
| `"playing 4K"` | The same 4K release, 30 seconds in. One app at a time |
| `"after playing"` | Back on Board for a minute |
| `"after an hour"` | Leave both open |

Three things to time by hand in the official app, with a phone's stopwatch, five times each and the middle one kept: from starting it to posters on Board; from opening a title to its streams; from picking a stream to the picture. In this app Speed shows the same figures, and *Copy these figures* copies them.

They go into the last column of the table in [00-bar.md](00-bar.md).

## Without an account

`tools/demo.py` serves made-up addons on the same machine:

```powershell
python tools\demo.py demo-data C:\path\to\any-video.mkv
```

and in another window:

```powershell
$env:STREMIO_ZEN_DATA = "demo-data"; cargo run --release
```

## Settings for testing

| Variable | Does |
| --- | --- |
| `STREMIO_ZEN_DATA` | Another folder for everything it keeps |
| `STREMIO_ZEN_MPV` | A `libmpv-2.dll` to use |
| `STREMIO_ZEN_MPV_OPTIONS` | mpv options, as `hwdec=no vo=gpu` |
| `STREMIO_ZEN_AIOSTREAMS` | An AIOStreams addon link, when the addon isn't installed. It holds a password: set it for one session, never in a file |
| `STREMIO_ZEN_LOG` | What to log, as `debug` |
