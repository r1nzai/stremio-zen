# Phases

The numbers in the other specs point here. Sizes are guesses for one developer from the feasibility study, 8 to 11 weeks in all. A phase ends when its checks pass **and** its screens beat the official app on [the bar](00-bar.md), B1 to B5 first.

## 1. Spike (about 1 week)

Prove the risky parts. Technical test only; looks don't count here.

- [ ] A GPUI window using Zen opens on Windows.
- [ ] Upstream stremio-core builds with `env-future-send` and runs on our DesktopEnv.
- [ ] Sign in to Stremio; the account's addons load; Board shows catalogs with posters.
- [ ] One AIOStreams search returns, with resolution, HDR, audio, size and cached status parsed.
- [ ] mpv plays a link in its own window with hardware decoding.
- [ ] A transparent GPUI overlay sits on it and follows it through move, resize, maximise, fullscreen and a monitor change.
- [ ] Memory and each addon's load time are measured from the first build, so there's a baseline (B1, B5).
- [ ] Search results are merged by the rule in B2, with tests.
- [ ] The window draws its own title bar (B4).
- [ ] The official app's numbers for the PC rows in the bar are written down.

Decide at the end: keep the two-window player, or go for `NativeView` in the fork.

## 2. Missing pieces (about 1 week)

- [ ] Image cache on disk and in memory: M5.
- [ ] Poster card in every state.
- [ ] Poster grid with 1,000 items: M4.
- [ ] Windows media session: media keys, and the title in Windows' own media controls.

## 3. Browse (2 to 3 weeks)

- [ ] Board, Discover, Details, Search, Library, Addons, Settings.
- [ ] Board painted from the last snapshot: M1, M2, M3.
- [ ] Everything reachable by keyboard; position kept on going back.
- [ ] Library changes show up in the official app on another device.

## 4. AIOStreams core (about 1.5 weeks)

A1, A2, A3, A5, A7, A11, A15 in [aiostreams.md](aiostreams.md).

- [ ] Poster to playing in one or two clicks: M6, M7.
- [ ] The list's order equals AIOStreams' order.
- [ ] Stopping AIOStreams shows the banner, and browsing goes on.
- [ ] A link that needs headers plays.
- [ ] The password is in Credential Manager and in no file or log.

## 5. Player (2 weeks)

- [ ] Everything in [player.md](player.md); A4, A6.
- [ ] M8, M9, M10, M12, M13.
- [ ] Three episodes in a row play without touching anything, on the same release when there is one.
- [ ] Resume works from this app to the phone and back.

## 6. Trakt (1.5 to 2 weeks)

T1 to T7 in [trakt.md](trakt.md).

- [ ] An episode watched here shows once in Trakt's history.
- [ ] A show paused on another Trakt app resumes at the right place.
- [ ] A recommended title plays in one tap.

## 7. AIOStreams extras (about 1 week)

A10, A12, A13, A14.

## 8. Polish

Calendar, notifications for new episodes, subtitle styling, picture in picture, and whatever still loses to the official app.
