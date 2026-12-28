# Phases

The numbers in the other specs point here. Sizes are guesses for one developer from the feasibility study, 8 to 11 weeks in all. A phase ends when its checks pass **and** its screens beat the official app on [the bar](00-bar.md), B1 to B5 first.

## 1. Spike (about 1 week)

Prove the risky parts. A box is ticked once it was seen on the PC; what has been seen elsewhere is said beside it.

- [x] A GPUI window using Zen opens on Windows.
- [x] Upstream stremio-core builds with `env-future-send` and runs on our DesktopEnv.
- [x] Sign in to Stremio; the account's addons load; Board shows catalogs with posters.
- [x] One AIOStreams search returns, with resolution, HDR, audio, size and cached status parsed.
- [ ] mpv plays a link in its own window with hardware decoding.
- [ ] The film is in the app's window, and stays with it through move, resize, maximise, fullscreen and a monitor change. *Wine: its place and size, but for monitors.*
- [ ] Memory and each addon's load time are measured from the first build, so there's a baseline (B1, B5). *Linux: yes, on the Speed page.*
- [ ] Search results are merged by the rule in B2, with tests. *Tests: yes.*
- [x] The window draws its own title bar (B4).
- [ ] The official app's numbers for the PC rows in the bar are written down.

Decide at the end: keep the two-window player, or go for `NativeView` in the fork.

## 2. Missing pieces (about 1 week)

- [ ] Image cache on disk and in memory: M5.
- [ ] Poster card in every state.
- [ ] Poster grid with 1,000 items: M4.
- [ ] Windows media session: media keys, and the title in Windows' own media controls.

## 3. Browse (2 to 3 weeks)

- [x] Board, Discover, Details, Search, Library, Addons, Settings. *Seen on Linux and under Wine; the PC has seen Board, Details and Search.*
- [ ] Board painted from the last snapshot: M1, M2, M3.
- [x] Everything reachable by keyboard; position kept on going back. *Seen on Linux in 0.21.0, on every page ([browse.md](browse.md#with-the-keyboard)).*
- [ ] Library changes show up in the official app on another device.

## 4. AIOStreams core (about 1.5 weeks)

A1, A2, A3, A5, A7, A11, A15 in [aiostreams.md](aiostreams.md).

- [ ] Poster to playing in one or two clicks: M6, M7.
- [ ] The list's order equals AIOStreams' order.
- [ ] Stopping AIOStreams shows the banner, and browsing goes on.
- [ ] A link that needs headers plays.
- [ ] The addon link, which holds the password, shows in no log and on no screen.

## 5. Player (2 weeks)

- [ ] Everything in [player.md](player.md); A4, A6.
- [ ] M8, M9, M10, M12, M13.
- [ ] Three episodes in a row play without touching anything, on the same release when there is one.
- [ ] Resume works from this app to the phone and back.

## 6. Trakt (1.5 to 2 weeks)

T1 to T7 in [trakt.md](trakt.md). Built in 0.14.0; what's below needs a real account.

- [ ] An episode watched here shows once in Trakt's history.
- [ ] A show paused on another Trakt app resumes at the right place.
- [ ] A recommended title plays in one tap.

## 7. AIOStreams extras (about 1 week)

A10, A12 and A13 are built, in 0.14.0 and 0.15.0; A14 isn't, on purpose ([aiostreams.md](aiostreams.md#settings-and-posters)).

- [ ] A source turned off here is off in the real AIOStreams, and nothing else changed there.

## 8. Polish

Built: subtitle styling (0.8.0), the calendar and picture in picture (0.15.0). To come: media keys, a clock in the player, and whatever still loses to the official app. No notifications ([browse.md](browse.md#calendar)).
