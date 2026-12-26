# Player

mpv draws into its own window, with GPUI's controls in the app's see-through window above. Stremio's own Windows shell does the same with WebView2 on top, and its README puts this at 2 to 5 times more efficient than drawing mpv through textures. *Confirmed in its README.*

## mpv

`libmpv-2.dll` is loaded when something is first played, through a dozen functions declared in `crates/player/src/ffi.rs`. Nothing of mpv's is needed to build, and without it everything but playing works. It's looked for in `STREMIO_ZEN_MPV`, beside the app, then in the official Stremio's folder.

One thread waits for mpv's events and keeps a `State`; commands are queued from any thread and return at once.

- **State**: phase (idle, loading, playing, paused, buffering, ended, failed), time, duration, cached until, volume, mute, speed, tracks (audio, subtitle), video size, hardware decoder in use, dropped frames.
- **Commands**: load (url, headers, start time, languages), play, pause, seek to, volume, mute, speed, choose track, add subtitle, stop.
- The screen takes a new state at most 5 times a second. The seek bar glides between them by itself (Zen's `SeekBar` does this).

Options that matter on Windows (our choices; shell-ng uses the same family):

| Option | Value | Why |
| --- | --- | --- |
| `vo` | `gpu-next,gpu` | Best HDR handling, with a fallback |
| `gpu-context` | `d3d11` | Hardware decode without copies |
| `hwdec` | `auto-safe` | Falls back to software quietly |
| `target-colorspace-hint` | `auto` | HDR passthrough on an HDR display |
| `keep-open` | `yes` | The last frame stays while the next episode loads |
| `input-default-bindings`, `osc`, `osd-level` | off | GPUI handles input and draws everything |
| `ytdl` | off | No Python dependency, no surprises |
| `cache`, `demuxer-max-bytes`, `demuxer-max-back-bytes` | on, 225 MiB, 125 MiB | Smooth 4K over a debrid link. What's been played is kept too: going back within it is at once, and beyond it the server has to be asked again |
| `media-controls` | off | The app tells Windows itself what plays ([below](#windows-media-panel)) |
| `volume-max` | 200 | Only for an mpv that can't run the limiter below |

**One's own options.** `mpv.conf` in the data folder, opened from Settings, Playback, is read with the next film (0.18.0, as the official app has it). What the app needs to play and draw at all wins over it: `OWN_OPTIONS` in `player/src/player.rs`.

**NVIDIA's upscaling**, off to begin with (0.18.0): a picture smaller than the display goes through the graphics card's own scaler, `d3d11vpp` with `scaling-mode=nvidia`, as in the shell. Without such a card mpv leaves it out and says so in the log. *PC.*

Request headers go in `http-header-fields`. mpv splits that on commas, so each is appended by itself. Links are taken out of mpv's own messages before they're logged.

**Servers that close the connection.** Until 0.12.0 a film could end where it stood right after a start or a seek, on Windows with the libmpv the official app installs. FFmpeg keeps the connection it had for the next request though it asked the server to close it, Windows answers "reset" (-10054), and mpv takes that for the end of the film. `stream-lavf-o` with `reconnect=1,reconnect_on_network_error=1` makes it connect again at once. *Confirmed* under Wine with that file: a start at 1:40 in a film failed on a server that closes and works with the options, on a server that keeps the connection too. The shell sets options of this family itself. Not seen with Linux's older FFmpeg.

**Another release may be longer or shorter.** What was left is a second in one file. In another it's the same second, as other cuts mostly differ by their credits; with a film at television's 25 pictures a second instead of 23.976 it's that second in the faster one; and past the end of a shorter file it's the same share of it, instead of its end, which would count as watched. `start_in` in `player/src/player.rs`, since 0.12.1. Until 0.14.0 that failed about one time in six: mpv says `time-pos` once before it has one, and that was taken for its answer. What Trakt knows of a film left in another app is a share alone, and mpv is told that (`start=43%`).

## Two windows as one

There's one window to whoever uses it, and it's the app's: its title bar, its place in the taskbar and Alt+Tab, its snapping, its fullscreen. While something plays it's see-through, and a second window with mpv's picture lies exactly under it. In code: `player::window::VideoWindow`.

- The **app's window** is an ordinary GPUI window, owned by none. Playing sets `WindowBackgroundAppearance::Transparent`, and nothing opaque is painted once there's a picture; closing sets it back.
- The **picture's window** is a plain Win32 one: no frame, no taskbar button, never focused, never clicked. mpv draws into it through `wid`. It's there only while something plays.
- **Neither owns the other**, since 0.16.0. Until then the picture's window owned the app's, and Windows itself kept the order. But an owned window isn't an app to every dock and switcher ([below](#as-other-programs-see-it)).
- A subclass on the app's window hears `WM_WINDOWPOSCHANGED` and moves the picture's to the client area and directly under the app's at once, in the same message. That covers moving, resizing, maximizing, minimizing, restoring, fullscreen and coming to the front.
- Another window can come between the two without the app's window hearing of it. Windows tells of that by its accessibility events (foreground, reorder), and they're put right then. The order is also looked at with each move of the pointer over the app and with each word from mpv, which costs nothing when it's right.
- On another virtual desktop the app's window is cloaked, and the picture's is hidden with it.
- The picture's corners are rounded as Windows rounds the app's, unless it's maximized or fullscreen.
- The pointer is hidden by the same subclass answering `WM_SETCURSOR`: GPUI has no way to. See *The bar and the pointer*.
- **Closing**: mpv ends on another thread first, since it waits for its own window, whose parent belongs to the main thread; only then does the picture's window go.

*Confirmed under Wine (`crates/player/tests/under.rs`): under the app's window, same place and size, after a move, a resize, maximize, minimize, restore, fullscreen and hiding, after the app comes to the front, and with another window put between; the app's window has no owner and outlives it. How it looks while moving is for the PC.*

Wine without a window manager sometimes puts the picture's window over the app's again without a message, with two plain windows of a test program too (*seen*, Wine 9). There the order was put right within half a second, and what X11 drew stayed wrong. So how the two look together can't be judged under Wine any more, only on Windows.

### As other programs see it

The app has to show in docks while it's open, and in Alt+Tab with a picture (2026-12-24: it was missing in one and empty in the other). Changed in 0.16.0. What a taskbar goes by, read from outside with `EnumWindows` under Wine, idle, playing, with the small player, with picture in picture, minimized and after closing the film, always the same:

| | |
| --- | --- |
| Windows that count as an app | One |
| Class, title | `GPUI::Window`, "Stremio Zen" |
| Visible, owner | Yes, none |
| Style | `14CF0000`, minimized `34CF0000` |
| Extended style | `00040100`: `WS_EX_APPWINDOW`, no `WS_EX_TOOLWINDOW`. On Windows also `WS_EX_NOREDIRECTIONBITMAP`, as GPUI makes it (*confirmed in its source*) |
| App ID | None set, on the process or the shortcuts, so Windows goes by the program's path for both |
| The picture's window | `StremioZenVideo`, "Stremio Zen video", `WS_EX_TOOLWINDOW` and `WS_EX_NOACTIVATE`: never an app |

- **Until 0.15.0**, while a film played, the app's window had an owner. Windows' own taskbar shows it all the same because of `WS_EX_APPWINDOW`; a dock that leaves out every owned window doesn't. Idle it was already as in the table, so a dock that leaves it out idle does it by a rule of its own.
- **The empty window in Alt+Tab** was the see-through window itself: its picture is in the other one. While a film fills the window, Windows is now given stills of it (`DWMWA_HAS_ICONIC_BITMAP` and `DWMWA_FORCE_ICONIC_REPRESENTATION`; `app/src/watch/stills.rs`). mpv makes one when Windows asks, and it's asked again if it's older than 5 seconds. With the small player the window shows its own page again, with a hole where the picture is.
- *Under Wine:* asked as Windows asks, a still is made and handed over, also while minimized. **What Alt+Tab, the taskbar and a dock then show is for the PC**: Wine has none of them.

Known risks, each to be settled on the PC:

1. The picture trailing by a frame while the window is dragged or resized ([below](#moving-together-and-one-window)).
2. Whether Windows still promotes the video to an overlay plane with a transparent window on top (affects power use and HDR).
3. HDR video under SDR controls: the controls' brightness.
4. Exclusive features such as variable refresh rate.

### Moving together, and one window

The video and the rest of the app have to move as one when the window is minimized, maximized or sized. Seen on the PC on 2026-12-24: the video changed at once while the rest moved. Windows animates each top-level window by itself, and the picture's had that turned off.

**Since 0.16.0** both have it turned off while something plays (`DWMWA_TRANSITIONS_FORCEDISABLED`), so both change at once. Without a film the app's window animates as always. While an edge is dragged each window still draws when it's ready, so the picture can be a frame behind: two windows can't do better.

**One window does.** What there is to choose from:

| Way | Moves as one | HDR, decoding on the graphics card | Memory | Needs |
| --- | --- | --- | --- | --- |
| **mpv in a child window, GPUI drawn above it** | Yes, Windows sees one window. While an edge is dragged the picture is clipped to it, and may be scaled a frame late | As now: mpv keeps its own swapchain | As now | One line in the GPUI fork |
| mpv's swapchain as a layer in GPUI's own tree (`d3d11-output-mode=composition`, in the libmpv we ship: *its option names are in the file*) | Yes, in one step | As now | As now | A new interface in the fork, and more code here |
| Each frame copied into a texture that GPUI draws | Yes | Copied, 8 bits, HDR lost: GPUI draws in SDR. mpv's own way out (`render_gl`, `sw`) is OpenGL or the processor | A few more frames of 4K | A new interface in the fork |
| Two windows | No | As now | As now | Nothing |

**The first is the one to take.** The line is `CreateTargetForHwnd(hwnd, false)` to `true` in `gpui_renderer_d3d11/src/directx_renderer.rs`. A window has four layers: what's drawn to it directly, one DirectComposition tree, its child windows, another tree (*confirmed* in Microsoft's documentation of `topmost`). GPUI is in the second and would be in the fourth, above a child that mpv draws in. An app without child windows sees no difference. It isn't possible without the fork: a window has one tree per layer, and GPUI has the lower one.

**The line is in the fork** since `caabd72` (*confirmed in its source*, 2026-12-25), with an example that puts a child window of the app's own under GPUI. Zen 0.58.0 pins the GPUI from before it, so the app can't use it yet.

It would also undo the stills for Alt+Tab, the hooks that keep the order, and the corners, as the window would simply have the film in it. *Untested*: Wine has no DirectComposition, so it takes the PC, and Zen has to pin the new GPUI.

## Glass

What lies over the picture is glass ([design.md](design.md#glass-over-a-film)), and mpv makes the picture soft behind it. In code: `player/src/glass.rs` and `app/src/watch/glass.rs`. Since 0.19.1.

- **A shader of ours** (`glass.glsl` in the data folder, written by the app) hooks mpv's finished picture (`OUTPUT`). Under up to four panes with round corners it's made a quarter as large, blurred both ways with Zen's 18 px, given stronger colours, and held back where it's bright. Subtitles are drawn later and stay sharp.
- **Where the panes are** goes to it as numbers (`glsl-shader-opts`), only when they change, and as they fade in and out with the controls. Nothing is compiled again for that. Without a pane the shader isn't run (`//!WHEN`).
- **Only `gpu-next`** takes such numbers. With the older `gpu`, which mpv falls back to, there's no blur and the panes are dark.
- One's own shaders in `mpv.conf` stay, before ours.
- **What it costs**, on a processor in place of a graphics card, a 720p film in 2560 x 1440: 15 ms a frame beside 84 ms for the rest of mpv's drawing, so about a fifth more, while something lies over the film and nothing otherwise. *PC:* what that is on the graphics card there.
- *Seen* with mpv 0.37 on Linux, the app's window laid over mpv's by hand, and with the libmpv we ship under Wine in Direct3D, playing and paused. *PC:* both windows together; HDR.

## The bar and the pointer

Asked for on 2026-12-24: the bar stays while the pointer is on it, the pointer doesn't flicker as it moves, the left arrow seeks back, and the volume goes above 100%. Changed in 0.6.0.

**They go together** after 2.5 seconds without a move, a click or a key, and never while the pointer is on the bar or the title bar, a mouse button is down, a menu is open, the keyboard is on one of the controls, or it's paused. `Watch::in_use` decides, and `Watch::show_pointer` is the only thing that shows or hides the pointer.

What was wrong (*confirmed in GPUI's source*): the bars keep what's under them from being clicked, and with that from hearing the pointer. So a pointer on the bar counted as gone. It was hidden there after 2.5 seconds, its moves didn't bring it back, and each time it crossed a button GPUI changed its shape and so showed it for a moment. Now its moves are heard before anything else gets them.

**The arrows** seek and set the volume whatever was clicked last. A click on the volume or the seek bar had left the keys with it, so that left turned the volume down (*confirmed in Zen's source, and here*). Whether that's all of it is for the PC.
- A seek goes to the exact second. The bar goes there at once, and presses in a row add up from there. A line says "20 s back · 0:46".
- While the server is asked for another part, the spinner shows.
- Back from the end plays on.

**Volume** goes to 200%, as in stremio-web (*confirmed in its source*), by the slider and the Up key. A mark shows 100%, and the slider holds on to it a little. Above 100 a filter in mpv makes it louder and holds the peaks under what the sound card takes; mpv's own volume would cut them off. *Measured here: at 200% a quiet tone is 18 dB louder, as with mpv's own, and a loud one peaks at -0.4 dB.* A boost lasts for the title it was made for, its other episodes included. Another title starts at 100% at most, so nothing starts too loud.

## Where it was left

Where something was left is saved and resumed; it went before the player's other wishes. In code: `bridge/src/watching.rs`.

**Core does the counting**, with the player model the official apps use, so other devices read the same record.

| Core hears | When | It does |
| --- | --- | --- |
| Load | At the first picture. A link that doesn't open changes nothing | Reads the title's record, or begins one |
| `TimeChanged` | Every 5 s, on pausing, at the end, on leaving | Saves the time, and counts it as watched |
| `Seek` | When the time jumped, whoever moved it | Saves the time, and counts nothing |
| `PausedChanged`, `Ended`, `PlaybackFailed` | As they happen | The first sends the record to the account |
| Unload | Back when it closes, the small player's cross, another title or release, signing out, quitting | Sends the record |

- **Watched** at 70% of its length actually played, not skipped. **Finished** past 90%: a film leaves Continue watching, and a series goes on to its next episode. Both are core's numbers, so the official app's.
- **To the account**: on pausing and playing on, every three minutes, and at the end. In between it's on disk alone, in `stremio_zen_left`, every 5 seconds: after a crash the next start puts it back, unless the account has a newer one. Quitting waits up to 2 s for what's being sent.
- **Resuming** is from the account's record on every page, not only from Continue watching. A series opens on the episode it was left at, or on the next one if that was watched. An episode left halfway shows how far on its still.

**What core sends elsewhere**, *confirmed in its source*:

| What | To | Here |
| --- | --- | --- |
| `TraktPlaying`, `TraktPaused`, `PlayerStopped` | The app, which in the official one passes them to Stremio as analytics; its servers scrobble from them | Dropped |
| Start, pause and stop | Installed addons that ask for the `player` resource | Sent, as in the official app. Held back once our own Trakt is connected: see [trakt.md](trakt.md) |
| "Watched" | Stremio's ratings, for a signed-in account, once a title is watched | Sent, as in the official app |
| What was sought over | Stremio, for accounts without premium, and only when the app asks core to collect it | Never: it isn't asked to |
| What's playing, its length and file name | Stremio, for accounts with premium, to ask when the opening titles are | Sent; for Skip intro |

**Checks** (Linux, on a made-up account that is signed out, 2026-12-24)
- [x] Playing, seeking both ways, a film to its end, an episode to its end and another after it: `bridge/tests/watching.rs`.
- [x] Killed while playing, the next start has it 0 to 5 s before. *In the app.*
- [x] Quitting and Back save it; the page and Continue watching show it at once. *In the app.*
- [ ] *PC:* the official app has the same time, both ways.

**At the next episode, from its start** (0.19.1). Going on to an episode, core puts the series at 1 ms, since what's at 0 isn't in Continue watching, and leaves the last episode's length beside it (*confirmed* in `advance_to_video`). Shown as it is, that said the next episode had all of the last one's minutes left, after a mark by hand and after watching one to its end. `place` in `bridge/src/watching.rs` takes it for not begun, everywhere; the record stays as core writes it. An own Trakt app's place in an episode that's marked is let go of too.

## Episodes and Up next

The next episode, and the list of all, without leaving the player (asked for on 2026-12-24). In code: `app/src/watch/episodes.rs` and `app/src/streams.rs`. Built in 0.7.0.

**Previous and next** stand on each side of pause, and in the small player, for a series only. They cross seasons, skip what isn't out yet, and are greyed out at the ends. A special's neighbours are specials.

**The list** opens over the right of the picture, which plays on. Seasons in a menu, a still for each episode, a tick on what's watched, a line for how far, the one that's playing marked and in view. Picking another changes to it. *Autoplay next* is switched there.

**Changing episode**
- What's on plays on until a release of the other one is there, with a line saying it's being looked for and a way to cancel. If there's none, or none that's cached, it says why, and nothing changes. If what's on has ended by then, the page of the episode that should have come opens instead, with its releases.
- **The release chosen for the series** is taken, and without one the same as is playing: its file name or group in the same resolution, from the same service. Then the best one: `Played::next` in `app/src/title.rs`, and [aiostreams.md](aiostreams.md).
- The one before is saved and let go of before the next begins, so each keeps its own position.
- Five minutes before the end the next episode is searched for, so that it starts at once.

**Up next.** 35 s before the end (core's setting, *confirmed in its source*), a card at the bottom right has the next episode's still and name and the time until it starts. *Play now* or Enter goes there; *Stay on this one* or Esc keeps what's on, and then it ends as a film does, with the next one offered and not started. With autoplay off, the card comes only at the end and waits. Where the credits are known it comes with them ([Skip intro](#skip-intro)).

**At the end**, when nothing comes next. Since 0.17.0 the player closes by itself after the last episode there is, and after a film, and the title's page shows it as watched. Until then it stopped on the last picture.
- From fullscreen too, which it leaves. The small player and picture in picture just close, whatever page is open.
- *Stay on this one* and autoplay that's off keep the last picture, as there is a next one to be asked about.
- What ended here is watched, also where core hadn't counted 70% of it, as after skipping through.
- **A stream that breaks off hasn't ended**: to mpv a server that hangs up is the end of the file too. It counts as the end in the last 3%, or the last 10 seconds. Before that the player says it broke off, nothing is marked, and *Go on* loads it again from there.

**Checks** (Linux, made-up series)
- [x] Next, previous, the first and the last, across a season: tests in `bridge/src/views.rs`, and the first two in the app.
- [x] The card, its countdown, changing by itself at the end, Stay, Play now. *In the app.*
- [x] The library has the episode it's on, and the one before keeps its place. *In the app.*
- [x] The end of a film and of a last episode, from the window, fullscreen and the small player: the page, with its tick. *In the app; the first also with the Windows build under Wine.*
- [x] A stream that breaks off, and a notice in the place of a film: `player/tests/plays.rs`.
- [ ] *PC:* the same release group follows, with real releases.

## Subtitles and audio

Asked for on 2026-12-24: a subtitles menu better than the official app's, with auto sync and a delay to set, and a choice of sound tracks that can be found (its button was a music note that said nothing). Built in 0.8.0. In code: `app/src/watch/tracks.rs` (what's chosen, and when they show), `side.rs` and `playback.rs` (the panel), `crates/subtitles` (files, languages, fitting), `player/src/hear.rs`, `bridge/src/{offered,choices}.rs`.

**One panel** at the right of the picture, with three tabs: Subtitles, Sound, Playback. The picture plays on beside it and shows each change at once. In the bar, two buttons say what's chosen: *English 5.1* and *English*, or *Off*. In a window under 1160 px they're icons, and say it when pointed at.

**Subtitles**
- *Off*, then each language with how many there are, the wanted ones first; one is open and lists its variants. Six at most, and the rest on asking.
- They come from the film's file, from AIOStreams with the release, from every installed addon with subtitles, and from a file of one's own (*Open a file*, or dropped on the picture; up to 50 MB, and one with no lines in it is refused). Each says where it's from, and whether it's for the hard of hearing or for foreign parts only.
- Core asks the addons, once, with the film's OpenSubtitles hash, size and file name. The hash is worked out from the first and last 64 KB of the file, which the link is asked for; after 4 s without them they're asked without it.
- An addon's file is fetched here and handed to mpv from disk: its server never gets the video's headers, a page that isn't subtitles is caught, and its lines are known for the two below.

**When they show**
- 0.1 and 0.5 s either way by button, 0.1 s by G and H, and Reset.
- **Auto sync**, one press or T. It says what it's doing, then what it found, with Undo.
  1. For an account with premium and a file from Stremio's own OpenSubtitles addon, Stremio is asked first. That's what the official app does (*confirmed in core*). It answers for whole releases it knows. 6 s at most.
  2. Otherwise it listens. A second mpv opens the same link without a picture, as fast as it comes in, and measures how loud the band is that people speak in, twenty times a second; with 5.1 or more, the centre channel alone. From half a minute before what's on the picture, 8 minutes at most. The lines are then laid over that at every place within a minute and at the speeds films are released at (25 against 23.976 pictures a second), and the place where it's loud under them and quiet between them is taken.
  3. **It would rather say nothing.** One place has to stand out by half again as much as any other, two of three parts of what was heard have to agree on it by themselves, and two looks in a row have to say the same. If not, it says so and moves nothing.
- **Match by ear**: the lines around now, and a press on the one that's heard.
- A timing is kept for that release and those subtitles, for the next time.
- Those in the film's own file fit it already. Auto sync says so, and the buttons still move them.

*Measured here:* on made-up films, right in 795 of 800 with speech 4 to 9 dB above the rest over 5 minutes, never wrong by more than 0.3 s, and sure of another film's file in 1 of 1600 (`cargo test --release -p subtitles how_often -- --ignored --nocapture`). On a film made of synthetic speech and noise it takes a second, over 2.7 s late, 1.4 s early and the wrong speed. *Not tried on a real film: that's for the PC.*

**How they look**: size, height, colour, outline, what's behind them, bold. The same for every film, in core's settings on this PC. Subtitles with a look of their own (ASS) take the size and the height, and the rest only when told to. While the bar shows they stand above it.

**Sound**: every track with its language, codec, channels and name; with one, it says so. Sooner or later than the picture in steps of 0.05 and 0.25 s.

**What's chosen by itself**
- Two languages in order for subtitles and two for sound, for every film. *List only these two* leaves the other languages out of the panel; what's on stays in it. In that language: the film's own first, then one that Stremio knows to fit, then the others; one that isn't for the hard of hearing before one that is; never foreign parts only, and never a commentary.
- An addon gets 10 s to answer before the second language is taken.
- **What's picked by hand** stays for the rest of the series, by language, source and name, *Off* included, and so does the speed. It's in our own file, `stremio_zen_choices`, on this PC: core has a place for it, but finds it again only for the same link, and a debrid service gives a new one each time (*confirmed in core*).

**Playback**: speed from 0.25 to 2; the picture fitted, filling or stretched; what plays (file, size, resolution, HDR, frame rate, codecs, bitrates, what decodes it, dropped frames, how far it's read ahead), to copy; and the video's link, to copy.

**Checks** (Linux, a made-up film and addon)
- [x] Languages, variants, picking, off and on again, the look, the lift above the bar. *In the app, with mpv's own picture beside it.*
- [x] Auto sync for late ones and for the wrong speed; another film's are left alone. *In the app.*
- [x] Hindi sound and the addon's English stay for the next episode, the timing for the same release. *In the app.*
- [x] What addons are asked: once, with the hash. `bridge/tests/subtitles.rs`.
- [ ] *PC:* auto sync on real films, and how long it takes over your line.
- [ ] *PC:* switching between two languages of sound, without a gap or a loss of sync.

## Skip intro

Skip intro, and only where the account has premium (asked for on 2026-12-24). In code: `bridge/src/skip.rs` and `app/src/watch/skip.rs`. Built in 0.9.0.

**Only with active Stremio premium.** The app looks at the same date core does (*confirmed in core*). Without it nothing is asked, no chapter is read, and neither the button nor the switch is there. An account whose premium has run out counts as without.

**Where the times come from**
1. **Stremio**, for series. Core sends the title, season, episode, length, and two hashes of the file, and gets the times other people skipped. Only those for a file exactly this long are taken (*confirmed in core*), so another release's times never land in this one.
2. **The file's own chapters**, for what Stremio doesn't know, and for films. Only by names that leave no doubt, as "Intro", "Opening", "Previously on", "End Credits". A chapter called "Chapter 5" is left alone.
3. Nothing else. No outside database (decision 24).

What makes no sense is dropped: titles under 4 s, over 5 minutes or in the second half, credits in the first half.

**What it does**
- *Skip intro* or *Skip recap* at the bottom right while one plays, for 15 s by itself and after that with the bar. Click it or press Enter. Going back brings it back.
- **Credits.** Up next comes when they start and not 35 s before the end, and says when the next episode begins.
- **Skip intros without asking**, under Playback, off to begin with. It skips each once: whoever goes back into the titles wants to see them. With it on, the next episode starts 10 s into the credits, and *Stay on this one* keeps them.

The log says whether Stremio was asked and whether times came, never for what.

**What else premium has in core that a player could use** (*read in core*): auto sync, used since 0.8.0. Storing a file's width, height and frame rate with Stremio is the other, and mpv already knows those. The rest (stream sorting, catalog weights, profiles) isn't the player's.

**Checks** (Linux, a made-up Stremio and made-up accounts)
- [x] Premium: the button, Enter, going back, the switch, credits into the next episode. *In the app.*
- [x] Premium, and Stremio knows nothing: recap, opening and credits from chapters. *In the app.*
- [x] Premium run out, and never had: nothing asked, nothing shown, with chapters in the file as well. *In the app.*
- [x] Stremio's own auto sync is asked and followed. *In the app.*
- [ ] *PC:* real times from Stremio for a real episode.

## The small player

Going back to Board while something plays leaves it in a small floating player (asked for on 2026-12-24). In code: `app/src/mini.rs`, and `Watch::small` in `watch.rs`.

**When.** Back, or Esc outside fullscreen, while there's a picture: playing or paused. It goes on without a break, on every page, until it's stopped or ends. While it's still loading, after it failed or in its last second, Back closes it as before.

**Where.** In a corner of the window, at first the bottom right, 20 px from the edges and the bars, 380 px wide, in the picture's own shape.
- Drag it anywhere; let go, it glides to the nearest corner.
- Pull the corner across from the one it's in to size it, 240 to 720 px and never more than 60% of the room.
- It keeps its corner and size until the app closes, and stays in its corner as the window changes.
- What scrolls has as much room at its end as the small player covers, so nothing can only be under it. The wheel over it scrolls the page.

**Controls** under the pointer, while it's paused, and when Tab is in it: pause, back to the player, stop. A line shows how far it is. A click on the picture goes back to the player. Ctrl+Space pauses and Ctrl+Enter goes back, wherever the keys are.

**Its own title's page** says *Back to S1 E1* in place of *Play*. Another release of it goes on from the same second. Playing anything else plays in the same mpv, large.

**How the picture shows.** Its window lies under the app's, so the page would hide it. The page isn't drawn there: it's painted through GPUI's masked layer, with everything but a rounded hole as the mask, and the picture's window is moved under just the hole (`VideoWindow::place`). The page keeps scrolling and changing behind it.

**So the two windows hold up.** Being a wrong base for this would have been the reason to change to one window; it isn't. What's left to see on the PC is whether the picture and its hole stay together to the frame while it's dragged.

**Checks**
- [x] Back shrinks it and what plays goes on; Back again, or the button, brings it back at the same place. *Linux.*
- [x] The hole is see-through, and only the hole. *Linux, from the window's own pixels: 0 to 50% cover inside for the controls, 100% outside.*
- [x] It drags to another corner, sizes, and the page scrolls under it. *Linux.*
- [x] Another title takes its place; the end and the cross close it. *Linux.*
- [x] The picture's window stays under the hole as the app's window moves, is resized, maximized and restored. *Under Wine, `under.rs`.*
- [ ] *PC:* the picture stays in its hole while dragged and while the window is moved.
- [ ] *PC:* no flash as it shrinks and grows.

## Picture in picture

Asked for on 2026-12-24. Built in 0.15.0. In code: `app/src/watch/outside.rs`, `VideoWindow::move_under`.

What plays, in a small window of its own over all others, those of other apps too. Meanwhile the app shows its pages or is minimized.

**Out and back.** W, the button at the end of the bar, or the one on the small player. Back with W, Enter, Esc, a double click or its button: the app comes to the front with the picture in all of it. Its cross stops it.

**The window**
- The first time at the bottom right of the display the app is on, 420 px wide. After that where it was left and as wide, unless that display is gone.
- A press anywhere that moves takes it along; its edges size it, 240 to 1600 px, always in the picture's shape. A click alone pauses.
- Not in the taskbar or Alt+Tab: it's a tool window, and the app keeps its one place there.
- Title, pause, seeking, the episodes on each side and a line that shows how far it is, under the pointer and while it's paused. *Skip intro* comes by itself.
- Its keys: Space, K, the arrows, J, L, M, N, P, as in the player.

**What goes on in the app**
- Playing something else there brings the player back into it. The next episode stays outside.
- Its title's page says *Back to S1 E2*.
- *Pause when minimized* doesn't count while it's out.
- Closing the app's window ends all of it, and saves where it was.

**How.** mpv isn't told anything. The picture's window lets go of the app's and lies under the small one instead, by the same code: order, subclass, same place. While that one is sized, the subclass answers `WM_SIZING` with a rectangle in the picture's shape, as GPUI has no way to ask for one. The app's own window is drawn whole again.

**A fullscreen game** in exclusive mode covers it, as it does everything else (*inferred*).

**Checks**
- [x] Out, back, stop, next episode, another title, closing the app. *Linux; all but the next two under Wine too.*
- [x] It opens where it was, with the size it had, also after a restart. *Linux.*
- [x] The picture's window goes with the small one, not with the app's, also while that's minimized, and returns. The shape is kept from each edge. *Under Wine, `under.rs`, and by dragging it there.*
- [ ] *PC:* the picture and the controls stay together while it's dragged and sized.
- [ ] *PC:* it stays above other apps, and on a second display with another scale.

Under Wine alone, the picture can come to lie over the app after a return, though Windows' own order, asked there, is right; and the app froze once, in Wine's own X11 code, with two of its threads each waiting for the other while windows moved (*seen in a debugger*). Windows has none of that code.

## What the official player has

Read through in stremio-web's player (*confirmed in its source*, 2026-12-24), so that nothing is missing by accident. "Same" is as good as theirs, "more" is past it.

| Theirs | Ours | Built in |
| --- | --- | --- |
| Play, pause, seek bar, 10 s steps, Shift for 3 s | Same, and seeks in a row add up | 0.6.0 |
| Volume to 100% by wheel and slider, 200% by keys | More: 200% everywhere, peaks held | 0.6.0, wheel 0.8.0 |
| Mute, fullscreen, double click | Same | 0.1.0 |
| Resume, watched, next in Continue watching | Same, through the same core | 0.6.0 |
| Next episode, its card before the end, autoplay | More: previous too, the same release group, searched for ahead | 0.7.0 |
| A drawer with the title and its episodes | More: what's playing goes on until the other is ready | 0.7.0 |
| Subtitles: language, variant, delay, size, position, toggle | More: [Subtitles and audio](#subtitles-and-audio) | 0.8.0 |
| Subtitles: auto sync (premium), live sync by a line | More: also by listening, without premium | 0.8.0 |
| Subtitles: load a file | Same, by dropping it on the picture too | 0.8.0 |
| Subtitles: download | Same: saved as a file, from the variant that's on | 0.18.0 |
| Subtitles: only the languages wanted | Same, in Settings and in the panel | 0.18.0 |
| Subtitles: colour, outline, background, bold | Same, the outline since 0.18.0 | 0.8.0 |
| Audio track | More: languages, channels and codec named, the choice kept | 0.8.0 |
| Speed 0.25 to 2, hold Space or the mouse for 2 times | Same, the mouse since 0.18.0 | 0.8.0 |
| Picture: fit, fill, stretch | Same | 0.8.0 |
| Copy the stream's link, playback information | Same, with what matters for debrid: codec, HDR, decoder, bitrate, dropped frames | 0.8.0 |
| Skip intro, recap and credits (premium) | Same condition; chapters as well | 0.9.0 |
| Media keys and Windows' media panel | Same: name, episode and picture, play, pause, previous and next ([below](#windows-media-panel)) | 0.18.0 |
| Picture in picture | Same, with the episodes, the keys and *Skip intro* in it, and it's remembered where | 0.15.0 |
| Clock in the player | More: and when the film ends. In Settings | 0.18.0 |
| Loading speed under the spinner | Same, in Settings | 0.18.0 |
| What it's about, in the drawer | Same, with who made it and who is in it; a name goes to a search, with the film in its corner. The *i* or the key I | 0.18.0 |
| One's own `mpv.conf` | Same | 0.18.0 |
| Upscaling by NVIDIA's card | Same | 0.18.0 |
| A pasted link plays | Same, from the search box | 0.18.0 |
| Pause when minimized | In Settings, off by default. It goes on when the window is back | 0.13.0 |
| Discord activity | Not so far: [a question](00-bar.md#left-out) | |
| Open in another player, download | Not so far: [a question](00-bar.md#left-out) | |
| Cast to a device or a TV | No, as asked | |
| Magnet link, torrent statistics | No. Links only, there are no torrents (decision 5) | |
| Live TV guide | Not so far: [a question](00-bar.md#left-out). Channels play | |
| Gamepad | Not so far: [a question](00-bar.md#left-out) | |
| Landscape lock | No, that's for phones | |
| List of shortcuts, Ctrl+/ | In Settings, and at the end of the Playback tab | 0.13.0 |

## Windows' media panel

Since 0.18.0, `app/src/watch/media.rs`. While something plays, Windows knows what: the panel over the volume, the lock screen and the media keys show the title, the episode and the poster, and have play, pause, stop, previous and next. It's `SystemMediaTransportControls`, got for the app's own window, so it's under the app's name; mpv's `media-controls` would put its own there. Where the film is goes along at each change and every few seconds.

*Not seen yet*: Linux has nothing of it, and Wine doesn't show it. **PC.**

## Playing something

1. Play is pressed: open the player at once with the backdrop and a spinner; don't wait for the search.
2. AIOStreams search, or its cached answer if under 10 minutes old. Take Play best, or the chosen result.
3. Load it with its headers, the resume time and the wanted languages.
4. First frame: fade out the backdrop.
5. Report progress to core ([above](#where-it-was-left)) and Trakt (scrobble).

**Keys**

| Key | Does |
| --- | --- |
| Space, K | Play or pause. Space or the mouse button held: twice the speed until it's let go |
| Left, Right, J, L | 10 s back or on; with Shift, the arrows go 3 s. Settings has other steps |
| Up, Down, the wheel | Volume, to 200% |
| M | Mute |
| S, A, D | Subtitles, sound, playback |
| C | Subtitles off and on |
| G, H | Subtitles 0.1 s sooner, later |
| T | Auto sync |
| -, = | Smaller and larger subtitles |
| [, ], R | Slower, faster, the usual speed |
| V | Fit, fill, stretch |
| N, P | Next episode, the one before |
| E | The list of episodes |
| I | What it's about, and who is in it |
| Enter | Take what's offered on the picture: skip the intro or recap, the next episode |
| F, double click | Fullscreen |
| Esc | Close what's open at the right, decline the next episode, leave fullscreen, then shrink the player to its corner: the first that applies |
| W | Picture in picture, and back |
| Ctrl+Space, Ctrl+Enter | Pause the small player, and go back to it, from any page |
| Media keys | Play, pause, stop, previous, next, from any program |

**When it won't play.** Say which part failed in plain words (link expired, server refused, format not supported, no network), and offer Try again and the next release by name.
