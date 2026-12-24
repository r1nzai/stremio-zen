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
| `volume-max` | 200 | Only for an mpv that can't run the limiter below |

Request headers go in `http-header-fields`. mpv splits that on commas, so each is appended by itself. Links are taken out of mpv's own messages before they're logged.

## Two windows as one

There's one window to whoever uses it, and it's the app's: its title bar, its place in the taskbar and Alt+Tab, its snapping, its fullscreen. While something plays it's see-through, and a second window with mpv's picture lies exactly under it. In code: `player::window::VideoWindow`.

- The **app's window** is an ordinary GPUI window. Playing sets `WindowBackgroundAppearance::Transparent`, and nothing opaque is painted once there's a picture; closing sets it back.
- The **picture's window** is a plain Win32 one: no frame, no taskbar button, never focused, never clicked. mpv draws into it through `wid`. It's there only while something plays.
- The picture's window *owns* the app's (`GWLP_HWNDPARENT`), and Windows keeps an owned window directly above its owner. Before the picture's window goes, the app's is let go of, because destroying an owner destroys what it owns.
- A subclass on the app's window hears `WM_WINDOWPOSCHANGED` and moves the picture's to the client area at once, in the same message. That covers moving, resizing, maximizing, minimizing, restoring and fullscreen.
- The picture's corners are rounded as Windows rounds the app's, unless it's maximized or fullscreen.
- The pointer is hidden by the same subclass answering `WM_SETCURSOR`: GPUI has no way to. See *The bar and the pointer*.
- **Closing**: mpv ends on another thread first, since it waits for its own window, whose parent belongs to the main thread; only then does the picture's window go.

*Confirmed under Wine (`crates/player/tests/under.rs`): under the app's window, same place and size, after a move, a resize, maximize, minimize, restore, fullscreen and hiding; and the app's window outlives it. How it looks while moving is for the PC.*

Known risks, each to be settled on the PC:

1. The picture trailing by a frame while the window is dragged or resized.
2. Whether Windows still promotes the video to an overlay plane with a transparent window on top (affects power use and HDR).
3. HDR video under SDR controls: the controls' brightness.
4. Exclusive features such as variable refresh rate.

If 1 or 2 is bad there's a way to one window, with one line changed in Rinzai's GPUI fork: `CreateTargetForHwnd(hwnd, false)` to `true` in `gpui_renderer_d3d11/src/directx_renderer.rs`. DirectComposition then draws GPUI above the window's child windows, and mpv's window could be such a child. *Inferred from Microsoft's documentation of `topmost`; untested.*

## The bar and the pointer

Rinzai, 2026-12-24: "seekbar and entire player bar hides even if mouse is hovering it, and mouse bugs in and out of visibility when trying to move mouse", "seeking backwards with left arrow doesnt seem to work", "volume should be adjustable beyond 100%". Changed in 0.6.0.

**They go together** after 2.5 seconds without a move, a click or a key, and never while the pointer is on the bar or the title bar, a mouse button is down, a menu is open, the keyboard is on one of the controls, or it's paused. `Watch::in_use` decides, and `Watch::show_pointer` is the only thing that shows or hides the pointer.

What was wrong (*confirmed in GPUI's source*): the bars keep what's under them from being clicked, and with that from hearing the pointer. So a pointer on the bar counted as gone. It was hidden there after 2.5 seconds, its moves didn't bring it back, and each time it crossed a button GPUI changed its shape and so showed it for a moment. Now its moves are heard before anything else gets them.

**The arrows** seek and set the volume whatever was clicked last. A click on the volume or the seek bar had left the keys with it, so that left turned the volume down (*confirmed in Zen's source, and here*). Whether that's all of what Rinzai saw is for the PC.
- A seek goes to the exact second. The bar goes there at once, and presses in a row add up from there. A line says "20 s back · 0:46".
- While the server is asked for another part, the spinner shows.
- Back from the end plays on.

**Volume** goes to 200%, as in stremio-web (*confirmed in its source*), by the slider and the Up key. A mark shows 100%, and the slider holds on to it a little. Above 100 a filter in mpv makes it louder and holds the peaks under what the sound card takes; mpv's own volume would cut them off. *Measured here: at 200% a quiet tone is 18 dB louder, as with mpv's own, and a loud one peaks at -0.4 dB.* A boost lasts for the title it was made for, its other episodes included. Another title starts at 100% at most, so nothing starts too loud.

## Where it was left

Rinzai, 2026-12-24: "Save position first". In code: `bridge/src/watching.rs`.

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
| What was sought over | Stremio, for accounts without premium, and only with the file's hash | Never: core isn't given the hash |
| What's playing, its length and file name | Stremio, for accounts with premium, to ask when the opening titles are | Sent; for Skip intro |

**Checks** (Linux, on a made-up account that is signed out, 2026-12-24)
- [x] Playing, seeking both ways, a film to its end, an episode to its end and another after it: `bridge/tests/watching.rs`.
- [x] Killed while playing, the next start has it 0 to 5 s before. *In the app.*
- [x] Quitting and Back save it; the page and Continue watching show it at once. *In the app.*
- [ ] *PC:* the official app has the same time, both ways.

## The small player

Rinzai, 2026-12-24: "i want it to go into a floating mini player if i hit back to home screen while watching something". In code: `app/src/mini.rs`, and `Watch::small` in `watch.rs`.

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

## In a window of its own (picture in picture), phase 8

Not built. Rinzai wants it, and the last phase is fine. What the small player taught:
- The picture has a window of its own already. Let go from under the app's, made topmost and small, it's the picture in picture. Nothing about mpv changes.
- Its controls need a second small GPUI window over it, see-through as the app's is now, kept in place by the same code with the two swapped.
- To settle then: closing or minimizing the app while it's out, which monitor it comes up on, and a fullscreen game above it.

## Playing something

1. Play is pressed: open the player at once with the backdrop and a spinner; don't wait for the search.
2. AIOStreams search, or its cached answer if under 10 minutes old. Take Play best, or the chosen result.
3. Load it with its headers, the resume time and the wanted languages.
4. First frame: fade out the backdrop.
5. Report progress to core ([above](#where-it-was-left)) and Trakt (scrobble).

**Languages.** Preferred audio and subtitle languages are settings. If `parsedFile.audioTracks` is there, choose by it before loading: wanted language, not commentary, most channels. If not, pass the languages to mpv (`alang`, `slang`) and correct once its track list arrives.

**Next episode.** At 90%, fetch the next episode's results in the background. Prefer the same `bingeGroup`; otherwise Play best. A card counts down at the credits or in the last 30 seconds; Enter plays now, Esc cancels.

**Keys**

| Key | Does |
| --- | --- |
| Space, K | Play or pause |
| Left, Right | 10 s back or on; Shift for 60 s |
| Up, Down | Volume, to 200% |
| M | Mute |
| F, double click | Fullscreen |
| Esc | Leave fullscreen, then shrink the player to its corner |
| Ctrl+Space, Ctrl+Enter | Pause the small player, and go back to it, from any page |
| A, S | Next audio track, next subtitle |
| N | Next episode |
| I | Playback details |
| Media keys | Through the Windows media session |

**When it won't play.** Say which part failed in plain words (link expired, server refused, format not supported, no network), and offer Try again and the next release by name.
