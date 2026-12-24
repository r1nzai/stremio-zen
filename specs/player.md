# Player

mpv through the `libmpv2` crate, drawing into its own window, with GPUI's controls in a transparent window above. Stremio's own Windows shell does the same with WebView2 on top, and its README puts this at 2 to 5 times more efficient than drawing mpv through textures. *Confirmed in its README.*

## mpv

One actor thread owns the handle. The app sends `Command`s and reads a `PlayerState`; nothing else touches mpv.

- **State**: phase (idle, loading, playing, paused, buffering, ended, failed), time, duration, cached until, volume, mute, speed, tracks (audio, subtitle), video size, hardware decoder in use, dropped frames.
- **Commands**: load (url, headers, start time, languages), play, pause, seek to, seek by, volume, mute, speed, choose track, add subtitle, stop.
- Keep `time` updates to about 10 a second. The seek bar glides between them by itself (Zen's `SeekBar` does this).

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
| `cache`, `demuxer-max-bytes` | on, 300 MiB | Smooth 4K over a debrid link |

Request headers go in `http-header-fields`. mpv splits that on commas, so values are escaped or set as a list. Never log a stream URL whole.

## Two windows as one

- The **video window** is the real one: it has the taskbar entry, the title, the size, the snapping. It's a plain Win32 window with a black background.
- The **overlay** is a GPUI window: `WindowBackgroundAppearance::Transparent`, no title bar, not in the taskbar. After it opens, its owner is set to the video window (`GWLP_HWNDPARENT`), so Windows keeps it directly above, and hides and closes it with the video.
- On every `WM_WINDOWPOSCHANGED` of the video window, the overlay is moved to the video's client area in screen coordinates.
- **Fullscreen** belongs to the video window: remember its placement, drop the frame, cover the monitor; the overlay follows as for any move.
- **Input**: the overlay covers the picture and takes the mouse and keys. Double click is fullscreen, drag moves the window, edges resize. A click pauses at once, and a double click undoes it, so there's no waiting.
- **DPI**: both windows are per-monitor aware; the overlay takes the size in physical pixels.

Known risks, each to be settled on the PC:

1. The overlay trailing by a frame while the window is dragged or resized.
2. Whether Windows still promotes the video to an overlay plane with a transparent window on top (affects power use and HDR).
3. Focus and Alt+Tab: one entry only, and clicking either window raises both.
4. HDR video under an SDR overlay: the controls' brightness.
5. Exclusive features such as variable refresh rate.

If 1 or 2 is bad: try the overlay as a child window with DirectComposition, or add `NativeView` for Windows to the GPUI fork.

## Playing something

1. Play is pressed: open the player at once with the backdrop and a spinner; don't wait for the search.
2. AIOStreams search, or its cached answer if under 10 minutes old. Take Play best, or the chosen result.
3. Load it with its headers, the resume time and the wanted languages.
4. First frame: fade out the backdrop.
5. Report progress to core (library) and Trakt (scrobble).

**Languages.** Preferred audio and subtitle languages are settings. If `parsedFile.audioTracks` is there, choose by it before loading: wanted language, not commentary, most channels. If not, pass the languages to mpv (`alang`, `slang`) and correct once its track list arrives.

**Next episode.** At 90%, fetch the next episode's results in the background. Prefer the same `bingeGroup`; otherwise Play best. A card counts down at the credits or in the last 30 seconds; Enter plays now, Esc cancels.

**Keys**

| Key | Does |
| --- | --- |
| Space, K | Play or pause |
| Left, Right | 10 s back or on; Shift for 60 s |
| Up, Down | Volume |
| M | Mute |
| F, double click | Fullscreen |
| Esc | Leave fullscreen, then close the player |
| A, S | Next audio track, next subtitle |
| N | Next episode |
| I | Playback details |
| Media keys | Through the Windows media session |

**When it won't play.** Say which part failed in plain words (link expired, server refused, format not supported, no network), and offer Try again and the next release by name.
